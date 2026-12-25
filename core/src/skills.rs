//! What agents learn: ~/skills/NAME.py, a script that does a job without a model, or NAME.md, a guide to read.
//! A script is only kept once it has worked, and when a new version keeps failing the one before it comes back.
use crate::agent::{sh, Hub};
use crate::Res;
use serde_json::{json, Value};
use std::io::Write;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::fs;

const RUNNER: &str = include_str!("skill.py");
/// What a script can use, for whoever writes one.
const HOW: &str = "A skill is Python with `def run(url: str, count: int = 1)`: one typed argument for each thing that varies, and nothing done outside `run`. Return what the caller wants to know. Without importing it has:
w = browse(url) or launch(\"mousepad\")   a window of its own, closed when run ends; desk=\"me\" for the person's desktop, which stays open
w.set(\"Full name\", \"Ann\")  w.fill(Name=\"Ann\", Gift=True)  w.press(\"Send\")  w.key(\"ctrl+s\")  w.type(\"text\")  w.click(x, y)
w.expect(\"Thank you\")   wait for text; raises if it does not come. Do this after everything that loads, and at the end as the proof
w.text(\"find\")   what the window says where this text is
sh(\"command\")   a shell command's output; raises if it fails
tool(\"app\", do=\"use\", name=\"expenses\", action=\"add\", args={...})   an app made here does something; tool(\"schedule\", do=\"add\", what=\"...\", when=\"daily 08:00\"), tool(\"agent\", do=\"start\", text=\"...\", wait=True)   any tool you have; tell(\"text\") writes to the person";

fn dir() -> PathBuf { PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("skills") }
fn fine(n: &str) -> Res<()> { if !n.is_empty() && n.len() < 41 && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') { Ok(()) } else { Err("`name` is lowercase letters, digits, - and _".into()) } }
/// The file of a skill, and whether it is a guide.
fn find(n: &str) -> Option<(PathBuf, bool)> { [("py", false), ("md", true)].into_iter().map(|(e, g)| (dir().join(format!("{n}.{e}")), g)).find(|f| f.0.exists()) }
fn before(p: &std::path::Path) -> PathBuf { dir().join(".before").join(p.file_name().unwrap_or_default()) }

pub fn path(n: &str) -> Option<String> { Some(find(n)?.0.display().to_string()) }
/// Out of use, but not gone.
pub fn remove(n: &str) -> Res<()> { let f = find(n).ok_or("no such skill")?.0; fs::create_dir_all(dir().join(".before"))?; Ok(fs::rename(&f, before(&f))?) }
/// One line for each: name, what it takes, what it is for.
pub fn list() -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir()).into_iter().flatten().flatten().filter_map(|f| {
        let n = f.file_name().into_string().ok()?;
        let (n, e) = n.rsplit_once('.')?;
        if n.is_empty() || !matches!(e, "py" | "md") { return None }
        let t = fs::read_to_string(f.path()).ok()?;
        let about = t.lines().next()?.trim_start_matches('#').trim();
        Some(if e == "md" { format!("{n} (a guide: read it): {about}") } else { format!("{n}({}): {about}", t.split_once("def run(")?.1.split_once("):").or(t.split_once("def run(")?.1.split_once(") ->"))?.0) })
    }).collect();
    v.sort(); v
}
/// For an agent's instructions.
pub fn known() -> String { let l = list(); if l.is_empty() { String::new() } else { format!("\n\nSkills saved on this computer. If one fits, run it with `skill` instead of doing the work step by step; pass several items at once:\n{}", l.join("\n")) } }

fn run(me: &str, n: &str, code: &str, with: &[Value]) -> Res<Vec<Value>> {
    let mut p = sh("exec timeout -k 2 900 python3 -c \"$RUNNER\"").env("RUNNER", RUNNER).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    p.stdin.take().ok_or("no input")?.write_all(json!({ "file": n, "code": code, "me": me, "with": with }).to_string().as_bytes())?;
    let o = p.wait_with_output()?;
    let mut v: Vec<Value> = String::from_utf8_lossy(&o.stdout).lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    v.sort_by_key(|r| r["i"].as_u64());
    if v.len() < with.len() { return Err(format!("it stopped after {} of {}: {}", v.len(), with.len(), String::from_utf8_lossy(&o.stderr)).into()) }
    Ok(v)
}
/// How often in a row a skill has failed.
static BAD: Mutex<Vec<(String, u32)>> = Mutex::new(vec![]);

pub fn tool(hub: &Arc<Hub>, me: &str, a: &Value) -> Res<String> {
    let s = |k: &str| a[k].as_str().unwrap_or("").trim();
    let n = s("name");
    // One item or a list of them; some models send either as text.
    let with = || -> Res<Vec<Value>> {
        let v = match &a["with"] { Value::String(t) if !t.trim().is_empty() => serde_json::from_str(t)?, Value::String(_) | Value::Null => json!({}), v => v.clone() };
        let l = match v { Value::Array(l) => l, v => vec![v] };
        if l.is_empty() || !l.iter().all(Value::is_object) { return Err("`with` is an object with the arguments, or a list of such objects".into()) }
        Ok(l)
    };
    let have = || find(n).ok_or_else(|| format!("no skill {n:?}; there are: {}", list().join("; ")));
    match s("do") {
        "list" => { let l = list(); Ok(if l.is_empty() { "none yet".into() } else { l.join("\n") }) }
        "how" => Ok(HOW.into()),
        "read" => Ok(fs::read_to_string(have()?.0)?),
        "remove" => { have()?; remove(n)?; hub.poke(); Ok("removed".into()) }
        "save" => {
            fine(n)?;
            let about = s("about").replace('\n', " ");
            if about.is_empty() { return Err("`about` must say in one line what it does and when to use it".into()) }
            let (code, guide) = (s("code"), s("guide"));
            if code.is_empty() == guide.is_empty() { return Err(format!("give either `code` or `guide`.\n{HOW}").into()) }
            let mut tried = String::new();
            if guide.is_empty() {
                let w = with()?;
                let r = run(me, n, code, &w[..1]).map_err(|e| format!("not saved: {e}\n{HOW}"))?;
                if r[0]["ok"] != true { return Err(format!("not saved, because it failed: {}\nWhat it did before that is done. Fix it and save again.\n{HOW}", r[0]["error"].as_str().unwrap_or("")).into()) }
                tried = format!(" It worked in {} s and returned: {}", r[0]["secs"], r[0]["returned"]);
            }
            let f = dir().join(format!("{n}.{}", if guide.is_empty() { "py" } else { "md" }));
            fs::create_dir_all(dir().join(".before"))?;
            if let Some((old, _)) = find(n) { fs::rename(&old, before(&old))?; }
            fs::write(&f, format!("# {about}\n{}\n", if guide.is_empty() { code } else { guide }))?;
            BAD.lock().unwrap().retain(|b| b.0 != n);
            hub.poke();
            Ok(format!("saved as {n}.{tried}"))
        }
        "run" => {
            let (f, guide) = have()?;
            let code = fs::read_to_string(&f)?;
            if guide { return Ok(code) }
            let r = run(me, n, &code, &with()?)?;
            let bad: Vec<&Value> = r.iter().filter(|r| r["ok"] != true).collect();
            let mut out: Vec<String> = r.iter().map(|r| if r["ok"] == true { format!("ok in {} s: {}", r["secs"], r["returned"]) } else { format!("FAILED with {}: {}", r["with"], r["error"].as_str().unwrap_or("")) }).collect();
            let times = { let mut b = BAD.lock().unwrap(); let t = if bad.len() == r.len() { b.iter().find(|b| b.0 == n).map_or(0, |b| b.1) + 1 } else { 0 }; b.retain(|b| b.0 != n); if t > 0 { b.push((n.into(), t)); } t };
            if times >= 2 && before(&f).exists() {
                let (new, old) = (dir().join(".before/.swap"), before(&f));
                fs::rename(&f, &new)?; fs::rename(&old, &f)?; fs::rename(&new, &old)?;
                BAD.lock().unwrap().retain(|b| b.0 != n);
                out.push("It has failed twice, so the version before it is back. Try once more.".into());
            } else if !bad.is_empty() { out.push("Only the failed ones still need doing; see how far each got first. If the skill itself is wrong, `read` it, fix it and `save` it under the same name.".into()); }
            let out = out.join("\n");
            if bad.len() == r.len() { Err(out.into()) } else { Ok(out) }
        }
        _ => Err("`do` is run, save, how, list, read or remove".into()),
    }
}
