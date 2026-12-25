//! What an app can do, for whoever does not look at its window. One line in `App::can` says it and does it.
use crate::*;
use serde_json::Map;
use std::{sync::atomic::Ordering::Relaxed, os::unix::{fs::MetadataExt, net::{UnixListener, UnixStream}}, time::Duration};

/// Given to `App::can`, either to hear what there is or to have one thing done.
#[derive(Default)]
pub struct Can { want: Option<(String, Map<String, Value>)>, list: Vec<String>, pub(crate) did: Option<String>, out: Option<Result<Value, String>> }
/// What came with the call, checked already against what the action takes.
pub struct Given(Map<String, Value>);

fn yes(v: &Value) -> Option<bool> { v.as_bool().or_else(|| match v.as_str()?.to_lowercase().as_str() { "yes" | "true" | "on" | "1" => Some(true), "no" | "false" | "off" | "0" | "" => Some(false), _ => None }) }
fn amount(v: &Value) -> Option<f64> { v.as_f64().or_else(|| number(v.as_str()?)).filter(|n| n.is_finite()) }

impl Can {
    /// `if let Some(x) = can.on("add", "what, amount: number, kind?: Food/Rent/Other", "Add an expense") { ... }`
    /// What it takes is text unless it says number, yes/no, day, month, list, or the choices; a ? makes it optional.
    /// A month is the first of it as a `day`; one that is left out is this month.
    pub fn on(&mut self, name: &str, takes: &str, about: &str) -> Option<Given> {
        let line = format!("{name}({takes}): {about}");
        let hit = self.want.as_ref().is_some_and(|w| w.0 == name) && self.did.is_none();
        self.list.push(line.clone());
        if !hit { return None }
        self.did = Some(about.into());
        let mut given = std::mem::take(&mut self.want.as_mut().unwrap().1);
        let mut out = Map::new();
        let mut check = || -> Result<(), String> {
            for t in takes.split(',').map(str::trim).filter(|t| !t.is_empty()) {
                let (n, kind) = t.split_once(':').map_or((t, "text"), |(n, k)| (n.trim(), k.trim()));
                let (n, maybe) = n.strip_suffix('?').map_or((n, false), |n| (n, true));
                // "month: day" means the whole month too.
                let kind = if n == "month" && kind == "day" { "month" } else { kind };
                let Some(v) = given.remove(n).filter(|v| !v.is_null()) else { if maybe { if kind == "month" { out.insert(n.into(), json!(Day::today().month(0))); } continue } return Err(format!("`{n}` is missing")) };
                let v = match kind {
                    "number" => json!(amount(&v).ok_or_else(|| format!("`{n}` is a number, not {v}"))?),
                    "day" => json!(v.as_str().and_then(Day::read).ok_or_else(|| format!("`{n}` is a day such as 2026-12-24, today or yesterday, not {v}"))?),
                    "month" => json!(v.as_str().and_then(|s| Day::read(s).or_else(|| Day::read(&format!("{}-1", s.trim()))).or_else(|| Some(Day::today().month(match s.trim().to_lowercase().as_str() { "this" | "this month" => 0, "last" | "last month" => -1, "next" | "next month" => 1, _ => return None })))).ok_or_else(|| format!("`{n}` is a month such as 2026-12, this or last, not {v}"))?.month(0)),
                    "yes/no" => json!(yes(&v).ok_or_else(|| format!("`{n}` is yes or no, not {v}"))?),
                    "list" => match v { Value::Array(_) => v, Value::String(s) => serde_json::from_str::<Vec<Value>>(&s).map_or_else(|_| json!(s.split(',').map(str::trim).collect::<Vec<_>>()), |l| json!(l)), v => json!([v]) },
                    // Anything else only says what kind of text it is.
                    k if !k.contains('/') => match v { Value::String(_) => v, v => json!(v.to_string()) },
                    k => { let s = v.as_str().map_or(v.to_string(), String::from); json!(k.split('/').map(str::trim).find(|c| c.eq_ignore_ascii_case(&s)).ok_or_else(|| format!("`{n}` is one of {k}, not {s}"))?) }
                };
                out.insert(n.into(), v);
            }
            match given.keys().next() { Some(k) => Err(format!("it does not take `{k}`")), None => Ok(()) }
        };
        if let Err(e) = check() { self.out = Some(Err(format!("{e}. {line}"))); return None }
        Some(Given(out))
    }
    /// The answer: text, a number or `json!(...)`. Without one it is "ok".
    pub fn answer(&mut self, v: impl Into<Value>) { let v = v.into(); self.out = Some(Ok(if v.as_f64() == Some(0.0) { json!(0) } else { v })); }
    /// It could not be done, and why.
    pub fn fail(&mut self, why: impl Into<String>) { self.out = Some(Err(why.into())); }
}
impl Given {
    pub fn has(&self, k: &str) -> bool { self.0.contains_key(k) }
    pub fn text(&self, k: &str) -> String { self.0.get(k).and_then(|v| v.as_str()).unwrap_or("").into() }
    pub fn number(&self, k: &str) -> f64 { self.0.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0) }
    /// The day given, or today.
    pub fn day(&self, k: &str) -> Day { self.0.get(k).and_then(|v| Day::read(v.as_str()?)).unwrap_or_default() }
    pub fn yes(&self, k: &str) -> bool { self.0.get(k).and_then(|v| v.as_bool()).unwrap_or(false) }
    pub fn list(&self, k: &str) -> Vec<String> { self.0.get(k).and_then(|v| v.as_array()).into_iter().flatten().map(|v| v.as_str().map_or(v.to_string(), String::from)).collect() }
}

/// Everything it can do, a line each.
fn list(app: &mut dyn App) -> String { let mut c = Can::default(); app.can(&mut c); c.list.push("read(): Everything it has saved".into()); c.list.join("\n") }
/// Do one thing: the answer, and what to call it if it changed something. An action that did not save only told something.
pub(crate) fn call(app: &mut dyn App, q: &Value) -> (Value, Option<String>) {
    let what = q["do"].as_str().unwrap_or("");
    if what.is_empty() { return (json!({ "ok": list(app) }), None) }
    let mut c = Can { want: Some((what.into(), q["args"].as_object().cloned().unwrap_or_default())), ..Default::default() };
    let was = SAVED.load(Relaxed);
    app.can(&mut c);
    let new = |d: String| Some(d).filter(|_| SAVED.load(Relaxed) != was);
    match (c.did, c.out) {
        (_, Some(Err(e))) => (json!({ "error": e }), None),
        (Some(d), Some(Ok(v))) => (json!({ "ok": v }), new(d)),
        (Some(d), None) => (json!({ "ok": "ok" }), new(d)),
        _ if what == "read" => (json!({ "ok": saved() }), None),
        _ => (json!({ "error": format!("it cannot {what:?}. It can:\n{}", list(app)) }), None),
    }
}
fn saved() -> Value {
    let all: Map<String, Value> = std::fs::read_dir(folder()).into_iter().flatten().flatten().filter_map(|f| { let n = f.file_name().into_string().ok()?; Some((n.strip_suffix(".json")?.to_string(), serde_json::from_slice(&std::fs::read(f.path()).ok()?).ok()?)) }).collect();
    if all.len() == 1 { all.into_iter().next().unwrap().1 } else if all.is_empty() { json!("nothing yet") } else { Value::Object(all) }
}

fn door() -> PathBuf { PathBuf::from("/run/dual/apps").join(copy() + ".sock") }
/// The app that is open does it, so that the person sees it happen; `f` is asked for each.
/// ponytail: of two windows of one app the newer one answers, and both save the same file.
pub(crate) fn listen(f: impl Fn(Value, mpsc::Sender<Value>) + Send + 'static) -> Option<u64> {
    let p = door(); std::fs::create_dir_all(p.parent()?).ok()?;
    let _ = std::fs::remove_file(&p);
    let l = UnixListener::bind(&p).ok()?;
    let me = std::fs::metadata(&p).ok()?.ino();
    std::thread::spawn(move || for mut s in l.incoming().flatten() {
        let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
        let mut line = String::new();
        if std::io::BufReader::new(&s).read_line(&mut line).is_err() { continue }
        let (tx, rx) = mpsc::channel();
        f(serde_json::from_str(&line).unwrap_or_default(), tx);
        // A window that closes just now answers nothing, and the caller does it without one.
        std::thread::spawn(move || if let Ok(v) = rx.recv() { let _ = writeln!(s, "{v}"); });
    });
    Some(me)
}
/// Leave the door to a newer one that has taken it over.
pub(crate) fn leave(me: Option<u64>) { let p = door(); if std::fs::metadata(&p).is_ok_and(|m| Some(m.ino()) == me) { let _ = std::fs::remove_file(p); } }

/// `NAME do`, `NAME do add what=Rent amount=900` or `NAME do add '{"what": "Rent"}'`: by the window if one is open, or else right here.
pub(crate) fn command(app: &mut dyn App) -> bool {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.first().map(String::as_str) != Some("do") { return false }
    let args = match &a[1..] { [_, j] if j.starts_with('{') => serde_json::from_str(j).unwrap_or_default(), [_, rest @ ..] => Value::Object(rest.iter().filter_map(|x| x.split_once('=')).map(|(k, v)| (k.trim_start_matches('-').to_string(), json!(v))).collect()), _ => json!({}) };
    let q = json!({ "do": a.get(1), "args": args, "who": std::env::var("DUAL_WHO").unwrap_or_default() });
    let there = || -> Option<Value> { let mut s = UnixStream::connect(door()).ok()?; writeln!(s, "{q}").ok()?; let mut l = String::new(); std::io::BufReader::new(s).read_line(&mut l).ok()?; serde_json::from_str(&l).ok() };
    let v = there().unwrap_or_else(|| call(app, &q).0);
    if let Some(e) = v["error"].as_str() { eprintln!("{e}"); std::process::exit(1) }
    println!("{}", v["ok"].as_str().map_or_else(|| v["ok"].to_string(), String::from));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    struct A(Vec<(String, f64)>);
    impl App for A {
        fn ui(&mut self, _: &mut Ui) {}
        fn can(&mut self, can: &mut Can) {
            if let Some(x) = can.on("add", "what, amount: number, kind?: Food/Rent, paid?: yes/no, on?: day, when?: YYYY-MM", "Add") { self.0.push((x.text("what") + &x.text("kind") + if x.yes("paid") { "!" } else { "" }, x.number("amount"))); }
            if let Some(x) = can.on("first", "month?: day", "Its first day") { can.answer(x.day("month").to_string()); }
            if can.on("total", "", "Sum").is_some() { can.answer(self.0.iter().map(|x| x.1).sum::<f64>()); }
        }
    }
    #[test]
    fn says_and_does() {
        let mut a = A(vec![]);
        let mut go = |d: &str, args: Value| call(&mut a, &json!({ "do": d, "args": args })).0;
        assert_eq!(go("add", json!({ "what": "x", "amount": "2,5", "kind": "rent", "paid": "yes", "on": "yesterday", "when": "2026-12" })), json!({ "ok": "ok" }));
        assert_eq!(go("total", json!({})), json!({ "ok": 2.5 }));
        for (bad, why) in [(json!({ "what": "x" }), "missing"), (json!({ "what": "x", "amount": "two" }), "number"), (json!({ "what": "x", "amount": 1, "kind": "Car" }), "one of"), (json!({ "what": "x", "amount": 1, "on": "soon" }), "a day"), (json!({ "what": "x", "amount": 1, "colour": 1 }), "not take")] {
            let r = go("add", bad); assert!(r["error"].as_str().is_some_and(|e| e.contains(why) && e.contains("add(")), "{r}");
        }
        assert_eq!(go("total", json!({})), json!({ "ok": 2.5 }), "what is refused changes nothing");
        for (m, first) in [("2026-12", "2026-12-01"), ("2026-02-24", "2026-02-01")] { assert_eq!(go("first", json!({ "month": m })), json!({ "ok": first })); }
        assert_eq!(go("first", json!({}))["ok"], json!(Day::today().month(0).to_string()), "this month if none is given");
        assert!(go("fly", json!({}))["error"].as_str().unwrap().contains("total()"));
        assert!(go("", json!({}))["ok"].as_str().unwrap().starts_with("add(what, amount: number"));
    }
}
