//! Turning keys into text and text into keys. The person has the keyboard they chose; agents type on a US one, with spare keys that take on any other character when needed.
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
/// Keys no keyboard here has (F13 to F24), lent to characters the layout lacks.
const SPARE: std::ops::Range<u32> = 183..195;
pub const SHIFT: u32 = 1;

/// One line for each: id, name, country, and what its keys type: plain, with Shift, with AltGr, with both. The last line is what accents make of letters. See keys.py.
const TABLE: &str = include_str!("../share/keys.txt");
const NONE: char = '\u{2400}';
static MINE: AtomicUsize = AtomicUsize::new(0);
/// The keyboards there are: id, name, country.
pub fn all() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> { TABLE.lines().map(|l| l.split('\t').collect::<Vec<_>>()).filter(|f| f.len() == 7).map(|f| (f[0], f[1], f[2])) }
pub fn choose(id: &str) { MINE.store(all().position(|k| k.0 == id).unwrap_or(0), Relaxed); }
pub fn mine() -> &'static str { all().nth(MINE.load(Relaxed)).map_or("us", |k| k.0) }
/// AltGr types something here; otherwise it is Alt.
pub fn altgr() -> bool { char(16, false, true).is_some() || char(18, false, true).is_some() }

/// The keyboard for an app: the person's, or the agents' with these characters added.
pub fn map(extra: Option<&[char]>) -> String {
    let own: String = extra.unwrap_or(&[]).iter().zip(13..).map(|(c, i)| format!("key <FK{i}> {{ type=\"ONE_LEVEL\", symbols[Group1]=[U{:04X}] }}; ", *c as u32)).collect();
    let lay = if extra.is_some() { "us".into() } else { match mine().split_once(':') { Some((l, v)) => format!("{l}({v})"), None => mine().to_string() } };
    format!("xkb_keymap {{ xkb_keycodes {{ include \"evdev+aliases(qwerty)\" }}; xkb_types {{ include \"complete\" }}; xkb_compat {{ include \"complete\" }}; xkb_symbols {{ include \"pc+{lay}+inet(evdev)\" {own}}}; }};\0")
}

const ROWS: [(u32, &str, &str); 4] = [(2, "1234567890-=", "!@#$%^&*()_+"), (16, "qwertyuiop[]", "QWERTYUIOP{}"), (30, "asdfghjkl;'`", "ASDFGHJKL:\"~"), (43, "\\zxcvbnm,./", "|ZXCVBNM<>?")];
/// A character on a US keyboard: key, modifiers.
fn us(c: char) -> Option<(u32, u32)> {
    match c { ' ' => return Some((57, 0)), '\n' => return Some((28, 0)), '\t' => return Some((15, 0)), _ => {} }
    ROWS.iter().find_map(|(k, a, b)| a.find(c).map(|i| (k + i as u32, 0)).or_else(|| b.find(c).map(|i| (k + i as u32, SHIFT))))
}

/// What a key types on the person's keyboard. An accent that waits for its letter is a combining one.
pub fn char(key: u32, shift: bool, alt: bool) -> Option<char> {
    let i = match key { 57 => return Some(' '), 2..=13 => key - 2, 16..=27 => key - 4, 30..=41 => key - 6, 43..=53 => key - 7, 86 => 47, _ => return None };
    let row = TABLE.lines().nth(MINE.load(Relaxed))?.split('\t').nth(3 + shift as usize + 2 * alt as usize)?;
    row.chars().nth(i as usize).filter(|c| *c != NONE)
}
/// The key by its letter, for shortcuts: where this keyboard has it, or else a US one.
pub fn letter(key: u32) -> char { char(key, false, false).filter(|c| c.is_ascii_alphabetic()).or_else(|| ROWS.iter().find_map(|(k, a, _)| a.chars().nth(key.checked_sub(*k)? as usize))).unwrap_or(' ') }
pub fn accent(c: char) -> bool { ('\u{300}'..='\u{36f}').contains(&c) }
/// An accent and what was typed after it.
pub fn compose(d: char, c: char) -> char {
    if c == ' ' { return match d { '\u{300}' => '`', '\u{301}' => '\'', '\u{302}' => '^', '\u{303}' => '~', '\u{308}' => '"', _ => ' ' } }
    let t: Vec<char> = TABLE.lines().last().unwrap_or("").chars().skip(2).collect();
    t.chunks_exact(3).find(|t| t[0] == d && t[1] == c).map_or(c, |t| t[2])
}

pub type Piece = (Vec<(u32, u32)>, Vec<char>);
/// Text as pieces small enough for any app to take in one go, each with the extra characters it needs.
pub fn text(s: &str) -> Vec<Piece> {
    let mut out: Vec<Piece> = vec![];
    for c in s.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')) {
        let k = us(c);
        let full = out.last().is_none_or(|(keys, x)| keys.len() >= 64 || (k.is_none() && !x.contains(&c) && x.len() >= SPARE.len()));
        if full { out.push((vec![], vec![])); }
        let (keys, x) = out.last_mut().unwrap();
        keys.push(k.unwrap_or_else(|| {
            let i = x.iter().position(|y| *y == c).unwrap_or_else(|| { x.push(c); x.len() - 1 });
            (SPARE.start + i as u32, 0)
        }));
    }
    out
}

/// "ctrl+shift+s", "Return", "alt+F4".
pub fn chord(s: &str) -> Option<(u32, u32)> {
    let mut mods = 0;
    let mut parts: Vec<&str> = s.split('+').collect();
    if s.ends_with("++") { parts.truncate(parts.len() - 2); parts.push("+"); }
    let last = parts.pop()?;
    for m in parts { mods |= match m.to_ascii_lowercase().as_str() { "shift" => 1, "ctrl" | "control" => 4, "alt" => 8, "super" | "cmd" | "meta" => 64, _ => return None }; }
    let mut ch = last.chars();
    if let (Some(c), None) = (ch.next(), ch.next()) { return us(c).map(|(k, m)| (k, m | mods)) }
    let l = last.to_ascii_lowercase();
    let k = match l.as_str() {
        "return" | "enter" => 28, "tab" => 15, "escape" | "esc" => 1, "backspace" => 14, "delete" | "del" => 111, "insert" => 110, "home" => 102, "end" => 107,
        "left" => 105, "right" => 106, "up" => 103, "down" => 108, "pageup" | "page_up" => 104, "pagedown" | "page_down" => 109, "space" => 57, "plus" => 13, "minus" => 12,
        f => { let n: u32 = f.strip_prefix('f')?.parse().ok()?; match n { 1..=10 => 58 + n, 11 | 12 => 76 + n, _ => return None } }
    };
    Some((k, mods | if l == "plus" { SHIFT } else { 0 }))
}
#[test]
fn keys() {
    assert_eq!(chord("ctrl+shift+s"), Some((31, 5))); assert_eq!(chord("ctrl++"), Some((13, 5))); assert_eq!(chord("F12"), Some((88, 0))); assert_eq!(chord("nope+a"), None); assert_eq!((char(31, true, false), char(41, false, false), char(28, false, false)), (Some('S'), Some('`'), None));
    assert_eq!(text("aA"), vec![(vec![(30, 0), (30, 1)], vec![])]);
    let t = text("éüé"); assert_eq!(t, vec![(vec![(183, 0), (184, 0), (183, 0)], vec!['é', 'ü'])]);
    assert_eq!(text(&"x".repeat(130)).len(), 3); assert_eq!(text("абвгдежзиклмно").len(), 2);
    assert_eq!((compose('\u{301}', 'e'), compose('\u{303}', 'n'), compose('\u{302}', ' '), compose('\u{301}', 'x')), ('é', 'ñ', '^', 'x'));
    assert!(TABLE.lines().filter(|l| !l.starts_with('+')).all(|l| { let f: Vec<&str> = l.split('\t').collect(); f.len() == 7 && f[3..].iter().all(|r| r.chars().count() == 48) }));
}
