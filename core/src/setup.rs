//! Setting the computer up, one question at a time, for somebody nothing is known about. What it draws is in view/setup.rs.
use crate::{keys, settings, view::form::Form, words, Desk, State};
use std::sync::Arc;

/// Each is a form of this kind; the last one makes the first agent.
pub const STEPS: [&str; 6] = ["lang", "keys", "you", "net", "zone", "hello"];
/// Who comes later finds the computer set up, but has a language and a keyboard of their own.
pub fn steps() -> Vec<&'static str> {
    let first = settings::people().first().is_none_or(|p| p.0 == settings::me());
    STEPS.into_iter().filter(|s| first || !matches!(*s, "you" | "net" | "zone")).collect()
}
/// What there is to choose from: id, name, and more about it.
pub fn choices(kind: &str, q: &str) -> Vec<(String, String, String)> {
    let has = |t: &str| t.to_lowercase().contains(&q.trim().to_lowercase());
    match kind {
        "lang" => words::ALL.iter().map(|l| (l.0.into(), l.1.into(), String::new())).collect(),
        "keys" => keys::all().filter(|k| has(k.1)).map(|k| (k.0.into(), k.1.into(), String::new())).collect(),
        // Those of the keyboard's country first.
        "zone" => {
            let cc = keys::all().find(|k| k.0 == keys::mine()).map_or("", |k| k.2);
            let mut v: Vec<_> = settings::places().into_iter().filter(|p| has(&p.city) || p.lands.iter().any(|l| has(l))).collect();
            v.sort_by_key(|p| (!p.codes.split(',').any(|c| c == cc), p.city.clone()));
            v.into_iter().map(|p| (p.id, p.city, p.lands.first().cloned().unwrap_or_default())).collect()
        }
        _ => vec![],
    }
}
impl Form {
    /// Part of setting up.
    pub fn first(&self) -> bool { STEPS.contains(&self.kind) }
    pub fn lists(&self) -> bool { matches!(self.kind, "lang" | "keys" | "zone") }
}

impl State {
    /// At the start: whatever is left of setting up.
    pub fn begin(&mut self) {
        if { let b = self.hub.book.lock().unwrap(); b.met || !b.agents.is_empty() } { return }
        let at = settings::get("setup").unwrap_or_default();
        self.step(steps().into_iter().find(|s| *s == at).unwrap_or(if at == "done" { "hello" } else { "lang" }));
    }
    pub fn starting(&self) -> bool { self.view.form.as_ref().is_some_and(|f| f.first()) }
    pub fn step(&mut self, kind: &str) {
        let _ = settings::put("setup", kind);
        self.view.form = Form::open(kind, "", &self.hub);
        self.view.roll = 0;
        let Some(f) = &mut self.view.form else { return };
        match kind {
            "lang" => f.put("v", &settings::get("lang").unwrap_or("en_US".into())),
            // Most people have the keyboard of their language.
            "keys" => { let l = settings::get("lang").unwrap_or_default(); f.put("v", &settings::get("keys").unwrap_or_else(|| match l.get(..2) { Some("en") | None => "us", Some(l) => l }.into())); }
            "you" => f.put("name", &settings::called(&settings::me()).filter(|n| *n != settings::me()).unwrap_or_default()),
            "zone" => { let now = settings::zone(); let near = choices("zone", ""); let one = near.first().filter(|_| near.get(1).is_none_or(|n| near[0].2 != n.2)).map(|n| n.0.clone()); if let Some(z) = now.or(one) { f.put("v", &z); } }
            _ => {}
        }
        f.old = "show".into();
        let v = f.get("v").to_string();
        if !v.is_empty() { self.chosen(&v); }
    }
    /// The step before or after this one.
    pub fn walk(&mut self, on: bool) {
        let all = steps();
        let Some(i) = self.view.form.as_ref().and_then(|f| all.iter().position(|s| *s == f.kind)) else { return };
        if let Some(s) = if on { all.get(i + 1) } else { i.checked_sub(1).and_then(|i| all.get(i)) } { self.step(s); }
    }
    /// Something in a list counts right away, so that one sees what it does.
    pub fn chosen(&mut self, v: &str) {
        let Some(f) = &mut self.view.form else { return };
        f.put("v", v);
        match f.kind {
            // Another language, another keyboard.
            "lang" => { if settings::get("lang").as_deref().unwrap_or("en_US") != v { let _ = settings::forget("keys"); } let _ = settings::put("lang", v); words::speak(v); }
            "keys" => self.keyboard(v), "zone" => std::env::set_var("TZ", v), _ => {} }
        self.dirty = true;
    }
    pub fn keyboard(&mut self, id: &str) {
        let _ = settings::put("keys", id);
        keys::choose(id);
        for c in self.apps.iter().filter(|a| a.1.extra.is_none()).map(|a| a.0.clone()).collect::<Vec<_>>() { self.respeak(&c, None); }
    }
    pub fn step_along(&mut self, down: bool) {
        let Some(f) = &self.view.form else { return };
        let all = choices(f.kind, f.get("q"));
        let i = all.iter().position(|c| c.0 == f.get("v")).map_or(0, |i| if down { (i + 1).min(all.len() - 1) } else { i.saturating_sub(1) });
        if let Some(c) = all.get(i) { self.chosen(&c.0); if let Some(f) = &mut self.view.form { f.old = "show".into(); } }
    }
    /// What is looked for changed: the first that fits is it.
    pub fn sought(&mut self) {
        self.view.roll = 0;
        let Some(f) = &self.view.form else { return };
        if f.get("q").trim().is_empty() { return }
        if let Some(c) = choices(f.kind, f.get("q")).first() { let v = c.0.clone(); self.chosen(&v); }
    }
    /// Continue. What is wrong, if it cannot.
    pub fn step_done(&mut self) -> crate::Res<()> {
        let Some(f) = self.view.form.clone() else { return Ok(()) };
        let me = settings::me();
        match f.kind {
            "you" => {
                let (name, pw) = (f.get("name").trim(), f.get("pw"));
                if name.is_empty() { return Err("What should this computer call you?".into()) }
                if pw != f.get("again") { return Err("The two passwords are not the same.".into()) }
                if pw.is_empty() && !settings::guarded(&me) { return Err("Choose a password. You need it to unlock this computer.".into()) }
                settings::apply(&format!("called\t{me}\t{name}"))?;
                if !pw.is_empty() { settings::apply(&format!("passwd\t{me}\t{pw}"))?; }
            }
            // A network that was chosen and is not joined yet.
            "net" if !f.get("ssid").is_empty() => {
                if let Some(f) = &mut self.view.form { f.why = "Connecting…".into(); }
                let (hub, nets, act) = (self.hub.clone(), self.view.nets.clone(), format!("wifi\t{}\t{}", f.get("ssid"), f.get("pw")));
                std::thread::spawn(move || {
                    let why = settings::apply(&act).map_or_else(|e| e.to_string(), |_| String::new());
                    let now = settings::nets(); *nets.lock().unwrap() = Some(now);
                    if why.is_empty() { let _ = hub.ask(serde_json::json!({ "cmd": "set", "act": "f-pick\tssid\t" })); }
                    let _ = hub.ask(serde_json::json!({ "cmd": "set", "act": format!("f-why\t{why}") }));
                });
                return Ok(())
            }
            "zone" if f.get("v").is_empty() => return Err("Choose a city with the same time as yours.".into()),
            "zone" => self.set(&format!("tz\t{}", f.get("v"))),
            _ => {}
        }
        self.walk(true);
        Ok(())
    }
    /// While the page about the internet is open, see what there is.
    pub fn look_for_nets(&mut self) {
        if self.view.form.as_ref().is_none_or(|f| f.kind != "net") || Arc::strong_count(&self.view.nets) > 1 { return }
        let (nets, hub) = (self.view.nets.clone(), self.hub.clone());
        std::thread::spawn(move || { let n = settings::nets(); *nets.lock().unwrap() = Some(n); drop(nets); let _ = hub.ask(serde_json::json!({ "cmd": "set", "act": "nothing" })); });
    }
    pub fn settled(&mut self) { let _ = settings::put("setup", "done"); let mut b = self.hub.book.lock().unwrap(); b.met = true; let _ = b.save(); drop(b); self.switch(Desk::Me); }
}
