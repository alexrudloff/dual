//! The desktop in the person's language. Texts are written in English where they are drawn, and looked up on the way to the screen.
use std::{borrow::Cow, collections::HashMap, sync::RwLock};

/// id, what its people call it, and what to call it to an agent.
pub const ALL: [(&str, &str, &str); 6] = [("en_US", "English", "English"), ("de_DE", "Deutsch", "German"), ("es_ES", "Español", "Spanish"), ("fr_FR", "Français", "French"), ("it_IT", "Italiano", "Italian"), ("pt_BR", "Português", "Brazilian Portuguese")];
/// One line for each text: English, then the others in the order above. {} is whatever stands there.
const TABLE: &str = include_str!("../share/words.tsv");

#[derive(Default)]
struct Words { on: usize, exact: HashMap<&'static str, &'static str>, forms: Vec<(Vec<&'static str>, &'static str)>, seen: HashMap<String, Option<String>> }
static WORDS: RwLock<Option<Words>> = RwLock::new(None);

/// Everything in this language from now on: us, dates, and apps that are started.
pub fn speak(id: &str) {
    let on = ALL.iter().position(|l| l.0 == id).unwrap_or(0);
    std::env::set_var("LANG", format!("{}.UTF-8", ALL[on].0));
    unsafe { libc::setlocale(libc::LC_ALL, c"".as_ptr()); }
    let mut w = Words { on, ..Default::default() };
    if on > 0 {
        for f in TABLE.lines().map(|l| l.split('\t').collect::<Vec<_>>()).filter(|f| f.len() == ALL.len()) {
            if f[0].contains("{}") { w.forms.push((f[0].split("{}").collect(), f[on])); } else { w.exact.insert(f[0], f[on]); }
        }
        // What says most is tried first.
        w.forms.sort_by_key(|f| std::cmp::Reverse(f.0.iter().map(|p| p.len()).sum::<usize>()));
    }
    *WORDS.write().unwrap() = (on > 0).then_some(w);
}
/// What to call it to an agent, if it is not English.
pub fn mine() -> Option<&'static str> { WORDS.read().unwrap().as_ref().map(|w| ALL[w.on].2) }

impl Words {
    fn find(&self, s: &str) -> Option<String> {
        if let Some(t) = self.exact.get(s) { return Some(t.to_string()) }
        self.forms.iter().find_map(|(parts, to)| {
            let mut rest = s.strip_prefix(parts[0])?.strip_suffix(parts[parts.len() - 1])?;
            let mut got = vec![];
            for p in &parts[1..parts.len() - 1] { let (a, b) = rest.split_once(p)?; got.push(a); rest = b; }
            got.push(rest);
            let mut out = to.to_string();
            for g in got { out = out.replacen("{}", &self.find(g).unwrap_or(g.into()), 1); }
            Some(out)
        })
    }
}
pub fn tr(s: &str) -> Cow<'_, str> {
    { let w = WORDS.read().unwrap(); let Some(w) = &*w else { return s.into() }; if let Some(t) = w.seen.get(s) { return t.clone().map_or(s.into(), Cow::Owned) } }
    let mut w = WORDS.write().unwrap();
    let Some(w) = &mut *w else { return s.into() };
    let t = w.find(s);
    if w.seen.len() > 2000 { w.seen.clear(); }
    w.seen.insert(s.into(), t.clone());
    t.map_or(s.into(), Cow::Owned)
}

#[test]
fn words() {
    // Some of these texts go through a shell in single quotes.
    for l in TABLE.lines() { let f: Vec<&str> = l.split('\t').collect(); assert!(f.len() == ALL.len() && f.iter().all(|t| !t.is_empty() && t.matches("{}").count() == f[0].matches("{}").count()) && f[1..].iter().all(|t| !t.contains('\'')), "{l}"); }
    speak("de_DE");
    assert_eq!((tr("Settings").as_ref(), tr("no such text").as_ref()), ("Einstellungen", "no such text"));
    assert_eq!(tr("Ada is ready. Ask for anything in plain words, or run a command. For example:").split(' ').next(), Some("Ada"));
    speak("en_US"); assert_eq!(tr("Settings"), "Settings");
}
