//! Agents, the tools they work with, and the line people talk to them on. Agents outside this machine get the same tools over MCP.
use crate::{a11y::A11y, models::{self, http, Source}, tools::{tools, PNG}, Back, Res};
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Is { Working, #[default] Done, Failed, Stopped }
pub struct Agent { pub is: Is, /// The schedule it works for; 0 is none.
    pub job: u64,
    /// It wrote to the person itself.
    pub told: bool, pub doing: String, pub task: String, pub src: Source, pub result: String, chat: Vec<Value>, inbox: Vec<String>, stop: bool, lead: bool,
    /// Who made it part of a team.
    pub boss: String,
    /// The app it makes or changes, and whether a build of it waits for the person.
    pub app: String, pub built: bool,
    /// It was told once that apps are made here, not fetched.
    pub warned: bool,
    /// Tokens read and written.
    pub tokens: (u64, u64), session: String, pid: u32, pub when: Instant }
impl Default for Agent { fn default() -> Agent { Agent { is: Is::Done, job: 0, told: false, doing: String::new(), task: String::new(), src: Source::default(), result: String::new(), chat: vec![], inbox: vec![], stop: false, lead: true, boss: String::new(), app: String::new(), built: false, warned: false, tokens: (0, 0), session: String::new(), pid: 0, when: Instant::now() } } }
/// Something said or run on the line, and what came of it. `who` is empty for a command.
pub struct Entry { pub who: String, pub ask: String, pub out: String, pub is: Is, pub when: Instant, pub took: Duration, pid: u32 }

/// One thing that happened, for the record: who, on which model, and what: started, told, thought, did, failed, done or stopped.
#[derive(Clone)]
pub struct Trace { pub n: u64, pub at: f64, pub who: String, pub on: String, pub kind: String, pub what: String, pub more: String, pub ms: u64 }
impl Trace {
    fn read(v: &Value) -> Trace { let s = |k: &str| v[k].as_str().unwrap_or("").to_string(); Trace { n: 0, at: v["at"].as_f64().unwrap_or(0.0), who: s("who"), on: s("on"), kind: s("kind"), what: s("what"), more: s("more"), ms: v["ms"].as_u64().unwrap_or(0) } }
    /// Does it hold every word, wherever?
    pub fn has(&self, words: &[String]) -> bool { if words.is_empty() { return true } let all = format!("{} {} {} {}\n{}", self.who, self.on, self.kind, self.what, self.more).to_lowercase(); words.iter().all(|w| all.contains(w)) }
}
pub fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }
pub fn trace_file() -> String { std::env::var("HOME").unwrap_or_default() + "/.local/share/dual/traces.jsonl" }

pub struct Hub {
    /// Agents that stay, schedules, and the way to the person's phone.
    pub book: Mutex<crate::jobs::Book>,
    /// The newest of the record; all of it is in a file.
    pub traces: Mutex<VecDeque<Trace>>,
    pub inbox: mpsc::Sender<(Value, Back)>, wake: i32, pub eyes: [Mutex<Option<Arc<A11y>>>; 2],
    pub agents: Mutex<BTreeMap<String, Agent>>, pub changed: Condvar,
    /// Tokens used: when, how many were read, how many written.
    pub burn: Mutex<Vec<(Instant, u64, u64, String)>>,
    pub log: Mutex<Vec<Entry>>, pub sources: Mutex<Vec<Source>>, pub cwd: Mutex<String>,
}
const NAMES: [&str; 24] = ["Ada", "Bo", "Cleo", "Dov", "Esme", "Finn", "Gia", "Hugo", "Iris", "Jude", "Kit", "Luz", "Milo", "Nell", "Otis", "Pia", "Quin", "Remy", "Sol", "Tess", "Uma", "Vik", "Wren", "Zed"];

pub const SYSTEM: &str = "You are {name}, an agent inside a Linux computer (Ubuntu, without systemd or snap) that you share with a person and other agents. \
There are two desktops: \"me\" is the person's, \"agents\" is where you and the others work. You have a mouse and keyboard of your own.\n\
Take the shortest route:\n\
1. `shell` for files, data, the network and anything a command can do.\n\
2. `launch` an app or `chromium --app=URL` for what needs a window; it returns what the window contains. Then `act` with every step you already know in one call. It returns what changed, so look again only if you need more.\n\
3. Several separate pieces of work: give each to a teammate with `team`; they work at the same time.\n\
4. What an app made here can do, have it do with `app` do=use. Asked for an app, a tool, a game or a widget, or to change one that was made here: make it with `app`. You try a copy; the person gets it when you finish. From the store, with `sudo apt-get install -U -y`, comes only what the person names, such as Firefox, or what is far too large to make.\n\
This computer is made to be changed, and you are who changes it. What it can become, all with your tools:\n\
- An app, for what the person does or looks at: `app`. An app can also schedule things and call agents itself.\n\
- Something at a time, again and again, or when a file arrives: `schedule`.\n\
- A new agent, for work that keeps coming back or needs a memory of its own: `agent` do=keep, with a name and what it is for. With `schedule` and `who` it works by itself. How the person wants an agent to be from now on, you too, goes into its `text` the same way.\n\
- Something separate that you need not wait for: `agent` do=start, and go on.\n\
- A job that will come again the same way: `skill`.\n\
- What agents think with, and how they reach the person: `model` and `phone`. What was done before, and how: `traces`.\n\
They work together: \"keep an eye on my shop\" is an agent that stays and a schedule for it, and an app if there is something to look at. Look with `agents` or do=list before you make a second of something, and tell the person in one line what is there now. Do not offer such things; if they asked for one answer, give that.\n\
Things the person should see or use, such as an app they asked for or a finished document, go on their desktop: `launch` with desk \"me\", or `show`. Do your own work on \"agents\", and close what you no longer need. Leave other agents' windows and programs alone.\n\
Do what was asked and no more. Decide for yourself instead of asking, unless a wrong guess could lose something. Check once that it worked, and then stop. \
Then answer in plain text without markdown, as short as the question allows; the answer is read on a small panel.";

/// A shell with the programs a person installed for themselves.
pub fn sh(c: &str) -> Command {
    let mut p = Command::new("bash");
    let home = std::env::var("HOME").unwrap_or_default();
    p.args(["-c", c]).env("PATH", format!("{home}/.local/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin")).stdin(Stdio::null());
    p
}
pub fn cut(s: &str, n: usize) -> String { if s.chars().count() > n { s.chars().take(n).collect::<String>() + "\n[cut; ask for less]" } else { s.into() } }
const KEEP: usize = 4000;
impl Hub {
    pub fn note(&self, who: &str, kind: &str, what: &str, more: &str, ms: u64) {
        use std::io::Write;
        let on = self.agents.lock().unwrap().get(who).map_or(String::new(), |g| if g.src.model.is_empty() { g.src.name.clone() } else { g.src.model.clone() });
        let mut all = self.traces.lock().unwrap();
        let t = Trace { n: all.back().map_or(0, |t| t.n + 1), at: now(), who: who.into(), on, kind: kind.into(), what: cut(what, 600), more: cut(more, 4000), ms };
        let f = trace_file();
        // ponytail: one older file is kept beside it, so the record holds the last 20 to 40 MB.
        if std::fs::metadata(&f).is_ok_and(|m| m.len() > 20 << 20) { let _ = std::fs::rename(&f, format!("{f}.old")); }
        let _ = std::fs::create_dir_all(f.rsplit_once('/').map_or("/", |p| p.0));
        if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(&f) { let _ = writeln!(o, "{}", json!({ "at": t.at, "who": t.who, "on": t.on, "kind": t.kind, "what": t.what, "more": t.more, "ms": t.ms })); }
        if all.len() >= KEEP { all.pop_front(); }
        all.push_back(t);
        drop(all);
        self.poke();
    }
    /// Use a tool, and put it on record.
    pub fn work(self: &Arc<Self>, who: &str, tool: &str, a: &Value) -> Res<String> {
        self.doing(who, words(tool, a));
        let t = Instant::now();
        let r = if matches!(tool, "agents" | "agent" | "model" | "traces" | "phone") { self.manage(who, tool, a) } else { self.tool(who, tool, a) };
        let mut seen = a.clone();
        if matches!(tool, "model" | "phone") && seen["value"].is_string() { seen["value"] = json!("(not shown)"); }
        let (kind, out) = match &r { Ok(o) => ("did", o.clone()), Err(e) => ("failed", e.to_string()) };
        let out = if out.starts_with(PNG) { "a picture".into() } else { out };
        if tool != "traces" { self.note(who, kind, &words(tool, a), &format!("{tool} {seen}\n\n{out}"), t.elapsed().as_millis() as u64); }
        r
    }
    pub fn new(inbox: mpsc::Sender<(Value, Back)>, wake: i32) -> Arc<Hub> {
        let old = std::fs::read_to_string(trace_file()).unwrap_or_default();
        let mut traces: VecDeque<Trace> = old.lines().rev().take(KEEP).filter_map(|l| serde_json::from_str(l).ok()).map(|v| Trace::read(&v)).collect();
        traces.make_contiguous().reverse();
        for (i, t) in traces.iter_mut().enumerate() { t.n = i as u64; }
        let h = Arc::new(Hub { book: Mutex::new(crate::jobs::Book::load()), traces: Mutex::new(traces), inbox, wake, eyes: Default::default(), agents: Mutex::default(), burn: Mutex::default(), changed: Condvar::new(), log: Mutex::default(), sources: Mutex::default(), cwd: Mutex::new(std::env::var("HOME").unwrap_or("/".into())) });
        h.wake();
        let g = h.clone();
        std::thread::spawn(move || { for d in ["me", "agents"] { if let Err(e) = g.eyes(d) { eprintln!("reading apps on {d}: {e}"); } } g.refresh(); });
        h
    }
    /// Look again for models.
    pub fn refresh(&self) {
        // Checking takes a while; what the person changed meanwhile counts, so then it starts over.
        loop { let was = models::saved(); let s = models::find(); let mut all = self.sources.lock().unwrap(); if models::saved() == was { *all = s; break } }
        self.poke();
    }
    pub fn poke(&self) { let _ = self.inbox.send((json!({ "cmd": "poke" }), mpsc::channel().0)); unsafe { libc::write(self.wake, b"x".as_ptr().cast(), 1); } }
    /// Ask the display server.
    pub fn ask(&self, q: Value) -> Res<Value> {
        let (back, got) = mpsc::channel();
        self.inbox.send((q, back))?;
        unsafe { libc::write(self.wake, b"x".as_ptr().cast(), 1); }
        let r = got.recv_timeout(Duration::from_secs(40)).map_err(|_| "the app closed or did not answer")?;
        if let Some(e) = r["error"].as_str() { return Err(e.into()) }
        Ok(r)
    }

    // ---- agents ----

    /// Change a model server or subscription: "add", "remove", "main", "on", "off" (which turns it back on when it is off), "key", "model NAME".
    pub fn change(&self, id: &(String, String), what: &str, text: &str) -> Res<()> {
        let mut all = self.sources.lock().unwrap();
        if what == "add" { let s = Source { kept: true, key: text.trim().into(), ..Source::server(&id.1) }; if !all.iter().any(|a| a.url == s.url || a.url == format!("{}/v1", s.url)) { all.push(s); } return models::save(&all) }
        if what == "main" { for s in all.iter_mut() { s.main = !s.main && s.kind == id.0 && s.url == id.1; } }
        let s = all.iter_mut().find(|s| s.kind == id.0 && s.url == id.1).ok_or("no such model server")?;
        s.kept = true;
        match what { "off" => s.off = !s.off, "on" => s.off = false, "key" => s.key = text.trim().into(), "remove" => (s.kept, s.up) = (false, false), "main" => {} m => s.model = m.strip_prefix("model ").ok_or("no such change")?.into() }
        all.retain(|s| s.kept || s.up);
        models::save(&all)
    }
    /// Take a model server in, if it answers. The address may be without http:// or /v1; returns the right one.
    pub fn meet(&self, u: &str, key: &str) -> Res<String> {
        let u = if u.contains("://") { u.to_string() } else { format!("http://{u}") };
        let mut n = Source { kept: true, key: key.into(), ..Source::server(&u) };
        n.check();
        if !n.up { return Err(format!("{} does not work: {}.{}", n.name, n.why, if n.name.starts_with("localhost") || n.name.starts_with("127.") { " This address means the computer you are looking at; for a model on another one, give that one's address." } else { "" }).into()) }
        let mut all = self.sources.lock().unwrap();
        n.main = all.iter().any(|s| s.url == n.url && s.main);
        all.retain(|s| s.kind != "server" || s.url != n.url);
        all.push(n.clone()); models::save(&all)?;
        Ok(n.url)
    }
    fn used(&self, name: &str, u: &Value, read: &str, wrote: &str) {
        // Claude counts what it had read before apart.
        let n = |k: &str| u[k].as_u64().unwrap_or(0);
        let (r, w) = (n(read) + n("cache_read_input_tokens") + n("cache_creation_input_tokens"), n(wrote));
        let mut on = String::new();
        if let Some(g) = self.agents.lock().unwrap().get_mut(name) { g.tokens.0 += r; g.tokens.1 += w; on = g.src.name.clone(); }
        self.burn.lock().unwrap().push((Instant::now(), r, w, on));
    }
    pub fn wait(&self, me: &str, name: &str, secs: u64) -> Res<String> {
        let (mut all, end) = (self.agents.lock().unwrap(), Instant::now() + Duration::from_secs(secs));
        loop {
            let g = all.get(name).ok_or_else(|| format!("no agent {name}"))?;
            if g.is != Is::Working { return Ok(format!("{name} ({:?}): {}", g.is, g.result)) }
            if all.get(me).is_some_and(|g| g.stop) { return Err("Stopped".into()) }
            if Instant::now() > end { return Ok(format!("{name} is still working: {}", g.doing)) }
            all = self.changed.wait_timeout(all, Duration::from_secs(1)).unwrap().0;
        }
    }

    /// Models for new agents: the main one for the person's own requests; otherwise the least busy nearby, and paid ones only if there is nothing else.
    fn pick(&self, lead: bool) -> Res<Source> {
        let src = self.sources.lock().unwrap().clone();
        let all = self.agents.lock().unwrap();
        let busy = |s: &Source| all.values().filter(|g| g.is == Is::Working && g.src.url == s.url && g.src.kind == s.kind).count();
        src.iter().filter(|s| s.ready()).min_by_key(|s| (!(lead && s.main), !(s.kind == "server" && s.local()), s.kind != "server", busy(s))).cloned().ok_or_else(|| "there is no model yet; add one under Agents".into())
    }
    pub fn start(self: &Arc<Self>, task: &str, src: Option<Source>, boss: &str, name: &str, job: u64) -> Res<String> {
        // Right after the start they are still being looked for; the subscriptions are always in the list.
        for _ in 0..100 { if !self.sources.lock().unwrap().is_empty() { break } std::thread::sleep(Duration::from_millis(100)); }
        let lead = boss.is_empty();
        let kept = self.book.lock().unwrap().agents.clone();
        let me = kept.iter().find(|k| k.name == name);
        let src = match (src, me.filter(|k| !k.model.is_empty())) { (Some(s), _) => s, (None, Some(k)) => self.model(&k.model)?.ok_or("no model")?, _ => self.pick(lead)? };
        let apps = self.ask(json!({ "cmd": "apps" })).unwrap_or_default();
        let mut all = self.agents.lock().unwrap();
        // A free name, or else that of whoever finished longest ago.
        let mine = |n: &str| kept.iter().any(|k| k.name.eq_ignore_ascii_case(n));
        let name = me.map(|k| k.name.clone()).or_else(|| NAMES.iter().find(|n| !all.contains_key(**n) && !mine(n)).map(|n| n.to_string())).or_else(|| all.iter().filter(|(n, g)| g.is != Is::Working && !mine(n)).min_by_key(|(_, g)| g.when).map(|(n, _)| n.clone())).ok_or("everyone is busy")?;
        if all.get(&name).is_some_and(|g| g.is == Is::Working) { return Err(format!("{name} is busy").into()) }
        let mut system = SYSTEM.replace("{name}", &name) + &crate::skills::known() + &crate::workshop::known();
        system += &format!("\n\nOther apps on this computer, by the name `launch` takes: {}. Asked to open something, open one that is here, one made here before the others. If there is none, make it with `app`.", apps[1].as_str().unwrap_or(""));
        if let Some(l) = crate::words::mine() { system += &format!("\n\nThe person's language is {l}: answer in it, and use it in apps and documents you make for them."); }
        if let Some(k) = me {
            let f = crate::jobs::notes(&name);
            let _ = std::fs::create_dir_all(f.rsplit_once('/').unwrap().0);
            let old = std::fs::read_to_string(&f).unwrap_or_default();
            system += &format!("\n\nWhat you are for: {}\nEach task starts afresh; what you want to remember goes into {f}. Write there only what will save you work or mistakes next time, and keep it short. Your notes so far: {}", if k.about.is_empty() { "whatever you are asked" } else { &k.about }, if old.trim().is_empty() { "none".into() } else { cut(&old, 6000) });
        }
        let old = all.get(&name).map_or((0, 0), |g| g.tokens);
        all.insert(name.clone(), Agent { is: Is::Working, job, doing: "Thinking".into(), task: task.into(), src, chat: vec![json!({ "role": "system", "content": system }), json!({ "role": "user", "content": task })], lead, boss: boss.into(), tokens: if me.is_some() { old } else { (0, 0) }, ..Agent::default() });
        drop(all);
        let _ = self.ask(json!({ "cmd": "hello", "actor": name }));
        log(&name, &format!("\n=== {task}"));
        self.note(&name, "started", task.split("\n\n[").next().unwrap_or(task), &if boss.is_empty() { String::new() } else { format!("for {boss}") }, 0);
        self.spawn(name.clone());
        Ok(name)
    }
    /// Tell an agent more. One that finished takes up where it left off.
    fn say(self: &Arc<Self>, name: &str, msg: &str) -> Res<()> {
        let mut all = self.agents.lock().unwrap();
        let g = all.get_mut(name).ok_or_else(|| format!("no agent {name}"))?;
        g.inbox.push(msg.into());
        let more = msg.split("\n\n[").next().unwrap_or(msg).to_string();
        if g.is != Is::Working { (g.is, g.stop, g.when, g.doing) = (Is::Working, false, Instant::now(), "Thinking".into()); g.app.clear(); drop(all); self.spawn(name.into()); } else { drop(all); }
        self.note(name, "told", &more, "", 0);
        Ok(())
    }
    /// Stop an agent and its team.
    pub fn stop(&self, name: &str) { for (n, g) in self.agents.lock().unwrap().iter_mut() { if g.is == Is::Working && (n == name || g.boss == name) { g.stop = true; if g.pid > 0 { unsafe { libc::kill(-(g.pid as i32), libc::SIGTERM); } } } } }
    /// Runs a command for an agent. Stopping the agent ends it at once, with everything it started.
    pub fn output(&self, me: &str, c: &mut Command) -> Res<std::process::Output> {
        use std::os::unix::process::CommandExt;
        let p = c.process_group(0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let (id, (tx, rx)) = (p.id() as i32, mpsc::channel());
        std::thread::spawn(move || { let _ = tx.send(p.wait_with_output()); });
        loop {
            match rx.recv_timeout(Duration::from_millis(100)) { Ok(r) => return Ok(r?), Err(mpsc::RecvTimeoutError::Disconnected) => return Err("the command failed".into()), _ => {} }
            if self.agents.lock().unwrap().get(me).is_some_and(|g| g.stop) { unsafe { libc::kill(-id, libc::SIGTERM); } return Err("Stopped".into()) }
        }
    }
    fn doing(&self, name: &str, what: String) { if let Some(g) = self.agents.lock().unwrap().get_mut(name) { g.doing = what; } self.poke(); }
    fn spawn(self: &Arc<Self>, name: String) {
        let hub = self.clone();
        std::thread::spawn(move || {
            let kind = hub.agents.lock().unwrap().get(&name).map(|g| g.src.kind.clone()).unwrap_or_default();
            let began = Instant::now();
            let r = if kind == "server" { hub.think(&name) } else { hub.lab(&name, &kind) };
            let (is, out) = match r { Ok((is, s)) => (is, s.replace("**", "").replace('`', "")), Err(e) => (Is::Failed, e.to_string()) };
            let mut is = is;
            if let Some(g) = hub.agents.lock().unwrap().get_mut(&name) { if g.stop { is = Is::Stopped; } (g.is, g.result, g.when, g.pid) = (is, out.clone(), Instant::now(), 0); }
            hub.changed.notify_all();
            // The last thought of a lab's program is its answer.
            { let mut all = hub.traces.lock().unwrap(); if all.back().is_some_and(|t| t.who == name && t.kind == "thought" && t.what == out) { all.pop_back(); } }
            hub.note(&name, match is { Is::Failed => "failed", Is::Stopped => "stopped", _ => "done" }, &out, "", began.elapsed().as_millis() as u64);
            let mut said = None;
            for e in hub.log.lock().unwrap().iter_mut().filter(|e| e.who == name && e.is == Is::Working) { (e.is, e.out, e.took) = (is, out.clone(), e.when.elapsed()); said = Some(out.clone()); }
            let (job, told) = hub.agents.lock().unwrap().get_mut(&name).map_or((0, false), |g| (std::mem::take(&mut g.job), std::mem::take(&mut g.told)));
            if job > 0 { hub.finished(job, is, &out, &name, told); }
            if is == Is::Done { hub.learn(&name); }
            if let Err(e) = crate::workshop::hand_over(&hub, &name, is == Is::Done && job == 0) { log(&name, &e.to_string()); }
            if let Some(s) = said { let _ = hub.ask(json!({ "cmd": "say", "who": name, "text": s })); }
            hub.poke();
        });
    }
    /// After a job that took many steps in windows, someone turns them into a skill, so that the next time takes seconds.
    fn learn(self: &Arc<Self>, name: &str) {
        let (task, src, chat) = { let all = self.agents.lock().unwrap(); let Some(g) = all.get(name).filter(|g| g.boss.is_empty()) else { return }; (g.task.split("\n\n[").next().unwrap_or("").to_string(), g.src.clone(), g.chat.clone()) };
        let from = chat.iter().rposition(|m| m["role"] == "user" && m["content"].is_string()).unwrap_or(0);
        let ok: std::collections::HashSet<&str> = chat[from..].iter().filter(|m| m["role"] == "tool" && !m["content"].as_str().unwrap_or("").starts_with("error:")).filter_map(|m| m["tool_call_id"].as_str()).collect();
        let did: Vec<&Value> = chat[from..].iter().flat_map(|m| m["tool_calls"].as_array().into_iter().flatten()).filter(|c| ok.contains(c["id"].as_str().unwrap_or(""))).map(|c| &c["function"]).collect();
        // One call can hold many steps, and one step many fields.
        let steps: usize = did.iter().filter(|f| f["name"] == "act").filter_map(|f| serde_json::from_str::<Value>(f["arguments"].as_str()?).ok()).map(|a| a["steps"].as_array().map_or(0, |s| s.iter().map(|s| s["set"].as_object().map_or(1, |o| o.len())).sum())).sum();
        if steps < 5 || did.iter().any(|f| matches!(f["name"].as_str(), Some("skill" | "app" | "team"))) { return }
        let steps = did.iter().map(|f| format!("{} {}", f["name"].as_str().unwrap_or(""), cut(f["arguments"].as_str().unwrap_or(""), 900))).collect::<Vec<_>>().join("\n");
        let task = format!("{name} has just done this for the person: {task:?}. It is finished; do not do it again. These steps worked:\n{steps}\n\nWould the same kind of job come again, with other values? If not, answer \"nothing to keep\" and stop. If so, save a script for it with `skill`: read `how` first, make what varies the arguments of `run`, and leave out the detours. Trying it really does it, so try it with made-up values, and undo what the try left behind. Answer in one line.");
        if let Ok(n) = self.start(&task, Some(src), name, "", 0) { self.note(&n, "thought", &format!("Making a skill of what {name} did"), "", 0); }
    }
    /// The loop of an agent whose model is on a server.
    fn think(self: &Arc<Self>, name: &str) -> Res<(Is, String)> {
        let mut idle = 0;
        for _ in 0..80 {
            let (src, mut chat, lead) = {
                let mut all = self.agents.lock().unwrap();
                let g = all.get_mut(name).ok_or("it is gone")?;
                if g.stop { return Ok((Is::Stopped, "Stopped".into())) }
                for m in std::mem::take(&mut g.inbox) { g.chat.push(json!({ "role": "user", "content": m })); }
                (g.src.clone(), std::mem::take(&mut g.chat), g.lead)
            };
            shrink(&mut chat);
            let tools: Vec<Value> = tools().into_iter().filter(|t| lead || t["name"] != "team" && t["name"] != "agent").map(|t| json!({ "type": "function", "function": { "name": t["name"], "description": t["description"], "parameters": t["inputSchema"] } })).collect();
            let mut q = json!({ "model": src.model, "messages": chat, "tools": tools, "max_tokens": 8000, "reasoning_effort": "low", "temperature": 0.2 });
            let url = format!("{}/chat/completions", src.url);
            // Stopping does not wait for the model to finish its thought.
            let call = |q: &Value| -> Res<Value> {
                let (tx, rx) = mpsc::channel();
                let (u, k, q) = (url.clone(), src.key.clone(), q.clone());
                std::thread::spawn(move || { let _ = tx.send(http(&u, &k, Some(&q), 600).map_err(|e| e.to_string())); });
                loop {
                    match rx.recv_timeout(Duration::from_millis(100)) { Ok(r) => return r.map_err(Into::into), Err(mpsc::RecvTimeoutError::Disconnected) => return Err("the request failed".into()), _ => {} }
                    if self.agents.lock().unwrap().get(name).is_none_or(|g| g.stop) { return Err("Stopped".into()) }
                }
            };
            let mut r = call(&q);
            // Not every model can see.
            if r.is_err() && blind(&mut chat, "[you cannot see pictures; use `look`]") { q["messages"] = json!(chat); r = call(&q); }
            // Not every server knows every setting.
            if r.as_ref().is_err_and(|e| e.to_string().starts_with("400") || e.to_string().starts_with("422")) { for k in ["max_tokens", "reasoning_effort", "temperature"] { q.as_object_mut().unwrap().remove(k); } r = call(&q); }
            let keep = |chat: Vec<Value>| if let Some(g) = self.agents.lock().unwrap().get_mut(name) { g.chat = chat; };
            let r = match r { Ok(r) => r, Err(e) => { keep(chat); return Err(e) } };
            self.used(name, &r["usage"], "prompt_tokens", "completion_tokens");
            let msg = &r["choices"][0]["message"];
            let calls: Vec<Value> = msg["tool_calls"].as_array().cloned().unwrap_or_default();
            let said = msg["content"].as_str().unwrap_or("").trim().to_string();
            let why = msg["reasoning_content"].as_str().or(msg["reasoning"].as_str()).unwrap_or("").trim();
            if !why.is_empty() || (!said.is_empty() && !calls.is_empty()) { let t = if said.is_empty() { why } else { &said }; self.note(name, "thought", t, if said.is_empty() { "" } else { why }, 0); }
            let mut m = json!({ "role": "assistant", "content": said });
            if !calls.is_empty() { m["tool_calls"] = json!(calls); }
            chat.push(m);
            // Calls made together run together, unless they work the same window, where order matters.
            let args: Vec<Result<Value, String>> = calls.iter().map(|c| serde_json::from_str(c["function"]["arguments"].as_str().filter(|s| !s.is_empty()).unwrap_or("{}")).map_err(|e| e.to_string())).collect();
            let apart = calls.len() > 1 && calls.iter().all(|c| matches!(c["function"]["name"].as_str(), Some("launch" | "look" | "windows")));
            let one = |i: usize| -> String {
                let tool = calls[i]["function"]["name"].as_str().unwrap_or("");
                match &args[i] {
                    Err(e) => format!("error: the arguments are not valid JSON: {e}"),
                    Ok(a) => self.work(name, tool, a).unwrap_or_else(|e| format!("error: {e}")),
                }
            };
            let outs: Vec<String> = if apart { std::thread::scope(|s| (0..calls.len()).map(|i| s.spawn({ let one = &one; move || one(i) })).collect::<Vec<_>>().into_iter().map(|t| t.join().unwrap_or("error: it crashed".into())).collect()) } else { (0..calls.len()).map(one).collect() };
            // Small models can go on for ever with what does nothing, a little different each time.
            if !calls.is_empty() && outs.iter().zip(&calls).all(|(o, c)| o.starts_with("error:") || o.contains("nothing visible changed") && !c["function"]["arguments"].as_str().unwrap_or("").contains("scroll")) { idle += 1 } else { idle = 0 }
            if idle > 9 { keep(chat); return Err(format!("got stuck: {}", outs[0].lines().next().unwrap_or("")).into()) }
            let more = if idle > 2 { format!("\nThe last {idle} calls had no effect. Do not do more of the same: look at the window, find out why, or go another way. If the job itself is done, finish now.") } else { String::new() };
            let mut seen = vec![];
            for (c, o) in calls.iter().zip(outs) { let o = if o.starts_with(PNG) { seen.push(json!({ "type": "image_url", "image_url": { "url": o } })); "the picture follows".to_string() } else { o }; log(name, &format!("> {} {}\n{}", c["function"]["name"], c["function"]["arguments"], cut(&o, 1500))); chat.push(json!({ "role": "tool", "tool_call_id": c["id"], "content": cut(&o, 14_000) + &more })); }
            if !seen.is_empty() { blind(&mut chat, "[an older picture was here]"); chat.push(json!({ "role": "user", "content": seen })); }
            keep(chat);
            self.doing(name, "Thinking".into());
            if calls.is_empty() && self.agents.lock().unwrap().get(name).is_some_and(|g| g.inbox.is_empty()) { log(name, &said); return Ok((Is::Done, said)) }
        }
        Err("gave up after 80 steps".into())
    }
    /// An agent that is a lab's own program, on the person's subscription, with this computer's tools.
    fn lab(self: &Arc<Self>, name: &str, kind: &str) -> Res<(Is, String)> {
        let mut last = String::new();
        loop {
            let (msg, session, model) = {
                let mut all = self.agents.lock().unwrap();
                let g = all.get_mut(name).ok_or("it is gone")?;
                let new = std::mem::take(&mut g.inbox);
                let msg = if g.session.is_empty() { format!("{}\n\nTask: {}{}", SYSTEM.replace("{name}", name).replace("`", ""), g.task, new.iter().map(|m| format!("\n{m}")).collect::<String>()) } else { new.join("\n") };
                (msg, g.session.clone(), g.src.model.clone())
            };
            if msg.is_empty() { return Ok((Is::Done, last)) }
            let dir = "/run/dual/lab"; std::fs::create_dir_all(dir)?;
            let mut c = sh(if kind == "claude" {
                "exec claude -p --output-format stream-json --verbose --tools '' --strict-mcp-config --mcp-config \"$MCP\" --allowedTools mcp__dual ${MODEL:+--model \"$MODEL\"} ${SESSION:+--resume \"$SESSION\"} -- \"$MSG\""
            } else {
                "exec codex exec ${SESSION:+resume \"$SESSION\"} --json --skip-git-repo-check -c sandbox_mode='\"read-only\"' -c features.shell_tool=false -c features.apps=false -c features.plugins=false ${MODEL:+-m \"$MODEL\"} -c mcp_servers.dual.required=true -c 'mcp_servers.dual.command=\"dual\"' -c \"mcp_servers.dual.args=[\\\"mcp\\\",\\\"$NAME\\\"]\" -c 'mcp_servers.dual.default_tools_approval_mode=\"approve\"' -- \"$MSG\""
            });
            use std::os::unix::process::CommandExt;
            let mut p = c.current_dir(dir).process_group(0).env("MSG", &msg).env("SESSION", &session).env("MODEL", &model).env("NAME", name)
                .env("MCP", json!({ "mcpServers": { "dual": { "command": "dual", "args": ["mcp", name] } } }).to_string()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
            if let Some(g) = self.agents.lock().unwrap().get_mut(name) { g.pid = p.id(); }
            let mut err = p.stderr.take().ok_or("no stderr")?;
            let err = std::thread::spawn(move || { let mut s = String::new(); let _ = err.read_to_string(&mut s); s });
            let (mut bad, mut over) = (None, false);
            for l in BufReader::new(p.stdout.take().ok_or("no stdout")?).lines().map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
                if let Some(s) = v["session_id"].as_str().or(v["thread_id"].as_str()) { if let Some(g) = self.agents.lock().unwrap().get_mut(name) { g.session = s.into(); } }
                if matches!(v["type"].as_str(), Some("result" | "turn.completed")) { self.used(name, &v["usage"], "input_tokens", "output_tokens"); }
                if v["type"] == "result" { let t = v["result"].as_str().unwrap_or("").to_string(); if v["is_error"] == true { bad = Some(t) } else { last = t } }
                if v["type"] == "assistant" { for b in v["message"]["content"].as_array().unwrap_or(&vec![]) { if let Some(t) = b["text"].as_str().or(b["thinking"].as_str()).filter(|t| !t.trim().is_empty()) { self.note(name, "thought", t.trim(), "", 0); } } }
                if v["type"] == "item.completed" && matches!(v["item"]["type"].as_str(), Some("agent_message" | "reasoning")) { if let Some(t) = v["item"]["text"].as_str().filter(|t| !t.trim().is_empty()) { self.note(name, "thought", t.trim(), "", 0); } }
                if v["type"] == "item.completed" && v["item"]["type"] == "agent_message" { last = v["item"]["text"].as_str().unwrap_or("").into(); }
                if matches!(v["type"].as_str(), Some("turn.failed" | "error")) { bad = Some(v["error"]["message"].as_str().or(v["message"].as_str()).unwrap_or("it failed").into()); }
                if matches!(v["type"].as_str(), Some("result" | "turn.completed" | "turn.failed")) { over = true; break }
            }
            // Some stay around after their last word.
            if over { for _ in 0..30 { if p.try_wait()?.is_some() { break } std::thread::sleep(Duration::from_millis(50)); } unsafe { libc::kill(-(p.id() as i32), libc::SIGKILL); } }
            let ok = p.wait()?.success() || over;
            let err = err.join().unwrap_or_default();
            if let Some(b) = bad { return Err(b.into()) }
            if !ok { return Err(err.lines().last().unwrap_or("it failed").to_string().into()) }
        }
    }

    // ---- the line ----

    fn enter(&self, who: &str, ask: &str, pid: u32) { let mut l = self.log.lock().unwrap(); if l.len() > 200 { l.remove(0); } l.push(Entry { who: who.into(), ask: ask.into(), out: String::new(), is: Is::Working, when: Instant::now(), took: Duration::ZERO, pid }); }
    /// Put a request to an agent: the one named, or a new one. `about` is what the person is looking at.
    pub fn request(self: &Arc<Self>, who: Option<&str>, src: Option<Source>, text: &str, about: &str) -> Res<String> {
        let full = format!("{text}\n\n[{about}The person's shell is in {}. Now it is {}.]", self.cwd.lock().unwrap(), crate::view::clock_at(now() as i64, c"%A %Y-%m-%d %H:%M"));
        // A kept agent takes each task afresh, unless the last was moments ago.
        let kept = who.filter(|w| self.book.lock().unwrap().agents.iter().any(|k| k.name == *w));
        let known = who.filter(|w| self.agents.lock().unwrap().get(*w).is_some_and(|g| kept.is_none() || g.is == Is::Working || (!g.chat.is_empty() && g.when.elapsed() < Duration::from_secs(1800))));
        let name = match known { Some(w) => { self.enter(w, text, 0); self.say(w, &full)?; return Ok(w.into()) } None => self.start(&full, src, "", kept.unwrap_or(""), 0) };
        match name { Ok(n) => {
            self.enter(&n, text, 0);
            // It may have been quicker than this line.
            if let Some(g) = self.agents.lock().unwrap().get(&n).filter(|g| g.is != Is::Working) { if let Some(e) = self.log.lock().unwrap().last_mut() { (e.is, e.out) = (g.is, g.result.clone()); } }
            Ok(n) } Err(e) => { self.enter("", text, 0); if let Some(l) = self.log.lock().unwrap().last_mut() { (l.is, l.out) = (Is::Failed, e.to_string()); } Err(e) } }
    }
    /// Run a command, as a shell would: the folder it leaves off in is where the next one starts.
    pub fn run(self: &Arc<Self>, cmd: &str) -> Res<()> {
        use std::os::unix::process::CommandExt;
        let mut c = sh("exec 2>&1; . ~/.profile; eval \"$CMD\"; r=$?; pwd > /run/dual/cwd; exit $r");
        let mut p = c.current_dir(&*self.cwd.lock().unwrap()).process_group(0).env("CMD", cmd).env("COLUMNS", "110").env("TERM", "dumb").env("PAGER", "cat").env("GIT_PAGER", "cat").env("WAYLAND_DISPLAY", "me").env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/run/dual/bus-me").stdout(Stdio::piped()).spawn()?;
        self.enter("", cmd, p.id());
        let (hub, pid) = (self.clone(), p.id());
        std::thread::spawn(move || {
            let mut out = p.stdout.take().unwrap();
            let (mut b, mut all) = ([0u8; 16384], vec![]);
            let put = |all: &[u8], f: &dyn Fn(&mut Entry)| if let Some(e) = hub.log.lock().unwrap().iter_mut().rev().find(|e| e.pid == pid) { e.out = plain(&String::from_utf8_lossy(all)); f(e); };
            while let Ok(n) = out.read(&mut b) { if n == 0 { break } all.extend_from_slice(&b[..n]); if all.len() > 400_000 { all.drain(..200_000); } put(&all, &|_| ()); hub.poke(); }
            let code = p.wait().ok().and_then(|s| s.code());
            if let Ok(d) = std::fs::read_to_string("/run/dual/cwd") { *hub.cwd.lock().unwrap() = d.trim_end_matches('\n').into(); }
            put(&all, &|e| { (e.is, e.took) = (if code == Some(0) { Is::Done } else if code.is_none() { Is::Stopped } else { Is::Failed }, e.when.elapsed()); if let Some(c) = code.filter(|c| *c != 0) { e.out += &format!("[exit {c}]"); } });
            if let Some(e) = hub.log.lock().unwrap().iter().rev().find(|e| e.pid == pid) { hub.note("You", if e.is == Is::Done { "did" } else { "failed" }, &e.ask, &e.out, e.took.as_millis() as u64); }
            hub.poke();
        });
        Ok(())
    }
    /// Stop what an entry of the line started.
    pub fn halt(&self, i: usize) {
        let Some((who, pid)) = self.log.lock().unwrap().get(i).filter(|e| e.is == Is::Working).map(|e| (e.who.clone(), e.pid)) else { return };
        if who.is_empty() { unsafe { libc::kill(-(pid as i32), libc::SIGTERM); } } else { self.stop(&who); }
    }
}
/// What an agent is doing, for people.
fn words(tool: &str, a: &Value) -> String {
    let t = |k: &str| a[k].as_str().unwrap_or("").lines().next().unwrap_or("").chars().take(90).collect::<String>();
    match tool { "shell" => format!("Running {}", t("command")), "launch" => format!("Opening {}", t("command")), "look" | "windows" => "Reading the screen".into(), "app" => format!("{} {}", match a["do"].as_str() { Some("new") => "Starting the app", Some("build") => "Building the app", Some("undo") => "Going back in the app", Some("remove") => "Removing the app", Some("use") => return format!("Using {}: {}", t("name"), t("action")), Some("read") => "Reading the app", _ => "Reading how apps are made" }, t("name")).trim_end().into(), "act" => {
            let steps = a["steps"].as_array().cloned().or_else(|| serde_json::from_str(a["steps"].as_str()?).ok()).unwrap_or_default();
            let v: Vec<String> = steps.iter().filter_map(|s| { let (k, v) = s.as_object()?.iter().next()?; let v = match v { Value::String(s) => s.lines().next().unwrap_or("").chars().take(40).collect(), Value::Object(o) => o.keys().cloned().collect::<Vec<_>>().join(", "), _ => String::new() };
                Some(match k.as_str() { "type" => format!("typing \"{v}\""), "press" => format!("pressing {v}"), "set" => format!("filling in {v}"), "key" => format!("keys {v}"), "wait" => format!("waiting for {v}"), "click" | "double" | "right" => "clicking".into(), k => k.into() }) }).take(4).collect();
            let v = v.join(", then "); let mut l = v.chars(); l.next().map_or("Working in a window".into(), |f| f.to_uppercase().collect::<String>() + l.as_str())
        }
        "agent" => match a["do"].as_str() { Some("start") => format!("Starting an agent: {}", t("text")), Some("wait") => format!("Waiting for {}", t("name")), Some("stop") => format!("Stopping {}", t("name")), Some("keep") => format!("Making {}", t("name")), Some("dismiss") => format!("Letting {} go", t("name")), _ => format!("Telling {}: {}", t("name"), t("text")) },
        "agents" => "Looking at the agents".into(), "model" => format!("Models: {} {}", t("do"), t("server")), "close" => "Closing a window".into(), "show" => "Bringing it to you".into(), "schedule" => match a["do"].as_str() { Some("add") => format!("Scheduling {}", t("what")), Some("list") => "Reading the schedules".into(), _ => "Changing a schedule".into() }, "tell" => format!("Telling you: {}", t("text")), "see" => "Looking at the screen".into(), "skill" => format!("{} {}", match a["do"].as_str() { Some("run") => "Using the skill", Some("save") => "Learning the skill", Some("remove") => "Forgetting the skill", _ => "Looking at what was learned" }, t("name")).trim_end().into(), "phone" => "Setting up the phone".into(), "team" => format!("Leading {} others", a["tasks"].as_array().map_or(0, Vec::len)), _ => "Working".into() }
}
/// Without terminal colours, and with each progress line only as it ended up.
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\x1b' => if it.next_if_eq(&'[').is_some() { for c in it.by_ref() { if ('@'..='~').contains(&c) { break } } } else if it.next_if_eq(&']').is_some() { for c in it.by_ref() { if c == '\x07' { break } } } else { it.next(); },
            '\r' => if it.peek() != Some(&'\n') { let i = out.rfind('\n').map_or(0, |i| i + 1); out.truncate(i); },
            '\t' => { let col = out.chars().rev().take_while(|c| *c != '\n').count(); out.extend(std::iter::repeat_n(' ', 8 - col % 8)); }
            c if c.is_control() && c != '\n' => {}
            c => out.push(c),
        }
    }
    out
}
pub fn log_file(name: &str) -> String { std::env::var("HOME").unwrap_or_default() + "/.cache/dual/" + &name.replace('/', "_") + ".log" }
fn log(name: &str, s: &str) {
    use std::io::Write;
    let f = log_file(name);
    let _ = std::fs::create_dir_all(std::path::Path::new(&f).parent().unwrap());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(f) { let _ = writeln!(f, "{s}"); }
}
/// Take the pictures out of a conversation. Were there any?
fn blind(chat: &mut [Value], why: &str) -> bool { let mut n = 0; for m in chat { if m["content"].is_array() { m["content"] = json!(why); n += 1; } } n > 0 }
/// Keep long jobs inside the context window: old tool output goes first.
fn shrink(chat: &mut [Value]) {
    if chat.iter().map(|m| m["content"].as_str().map_or(0, str::len)).sum::<usize>() < 120_000 { return }
    let keep = chat.len().saturating_sub(6);
    for m in &mut chat[..keep] { if m["role"] == "tool" { if let Some(t) = m["content"].as_str().filter(|t| t.len() > 300) { m["content"] = json!(t.chars().take(200).collect::<String>() + " [older output removed]"); } } }
}

#[test]
fn terminal_text() {
    assert_eq!(plain("a\x1b[1;31mb\x1b[0m\r\nc 10%\rc 100%\n"), "ab\nc 100%\n");
    assert_eq!(plain("a\tb"), "a       b");
}
