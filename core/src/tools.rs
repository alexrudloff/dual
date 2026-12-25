//! The tools agents work with, and how windows are read and worked by what they contain.
use crate::{a11y::{A11y, Node}, agent::{sh, Hub, Is}, Res};
use serde_json::{json, Value};
use std::io::Read;
use std::sync::Arc;
use std::time::{Duration, Instant};

impl Hub {
    pub fn eyes(&self, desk: &str) -> Res<Arc<A11y>> {
        let mut e = self.eyes[(desk == "agents") as usize].lock().unwrap();
        if e.is_none() {
            // Just after the start the bus may still be on its way.
            for _ in 0..200 { if std::path::Path::new(&format!("/run/dual/bus-{desk}")).exists() { break } std::thread::sleep(Duration::from_millis(5)); }
            *e = Some(Arc::new(A11y::start(&format!("unix:path=/run/dual/bus-{desk}"))?));
        }
        Ok(e.clone().unwrap())
    }
    pub fn window(&self, id: u64) -> Res<(Value, usize)> {
        let all = self.ask(json!({ "cmd": "windows" }))?;
        let all = all.as_array().ok_or("no windows")?;
        let w = all.iter().find(|w| w["window"] == id).ok_or_else(|| format!("no window {id}; open ones: {}", brief(all)))?;
        Ok((w.clone(), all.iter().filter(|o| o["pid"] == w["pid"] && o["title"] == w["title"] && o["window"].as_u64() < Some(id)).count()))
    }
    pub fn tree(&self, id: u64) -> Res<(Node, Arc<A11y>, Value)> {
        let (w, nth) = self.window(id)?;
        let eyes = self.eyes(w["desk"].as_str().unwrap_or("agents"))?;
        Ok((eyes.look(id as u32, w["title"].as_str().unwrap_or(""), w["pid"].as_u64().unwrap_or(0) as u32, (w["size"][0].as_i64().unwrap_or(0) as i32, w["size"][1].as_i64().unwrap_or(0) as i32), nth)?, eyes, w))
    }
    pub fn lines(&self, id: u64, find: &str) -> Res<Vec<String>> { let mut v = vec![]; self.tree(id)?.0.print(&find.to_lowercase(), 0, &mut v); Ok(v) }
    /// A window as the person sees it who asks about it, and what they point at.
    pub fn seen(&self, (w, x, y): (u32, i32, i32)) -> String {
        let Ok((t, ..)) = self.tree(w as u64) else { return String::new() };
        let mut v = vec![]; t.print("", 0, &mut v);
        format!("\n{}Its window shows now, which is not a request:\n{}\n", t.at(x, y).map_or(String::new(), |n| format!("They point at this part, and mean it by \"this\": {}\n", n.line())), crate::agent::cut(&v.join("\n"), 4000))
    }
    /// Read a window once it has stopped changing.
    pub fn settled(&self, id: u64, least: usize, wait: f32) -> Res<Vec<String>> {
        let end = Instant::now() + Duration::from_secs_f32(wait);
        // An app made here says itself when it has drawn what it was told.
        if let Ok((w, _)) = self.window(id) { if crate::workshop::still(w["app"].as_str().unwrap_or(""), &w["pid"]) { if let Ok(l) = self.lines(id, "") { if l.len() >= least { return Ok(l) } } } }
        let mut last = self.lines(id, "");
        loop {
            std::thread::sleep(Duration::from_millis(110));
            let now = self.lines(id, "");
            let same = matches!((&last, &now), (Ok(a), Ok(b)) if a == b && b.len() >= least);
            if same || Instant::now() > end { return now }
            last = now;
        }
    }
    pub fn act(&self, me: &str, id: u64, steps: &[Value]) -> Res<String> {
        let before = self.lines(id, "").unwrap_or_default();
        let had = self.ask(json!({ "cmd": "windows" }))?;
        let run = |ops: Value| self.ask(json!({ "cmd": "do", "window": id, "actor": me, "ops": ops })).map(|_| ());
        let mut tree: Option<(Node, Arc<A11y>, Value)> = None;
        for (i, s) in steps.iter().enumerate() {
            let (k, v) = s.as_object().and_then(|o| o.iter().next()).ok_or("each step is an object such as {\"press\": \"Save\"}")?;
            let done = (|| -> Res<()> {
                match k.as_str() {
                    "press" => { let (n, eyes, w) = self.element(id, &mut tree, v, false)?; tree = None; self.press(&n, &eyes, &w, &run) }
                    "set" => {
                        let pairs: Vec<(Value, Value)> = match v { Value::Object(o) => o.iter().map(|(k, v)| (json!(k), v.clone())).collect(), Value::Array(a) if a.len() == 2 => vec![(a[0].clone(), a[1].clone())], _ => return Err("`set` takes {\"field\": \"value\", ...}".into()) };
                        for (f, val) in pairs { let (n, eyes, w) = self.element(id, &mut tree, &f, true)?; self.set(&n, &eyes, &w, &val, &run)?; }
                        Ok(())
                    }
                    "wait" => {
                        let (want, end) = (v.as_str().ok_or("`wait` takes the text to wait for")?, Instant::now() + Duration::from_secs(10));
                        while self.lines(id, want).unwrap_or_default().is_empty() { if Instant::now() > end { return Err("it did not appear".into()) } std::thread::sleep(Duration::from_millis(80)); }
                        Ok(())
                    }
                    // File dialogs drop an Enter that comes right after the name.
                    _ => { tree = None; if s["key"] == "Return" && i > 0 && steps[i - 1]["type"].is_string() { std::thread::sleep(Duration::from_millis(250)); } run(json!([s])) }
                }
            })();
            if let Err(e) = done { return Err(format!("step {} {s} failed: {e}. {} The window now:\n{}", i + 1, if i > 0 { "The steps before it were done." } else { "" }, self.lines(id, "").unwrap_or_default().join("\n")).into()) }
        }
        // What is different now, here and in windows that opened or closed.
        let mut now = self.settled(id, 0, 1.2);
        // A file dialog takes half a second to do what it was told, and then closes.
        if before.first().is_some_and(|l| l.contains("file chooser")) && steps.last().is_some_and(|s| s["key"] == "Return" || s["press"].is_string()) { for _ in 0..12 { if now.is_err() { break } std::thread::sleep(Duration::from_millis(80)); now = self.lines(id, ""); } }
        let after = self.ask(json!({ "cmd": "windows" }))?;
        let (had, after) = (had.as_array().cloned().unwrap_or_default(), after.as_array().cloned().unwrap_or_default());
        let mut out = vec![];
        match now {
            Ok(n) => { let new: Vec<&String> = n.iter().filter(|l| !before.contains(l)).collect(); out.push(if new.is_empty() { "done; nothing visible changed".into() } else { format!("done; new or changed:\n{}", new.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n")) }); }
            Err(_) if !after.iter().any(|w| w["window"] == id) => out.push("done; the window closed".into()),
            Err(e) => out.push(format!("done; {e}")),
        }
        let pid = had.iter().find(|w| w["window"] == id).map(|w| w["pid"].clone()).unwrap_or_default();
        for w in after.iter().filter(|w| w["pid"] == pid && !had.iter().any(|h| h["window"] == w["window"])) {
            let n = w["window"].as_u64().unwrap_or(0);
            out.push(format!("window {n} {} opened:\n{}", w["title"], self.settled(n, 1, 1.5).unwrap_or_default().join("\n")));
        }
        Ok(out.join("\n"))
    }
    /// An element by id or by name. A name is waited for.
    pub fn element(&self, id: u64, tree: &mut Option<(Node, Arc<A11y>, Value)>, what: &Value, set: bool) -> Res<(Node, Arc<A11y>, Value)> {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            if tree.is_none() { *tree = Some(self.tree(id)?); }
            let (root, eyes, w) = tree.as_ref().unwrap();
            // The "7" of a calculator is a name; 7 is an id, and so is "7" where nothing is called that.
            let named = |s: &str| root.named(s, set).iter().any(|n| eyes.get(*n).is_ok_and(|e| e.name.trim() == s));
            let n = match what.as_u64().or_else(|| { let s = what.as_str()?; s.parse().ok().filter(|_| !named(s)) }) {
                Some(n) => n as u32,
                None => {
                    let name = what.as_str().ok_or("name an element, or give its id")?;
                    match root.named(name, set)[..] {
                        [n] => n,
                        [] if Instant::now() > end => return Err(format!("nothing called {name:?} can be {}", if set { "set" } else { "pressed" }).into()),
                        [] => { *tree = None; std::thread::sleep(Duration::from_millis(80)); continue }
                        ref many => return Err(format!("{name:?} fits several: {}; use an id", many.iter().filter_map(|n| eyes.get(*n).ok()).map(|n| n.line()).collect::<Vec<_>>().join("; ")).into()),
                    }
                }
            };
            return Ok((eyes.get(n)?, eyes.clone(), w.clone()))
        }
    }
    /// The middle of an element, once it is in view.
    pub fn spot(&self, n: &Node, eyes: &A11y, w: &Value) -> Option<(i32, i32)> {
        let inside = |n: &Node| { let (x, y) = (n.r.x + n.r.w / 2, n.r.y + n.r.h / 2); (n.r.w > 0 && n.r.h > 0 && x > 0 && y > 0 && x < w["size"][0].as_i64()? as i32 && y < w["size"][1].as_i64()? as i32).then_some((x, y)) };
        inside(n).or_else(|| { eyes.scroll_to(n.id).ok()?; std::thread::sleep(Duration::from_millis(120)); inside(&eyes.get(n.id).ok()?) })
    }
    pub fn press(&self, n: &Node, eyes: &A11y, w: &Value, run: &dyn Fn(Value) -> Res<()>) -> Res<()> {
        // Lines of an open menu are on a surface of their own, where positions mean something else.
        if !n.role.ends_with("menu item") { if let Some((x, y)) = self.spot(n, eyes, w) { return run(json!([{ "click": [x, y] }])) } }
        if eyes.press(n.id)? { Ok(()) } else { Err("it cannot be pressed".into()) }
    }
    pub fn set(&self, n: &Node, eyes: &A11y, w: &Value, v: &Value, run: &dyn Fn(Value) -> Res<()>) -> Res<()> {
        let text = v.as_str().map_or_else(|| v.to_string(), String::from);
        if n.toggle() || (n.role == "radio button") {
            let want = !matches!(text.to_lowercase().as_str(), "false" | "off" | "no" | "0" | "");
            return if want == (n.is(4) || n.is(20)) { Ok(()) } else { self.press(n, eyes, w, run) };
        }
        let holds = || (0..12).any(|i| { if i > 0 { std::thread::sleep(Duration::from_millis(15)); } eyes.get(n.id).is_ok_and(|n| n.text.as_deref().unwrap_or("").trim_end_matches('\n') == text.trim_end_matches('\n')) });
        if !n.options.is_empty() {
            if eyes.choose(n, &text)? { return Ok(()) }
            // The app does not take choices from outside: type it on the closed list. An open one would be closed by a click in any other window of the app.
            eyes.grab_focus(n.id)?;
            for _ in 0..40 { if eyes.get(n.id).is_ok_and(|n| n.is(12)) { break } std::thread::sleep(Duration::from_millis(15)); }
            run(json!([{ "type": text }]))?;
            return if holds() { Ok(()) } else { Err("the choice did not take".into()) };
        }
        if n.is(7) { if let Some((x, y)) = self.spot(n, eyes, w) { run(json!([{ "put": [x, y, text] }]))?; if holds() { return Ok(()) } } }
        if eyes.set(n.id, n, &text)? { return Ok(()) }
        Err(format!("the field holds {:?} instead", eyes.get(n.id)?.text.unwrap_or_default()).into())
    }
    pub fn tool(self: &Arc<Self>, me: &str, tool: &str, a: &Value) -> Res<String> {
        let s = |k: &str| a[k].as_str().ok_or_else(|| format!("`{k}` is missing"));
        let win = || a["window"].as_u64().or_else(|| a["window"].as_str()?.parse().ok()).ok_or("`window` must be a window number");
        let desk = if a["desk"] == "me" { "me" } else { "agents" };
        // Some models send lists as text.
        let list = |k: &str| a[k].as_array().cloned().or_else(|| serde_json::from_str(a[k].as_str()?).ok()).ok_or_else(|| format!("`{k}` must be a list"));
        Ok(match tool {
            "schedule" => self.schedule(me, a)?,
            "app" => crate::workshop::tool(self, me, a)?,
            t if t.starts_with("app_") => crate::workshop::use_it(self, me, &t[4..], a["action"].as_str().unwrap_or(""), &a["args"])?,
            "skill" => crate::skills::tool(self, me, a)?,
            "see" => self.picture(a["window"].as_u64().or_else(|| a["window"].as_str()?.parse().ok()).unwrap_or(0))?,
            "tell" => { let r = self.tell(me, s("text")?)?; if let Some(g) = self.agents.lock().unwrap().get_mut(me) { g.told = true; } r }
            "shell" => {
                if let Some(p) = crate::store::unasked(s("command")?, &self.wishes(me)) { if self.agents.lock().unwrap().get_mut(me).is_some_and(|g| !std::mem::replace(&mut g.warned, true)) {
                    return Err(format!("not installed: the person did not name {p}. If they want an app, make it for them: `app` with do=new. Only if it is a command for your own work, or something far too large to make, such as an office suite, run this again.").into())
                } }
                let t = a["timeout_s"].as_u64().unwrap_or(60).clamp(1, 1800);
                let dir = self.cwd.lock().unwrap().clone();
                let o = self.output(me, sh(&format!("exec 2>&1; exec timeout -k 2 {t} sh -c \"$CMD\"")).env("CMD", s("command")?).current_dir(dir))?;
                let out = String::from_utf8_lossy(&o.stdout).to_string();
                match o.status.code() { Some(0) if out.is_empty() => "ok, no output".into(), Some(0) => out, c => format!("{out}\n[exit {}]", c.unwrap_or(-1)) }
            }
            "windows" => { let w = self.ask(json!({ "cmd": "windows" }))?; brief(w.as_array().unwrap_or(&vec![])) }
            "launch" => {
                let r = self.ask(json!({ "cmd": "launch", "command": s("command")?, "desk": desk, "actor": me }))?;
                let id = r["window"].as_u64().ok_or("no window opened; `windows` lists the open ones, the app may have used one of those")?;
                format!("window {id}\n{}", self.settled(id, 4, 4.0).map_or_else(|e| e.to_string(), |l| l.join("\n")))
            }
            "look" => {
                let (w, find) = (win()?, a["find"].as_str().unwrap_or(""));
                // A window that has only just opened says nothing yet.
                let l = match self.lines(w, find) { Err(_) if self.settled(w, 1, 0.6).is_ok() => self.lines(w, find)?, l => l? };
                if l.is_empty() { "nothing found".into() } else { l.join("\n") } }
            "act" => self.act(me, win()?, &list("steps")?)?,
            "show" if crate::workshop::trial(self, me, win()?)? => "this is your copy to try; the person gets the app by itself as soon as you finish".into(),
            "show" => { self.ask(json!({ "cmd": "move", "window": win()?, "desk": "me" }))?; "it is on the person's desktop now".into() }
            "close" => { self.ask(json!({ "cmd": "close", "window": win()? }))?; "ok".into() }
            "team" => {
                let names = list("tasks")?.iter().filter_map(|t| t.as_str()).map(|t| self.start(t, None, me, "", 0)).collect::<Res<Vec<_>>>()?;
                let mut all = self.agents.lock().unwrap();
                while names.iter().any(|n| all.get(n).is_some_and(|g| g.is == Is::Working)) { all = self.changed.wait(all).unwrap(); }
                names.iter().filter_map(|n| all.get(n).map(|g| format!("{n} ({:?}): {}", g.is, g.result))).collect::<Vec<_>>().join("\n\n")
            }
            t => return Err(format!("no tool {t}").into()),
        })
    }
    /// What is on the screen, or in one window, as a PNG in a data address.
    pub fn picture(&self, id: u64) -> Res<String> {
        use base64::Engine;
        let f = format!("/tmp/see-{:x}.ppm", { let mut n = [0u8; 8]; std::fs::File::open("/dev/urandom")?.read_exact(&mut n)?; u64::from_le_bytes(n) });
        self.ask(json!({ "cmd": "shot", "window": id, "path": f }))?;
        let b = std::fs::read(&f); let _ = std::fs::remove_file(&f);
        Ok(PNG.to_string() + &base64::engine::general_purpose::STANDARD.encode(crate::paint::Canvas::from_ppm(&b?).ok_or("no picture")?.png()))
    }
}

pub const PNG: &str = "data:image/png;base64,";

pub fn brief(all: &[Value]) -> String { if all.is_empty() { return "no windows are open".into() } all.iter().map(|w| format!("window {} {} {}on {}{}{}", w["window"], w["title"], w["over"].as_u64().map_or(String::new(), |o| format!("of window {o} ")), w["desk"].as_str().unwrap_or(""), if w["front"] == true { ", in front of the person" } else { "" }, w["owner"].as_str().map_or(String::new(), |o| format!(", opened by {o}")))).collect::<Vec<_>>().join("\n") }

pub fn tools() -> Vec<Value> {
    let s = |d: &str| json!({ "type": "string", "description": d });
    let n = |d: &str| json!({ "type": "integer", "description": d });
    let win = || n("Window number");
    let t = |name: &str, d: &str, p: Value, need: &[&str]| json!({ "name": name, "description": d, "inputSchema": { "type": "object", "properties": p, "required": need } });
    vec![
        t("shell", "Run a shell command and get its output. Not for programs with windows. It is bash; `sudo` gives root; `sudo apt-get install -U -y NAME` installs software.", json!({ "command": s(""), "timeout_s": n("Default 60") }), &["command"]),
        t("windows", "List the open windows on both desktops, and which one the person is looking at.", json!({}), &[]),
        t("launch", "Start an app or open a web page (`chromium --app=URL`) in a window of its own. Returns the window number and what it contains: one element per line with id, role, name, state and @x,y position.", json!({ "command": s(""), "desk": { "type": "string", "enum": ["agents", "me"], "description": "Whose desktop; default agents. Use me for something the person should see." } }), &["command"]),
        t("look", "Read what a window contains.", json!({ "window": win(), "find": s("Only lines with this text") }), &["window"]),
        t("see", "Take a picture of a window, or of the whole screen, and look at it. Only for what `look` does not tell: drawings, layout, colours, a canvas. Positions in it are the ones `act` clicks.", json!({ "window": n("Window number; leave out for the screen the person is looking at") }), &[]),
        t("act", "Work in a window: do these steps in order, without anyone else in between. Returns what changed. Elements are given by name (\"Save\", \"7\"), or by id from `look` (7); a named one is waited for.", json!({ "window": win(), "steps": { "type": "array", "description": "Each step is one of: {\"press\": \"Save\"} | {\"set\": {\"Name\": \"Ada\", \"Subscribe\": true, \"Colour\": \"Red\"}} (text fields, checkboxes, choices) | {\"wait\": \"text that will appear\"} | {\"type\": \"text\"} | {\"key\": \"ctrl+s\"} | {\"click\": [x, y]} | {\"hover\": [x, y]} (only point) | {\"double\": [x, y]} | {\"right\": [x, y]} | {\"drag\": [x, y, x2, y2]} | {\"scroll\": [x, y, 0, 3]}", "items": { "type": "object" } } }), &["window", "steps"]),
        t("show", "Move a window to the person's desktop, in front.", json!({ "window": win() }), &["window"]),
        t("close", "Close a window.", json!({ "window": win() }), &["window"]),
        t("app", "The apps made for this computer. use: have one do something, by its action and args. To make one: new (its folder, an example, and the guide to read before you write), then build with the whole `code`, `icon` and `about` in one call. To change one: read (its source and what the kit has), then build with `edits`. build compiles and installs it and opens a copy for you to try, or gives the errors. undo: back to the version before; remove; list; guide.", json!({ "do": { "type": "string", "enum": ["use", "read", "new", "build", "undo", "remove", "list", "guide"] }, "name": s("lowercase with dashes, such as tip-calculator"), "action": s("for use: what to do; without one, what it can"), "args": { "type": "object", "description": "for use: what the action takes" }, "title": s("what the person sees"), "about": s("what it does, in a few words"), "code": s("for build: all of src/main.rs"), "edits": { "type": "array", "description": "for build: pieces of src/main.rs to replace; each `old` is there exactly once", "items": { "type": "object", "properties": { "old": s(""), "new": s("") }, "required": ["old", "new"] } }, "icon": s("for build: icon.svg"), "desk": { "type": "string", "enum": ["me", "agents"], "description": "only for programs outside this computer: where build opens it" } }), &["do"]),
        t("skill", "What was learned here: scripts that do a job at once, without thinking it through again, and guides. run: with one or many items, which run at the same time; save: a script (it is tried with `with` first and only kept if it works) or a guide, also to replace one; how: what a script can use, read it before you write one; list; read; remove.", json!({ "do": { "type": "string", "enum": ["run", "save", "how", "list", "read", "remove"] }, "name": s("lowercase, such as fill_order_form"), "with": { "description": "Its arguments as an object, or a list of such objects for many items. For save: an example to try, harmless to do for real" }, "about": s("for save: one line, what it does and when to use it"), "code": s("for save: Python with def run(...)"), "guide": s("for save, instead of code: instructions for work that takes judgment") }), &["do"]),
        t("schedule", "Do something later or again and again, also while the person is away. add: `what` as a complete instruction (whoever does it knows nothing else), and `when`. Use this whenever a request has a time or a rhythm in it, instead of waiting or using cron.", json!({ "do": { "type": "string", "enum": ["add", "list", "change", "remove", "run", "on", "off"] }, "id": n("Its number; not for add"), "what": s("Without the time and without how to tell the person"), "when": s("\"every 30m\", \"every 2h 08:00-22:00\", \"daily 08:00\", \"weekdays 08:00\", \"mon,thu 18:30\", \"once 2026-12-24 09:00\", \"in 20m\", or \"file ~/Downloads/*.pdf\" to do it whenever such a file arrives"), "who": s("Which kept agent does it; leave out for anyone"), "tell": { "type": "string", "enum": ["always", "news", "never"], "description": "When the person gets the answer on screen and phone: always (reports, reminders), news (watching something: only changes and problems), never" } }), &["do"]),
        t("tell", "Send the person a message, on the screen and on their phone. Only if they asked for a message; your answer reaches them anyway.", json!({ "text": s("") }), &["text"]),
        t("team", "Give separate pieces of work to new teammates, one each. They work at the same time and know nothing but the task, so say everything they need. They open their own windows. Returns all their answers.", json!({ "tasks": { "type": "array", "items": { "type": "string" } } }), &["tasks"]),
        t("agents", "List the agents of this computer (state, task, result) and the model servers and subscriptions they think with. With a name: everything about that agent, and its log.", json!({ "name": s("") }), &[]),
        t("traces", "Search the record of everything agents and people did here, also in earlier sessions, newest first: tasks, thoughts, actions, results and failures. Good for finding out how something was done before.", json!({ "find": s("Words that must all occur"), "who": s("Only this agent"), "kind": { "type": "string", "enum": ["started", "told", "thought", "did", "failed", "done", "stopped"] }, "limit": { "type": "integer" }, "full": { "type": "boolean", "description": "Also the full input and output" } }), &[]),
        t("agent", "The agents of this computer. keep: make one that stays, with a name, a purpose and notes of its own, or change one (its purpose is the new `text`), yourself included; start: a new one for a separate task, which goes on beside you and gives its answer to the person; tell: more for one that is working or done; wait: until it is done, and get its answer; stop: it and its team; dismiss: let one that stays go, with its schedules.", json!({ "do": { "type": "string", "enum": ["start", "tell", "wait", "stop", "keep", "dismiss"] }, "name": s("Which agent, written as the person writes it; not for start"), "text": s("The task or message; for keep, what the agent is for"), "model": s("Model, model server or subscription for a new agent; default the first choice"), "wait": { "type": "boolean", "description": "Return its answer instead of returning at once" }, "timeout_s": { "type": "integer", "description": "For wait; default 600" } }), &["do"]),
        t("phone", "How agents reach the person when away. telegram: connect a bot by its token (empty: off); ntfy: a topic; test: send a message.", json!({ "do": { "type": "string", "enum": ["telegram", "ntfy", "test"] }, "value": s("") }), &["do"]),
        t("model", "Change the model servers and subscriptions agents think with. add: an OpenAI-style server by address, with its key as `value` if it needs one; use: pick its model; first: the first choice for new agents; key; on; off; remove.", json!({ "do": { "type": "string", "enum": ["add", "use", "first", "key", "on", "off", "remove"] }, "server": s("Address or name"), "value": s("The key or the model") }), &["do", "server"]),
    ]
}

impl Hub {
    /// Everything the person or the lead said to this agent.
    fn wishes(&self, me: &str) -> String {
        let t = self.agents.lock().unwrap().get(me).map_or(String::new(), |g| g.task.split("\n\n[").next().unwrap_or("").to_lowercase());
        self.log.lock().unwrap().iter().filter(|e| e.who == me).fold(t, |t, e| t + "\n" + &e.ask.to_lowercase())
    }
}
