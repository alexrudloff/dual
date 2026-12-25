//! What is filled in: the forms on the agents' desktop.
use super::{parts::*, *};
use crate::agent::now;
use crate::jobs::{away, next, notes, tidy, watched, words, Job, Kept};

/// To start from: title, when, what, when to tell.
pub const IDEAS: [(&str, &str, &str, &str); 3] = [
    ("Watch a website", "every 15m", "Check that https://example.com answers, and quickly. If it is down, slow or shows an error, say what is wrong.", "news"),
    ("Morning weather", "daily 08:00", "Get today's weather here from wttr.in, and say in two lines what to wear.", "always"),
    ("News on a subject", "weekdays 09:00", "Find what is new since last time about local language models. Give at most three things, each with a link.", "news"),
];

/// What is being filled in, on the right. `at` is the field with the cursor.
#[derive(Default, Clone)]
pub struct Form { pub kind: &'static str, pub old: String, pub f: Vec<(&'static str, String)>, pub at: &'static str, pub why: String }
impl Form {
    pub fn get(&self, k: &str) -> &str { self.f.iter().find(|f| f.0 == k).map_or("", |f| &f.1) }
    pub fn put(&mut self, k: &str, v: &str) { if let Some(f) = self.f.iter_mut().find(|f| f.0 == k) { f.1 = v.into(); } }
    fn new(kind: &'static str, old: &str, f: &[(&'static str, &str)]) -> Form { Form { kind, old: old.into(), at: f.first().map_or("", |f| f.0), f: f.iter().map(|f| (f.0, f.1.to_string())).collect(), why: String::new() } }
    pub fn agent(k: &Kept) -> Form { Form::new("agent", &k.name, &[("name", &k.name), ("about", &k.about), ("model", &k.model)]) }
    pub fn job(j: &Job) -> Form {
        let w: Vec<&str> = j.when.split_whitespace().collect();
        let mut f = Form::new("job", &if j.id > 0 { j.id.to_string() } else { String::new() }, &[("what", &j.what), ("rhythm", "daily"), ("path", "~/Downloads"), ("n", "30"), ("unit", "m"), ("between", ""), ("days", "mon"), ("time", "08:00"), ("date", &clock_at(now() as i64 + 86400, c"%Y-%m-%d")), ("who", &j.who), ("tell", if j.tell.is_empty() { "always" } else { &j.tell })]);
        if let Some(p) = watched(&j.when) { f.put("rhythm", "file"); f.put("path", p); return f }
        match w[..] {
            ["every", n, ..] => { let k = n.trim_end_matches(char::is_alphabetic); f.put("rhythm", "every"); f.put("n", k); f.put("unit", &n[k.len()..]); f.put("between", w.get(2).unwrap_or(&"")); }
            ["once", d, t] => { f.put("rhythm", "once"); f.put("date", d); f.put("time", t); }
            [d @ ("daily" | "weekdays"), t] => { f.put("rhythm", d); f.put("time", t); }
            [d, t] => { f.put("rhythm", "days"); f.put("days", if d == "weekends" { "sat,sun" } else { d }); f.put("time", t); }
            _ => {}
        }
        f
    }
    pub fn when(&self) -> String {
        match self.get("rhythm") {
            "every" => format!("every {}{} {}", self.get("n").trim(), self.get("unit"), self.get("between").replace(' ', "")).trim().into(),
            "file" => format!("file {}", self.get("path").trim()),
            "once" => format!("once {} {}", self.get("date").trim(), self.get("time").trim()), "days" => format!("{} {}", self.get("days"), self.get("time").replace(' ', "")), r => format!("{r} {}", self.get("time").replace(' ', "")),
        }
    }
    pub fn plan(&self) -> Job { Job { id: self.old.parse().unwrap_or(0), what: self.get("what").trim().into(), when: self.when(), who: self.get("who").into(), tell: self.get("tell").into(), ..Job::default() } }
    pub fn open(kind: &str, what: &str, hub: &crate::agent::Hub) -> Option<Form> {
        let b = hub.book.lock().unwrap();
        Some(match kind {
            "agent" => Form::agent(&b.agents.iter().find(|a| a.name == what).cloned().unwrap_or_default()),
            "job" => Form::job(&b.jobs.iter().find(|j| j.id.to_string() == what).cloned().unwrap_or_default()),
            // A new one for this agent.
            "jobfor" => Form::job(&Job { who: what.into(), when: "daily 08:00".into(), ..Job::default() }),
            "idea" => { let i = IDEAS.get(what.parse::<usize>().ok()?)?; Form::job(&Job { what: crate::words::tr(i.2).into(), when: i.1.into(), tell: i.3.into(), ..Job::default() }) }
            "task" => Form::new("task", what, &[("what", "")]),
            "hello" => Form { at: "name", ..Form::new("hello", "", &[("model", ""), ("url", ""), ("key", ""), ("name", "Ada"), ("ask", "")]) },
            "lang" => Form { at: "", ..Form::new("lang", "", &[("v", "")]) },
            "keys" => Form::new("keys", "", &[("q", ""), ("v", ""), ("try", "")]),
            "you" => Form::new("you", "", &[("name", ""), ("pw", ""), ("again", "")]),
            "net" => Form { at: "pw", ..Form::new("net", "", &[("ssid", ""), ("pw", "")]) },
            "zone" => Form::new("zone", "", &[("q", ""), ("v", "")]),
            "server" => Form::new("server", "", &[("url", ""), ("key", "")]),
            "telegram" => Form::new("telegram", "", &[("token", "")]),
            "ntfy" => Form::new("ntfy", "", &[("topic", &b.phone.ntfy)]),
            _ => return None,
        })
    }
    /// Tab goes round the fields that are typed into and showing.
    pub fn round(&mut self, back: bool) {
        let show: Vec<&'static str> = self.f.iter().map(|f| f.0).filter(|k| match *k { "url" | "key" => self.kind != "hello" || self.old == "own", "pw" => self.kind != "net" || !self.get("ssid").is_empty(), "name" | "again" | "q" | "try" | "about" | "what" | "token" | "topic" => true, "n" | "between" => self.get("rhythm") == "every", "path" => self.get("rhythm") == "file", "time" => !matches!(self.get("rhythm"), "every" | "file"), "date" => self.get("rhythm") == "once", _ => false }).collect();
        let i = show.iter().position(|k| *k == self.at).unwrap_or(0);
        if !show.is_empty() { self.at = show[(i + if back { show.len() - 1 } else { 1 }) % show.len()]; }
    }
}

impl State {
    /// The form on the right.
    pub(super) fn fill(&self, c: &mut Canvas, hits: &mut Hits, (x, y, w, h): Rect, f: &Form) {
        let title = match (f.kind, f.old.is_empty()) { ("agent", true) => "New Agent".into(), ("agent", _) => f.old.clone(), ("job", true) => "New Scheduled Task".into(), ("job", _) => "Scheduled Task".into(), ("server", _) => "Add a Model Server".into(), ("telegram", _) => "Connect Telegram".into(), ("ntfy", _) => "Notifications".into(), _ => format!("Ask {}", f.old) };
        c.text(x as f32, y + 22, Face::Bold, 20.0, WHITE, 255, &title);
        let mut ty = y + 44;
        let label = |c: &mut Canvas, ty: &mut i32, t: &str| { c.text(x as f32, *ty + 14, Face::Medium, 12.5, SOFT, 245, t); *ty += 22; };
        macro_rules! field { ($k:expr, $hint:expr, $n:expr) => { ty += self.field(c, hits, (x, ty, w), f.get($k), f.at == $k, $hint, $n, format!("f-at\t{}", $k)) + 14 } }
        macro_rules! pick { ($k:expr, $all:expr) => { { let v: Vec<(String, String, bool)> = $all.into_iter().map(|(t, v): (String, String)| { let on = f.get($k) == v; (t, format!("f-pick\t{}\t{v}", $k), on) }).collect(); ty += self.chips(c, hits, (x, ty, w), &v) + 16; } } }
        let s = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
        let hub = self.hub.clone();
        let mut buttons: Vec<(&str, String, u8)> = vec![("Save", "f-save".into(), 1), ("Cancel", "f-shut".into(), 0)];
        match f.kind {
            "agent" => {
                label(c, &mut ty, "Name"); field!("name", "Max", 1);
                label(c, &mut ty, "What it is for"); field!("about", "Looks after my website: knows how it is built, checks it, and fixes what it can.", 4);
                label(c, &mut ty, "Thinks with");
                let mut all = s(&[("Whatever is best", "")]);
                for m in hub.sources.lock().unwrap().iter().filter(|m| m.ready()) { all.push((m.name.clone(), if m.kind == "server" { m.url.clone() } else { m.name.clone() })); }
                pick!("model", all);
                if !f.old.is_empty() {
                    label(c, &mut ty, "Scheduled tasks");
                    let b = hub.book.lock().unwrap();
                    for j in b.jobs.iter().filter(|j| j.who == f.old).take(4) {
                        let q = (x - 8, ty - 2, w + 16, 26);
                        if self.on(q) { c.round(q.0, q.1, q.2, q.3, 7, WHITE, 18); }
                        let t = words(&j.when); let e = c.text(x as f32, ty + 16, Face::Medium, 13.0, 0x9fb4ff, 250, &t);
                        c.text(e + 10.0, ty + 16, Face::Text, 13.0, WHITE, 235, &fit(Face::Text, 13.0, j.what.lines().next().unwrap_or(""), (x + w) as f32 - e - 10.0));
                        hits.push((q, hit(format!("f-edit\tjob\t{}", j.id)))); ty += 26;
                    }
                    drop(b);
                    ty += 6; self.button(c, hits, x, ty, "Add…", format!("f-new\tjobfor\t{}", f.old), 0); ty += 48;
                    label(c, &mut ty, "Its notes");
                    let n = std::fs::read_to_string(notes(&f.old)).unwrap_or_default();
                    let l: Vec<String> = n.lines().filter(|l| !l.trim().is_empty()).flat_map(|l| wrap(Face::Text, 13.0, l, w as f32)).take(5).collect();
                    if l.is_empty() { c.text(x as f32, ty + 13, Face::Text, 13.0, SOFT, 230, "None yet. It writes down what helps it next time."); ty += 24; }
                    for l in &l { c.text(x as f32, ty + 13, Face::Text, 13.0, 0xc8cee4, 240, l); ty += 18; }
                    if !l.is_empty() { ty += 8; self.button(c, hits, x, ty, "Open", format!("f-notes\t{}", f.old), 0); }
                    buttons.push(("Ask Something…", format!("f-new\ttask\t{}", f.old), 0));
                    buttons.push(("Remove", format!("sure\tRemove {} and Its Tasks\tf-dismiss\t{}", f.old, f.old), 2));
                }
            }
            "job" => {
                label(c, &mut ty, "What to do"); field!("what", "Check that my website https://… answers. If not, say what is wrong.", 4);
                label(c, &mut ty, "When");
                pick!("rhythm", s(&[("Again and again", "every"), ("Every day", "daily"), ("Weekdays", "weekdays"), ("Some days", "days"), ("Once", "once"), ("When a file arrives", "file")]));
                ty -= 4;
                let small = |c: &mut Canvas, hits: &mut Hits, x: i32, ty: i32, w: i32, k: &str, hint: &str| { self.field(c, hits, (x, ty, w), f.get(k), f.at == k, hint, 1, format!("f-at\t{k}")); };
                let word = |c: &mut Canvas, x: i32, ty: i32, t: &str| c.text(x as f32, ty + 23, Face::Text, 14.0, SOFT, 245, t) as i32 + 10;
                match f.get("rhythm") {
                    "every" => {
                        let a = word(c, x, ty, "Every"); small(c, hits, a, ty, 62, "n", "30");
                        let v: Vec<_> = [("minutes", "m"), ("hours", "h"), ("days", "d")].iter().map(|(t, v)| (t.to_string(), format!("f-pick\tunit\t{v}"), f.get("unit") == *v)).collect();
                        self.chips(c, hits, (a + 72, ty + 3, w), &v); ty += 46;
                        let a = word(c, x, ty, "Only between"); small(c, hits, a, ty, 150, "between", "08:00-22:00"); word(c, a + 160, ty, "or empty"); ty += 48;
                    }
                    "days" => {
                        let d: Vec<&str> = f.get("days").split(',').collect();
                        let v: Vec<_> = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"].iter().map(|k| (k[..1].to_uppercase() + &k[1..], format!("f-day\t{k}"), d.contains(k))).collect();
                        ty += self.chips(c, hits, (x, ty, w), &v) + 10;
                        let a = word(c, x, ty, "At"); small(c, hits, a, ty, 90, "time", "08:00"); ty += 48;
                    }
                    "once" => { let a = word(c, x, ty, "On"); small(c, hits, a, ty, 120, "date", "2026-12-24"); let a = word(c, a + 132, ty, "at"); small(c, hits, a, ty, 80, "time", "08:00"); ty += 48; }
                    "file" => { let a = word(c, x, ty, "In"); small(c, hits, a, ty, w - (a - x), "path", "~/Downloads/*.pdf"); ty += 48; }
                    _ => { let a = word(c, x, ty, "At"); small(c, hits, a, ty, 150, "time", "08:00"); ty += 48; }
                }
                label(c, &mut ty, "Who does it");
                let mut all = s(&[("Anyone", "")]); all.extend(hub.book.lock().unwrap().agents.iter().map(|k| (k.name.clone(), k.name.clone())));
                pick!("who", all);
                label(c, &mut ty, "Tell me");
                pick!("tell", s(&[("Every time", "always"), ("Only news or problems", "news"), ("Never", "never")]));
                let when = f.when();
                let (t, k) = match tidy(&when).ok().and_then(|w| next(&w, now() as i64)) { Some(_) if watched(&when).is_some() => (words(&when) + ".", GOOD), Some(n) => (format!("{}. First {}.", words(&when), away(n)), GOOD), None => ("That is not a time to come. Times look like 08:00.".into(), 0xffc247) };
                for l in wrap(Face::Medium, 13.0, &t, w as f32) { c.text(x as f32, ty + 13, Face::Medium, 13.0, k, 240, &l); ty += 18; }
                if f.old.parse::<u64>().is_ok() { buttons.push(("Remove", format!("sure\tRemove This Task\tf-unplan\t{}", f.old), 2)); }
            }
            "server" => { label(c, &mut ty, "Address, in the way of OpenAI"); field!("url", "http://host:8000/v1", 1); label(c, &mut ty, "Key, if it needs one"); let dots = "•".repeat(f.get("key").chars().count()); ty += self.field(c, hits, (x, ty, w), &dots, f.at == "key", "", 1, "f-at\tkey".into()) + 14; buttons[0].0 = "Add"; }
            "telegram" => {
                for (i, l) in ["In Telegram, open @BotFather and send /newbot.", "Give it a name. It answers with a token.", "Paste the token here (Ctrl+V)."].iter().enumerate() { c.text(x as f32, ty + 16, Face::Medium, 14.0, 0x7aa2ff, 255, &(i + 1).to_string()); c.text(x as f32 + 22.0, ty + 16, Face::Text, 14.0, WHITE, 240, l); ty += 26; }
                ty += 10; field!("token", "123456789:AAE…", 1); buttons[0].0 = "Connect";
            }
            "ntfy" => {
                for l in wrap(Face::Text, 14.0, "Install the ntfy app on your phone and subscribe to a topic with a name nobody would guess. Whoever knows it can read along.", w as f32) { c.text(x as f32, ty + 16, Face::Text, 14.0, WHITE, 235, &l); ty += 21; }
                ty += 12; label(c, &mut ty, "Topic, or the address of your own server; empty turns it off"); field!("topic", "my-dual-8f3k2", 1);
            }
            _ => { label(c, &mut ty, "What should it do?"); field!("what", "", 5); buttons[0].0 = "Ask"; }
        }
        if !f.why.is_empty() { ty += 4; for l in wrap(Face::Medium, 13.0, &f.why, w as f32).iter().take(3) { c.text(x as f32, ty + 13, Face::Medium, 13.0, 0xff8a9b, 255, l); ty += 18; } }
        let mut bx = x;
        for (t, act, k) in buttons { bx += self.button(c, hits, bx, y + h - 34, t, act, k) + 8; }
    }
}
