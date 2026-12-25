//! What setting up looks like: one question on a page, the way back at the left, the way on at the right.
use super::{form::Form, parts::*, *};
use crate::setup::{choices, steps};

const RED: u32 = 0xff8a9b;
impl State {
    pub(super) fn setup(&mut self, c: &mut Canvas, soft: &Canvas) {
        let w = c.w as usize; c.each(|i, _| crate::paint::times(soft.behind((i % w) as i32, (i / w) as i32), 150) | 0xff000000);
        let mut f = self.view.form.take().unwrap();
        let mut hits: Hits = vec![];
        let w = 560.min(c.w - 40);
        let h = 700.min(c.h - TOP - 32);
        let (x, y) = ((c.w - w) / 2, TOP + (c.h - TOP - h) / 2);
        let name = settings::called(&settings::me()).unwrap_or_default();
        let (title, sub, on) = match f.kind {
            "lang" => ("Hello", "Choose your language.".to_string(), "Continue"),
            "keys" => ("Keyboard", "Choose the one in front of you, then try it below.".into(), "Continue"),
            "you" => ("About you", "Your name, and a password to unlock this computer.".into(), "Continue"),
            "net" => ("Internet", "Agents look things up, and apps come from the internet.".into(), if !f.get("ssid").is_empty() { "Join" } else if self.view.nets.lock().unwrap().as_ref().is_some_and(|n| n.online) { "Continue" } else { "Skip" }),
            "zone" => ("Time zone", "Look for your city, or a big one nearby.".into(), "Continue"),
            _ => ("Your agent", if name.is_empty() || name == settings::me() { "Say what you want in plain words, and it uses the computer for you, or builds the app you need.".into() } else { format!("{name}, this computer comes with an agent. Say what you want in plain words, and it uses the computer for you, or builds the app you need.") }, "Start"),
        };
        c.text(x as f32 - 2.0, y + 42, Face::Thin, 48.0, WHITE, 250, title);
        let mut top = y + 50;
        for l in wrap(Face::Text, 16.0, &sub, w as f32) { top += 23; c.text(x as f32, top, Face::Text, 16.0, 0xd3d7e6, 245, &l); }
        top += 24;
        // At the bottom: back, how far it is, and on. What is wrong stands above.
        let by = y + h - 36;
        let first = settings::get("setup").as_deref() != Some("done");
        let all = steps();
        let at = all.iter().position(|s| *s == f.kind).unwrap_or(0);
        if first && at > 0 { self.button(c, &mut hits, x, by, "Back", "f-back".into(), 0); }
        if first { for i in 0..all.len() as i32 { c.round(c.w / 2 - all.len() as i32 * 8 + i * 16 + 4, by + 13, 7, 7, 3, WHITE, if i as usize == at { 255 } else { 70 }); } }
        let set = match f.kind { "hello" => !f.get(if f.old == "own" { "url" } else { "model" }).is_empty(), "zone" => !f.get("v").is_empty(), _ => on != "Skip" };
        let bw = |t: &str| width(Face::Medium, 13.0, t) as i32 + 30;
        self.button(c, &mut hits, x + w - bw(on), by, on, "f-save".into(), set as u8);
        if f.kind == "hello" { self.button(c, &mut hits, x + w - bw(on) - 8 - bw("Not Now"), by, "Not Now", "f-shut".into(), 0); }
        let mut end = by - 16;
        let why = wrap(Face::Medium, 13.0, &f.why, w as f32);
        for l in why.iter().rev() { c.text(x as f32, end - 4, Face::Medium, 13.0, if f.why.ends_with('…') { 0x9fb4ff } else { RED }, 255, l); end -= 20; }
        let area = (x, top, w, end - top);
        match f.kind {
            "you" => self.about_you(c, &mut hits, area, &f),
            "net" => self.internet(c, &mut hits, area, &f),
            "hello" => self.hello(c, &mut hits, area, &mut f),
            _ => self.pick_one(c, &mut hits, area, &mut f),
        }
        self.view.form = Some(f);
        self.view.ui.extend(hits);
    }
    fn label(c: &mut Canvas, x: i32, y: &mut i32, t: &str) { c.text(x as f32, *y + 14, Face::Medium, 14.0, WHITE, 245, t); *y += 24; }
    /// One to choose, with more about it on the right.
    fn choice(&self, c: &mut Canvas, q: Rect, name: &str, right: (&str, u32), on: bool) {
        c.round(q.0, q.1, q.2, q.3, 11, WHITE, if on { 40 } else if self.on(q) { 28 } else { 14 });
        if on { c.rim(q.0, q.1, q.2, q.3, 11, 0x7aa2ff, 255); }
        let rw = width(Face::Medium, 13.0, right.0);
        c.text((q.0 + q.2 - 18) as f32 - rw, q.1 + q.3 / 2 + 5, Face::Medium, 13.0, right.1, 255, right.0);
        c.text((q.0 + 18) as f32, q.1 + q.3 / 2 + 6, Face::Medium, 16.0, WHITE, 255, &fit(Face::Medium, 16.0, name, q.2 as f32 - rw - 54.0));
    }
    /// Rows of 48 that fit in here; the wheel moves them, and the chosen one is brought into sight when `show` is set.
    fn scrolled(&mut self, n: usize, h: i32, chosen: Option<usize>) -> std::ops::Range<usize> {
        let fits = (h / 48).max(1) as usize;
        let mut from = self.view.roll as usize;
        if let Some(i) = chosen { from = from.clamp((i + 1).saturating_sub(fits), i); }
        from = from.min(n.saturating_sub(fits));
        self.view.roll = from as i32;
        from..(from + fits).min(n)
    }
    fn pick_one(&mut self, c: &mut Canvas, hits: &mut Hits, (x, mut y, w, h): Rect, f: &mut Form) {
        let mut end = y + h;
        if f.kind != "lang" { y += self.field(c, hits, (x, y, w), f.get("q"), f.at == "q", "Search", 1, "f-at\tq".into()) + 12; }
        if f.kind == "keys" { end -= 48; self.field(c, hits, (x, end + 6, w), f.get("try"), f.at == "try", "Type here to try it", 1, "f-at\ttry".into()); }
        let all = choices(f.kind, f.get("q"));
        let now = all.iter().position(|a| a.0 == f.get("v"));
        let show = std::mem::take(&mut f.old) == "show";
        for i in self.scrolled(all.len(), end - y, now.filter(|_| show)) {
            let q = (x, y, w, 42);
            self.choice(c, q, &all[i].1, (&all[i].2, SOFT), now == Some(i));
            hits.push((q, hit(format!("f-pick\tv\t{}", all[i].0)))); y += 48;
        }
        if all.is_empty() { c.text(x as f32, y + 22, Face::Text, 15.0, SOFT, 255, "Nothing by that name"); }
    }
    fn about_you(&mut self, c: &mut Canvas, hits: &mut Hits, (x, mut y, w, _): Rect, f: &Form) {
        let dots = |k: &str| "•".repeat(f.get(k).chars().count());
        Self::label(c, x, &mut y, "Your name");
        y += self.field(c, hits, (x, y, w), f.get("name"), f.at == "name", "", 1, "f-at\tname".into()) + 16;
        Self::label(c, x, &mut y, "Password");
        y += self.field(c, hits, (x, y, w), &dots("pw"), f.at == "pw", "", 1, "f-at\tpw".into()) + 16;
        Self::label(c, x, &mut y, "The same password again");
        self.field(c, hits, (x, y, w), &dots("again"), f.at == "again", "", 1, "f-at\tagain".into());
    }
    fn internet(&mut self, c: &mut Canvas, hits: &mut Hits, (x, mut y, w, h): Rect, f: &Form) {
        let end = y + h;
        let n = self.view.nets.lock().unwrap().clone();
        let Some(n) = n else { c.text(x as f32, y + 22, Face::Text, 15.0, SOFT, 255, "Looking…"); return };
        let (what, how) = match (n.online, n.wired, n.on.is_empty()) {
            (true, true, _) => ("Connected to the internet", "By cable".to_string()), (true, ..) => ("Connected to the internet", n.on.clone()),
            (_, true, _) => ("Connected, but the internet does not answer", "By cable".into()), (.., false) => ("Connected, but the internet does not answer", n.on.clone()),
            _ if n.card => ("Not connected", "Plug in a cable, or choose a Wi-Fi network".into()), _ => ("Not connected", "Plug in a cable. No Wi-Fi card was found".into()),
        };
        let q = (x, y, w, 62);
        c.round(q.0, q.1, q.2, q.3, 13, WHITE, 18);
        c.round(x + 20, y + 19, 9, 9, 4, if n.online { GOOD } else { 0xffc247 }, 255);
        c.text((x + 42) as f32, y + 28, Face::Medium, 16.0, WHITE, 255, what);
        c.text((x + 42) as f32, y + 47, Face::Text, 13.0, SOFT, 245, &how);
        y += 74;
        if !n.online && !n.card { self.button(c, hits, x, y, "Set the Address by Hand…", "ask\tAddress/bits, gateway, name server\t\tnet\t".into(), 0); }
        if !n.card { return }
        y += 6; Self::label(c, x, &mut y, "Wi-Fi");
        if n.list.is_empty() { c.text(x as f32, y + 22, Face::Text, 15.0, SOFT, 255, "No networks in reach"); }
        let ask = n.list.iter().any(|l| l.name == f.get("ssid") && l.locked);
        for i in self.scrolled(n.list.len(), end - y - if ask { 48 } else { 0 }, None) {
            let l = &n.list[i];
            let (q, on) = ((x, y, w, 42), f.get("ssid") == l.name);
            let right = if l.name == n.on { ("Connected", GOOD) } else if l.locked { ("Password", SOFT) } else { ("No password", SOFT) };
            self.choice(c, q, &l.name, right, on);
            let bx = x + w - 54 - width(Face::Medium, 13.0, right.0) as i32;
            // How strong it is.
            for b in 0..4 { c.round(bx + b * 6, y + 27 - b * 4, 4, 4 + b * 4, 1, WHITE, if l.bars > b { 230 } else { 60 }); }
            hits.push((q, hit(format!("f-pick\tssid\t{}", if l.name == n.on { "" } else { &l.name })))); y += 48;
            if on && ask { let dots = "•".repeat(f.get("pw").chars().count()); self.field(c, hits, (x, y, w), &dots, f.at == "pw", "Its password", 1, "f-at\tpw".into()); y += 48; }
        }
    }
    /// What the first agent thinks with, and its name.
    fn hello(&mut self, c: &mut Canvas, hits: &mut Hits, (x, mut y, w, h): Rect, f: &mut Form) {
        let sources = self.hub.sources.lock().unwrap().clone();
        let key = |m: &crate::models::Source| if m.kind == "server" { m.url.clone() } else { m.name.clone() };
        let own = f.old == "own";
        if !own && f.get("model").is_empty() { if let Some(m) = sources.iter().find(|m| m.ready()) { f.put("model", &key(m)); } }
        // Name, what is on the right, chosen, what a click does.
        let mut rows: Vec<(String, (&str, u32), bool, String)> = vec![];
        for l in crate::models::LABS {
            let up = sources.iter().any(|s| s.kind == l.0 && s.ready());
            rows.push((l.1.split(' ').next().unwrap_or("").into(), if up { ("Signed in", GOOD) } else { ("Sign In or Create an Account", 0x9fb4ff) }, up && !own && f.get("model") == l.1, if up { format!("f-pick\tmodel\t{}", l.1) } else { format!("f-login\t{}", l.0) }));
        }
        for m in sources.iter().filter(|m| m.kind == "server" && m.ready()) { rows.push((m.name.clone(), ("Connected", GOOD), !own && f.get("model") == m.url, format!("f-pick\tmodel\t{}", m.url))); }
        rows.push(("Your own model".into(), if own { ("", SOFT) } else { ("Enter Address", 0x9fb4ff) }, own, "f-own".into()));
        Self::label(c, x, &mut y, "Give it a name");
        y += self.field(c, hits, (x, y, w), f.get("name"), f.at == "name", "Ada", 1, "f-at\tname".into()) + 14;
        Self::label(c, x, &mut y, "Choose the AI it thinks with");
        let room = h - 116 - if own { 92 } else { 0 };
        for i in self.scrolled(rows.len(), room, rows.iter().position(|r| r.2)) {
            let (n, right, on, act) = &rows[i];
            let q = (x, y, w, 42);
            self.choice(c, q, n, *right, *on);
            hits.push((q, hit(act.clone()))); y += 48;
        }
        if own {
            y += self.field(c, hits, (x, y, w), f.get("url"), f.at == "url", "Address, such as http://192.168.1.20:11434", 1, "f-at\turl".into()) + 10;
            let dots = "•".repeat(f.get("key").chars().count());
            self.field(c, hits, (x, y, w), &dots, f.at == "key", "Key, if it needs one", 1, "f-at\tkey".into());
        }
    }
}
