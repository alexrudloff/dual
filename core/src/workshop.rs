//! Apps made here, by agents: each is a small Rust program in ~/apps, built on the kit and installed like any other.
use crate::{agent::{sh, Hub, Is}, Res};
use serde_json::{json, Value};
use std::{fs, path::PathBuf, sync::{Arc, Mutex}};

macro_rules! kit { ($($f:literal)*) => { [$((concat!(".kit/", $f), include_str!(concat!("../kit/", $f)))),*, (".cargo/config.toml", include_str!("../kit/.cargo/config.toml"))] } }
const KIT: [(&str, &str); 11] = kit!("Cargo.toml" "Cargo.lock" "example/Cargo.toml" "example/src/main.rs" "src/lib.rs" "src/can.rs" "src/data.rs" "src/look.rs" "src/parts.rs" "src/window.rs");
const LOCK: &str = KIT[1].1; const CARGO: &str = KIT[2].1; const EXAMPLE: &str = KIT[3].1;
const GUIDE: &str = include_str!("../kit/GUIDE.md");

fn home() -> PathBuf { std::env::var("HOME").unwrap_or_default().into() }
fn dir() -> PathBuf { home().join("apps") }
/// Is this an app made here, or the copy of one that is being tried?
pub fn app(name: &str) -> bool { made(name.trim_end_matches(".try")) }
pub fn made(name: &str) -> bool { fine(name).is_ok() && dir().join(name).join("Cargo.toml").exists() }
fn fine(n: &str) -> Res<()> { if !n.is_empty() && n.len() < 40 && n.starts_with(|c: char| c.is_ascii_lowercase()) && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') { Ok(()) } else { Err("`name` is lowercase letters, digits and dashes, such as tip-calculator".into()) } }
fn entry(n: &str) -> PathBuf { home().join(format!(".local/share/applications/{n}.desktop")) }

/// The tools and the kit, compiled once so that an app takes seconds. Does nothing when all is there.
pub fn ready() -> Res<()> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut fresh = !dir().join(".build/release/libdual.rlib").exists();
    for (f, text) in KIT {
        let p = dir().join(f);
        if fs::read_to_string(&p).is_ok_and(|t| t == text) { continue }
        fs::create_dir_all(p.parent().unwrap())?; fs::write(p, text)?; fresh = true;
        // Compiled for other settings, all of it is waste.
        if f.ends_with("config.toml") || f.ends_with(".lock") { let _ = fs::remove_dir_all(dir().join(".build")); }
    }
    if !fresh { return Ok(()) }
    let o = sh("exec 2>&1; nice cargo build --release -q").current_dir(dir().join(".kit")).output()?;
    if o.status.success() { Ok(()) } else { Err(format!("the tools for making apps are not ready: {}", tail(&o.stdout)).into()) }
}
fn tail(b: &[u8]) -> String { let t = String::from_utf8_lossy(b); let l: Vec<&str> = t.trim().lines().collect(); l[l.len().saturating_sub(12)..].join("\n") }
/// "expense-tracker" is "Expense Tracker" to a person.
fn called(n: &str) -> String { n.split('-').filter(|w| !w.is_empty()).map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" ") }
/// What Cargo.toml says about the app.
fn facts(n: &str) -> (String, String) {
    let t = fs::read_to_string(dir().join(n).join("Cargo.toml")).unwrap_or_default();
    let get = |k: &str| t.lines().skip_while(|l| !l.contains("metadata.dual")).find_map(|l| Some(l.strip_prefix(k)?.trim().strip_prefix('=')?.trim().trim_matches('"').to_string())).unwrap_or_default();
    let title = get("title"); (if title.is_empty() || title == n { called(n) } else { title }, get("about"))
}
const SOURCE: &str = "Cargo.toml Cargo.lock src icon.svg";
/// What came with a build: the whole source or pieces to replace in it, the icon, and what it says about itself.
fn write(d: &std::path::Path, a: &Value) -> Res<()> {
    let main = d.join("src/main.rs");
    if let Some(c) = a["code"].as_str().filter(|c| !c.trim().is_empty()) { fs::write(&main, c)?; }
    let edits = a["edits"].as_array().cloned().or_else(|| serde_json::from_str(a["edits"].as_str()?).ok()).unwrap_or_default();
    if !edits.is_empty() {
        let mut t = fs::read_to_string(&main)?;
        for e in &edits {
            let (old, new) = (e["old"].as_str().ok_or("each edit is {old, new}")?, e["new"].as_str().ok_or("each edit is {old, new}")?);
            match t.matches(old).count() { 1 if !old.is_empty() => t = t.replacen(old, new, 1), k => return Err(format!("nothing was changed: this is in src/main.rs {k} times, and has to be there exactly once: {old:?}").into()) }
        }
        fs::write(&main, t)?;
    }
    if let Some(i) = a["icon"].as_str().filter(|i| i.contains("<svg")) { fs::write(d.join("icon.svg"), i)?; }
    let c = d.join("Cargo.toml");
    for k in ["title", "about"] { if let Some(v) = a[k].as_str().filter(|v| !v.trim().is_empty()) {
        let v: String = v.chars().filter(|c| !matches!(c, '"' | '\\') && !c.is_control()).collect();
        let t = fs::read_to_string(&c)?; let mut on = false;
        fs::write(&c, t.lines().map(|l| { on |= l.contains("metadata.dual"); if on && l.split('=').next().is_some_and(|w| w.trim() == k) { format!("{k} = \"{v}\"\n") } else { format!("{l}\n") } }).collect::<String>())?;
    } }
    Ok(())
}
/// Keep what makes up the app as it is now under this name.
fn keep(n: &str, from: &str, to: &str) -> Res<()> { let o = sh("rm -rf \"$TO\" && mkdir \"$TO\" && cd \"$FROM\" && for f in $FILES; do [ ! -e $f ] || cp -r $f \"$OLDPWD/$TO/\" || exit; done").current_dir(dir().join(n)).env("FROM", from).env("TO", to).env("FILES", SOURCE).output()?; if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).to_string().into()) } }

fn windows(hub: &Hub, n: &str, desk: &str) -> Res<Vec<u64>> { Ok(hub.ask(json!({ "cmd": "windows" }))?.as_array().into_iter().flatten().filter(|w| w["app"] == n && w["desk"] == desk).filter_map(|w| w["window"].as_u64()).collect()) }
fn close(hub: &Hub, n: &str, desk: &str) -> Res<()> { for w in windows(hub, n, desk)? { hub.ask(json!({ "cmd": "close", "window": w }))?; } Ok(()) }
pub fn earlier(n: &str) -> bool { dir().join(n).join(".before").exists() }
/// Open the app; where it is open already, the new one takes the place of the old.
fn open(hub: &Hub, me: &str, n: &str, desk: &str) -> Res<u64> {
    if desk == "agents" { close(hub, n, desk)?; }
    let old = windows(hub, n, desk)?;
    let mut new = 0;
    for w in old.iter().map(Some).chain(old.is_empty().then_some(None)) { new = hub.ask(json!({ "cmd": "launch", "command": dir().join(n).join(n), "desk": desk, "actor": (!me.is_empty()).then_some(me), "over": w }))?["window"].as_u64().ok_or("no window opened")?; }
    Ok(new)
}
/// Is this window the copy an agent tries? That one is not for the person.
pub fn trial(hub: &Hub, me: &str, w: u64) -> Res<bool> {
    let n = hub.agents.lock().unwrap().get(me).filter(|g| g.built).map(|g| g.app.clone());
    Ok(match n { Some(n) => windows(hub, &n, "agents")?.contains(&w), None => false })
}
/// The agent finished: what it built goes to the person, unless it was stopped, failed or worked by the clock.
pub fn hand_over(hub: &Hub, me: &str, show: bool) -> Res<()> {
    let Some(n) = hub.agents.lock().unwrap().get_mut(me).and_then(|g| std::mem::take(&mut g.built).then(|| g.app.clone())) else { return Ok(()) };
    close(hub, &n, "agents")?;
    hub.unplan_all(&format!("{n}.try"))?;
    if made(&n) && (show || !windows(hub, &n, "me")?.is_empty()) { open(hub, me, &n, "me")?; }
    Ok(())
}

/// The new build could not read what the old one saved: say so while it can still be put right.
fn lost(n: &str) -> String {
    fs::read_dir(home().join(format!(".local/share/apps/{n}.try"))).into_iter().flatten().flatten().find(|f| f.path().extension().is_some_and(|e| e == "lost")).map_or(String::new(), |f| { let t = fs::read_to_string(f.path()).unwrap_or_default(); format!("\n\nWRONG: what the person saved does not fit your new types and would be lost. {}\nIt looks like this: {}\nKeep the names and types of fields as they were, and only add new ones; or read the old form as well.", t.lines().next().unwrap_or(""), crate::agent::cut(t.split_once('\n').map_or("", |t| t.1), 500)) })
}
/// What each app said it can do when it was built. Without this file it is one from before apps could.
fn cans(n: &str) -> Option<String> { fs::read_to_string(dir().join(n).join("can")).ok() }
fn all() -> Vec<String> { let mut v: Vec<String> = fs::read_dir(dir()).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().to_string()).filter(|n| made(n)).collect(); v.sort(); v }
/// For an agent's instructions: the apps made here, and how to have them do things.
pub fn known() -> String {
    let v: Vec<String> = all().into_iter().filter(|n| entry(n).exists()).map(|n| { let (t, about) = facts(&n); format!("{n}: {t}. {about}{}", cans(&n).map_or(String::new(), |c| c.lines().map(|l| format!("\n  {l}")).collect())) }).collect();
    if v.is_empty() { String::new() } else { format!("\n\nApps made here, and what each can do. Have it done with `app` do=use, name, action and args: one call, no window, no clicks, and the person sees it if the app is open. In `shell` it is `app NAME ACTION key=value`:\n{}", crate::agent::cut(&v.join("\n"), 6000)) }
}
/// For programs outside: a tool for each app.
pub fn as_tools() -> Vec<Value> {
    all().into_iter().filter_map(|n| { let c = cans(&n)?; let (t, about) = facts(&n);
        Some(json!({ "name": format!("app_{n}"), "description": format!("{t}, an app on this computer. {about}\n{c}"), "inputSchema": { "type": "object", "properties": { "action": { "type": "string", "enum": c.lines().filter_map(|l| l.split('(').next()).collect::<Vec<_>>() }, "args": { "type": "object", "description": "What the action takes, by name" } }, "required": ["action"] } })) }).collect()
}
/// To the open window of an app, and its answer.
fn say(n: &str, q: Value, ms: u64) -> Option<Value> {
    use std::io::{BufRead, Write};
    let mut s = std::os::unix::net::UnixStream::connect(format!("/run/dual/apps/{n}.sock")).ok()?;
    s.set_read_timeout(Some(std::time::Duration::from_millis(ms))).ok()?;
    writeln!(s, "{q}").ok()?;
    let mut l = String::new(); std::io::BufReader::new(s).read_line(&mut l).ok()?; serde_json::from_str(&l).ok()
}
/// Wait until this window shows everything that was sent to it. False if it is not of an app that can say so.
pub fn still(n: &str, pid: &Value) -> bool { !n.is_empty() && ["", ".try"].iter().any(|t| say(&format!("{n}{t}"), json!({ "still": pid }), 400).is_some_and(|v| v["ok"] == "still")) }
/// Have an app do something: by its open window, or without one.
pub fn use_it(hub: &Hub, me: &str, n: &str, action: &str, args: &Value) -> Res<String> {
    fine(n)?;
    if !made(n) { return Err(format!("no app {n} was made here; there are: {}", all().join(", ")).into()) }
    if cans(n).is_none() { return Err(format!("{n} was made before apps could be used like this: build it once more, or work its window").into()) }
    // Whoever has just built it means the copy to try.
    let trying = hub.agents.lock().unwrap().get(me).is_some_and(|g| g.built && g.app == n);
    let args = match args { Value::String(s) => serde_json::from_str(s).map_err(|e| format!("`args` is an object: {e}"))?, Value::Null => json!({}), v => v.clone() };
    let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), String::from);
    if let Some(v) = say(&if trying { format!("{n}.try") } else { n.into() }, json!({ "do": action, "args": args, "who": me }), 60_000) { return v["error"].as_str().map_or_else(|| Ok(text(&v["ok"])), |e| Err(e.into())) }
    let mut c = sh("exec timeout 60 \"$APP\" do $ACTION ${ACTION:+\"$ARGS\"}");
    c.env("APP", dir().join(n).join(n)).env("ACTION", action.split_whitespace().next().unwrap_or("")).env("ARGS", args.to_string());
    if trying { c.env("DUAL_TRY", "1"); }
    let o = c.output()?;
    if o.status.success() { Ok(String::from_utf8_lossy(&o.stdout).trim_end().into()) } else { Err(tail(&o.stderr).into()) }
}
/// Everything somebody needs who is to change this app and has not seen it.
pub fn brief(n: &str) -> String {
    let src = fs::read_to_string(dir().join(n).join("src/main.rs")).unwrap_or_default();
    if src.is_empty() || src.len() > 40_000 { return String::new() }
    format!("\nIf it is to change, do it in one call: `app` do=build, name={n}, edits=[{{\"old\": ..., \"new\": ...}}]. What the kit has is below. Its src/main.rs now:\n```rust\n{src}```\n{}\n", GUIDE.split_once("## The kit").map_or("", |g| g.1))
}

pub fn tool(hub: &Arc<Hub>, me: &str, a: &Value) -> Res<String> {
    let s = |k: &str| a[k].as_str().unwrap_or("").trim();
    // What is left out can be told from the rest.
    let mine = hub.agents.lock().unwrap().get(me).map(|g| g.app.clone()).unwrap_or_default();
    let n = if s("name").is_empty() { mine.as_str() } else { s("name") };
    let what = match s("do") { "" if !s("code").is_empty() || !a["edits"].is_null() => "build", "" if !s("action").is_empty() => "use", "" => "list", d => d };
    if matches!(what, "new" | "build" | "undo") { if let Some(g) = hub.agents.lock().unwrap().get_mut(me) { g.app = n.into(); } }
    match what {
        "list" => {
            let v: Vec<String> = all().into_iter().map(|n| { let (t, about) = facts(&n); format!("{n}: {t}. {about}{}", if entry(&n).exists() { "" } else { " (not built yet)" }) }).collect();
            Ok(if v.is_empty() { "none yet".into() } else { v.join("\n") })
        }
        "guide" => Ok(GUIDE.into()),
        "read" => { fine(n)?; let b = brief(n); if b.is_empty() { Err(format!("no source of {n:?} to show; there are: {}", all().join(", ")).into()) } else { Ok(b) } }
        "use" => use_it(hub, me, n, s("action"), &a["args"]),
        "new" => {
            fine(n)?;
            if made(n) { return Err(format!("{n} is there already, in ~/apps/{n}: change that one, or take another name").into()) }
            ready()?;
            let d = dir().join(n);
            fs::create_dir_all(d.join("src"))?;
            let title: String = if s("title").is_empty() { called(n) } else { s("title").chars().filter(|c| !matches!(c, '"' | '\\') && !c.is_control()).collect() };
            for (f, t) in [("Cargo.toml", CARGO), ("src/main.rs", EXAMPLE)] { fs::write(d.join(f), t.replace("\"NAME\"", &format!("\"{n}\"")).replace("TITLE", &title))?; }
            fs::write(d.join("Cargo.lock"), LOCK)?;
            Ok(format!("Made ~/apps/{n}.\n\n{GUIDE}\n\n## The example, now in src/main.rs\n```rust\n{}```", EXAMPLE.replace("TITLE", &title)))
        }
        "build" | "undo" => {
            fine(n)?;
            if !made(n) { return Err(format!("there is no ~/apps/{n}; start with do=new").into()) }
            ready()?;
            let d = dir().join(n);
            if what == "undo" { if !earlier(n) { return Err("there is no earlier one".into()) } let o = sh("rm -rf src icon.svg && cp -r .before/. .").current_dir(&d).output()?; if !o.status.success() { return Err(tail(&o.stderr).into()) } }
            if what == "build" { write(&d, a)?; }
            let o = hub.output(me, sh("exec 2>&1; exec timeout 600 cargo build --release -q --color never --message-format short").current_dir(&d))?;
            if !o.status.success() {
                // The short form says where; the long form of the first few says why.
                let long = sh("exec 2>&1; cargo build --release -q --color never | grep -vE '^ *= note|^ *\\|$' | head -70").current_dir(&d).output()?;
                return Err(format!("it does not compile:\n{}", String::from_utf8_lossy(&long.stdout)).into())
            }
            // Written beside the old one and moved over it, which may be running.
            fs::copy(dir().join(".build/release").join(n), d.join(".new"))?; fs::rename(d.join(".new"), d.join(n))?;
            // The version before is what the person had: not an agent's earlier try at the same change, nor the same thing built twice.
            let again = hub.agents.lock().unwrap().get(me).is_some_and(|g| g.built) || sh("for f in src Cargo.toml icon.svg; do [ ! -e $f ] && [ ! -e .now/$f ] || diff -r $f .now/$f || exit; done").current_dir(&d).output()?.status.success();
            if !again && d.join(".now").exists() { let _ = fs::remove_dir_all(d.join(".before")); fs::rename(d.join(".now"), d.join(".before"))?; }
            keep(n, ".", ".now")?;
            let (title, about) = facts(n);
            let icon = if d.join("icon.svg").exists() { d.join("icon.svg").display().to_string() } else { String::new() };
            let e = entry(n); fs::create_dir_all(e.parent().unwrap())?;
            fs::write(e, format!("[Desktop Entry]\nType=Application\nName={title}\nComment={about}\nExec={}\nIcon={icon}\n", d.join(n).display()))?;
            // It says itself what it can do. One that has no part in this would open a window instead, and not come back.
            let can = sh("exec timeout 5 \"$APP\" do 2>/dev/null").env("APP", d.join(n)).env("DUAL_TRY", "1").output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim_end().to_string());
            match &can { Some(c) => fs::write(d.join("can"), c)?, None => { let _ = fs::remove_file(d.join("can")); } }
            let can = can.map_or(String::new(), |c| format!("\nIt can do this for agents (`app` do=use): {}", c.replace('\n', "; ")));
            hub.ask(json!({ "cmd": "rescan" }))?;
            // An agent at work here tries it aside, on a copy of what is saved; the person goes on with the one they have until it is done.
            hub.unplan_all(&format!("{n}.try"))?;
            let mine = hub.agents.lock().unwrap().get_mut(me).filter(|g| g.is == Is::Working).map(|g| g.built = true).is_some();
            if mine {
                close(hub, n, "agents")?;
                sh("cd ~/.local/share/apps 2>/dev/null || exit 0; rm -rf \"$N.try\"; [ ! -d \"$N\" ] || cp -r \"$N\" \"$N.try\"").env("N", n).status()?;
                return Ok(format!("{title} is built and installed. A copy to try, with its own copy of what is saved, is open on the agents' desktop. The person gets it by itself when you finish.{can}\n{}{}", hub.tool(me, "launch", &json!({ "command": format!("DUAL_TRY=1 {}", d.join(n).display()) }))?, lost(n)))
            }
            let w = open(hub, me, n, if a["desk"] == "agents" { "agents" } else { "me" })?;
            Ok(format!("{title} is built and installed.{can}\nIt is open:\nwindow {w}\n{}", hub.settled(w, 4, 4.0)?.join("\n")))
        }
        "remove" => {
            for by in [n.to_string(), format!("{n}.try")] { hub.unplan_all(&by)?; }
            fine(n)?;
            if !made(n) { return Err(format!("there is no app {n} that was made here").into()) }
            let _ = fs::remove_file(entry(n));
            // Out of the way, not gone: somebody may want it back.
            fs::create_dir_all(dir().join(".removed"))?;
            fs::rename(dir().join(n), dir().join(format!(".removed/{n}-{}", crate::agent::now() as u64)))?;
            hub.ask(json!({ "cmd": "rescan" }))?;
            Ok("removed; its source is kept in ~/apps/.removed".into())
        }
        _ => Err("`do` is use, read, new, build, undo, remove, list or guide".into()),
    }
}
