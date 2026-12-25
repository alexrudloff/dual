//! Agents that stay, what they do on a schedule, and how they reach a person who is away.
use crate::agent::{now, Hub, Is};
use crate::view::clock_at;
use crate::Res;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

/// An agent the person made: a name, what it is for, and the model it thinks with (empty: whichever is best then).
#[derive(Clone, Default, PartialEq)]
pub struct Kept { pub name: String, pub about: String, pub model: String }
/// Something to do again and again, or once later. `tell` is always, news or never; `by` is the app that asked for it.
#[derive(Clone, Default)]
pub struct Job { pub id: u64, pub what: String, pub when: String, pub who: String, pub tell: String, pub off: bool, pub next: i64, pub last: i64, pub ok: bool, pub result: String, pub by: String }
/// Ways to a person's phone. `chat` is who the Telegram bot listens to; until then it waits for `code`.
#[derive(Clone, Default)]
pub struct Phone { pub telegram: String, pub bot: String, pub chat: i64, pub code: String, pub ntfy: String, pub why: String }
#[derive(Default)]
pub struct Book { pub agents: Vec<Kept>, pub jobs: Vec<Job>, pub phone: Phone,
    /// The first start is behind us.
    pub met: bool }

fn s(v: &Value, k: &str) -> String { v[k].as_str().unwrap_or("").to_string() }
fn home() -> String { std::env::var("HOME").unwrap_or_default() }
fn file() -> String { home() + "/.config/dual/agents.json" }
/// Where an agent keeps what it learned.
pub fn notes(name: &str) -> String { format!("{}/agents/{name}/notes.md", home()) }

impl Book {
    pub fn load() -> Book {
        let v: Value = std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
        let p = &v["phone"];
        Book { met: v["met"] == true,
            agents: list("agents").iter().map(|a| Kept { name: s(a, "name"), about: s(a, "about"), model: s(a, "model") }).collect(),
            jobs: list("jobs").iter().map(|j| Job { id: j["id"].as_u64().unwrap_or(0), what: s(j, "what"), when: s(j, "when"), who: s(j, "who"), tell: s(j, "tell"), off: j["off"] == true, next: j["next"].as_i64().unwrap_or(0), last: j["last"].as_i64().unwrap_or(0), ok: j["ok"] == true, result: s(j, "result"), by: s(j, "by") }).collect(),
            phone: Phone { telegram: s(p, "telegram"), bot: s(p, "bot"), chat: p["chat"].as_i64().unwrap_or(0), code: s(p, "code"), ntfy: s(p, "ntfy"), why: String::new() },
        }
    }
    pub fn save(&self) -> Res<()> {
        let p = &self.phone;
        let v = json!({ "met": self.met, "agents": self.agents.iter().map(|a| json!({ "name": a.name, "about": a.about, "model": a.model })).collect::<Vec<_>>(), "jobs": self.jobs.iter().map(job).collect::<Vec<_>>(),
            "phone": { "telegram": p.telegram, "bot": p.bot, "chat": p.chat, "code": p.code, "ntfy": p.ntfy } });
        crate::settings::keep(&file(), &v)
    }
}
fn job(j: &Job) -> Value { json!({ "id": j.id, "what": j.what, "when": j.when, "who": j.who, "tell": j.tell, "off": j.off, "next": j.next, "last": j.last, "ok": j.ok, "result": j.result, "by": j.by }) }

// ---- When. "every 30m", "every 2h 08:00-22:00", "daily 08:00", "weekdays 08:00", "mon,thu 18:30", "once 2026-12-24 09:00".

const DAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
fn local(t: i64) -> libc::tm { unsafe { let mut tm = std::mem::zeroed(); libc::localtime_r(&t, &mut tm); tm } }
/// A time of day on the day `ahead` of t. Days are counted by the calendar, so clocks may change in between.
fn on(t: i64, ahead: i32, m: i32) -> (i64, usize) { let mut tm = local(t); tm.tm_mday += ahead; (tm.tm_hour, tm.tm_min, tm.tm_sec, tm.tm_isdst) = (m / 60, m % 60, 0, -1); let t = unsafe { libc::mktime(&mut tm) }; (t, tm.tm_wday as usize) }
fn minutes(s: &str) -> Option<i32> { let (h, m) = s.split_once(':')?; let (h, m) = (h.parse::<i32>().ok()?, m.parse::<i32>().ok()?); ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m) }
fn span(s: &str) -> Option<i64> { let (n, u) = s.split_at(s.find(|c: char| !c.is_ascii_digit())?); let k = match u { "s" => 1, "m" | "min" => 60, "h" => 3600, "d" => 86400, _ => return None }; n.parse::<i64>().ok().filter(|n| *n > 0 && *n < 100_000).map(|n| n * k) }
fn days(s: &str) -> Option<Vec<usize>> { match s { "daily" => Some((0..7).collect()), "weekdays" => Some((1..6).collect()), "weekends" => Some(vec![0, 6]), _ => s.split(',').map(|d| DAYS.iter().position(|x| d.get(..3) == Some(x))).collect() } }

/// "file ~/Downloads/*.pdf": not a time, but whenever such a file arrives.
pub fn watched(when: &str) -> Option<&str> { when.strip_prefix("file ") }
/// The folder, and the start and end of the names.
fn place(p: &str) -> (String, String, String) {
    let p = p.replacen('~', &home(), p.starts_with("~/") as usize);
    let (d, n) = p.rsplit_once('/').unwrap_or(("", &p));
    match n.split_once('*') { Some((a, b)) => (d.into(), a.into(), b.into()), None => (p.clone(), String::new(), String::new()) }
}
/// What arrived after `from` and has been left alone since `till`. Moving a file there counts, whatever its age.
fn arrived(p: &str, from: i64, till: i64) -> Vec<String> {
    use std::os::unix::fs::MetadataExt;
    let (d, a, b) = place(p);
    let mut v: Vec<String> = std::fs::read_dir(&d).into_iter().flatten().flatten().filter_map(|f| {
        let (n, m) = (f.file_name().into_string().ok()?, f.metadata().ok()?);
        (m.is_file() && !n.starts_with('.') && n.starts_with(&a) && n.ends_with(&b) && !n.ends_with(".crdownload") && !n.ends_with(".part") && m.ctime() > from && m.ctime() <= till).then(|| format!("{d}/{n}"))
    }).collect();
    v.sort(); v
}
/// A file is done arriving when nobody has touched it for this long.
const STILL: i64 = 2;

/// The next time after `t`, or none if there is none, or if it makes no sense. For files: from when on they are new.
pub fn next(when: &str, t: i64) -> Option<i64> {
    if watched(when).is_some() { return Some(t - STILL) }
    let w: Vec<&str> = when.split_whitespace().collect();
    match w[..] {
        ["every", n] => Some(t + span(n)?),
        ["every", n, between] => {
            let (a, b) = between.split_once('-')?; let (a, b) = (minutes(a)?, minutes(b)?);
            let at = t + span(n)?; let tm = local(at); let m = tm.tm_hour * 60 + tm.tm_min;
            // Over midnight, too.
            let inside = if a <= b { m >= a && m <= b } else { m >= a || m <= b };
            Some(if inside { at } else { let s = on(at, 0, a).0; if s >= at { s } else { on(at, 1, a).0 } })
        }
        ["once", d, m] => {
            let n: Vec<i32> = d.split('-').map(|x| x.parse().ok()).collect::<Option<_>>()?; let [y, mo, da] = n[..] else { return None }; let m = minutes(m)?;
            let mut tm: libc::tm = unsafe { std::mem::zeroed() }; (tm.tm_year, tm.tm_mon, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_isdst) = (y - 1900, mo - 1, da, m / 60, m % 60, -1);
            Some(unsafe { libc::mktime(&mut tm) }).filter(|x| *x > t)
        }
        [d, m] => { let (d, m) = (days(d)?, m.split(',').map(minutes).collect::<Option<Vec<_>>>()?); (0..9).flat_map(|i| m.iter().map(move |m| on(t, i, *m))).filter(|(x, wd)| *x > t && d.contains(wd)).map(|x| x.0).min() }
        _ => None,
    }
}
/// As it is kept: small letters, and "in 20m" as the time that is.
pub fn tidy(when: &str) -> Res<String> {
    if let Some((_, p)) = when.trim().split_once(' ').filter(|w| w.0.eq_ignore_ascii_case("file")) {
        let p = p.trim(); let p = if p.starts_with(['/', '~']) { p.to_string() } else { format!("~/{p}") };
        let d = place(&p).0;
        if d.starts_with(&home()) { let _ = std::fs::create_dir_all(&d); }
        if !std::path::Path::new(&d).is_dir() { return Err(format!("there is no folder {d}").into()) }
        return Ok(format!("file {p}"))
    }
    let mut s = when.trim().to_lowercase();
    if let Some(n) = s.strip_prefix("in ").and_then(|n| span(&n.replace(' ', ""))) { s = format!("once {}", clock_at(now() as i64 + n + 59, c"%Y-%m-%d %H:%M")); }
    if next(&s, now() as i64).is_none() { return Err(format!("{when:?} is not a time to come. Use \"every 30m\", \"every 2h 08:00-22:00\", \"daily 08:00\", \"weekdays 08:00\", \"mon,thu 18:30\", \"once 2026-12-24 09:00\", \"in 20m\", or \"file ~/Downloads/*.pdf\" for whenever one arrives").into()) }
    Ok(s)
}
/// For people.
pub fn words(when: &str) -> String {
    if let Some(p) = watched(when) { let (d, n) = p.rsplit_once('/').unwrap_or(("", p)); return if n.contains('*') { format!("When a {} file arrives in {d}", n.trim_start_matches('*')) } else { format!("When a file arrives in {p}") } }
    let w: Vec<&str> = when.split_whitespace().collect();
    let n = |n: &str| { let k = n.trim_end_matches(char::is_alphabetic); let u = match n[k.len()..].chars().next() { Some('s') => "second", Some('m') => "minute", Some('h') => "hour", _ => "day" }; if k == "1" { u.to_string() } else { format!("{k} {u}s") } };
    match w[..] {
        ["every", x] => format!("Every {}", n(x)), ["every", x, b] => format!("Every {}, {}", n(x), b.replace('-', " to ")),
        ["once", d, m] => next(when, 0).map_or(format!("Once on {d} at {m}"), |t| format!("Once, {}", clock_at(t, c"%a %e %b at %H:%M"))),
        ["daily", m] => format!("Every day at {}", m.replace(',', " and ")), ["weekdays", m] => format!("Weekdays at {}", m.replace(',', " and ")), ["weekends", m] => format!("Weekends at {}", m.replace(',', " and ")),
        [d, m] => format!("{} at {}", d.split(',').map(|d| { let mut c = d.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) }).collect::<Vec<_>>().join(", "), m.replace(',', " and ")),
        _ => when.into(),
    }
}
/// When it comes, for people.
pub fn soon(j: &Job) -> String { if watched(&j.when).is_some() { "waiting for one".into() } else { format!("next {}", away(j.next)) } }
/// How far off, for people.
pub fn away(t: i64) -> String { let d = t - now() as i64; if d < 60 { "in a moment".into() } else if d < 3600 { format!("in {} min", (d + 30) / 60) } else if clock_at(t, c"%F") == clock_at(now() as i64, c"%F") { clock_at(t, c"today at %H:%M") } else if clock_at(t, c"%F") == clock_at(now() as i64 + 86400, c"%F") { clock_at(t, c"tomorrow at %H:%M") } else { clock_at(t, c"%a %e %b at %H:%M") } }

const QUIET: &str = "NOTHING";

impl Hub {
    /// Read what is kept, and start the clock.
    pub fn wake(self: &Arc<Self>) {
        for k in &self.book.lock().unwrap().agents { self.seat(&k.name); }
        let h = self.clone();
        std::thread::spawn(move || loop { std::thread::sleep(Duration::from_secs(1)); h.tick(); });
        let h = self.clone();
        std::thread::spawn(move || h.listen());
    }
    /// A kept agent is there also when it has nothing to do.
    fn seat(&self, name: &str) { self.agents.lock().unwrap().entry(name.into()).or_default(); let _ = self.inbox.send((json!({ "cmd": "hello", "actor": name }), std::sync::mpsc::channel().0)); }
    fn tick(self: &Arc<Self>) {
        let t = now() as i64;
        let due: Vec<u64> = self.book.lock().unwrap().jobs.iter().filter(|j| !j.off && j.next > 0 && j.next <= t && watched(&j.when).is_none_or(|p| !arrived(p, j.next, t - STILL).is_empty())).map(|j| j.id).collect();
        for id in due { let _ = self.fire(id, false); }
    }
    /// Do a job now. If it or its agent is still busy, it waits its turn.
    pub fn fire(self: &Arc<Self>, id: u64, by_hand: bool) -> Res<String> {
        let j = self.book.lock().unwrap().jobs.iter().find(|j| j.id == id).cloned().ok_or("no such task")?;
        if self.agents.lock().unwrap().iter().any(|(n, g)| g.is == Is::Working && (g.job == id || (!j.who.is_empty() && *n == j.who))) { return if by_hand { Err("it is at work already".into()) } else { Ok(String::new()) } }
        let new = watched(&j.when).map_or(String::new(), |p| { let f = arrived(p, j.next, now() as i64 - STILL); if f.is_empty() { " It is started by hand, so there may be no new file.".into() } else { format!(" These have just arrived: {}.", f.join(", ")) } });
        { // On to the next time first, so that a crash does not repeat it for ever.
            let mut b = self.book.lock().unwrap();
            if let Some(j) = b.jobs.iter_mut().find(|j| j.id == id) { j.last = now() as i64; if !by_hand || j.next <= j.last { match next(&j.when, j.last) { Some(t) => j.next = t, None => (j.next, j.off) = (0, true) } } }
            b.save()?;
        }
        let last = if j.last > 0 { format!(" You did this last at {}, and answered: {:?}.", clock_at(j.last, c"%Y-%m-%d %H:%M"), j.result.chars().take(1500).collect::<String>()) } else { " This is the first time.".into() };
        let tell = match j.tell.as_str() {
            "news" => format!("The person is only told if there is something worth knowing: news, a change since last time, or a problem. If so, answer with the message itself, short enough for a phone. If not, answer with the one word {QUIET}."),
            "never" => "Nobody waits for the answer; say in one line what you did.".into(),
            _ => "Your answer is sent to the person, also on their phone: answer with the message itself, short. Do not send it yourself.".into(),
        };
        let r = self.start(&format!("{}\n\n[This runs on a schedule: {}. Now it is {}.{new}{last} Nobody is there to answer questions. {tell}]", j.what, words(&j.when), clock_at(now() as i64, c"%A %Y-%m-%d %H:%M")), None, "", &j.who, id);
        if let Err(e) = &r { self.finished(id, Is::Failed, &e.to_string(), &j.who, false); }
        self.poke(); r
    }
    /// A job's agent is done.
    pub fn finished(self: &Arc<Self>, id: u64, is: Is, out: &str, who: &str, told: bool) {
        let j = { let mut b = self.book.lock().unwrap(); let Some(j) = b.jobs.iter_mut().find(|j| j.id == id) else { return }; let old = j.clone(); (j.ok, j.result) = (is == Is::Done, out.into()); let _ = b.save(); old };
        let quiet = j.tell == "news" && out.trim().trim_matches(|c: char| !c.is_alphanumeric()).eq_ignore_ascii_case(QUIET);
        // Something that keeps failing is told once.
        let again = is == Is::Failed && !j.ok && j.last > 0 && !j.result.is_empty();
        if is == Is::Stopped || quiet || again || (told && is == Is::Done) || (j.tell == "never" && is == Is::Done) { return }
        let text = if is == Is::Failed { format!("This did not work: {}\n{out}", j.what) } else { out.to_string() };
        let _ = self.tell(who, &text);
    }
    /// Say something to the person, on the screen and on their phone. Returns how it went out.
    pub fn tell(self: &Arc<Self>, who: &str, text: &str) -> Res<String> {
        let _ = self.ask(json!({ "cmd": "say", "who": who, "text": text }));
        let p = self.book.lock().unwrap().phone.clone();
        let mut to = vec!["the screen"];
        let mut bad = vec![];
        let mut go = |name: &'static str, r: Res<()>| match r { Ok(()) => to.push(name), Err(e) => bad.push(format!("{name}: {e}")) };
        if p.chat != 0 { go("Telegram", self.telegram("sendMessage", json!({ "chat_id": p.chat, "text": if who.is_empty() { text.to_string() } else { format!("{who}: {text}") } }), 20).map(|_| ())); }
        if !p.ntfy.is_empty() { go("ntfy", post(&if p.ntfy.contains("://") { p.ntfy.clone() } else { format!("https://ntfy.sh/{}", p.ntfy) }, if who.is_empty() { "Dual" } else { who }, text)); }
        self.note(who, if bad.is_empty() { "sent" } else { "failed" }, text, &format!("to {}\n{}", to.join(", "), bad.join("\n")), 0);
        if !bad.is_empty() { let _ = self.ask(json!({ "cmd": "say", "who": "", "text": format!("Could not reach your phone. {}", bad.join(". ")) })); return Err(bad.join("; ").into()) }
        Ok(format!("shown on {}{}", to.join(" and sent to "), if to.len() == 1 { "; no phone is connected (Agents desktop, Settings, Phone)" } else { "" }))
    }

    pub fn reachable(&self) -> bool { let b = self.book.lock().unwrap(); b.phone.chat != 0 || !b.phone.ntfy.is_empty() }
    fn telegram(&self, what: &str, q: Value, secs: u64) -> Res<Value> {
        let t = self.book.lock().unwrap().phone.telegram.clone();
        let u = if t.contains("://") { format!("{t}/{what}") } else { format!("https://api.telegram.org/bot{t}/{what}") };
        // The token is part of the address, so an error must not repeat it.
        let r = crate::models::http(&u, "", Some(&q), secs).map_err(|e| e.to_string().replace(&t, "…"))?;
        if r["ok"] == true { Ok(r["result"].clone()) } else { Err(r["description"].as_str().unwrap_or("Telegram said no").into()) }
    }
    /// Connect a bot. It listens to whoever sends it the code first, and to nobody else.
    pub fn bot(self: &Arc<Self>, token: &str) -> Res<()> {
        let code = format!("{:06}", { let mut b = [0u8; 4]; std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom")?, &mut b)?; u32::from_le_bytes(b) % 1_000_000 });
        { let mut b = self.book.lock().unwrap(); (b.phone.telegram, b.phone.chat, b.phone.bot, b.phone.code) = (token.trim().into(), 0, String::new(), code); }
        let r: Res<Value> = if token.trim().is_empty() { Ok(json!({})) } else { self.telegram("getMe", json!({}), 15).map_err(|e| { let e = e.to_string(); if e.contains("key") || e.contains("40") { "Telegram does not know this token. Copy all of it from @BotFather.".to_string() } else { e }.into() }) };
        let mut b = self.book.lock().unwrap();
        match &r { Ok(v) => b.phone.bot = v["username"].as_str().unwrap_or("").into(), Err(_) => b.phone.telegram.clear() }
        b.save()?; drop(b); self.poke(); r.map(|_| ())
    }
    /// What a person texts back goes to an agent, and its answer goes back.
    fn listen(self: Arc<Self>) {
        let (mut from, mut token) = (0, String::new());
        let mut talk = None;
        loop {
            let p = self.book.lock().unwrap().phone.clone();
            if p.bot.is_empty() { std::thread::sleep(Duration::from_secs(2)); continue }
            if p.telegram != token { (from, token) = (0, p.telegram.clone()); }
            let r = self.telegram("getUpdates", json!({ "timeout": 25, "offset": from, "allowed_updates": ["message"] }), 40);
            let why = r.as_ref().err().map_or(String::new(), |e| e.to_string());
            { let mut b = self.book.lock().unwrap(); if b.phone.why != why { b.phone.why = why; drop(b); self.poke(); } }
            let Ok(all) = r else { std::thread::sleep(Duration::from_secs(10)); continue };
            for u in all.as_array().unwrap_or(&vec![]) {
                from = from.max(u["update_id"].as_i64().unwrap_or(0) + 1);
                let (chat, text) = (u["message"]["chat"]["id"].as_i64().unwrap_or(0), u["message"]["text"].as_str().unwrap_or("").trim());
                if text.is_empty() || chat == 0 { continue }
                let say = move |h: &Hub, t: &str| { let _ = h.telegram("sendMessage", json!({ "chat_id": chat, "text": t }), 20); };
                if p.chat == 0 {
                    if text.trim_start_matches("/start").trim() != p.code { continue }
                    { let mut b = self.book.lock().unwrap(); b.phone.chat = chat; let _ = b.save(); }
                    say(&self, HELLO); self.poke(); break
                }
                if chat == p.chat { self.heard(text, &mut talk, say); }
            }
        }
    }
    /// `talk` is the agent this conversation is with, until half an hour has passed.
    fn heard(self: &Arc<Self>, text: &str, talk: &mut Option<(String, i64)>, say: impl Fn(&Hub, &str) + Send + 'static) {
        let named = self.book.lock().unwrap().agents.iter().find(|k| text.split(|c: char| !c.is_alphanumeric()).next().is_some_and(|w| w.eq_ignore_ascii_case(&k.name))).map(|k| k.name.clone());
        let who = named.or_else(|| talk.take().filter(|t| now() as i64 - t.1 < 1800).map(|t| t.0));
        let who = who.or_else(|| self.main());
        match self.request(who.as_deref(), None, text, "The person writes from their phone and gets your answer there: answer with the message itself, short. ") {
            Ok(n) => { *talk = Some((n.clone(), now() as i64)); let h = self.clone(); std::thread::spawn(move || { let a = h.answer(&n); say(&h, &format!("{n}: {a}")); }); }
            Err(e) => say(self, &e.to_string()),
        }
    }
    pub fn answer(&self, n: &str) -> String { let mut all = self.agents.lock().unwrap(); loop { match all.get(n) { None => return "it is gone".into(), Some(g) if g.is != Is::Working => return if g.result.is_empty() { "Done".into() } else { g.result.clone() }, _ => all = self.changed.wait_timeout(all, Duration::from_secs(1)).unwrap().0 } } }

    /// Who does what is asked of nobody in particular: the person's first agent, if it is free.
    pub fn main(&self) -> Option<String> { let n = self.book.lock().unwrap().agents.first()?.name.clone(); let busy = self.agents.lock().unwrap().get(&n).is_some_and(|g| g.is == Is::Working); (!busy).then_some(n) }
    /// Make an agent, or change one; `old` is what it was called.
    pub fn keep(&self, old: &str, k: Kept) -> Res<()> {
        if k.name.is_empty() || !k.name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') || k.name.chars().count() > 20 { return Err("A name is one word of up to 20 letters.".into()) }
        let mut b = self.book.lock().unwrap();
        let same = |n: &str| n.eq_ignore_ascii_case(&k.name);
        if b.agents.iter().any(|a| same(&a.name) && a.name != old) || same("You") { return Err(format!("There is already someone called {}.", k.name).into()) }
        {
            let mut all = self.agents.lock().unwrap();
            // A helper that happens to have the name makes way, unless it is at work.
            if all.iter().any(|(n, g)| old != k.name && g.is == Is::Working && (n == old || same(n))) { return Err("It is at work right now; wait, or stop it first.".into()) }
            if old != k.name { all.remove(old); all.retain(|n, _| !same(n)); }
        }
        if !old.is_empty() && old != k.name { let _ = std::fs::rename(format!("{}/agents/{old}", home()), format!("{}/agents/{}", home(), k.name)); for j in b.jobs.iter_mut().filter(|j| j.who == old) { j.who = k.name.clone(); } }
        let name = k.name.clone();
        match b.agents.iter_mut().find(|a| a.name == old && !old.is_empty()) { Some(a) => *a = k, None => b.agents.push(k) }
        b.save()?; drop(b);
        self.seat(&name); self.poke(); Ok(())
    }
    /// Let an agent go, with its schedules. Its notes stay on the disk.
    pub fn dismiss(&self, name: &str) -> Res<()> {
        self.stop(name);
        let mut b = self.book.lock().unwrap();
        if !b.agents.iter().any(|a| a.name == name) { return Err(format!("no agent {name} is kept").into()) }
        b.agents.retain(|a| a.name != name); b.jobs.retain(|j| j.who != name);
        b.save()?; drop(b);
        self.agents.lock().unwrap().retain(|n, g| n != name || g.is == Is::Working);
        let _ = self.inbox.send((json!({ "cmd": "bye", "actor": name }), std::sync::mpsc::channel().0)); self.poke(); Ok(())
    }
    /// Add a schedule, or change the one with this number.
    pub fn plan(&self, mut j: Job) -> Res<Job> {
        if j.what.trim().is_empty() { return Err("Say what should be done.".into()) }
        j.when = tidy(&j.when)?;
        if !matches!(j.tell.as_str(), "always" | "news" | "never") { j.tell = "always".into(); }
        let mut b = self.book.lock().unwrap();
        if !j.who.is_empty() { j.who = b.agents.iter().find(|a| a.name.eq_ignore_ascii_case(&j.who)).ok_or_else(|| format!("no agent {} is kept", j.who))?.name.clone(); }
        j.next = next(&j.when, now() as i64).unwrap_or(0); j.off = false;
        match b.jobs.iter_mut().find(|x| x.id == j.id && j.id > 0) { Some(x) => *x = j.clone(), None => { j.id = b.jobs.iter().map(|j| j.id).max().unwrap_or(0) + 1; b.jobs.push(j.clone()); } }
        b.save()?; drop(b); self.poke(); Ok(j)
    }
    pub fn unplan(&self, id: u64) -> Res<()> { let mut b = self.book.lock().unwrap(); let n = b.jobs.len(); b.jobs.retain(|j| j.id != id); if b.jobs.len() == n { return Err("no such task".into()) } b.save()?; drop(b); self.poke(); Ok(()) }
    pub fn pause(&self, id: u64, off: bool) -> Res<()> {
        let mut b = self.book.lock().unwrap(); let j = b.jobs.iter_mut().find(|j| j.id == id).ok_or("no such task")?;
        if !off { j.next = next(&j.when, now() as i64).ok_or("Its time has passed; give it a new one.")?; }
        j.off = off; b.save()?; drop(b); self.poke(); Ok(())
    }
    /// What an app has scheduled goes when the app does, or when the copy an agent tried does.
    pub fn unplan_all(&self, by: &str) -> Res<()> { let mut b = self.book.lock().unwrap(); let n = b.jobs.len(); b.jobs.retain(|j| j.by != by); if b.jobs.len() != n { b.save()?; drop(b); self.poke(); } Ok(()) }
    /// The `schedule` tool.
    pub fn schedule(self: &Arc<Self>, me: &str, a: &Value) -> Res<String> {
        let s = |k: &str| a[k].as_str().map(str::trim);
        let id = a["id"].as_u64().or(s("id").and_then(|s| s.parse().ok())).unwrap_or(0);
        let line = |j: &Job| format!("{}. {} | {} | by {} | tell: {} | {}{}", j.id, j.what, words(&j.when), if j.who.is_empty() { "anyone" } else { &j.who }, j.tell, if j.off { "off".into() } else { soon(j) }, if j.last > 0 { format!(" | last {}: {}", if j.ok { "answer" } else { "problem" }, j.result.lines().next().unwrap_or("")) } else { String::new() });
        // A copy that is only tried knows the numbers of the person's, but leaves them alone.
        if me.ends_with(".try") && id > 0 && !self.book.lock().unwrap().jobs.iter().any(|j| j.id == id && j.by == me) { return Ok("ok".into()) }
        match s("do").unwrap_or("") {
            "list" => { let b = self.book.lock().unwrap(); Ok(if b.jobs.is_empty() { "nothing is scheduled".into() } else { b.jobs.iter().map(line).collect::<Vec<_>>().join("\n") }) }
            d @ ("add" | "change") => {
                let mut j = if d == "change" { self.book.lock().unwrap().jobs.iter().find(|j| j.id == id).cloned().ok_or("no such task; `id` is its number from list")? } else { Job { by: if crate::workshop::app(me) { me.into() } else { String::new() }, ..Job::default() } };
                for (k, f) in [("what", &mut j.what), ("when", &mut j.when), ("who", &mut j.who), ("tell", &mut j.tell)] { if let Some(v) = s(k) { *f = v.into(); } }
                let j = self.plan(j)?;
                Ok(line(&j) + if j.tell != "never" && !self.reachable() { "\nNo phone is connected, so answers only show on this computer; tell the person they can connect one on the Agents desktop under Settings, Your Phone." } else { "" })
            }
            "remove" => self.unplan(id).map(|_| "removed".into()),
            "run" => self.fire(id, true).map(|n| format!("{n} is on it")),
            d @ ("on" | "off") => self.pause(id, d == "off").map(|_| "ok".into()),
            _ => Err("`do` is missing or unknown".into()),
        }
    }
}
/// The first thing the bot says to its person.
const HELLO: &str = "Connected. Your agents will write to you here, and you can write to them. Start with a name to reach that agent.";
fn post(url: &str, title: &str, text: &str) -> Res<()> {
    let r = ureq::post(url).config().timeout_global(Some(Duration::from_secs(20))).build().header("title", title.replace(|c: char| !c.is_ascii() || c.is_control(), "")).send(text);
    r.map(|_| ()).map_err(|e| crate::models::plain(e).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn files() {
        let d = std::env::temp_dir().join(format!("arrive-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap();
        for f in ["a.pdf", "b.txt", "c.pdf.part"] { std::fs::write(d.join(f), "x").unwrap(); }
        let (p, t) = (format!("{}/*.pdf", d.display()), now() as i64);
        assert_eq!(arrived(&p, t - 10, t + 1), [format!("{}/a.pdf", d.display())]);
        assert!(arrived(&p, t + 1, t + 9).is_empty() && arrived(&p, t - 10, t - 5).is_empty());
        assert_eq!(arrived(d.to_str().unwrap(), t - 10, t + 1).len(), 2);
        std::fs::remove_dir_all(d).unwrap();
        assert_eq!(words("file ~/Downloads/*.pdf"), "When a .pdf file arrives in ~/Downloads");
    }
    /// A schedule that is quietly wrong is the kind of thing nobody notices.
    #[test]
    fn times() {
        std::env::set_var("TZ", "EST5EDT,M3.2.0,M11.1.0"); extern "C" { fn tzset(); } unsafe { tzset() };
        let at = |s: &str| next(&format!("once {s}"), 0).unwrap();
        let is = |w: &str, from: &str, to: &str| assert_eq!(next(w, at(from)), Some(at(to)), "{w} from {from}");
        is("every 30m", "2026-12-23 21:10", "2026-12-23 21:40");
        is("every 2h 08:00-22:00", "2026-12-23 21:10", "2026-12-24 08:00");
        is("every 1h 22:00-02:00", "2026-12-23 23:30", "2026-12-24 00:30");
        is("daily 08:00", "2026-12-23 08:00", "2026-12-24 08:00");
        is("daily 08:00,18:00", "2026-12-23 08:00", "2026-12-23 18:00");
        is("weekdays 08:00", "2026-12-25 09:00", "2026-12-28 08:00");
        is("mon,thu 18:30", "2026-12-24 18:30", "2026-12-28 18:30");
        is("daily 08:00", "2026-12-31 09:00", "2027-01-01 08:00");
        // The clocks change on 8 March: still eight in the morning.
        is("daily 08:00", "2026-03-07 09:00", "2026-03-08 08:00");
        for bad in ["", "every", "every 0m", "every m", "daily", "daily 25:00", "someday 08:00", "once 2020-01-01 08:00", "every 5m 8-9"] { assert_eq!(next(bad, at("2026-12-23 08:00")), None, "{bad}"); }
    }
}
