//! What clicks, lines and settings do.
use super::*;

impl State {
    /// Open the app on this line of the menu, or install it.
    pub fn choose(&mut self, i: usize) {
        let Some(a) = self.view.menu.as_ref().and_then(|m| m.list.get(i)).cloned() else { return };
        if !a.act.is_empty() { return self.enter(&a.act) }
        if !a.exec.is_empty() {
            self.view.menu = None;
            if self.desk == Desk::Agents { self.switch(Desk::Me); }
            let _ = self.launch(&a.exec, Desk::Me, None, None);
        } else if self.view.busy.insert(a.pkg.clone()) {
            self.view.say(format!("Installing {}…", a.name));
            let (tx, wake) = (self.inbox.clone(), self.wake);
            std::thread::spawn(move || {
                let why = crate::store::add(&a.pkg).err().map_or(String::new(), |e| e.to_string());
                let _ = tx.send((json!({ "cmd": "installed", "pkg": a.pkg, "name": a.name, "error": why }), mpsc::channel().0));
                unsafe { libc::write(wake, b"x".as_ptr().cast(), 1); }
            });
        }
    }
    /// What Enter does on a line of the menu that is not an app.
    pub fn enter(&mut self, act: &str) {
        if let Some(a) = act.strip_prefix("set:") { if let Some(m) = &mut self.view.menu { m.ask = None; m.q.clear(); } self.search(); return self.set(a) }
        let Some(q) = self.view.menu.as_mut().map(|m| { (m.tab, m.scroll) = (1, 0); std::mem::take(&mut m.q).trim().to_string() }) else { return };
        let about = self.mine.filter(|w| !self.hidden.contains(w)).and_then(|w| self.window(w).ok()).map_or(String::new(), |s| format!("The person is looking at window {} {:?}. ", s.id, s.title));
        let kind = act.strip_prefix("lab:").and_then(|k| self.hub.sources.lock().unwrap().iter().find(|s| s.kind == k).cloned());
        match act {
            "run" => { if let Err(e) = self.hub.run(&q) { self.view.say(e.to_string()); } }
            "term" | "web" => {
                self.view.menu = None;
                let safe = q.replace('\'', "'\\''");
                let dir = self.hub.cwd.lock().unwrap().replace('\'', "'\\''");
                let _ = self.launch(&if act == "web" { format!("chromium '{safe}'") } else { format!("cd '{dir}'; CMD='{safe}' exec xfce4-terminal --disable-server -x sh -c '. ~/.profile; eval \"$CMD\"; exec sh'") }, Desk::Me, None, None);
            }
            "server" => {
                if let Err(e) = self.hub.change(&("server".into(), q.clone()), "add", "") { self.view.say(e.to_string()); }
                self.set("pane\t3"); self.view.part = 2;
            }
            _ => self.put_to(act.strip_prefix("ask:").map(String::from), kind, q, about, String::new(), None),
        }
        self.search();
    }
    /// A request from the person, to this agent, a new one (""), or the main one; `app` is the one it is to change.
    fn put_to(&mut self, who: Option<String>, kind: Option<models::Source>, q: String, mut about: String, app: String, sees: Option<(u32, i32, i32)>) {
        // Nobody to ask yet: first the first start, then this.
        if self.hub.main().is_none() && !self.hub.sources.lock().unwrap().iter().any(|s| s.ready()) { self.view.menu = None; self.set("f-hello"); if let Some(x) = &mut self.view.form { x.put("ask", &q); } return }
        // Off the main loop: starting an agent asks it for things.
        let (hub, who) = (self.hub.clone(), who.or_else(|| if kind.is_none() { self.hub.main() } else { None }));
        std::thread::spawn(move || {
            if let Some(s) = sees { about += &hub.seen(s); }
            match hub.request(who.as_deref(), kind, &q, &about) {
                Ok(n) => if !app.is_empty() { if let Some(g) = hub.agents.lock().unwrap().get_mut(&n) { g.app = app; } },
                Err(e) => { let _ = hub.ask(json!({ "cmd": "say", "who": "", "text": e.to_string() })); }
            }
            hub.poke();
        });
    }
    pub fn look_for_models(&mut self) { self.looked = Instant::now(); let hub = self.hub.clone(); std::thread::spawn(move || hub.refresh()); }
    /// What a click on a model server or subscription offers.
    pub fn source_menu(&mut self, kind: String, url: String) {
        let id = (kind, url);
        let Some(s) = self.hub.sources.lock().unwrap().iter().find(|s| s.kind == id.0 && s.url == id.1).cloned() else { return };
        let mut v: Vec<(String, &str)> = vec![];
        if s.kind != "server" && !s.up { v.push((if s.why == "not installed" { "Install and Sign In" } else { "Sign In" }.into(), "login")); }
        if s.models.len() > 1 { v.extend(s.models.iter().take(10).map(|m| (format!("{} {m}", if *m == s.model { "✓" } else { "Use" }), "model"))); }
        if s.up { v.push((if s.main { "Stop Using First" } else { "Use First" }.into(), "main")); v.push((if s.off { "Turn On" } else { "Turn Off" }.into(), "off")); }
        if s.kind == "server" { v.push(("Set Key…".into(), "ask-key")); v.push(("Remove".into(), "remove")); }
        let items = v.into_iter().map(|(t, w)| (t.clone(), view::Act::Source(id.clone(), if w == "model" { format!("model {}", t.split_once(' ').map_or("", |t| t.1)) } else { w.into() }))).collect();
        self.view.pop = Some(view::Pop { at: (self.mouse.0, self.mouse.1 + 40), items });
    }
    pub fn source(&mut self, id: &(String, String), what: &str, text: &str) {
        self.dirty = true;
        if what == "ask-key" { if self.view.menu.is_none() { self.open_menu(""); } if let Some(m) = &mut self.view.menu { m.ask = Some(view::Ask { hint: "Paste or type the key".into(), hide: true, act: format!("key\t{}\t{}\t", id.0, id.1) }); m.q.clear(); } return }
        if what == "login" {
            let Some(l) = models::LABS.iter().find(|l| l.0 == id.0) else { return };
            self.view.menu = None;
            let _ = self.launch(&format!("DO='export PATH=$HOME/.local/bin:$PATH BROWSER=chromium; command -v {} >/dev/null || {{ echo \"{}\"; {}; }}; {} && echo && echo \"{}\"' exec xfce4-terminal --disable-server -x sh -c 'eval \"$DO\"; exec sh'", l.0, crate::words::tr(&format!("Getting {} ready. Then your browser opens, and you sign in there.", l.1.split(' ').next().unwrap_or(""))), l.2, l.3, crate::words::tr("Signed in. You can close this window.")), Desk::Me, None, None);
            return;
        }
        if let Err(e) = self.hub.change(id, what, text) { self.view.say(e.to_string()); }
        if what == "key" { self.look_for_models(); }
    }
    /// Signed in from the first start: put the windows for it away and go on with that.
    pub fn signed_in(&mut self) {
        let Some(k) = self.view.form.as_ref().filter(|f| f.kind == "hello").map(|f| f.old.clone()) else { return };
        let Some(n) = self.hub.sources.lock().unwrap().iter().find(|s| s.kind == k && s.ready()).map(|s| s.name.clone()) else { return };
        for w in self.windows(Desk::Me) { if let Some(t) = &w.top { t.close(); } }
        self.set(&format!("f-pick\tmodel\t{n}"));
    }
    /// The first start, unless a window is open over it, such as one to sign in.
    pub fn meeting(&self) -> bool { self.starting() && self.view.lock.is_none() && self.view.menu.is_none() && self.windows(Desk::Me).is_empty() }
    /// What the buttons on the agents' settings do.
    pub fn fill_in(&mut self, f: &[&str]) {
        use view::form::Form;
        let at = |i: usize| f.get(i).copied().unwrap_or("");
        let hub = self.hub.clone();
        self.dirty = true;
        let part = |k: &str| match k { "agent" | "task" => 0, "job" | "jobfor" | "idea" => 1, "server" => 2, _ => 3 };
        // Off the main loop: these ask it for things, or wait for the network.
        let off = |w: Box<dyn FnOnce(&Arc<agent::Hub>) -> Res<()> + Send>| { let h = hub.clone(); std::thread::spawn(move || { if let Err(e) = w(&h) { let _ = h.ask(json!({ "cmd": "say", "who": "", "text": e.to_string() })); } }); };
        let done = |r: Res<()>, v: &mut view::View| match r { Ok(()) => v.form = None, Err(e) => if let Some(f) = &mut v.form { f.why = e.to_string() } else { v.say(e.to_string()) } };
        match at(0) {
            "f-part" => { self.view.part = at(1).parse().unwrap_or(0).min(view::staff::PARTS.len() - 1); self.view.form = None; self.view.roll = 0; }
            "f-new" | "f-edit" => { if !self.staffed() { self.set("pane\t3"); } let p = part(at(1)); if p != self.view.part { self.view.roll = 0; } self.view.part = p; self.view.form = Form::open(at(1), at(2), &hub); }
            "f-shut" => { if self.starting() { self.settled(); } self.view.form = None; }
            "f-back" => self.walk(false),
            "f-hello" => { { let mut b = hub.book.lock().unwrap(); b.met = false; let _ = b.save(); } self.switch(Desk::Me); self.view.form = Form::open("hello", "", &hub); self.view.roll = 0; }
            "f-own" => if let Some(x) = &mut self.view.form { x.old = "own".into(); x.at = "url"; x.put("model", ""); }
            "f-login" => { if let Some(x) = &mut self.view.form { x.old = at(1).into(); x.why.clear(); } self.source(&(at(1).into(), String::new()), "login", "") }
            "f-say" => { self.open_menu(at(1)); self.enter("ask"); }
            "f-at" => if let Some(x) = &mut self.view.form { if let Some(k) = x.f.iter().map(|f| f.0).find(|k| *k == at(1)) { x.at = k; } }
            "f-pick" if at(1) == "v" => self.chosen(at(2)),
            "f-pick" => if let Some(x) = &mut self.view.form { x.put(at(1), at(2)); x.why.clear(); if x.kind == "hello" { x.old.clear(); x.put("url", ""); x.put("key", ""); x.at = "name"; } if at(1) == "ssid" { x.put("pw", ""); x.at = "pw"; } }
            "f-why" => if let Some(x) = &mut self.view.form { x.why = at(1).into(); }
            "f-day" => if let Some(x) = &mut self.view.form {
                let old: Vec<String> = x.get("days").split(',').map(String::from).collect();
                let v: Vec<&str> = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"].into_iter().filter(|d| old.iter().any(|o| o == d) != (*d == at(1))).collect();
                if !v.is_empty() { x.put("days", &v.join(",")); }
            }
            "f-save" => {
                let Some(x) = self.view.form.clone() else { return };
                if x.first() && x.kind != "hello" { if let (Err(e), Some(f)) = (self.step_done(), &mut self.view.form) { f.why = e.to_string(); } return }
                // A server's address: only if it answers. The first start goes on with it as if it had been picked.
                let (kind, u, key) = (x.kind, x.get("url").trim().to_string(), x.get("key").trim().to_string());
                if kind == "server" && u.is_empty() { return }
                if !u.is_empty() {
                    if let Some(x) = &mut self.view.form { x.why = "Asking the server…".into(); }
                    return off(Box::new(move |h| {
                        let next = match h.meet(&u, &key) { Err(e) => vec![format!("f-why\t{e}")], Ok(u) if kind == "hello" => vec![format!("f-pick\tmodel\t{u}"), "f-save".into()], Ok(_) => vec!["f-part\t2".into()] };
                        for a in next { h.ask(json!({ "cmd": "set", "act": a }))?; }
                        Ok(())
                    }));
                }
                match x.kind {
                    "agent" => done(hub.keep(&x.old, jobs::Kept { name: x.get("name").trim().into(), about: x.get("about").trim().into(), model: x.get("model").into() }), &mut self.view),
                    "job" => done(hub.plan(x.plan()).map(|_| ()), &mut self.view),
                    // The first start: who thinks, and what the agent is called. Then straight to work.
                    "hello" => {
                        let id = ("server", x.get("model"));
                        let from = hub.sources.lock().unwrap().iter().find(|s| s.url == id.1 && s.kind == "server" || s.name == id.1).map(|s| ((s.kind.clone(), s.url.clone()), s.main));
                        let Some((from, main)) = from.filter(|_| !id.1.is_empty()) else { return done(Err("First sign in to Claude or ChatGPT, or give the address of your own model.".into()), &mut self.view) };
                        if let Err(e) = hub.keep("", jobs::Kept { name: x.get("name").trim().into(), ..Default::default() }) { return done(Err(e), &mut self.view) }
                        if !main { let _ = hub.change(&from, "main", ""); }
                        self.settled();
                        self.view.form = None; self.look_for_models(); self.open_menu(x.get("ask")); if let Some(m) = &mut self.view.menu { m.tab = 1; }
                        std::thread::spawn(|| workshop::ready().map_err(|e| eprintln!("{e}")));
                    }
                    "telegram" => { let t = x.get("token").trim().to_string(); if t.is_empty() { return } self.view.form = None; self.view.say("Asking Telegram…".into()); off(Box::new(move |h| { h.bot(&t)?; let p = h.book.lock().unwrap().phone.clone(); h.ask(json!({ "cmd": "say", "who": "", "text": format!("Now send {} to @{} in Telegram.", p.code, p.bot) })).map(|_| ()) })); }
                    "ntfy" => { let r = { let mut b = hub.book.lock().unwrap(); b.phone.ntfy = x.get("topic").trim().into(); b.save() }; done(r, &mut self.view); }
                    _ => { let (n, t) = (x.old.clone(), x.get("what").trim().to_string()); if t.is_empty() { return } self.view.form = None; self.set("pane\t0"); off(Box::new(move |h| h.request(Some(&n), None, &t, "").map(|_| ()))); }
                }
            }
            "f-quick" => {
                let t = std::mem::take(&mut self.view.quick).trim().to_string(); if t.is_empty() { return }
                self.view.wait = Some(Instant::now());
                off(Box::new(move |h| {
                    let r = h.request(None, None, &t, "They typed this where schedules are made: add it with `schedule`, do not do it now. Choose a sensible time if none is given. Then say in one line what will happen when. ").and_then(|n| h.wait("", &n, 90));
                    let _ = h.ask(json!({ "cmd": "planned" })); r.map(|_| ())
                }));
            }
            "f-flip" => { let id = at(1).parse().unwrap_or(0); let on = hub.book.lock().unwrap().jobs.iter().any(|j| j.id == id && !j.off); if let Err(e) = hub.pause(id, on) { self.view.say(e.to_string()); } }
            "f-run" => { let id = at(1).parse().unwrap_or(0); off(Box::new(move |h| h.fire(id, true).map(|_| ()))); }
            "f-unplan" => { let r = hub.unplan(at(1).parse().unwrap_or(0)); done(r, &mut self.view); }
            "f-dismiss" => { let r = hub.dismiss(at(1)); done(r, &mut self.view); }
            "f-source" => self.source(&(at(1).into(), at(2).into()), "off", ""),
            "f-skill" => if let Some(p) = crate::skills::path(at(1)) { self.switch(Desk::Me); let _ = self.launch(&format!("mousepad '{p}'"), Desk::Me, None, None); },
            "f-unlearn" => if let Err(e) = crate::skills::remove(at(1)) { self.view.say(e.to_string()) },
            "f-notes" => {
                // An editor takes a file that is not there for one with changes.
                let n = jobs::notes(at(1));
                let _ = std::fs::create_dir_all(n.rsplit_once('/').unwrap().0).and_then(|_| std::fs::OpenOptions::new().create(true).append(true).open(&n));
                self.switch(Desk::Me); let _ = self.launch(&format!("mousepad '{n}'"), Desk::Me, None, None);
            }
            "f-bot" => off(Box::new(|h| h.bot(""))),
            // It says itself what went wrong.
            "f-test" => off(Box::new(|h| { let _ = h.tell("", "This is a test. Your agents can reach you here."); Ok(()) })),
            "f-forget" => if let Err(e) = hub.forget(at(1).parse().unwrap_or(0.0)) { self.view.say(e.to_string()); }
            _ => {}
        }
    }
    /// Is the page about agents on the desktop itself?
    pub fn staffed(&self) -> bool { self.desk == Desk::Agents && self.view.pane == 3 }
    /// Something on a settings page, in the desktop's menu, or asked for by name.
    pub fn set(&mut self, act: &str) {
        self.dirty = true;
        let f: Vec<&str> = act.split('\t').collect();
        let at = |i: usize| f.get(i).copied().unwrap_or("");
        let ask = |hint: &str, hide: bool, act: String| Some(view::Ask { hint: hint.into(), hide, act });
        // The menu stays where it is, unless something is asked on the way.
        let prompt = |st: &mut State, a: Option<view::Ask>, q: &str| { if st.view.menu.is_none() { st.open_menu(""); } if let Some(m) = &mut st.view.menu { m.tab = 3; m.ask = a; m.q = q.into(); } st.search(); };
        match at(0) {
            "pane" => {
                if self.desk != Desk::Agents { self.switch(Desk::Agents); }
                (self.view.pane, self.view.roll, self.zoom, self.view.watch, self.view.menu) = (at(1).parse().unwrap_or(0).min(3), 0, None, false, None);
                if self.view.pane == 3 { self.look_for_models(); }
            }
            "to" => self.view.to = at(1).into(),
            "halt" => self.hub.stop(at(1)),
            "tell" => {
                let q = std::mem::take(&mut self.view.tell).trim().to_string();
                if !q.is_empty() { self.put_to(Some(self.view.to.clone()), None, q, String::new(), String::new(), None); }
            }
            "window" => { self.set("pane\t1"); self.zoom = at(1).parse().ok(); }
            "sift" => (self.view.sift, self.view.roll) = (at(1).parse().unwrap_or(0), 0),
            "seek" => { self.set("pane\t2"); self.view.find = at(1).into(); }
            "trace" => {
                let n = at(1).parse().ok();
                if at(2) == "go" { self.set("pane\t2"); self.view.find.clear(); self.view.sift = 0; self.view.open = None; }
                self.view.open = if self.view.open == n { None } else { n };
            }
            w if w.starts_with("f-") => return self.fill_in(&f),
            "page" => { let p = at(1).parse().unwrap_or(0); prompt(self, None, ""); if let Some(m) = &mut self.view.menu { (m.page, m.scroll) = (p, 0); } self.view.learn(self.hub.clone()); }
            "ask" => prompt(self, ask(at(1), at(2) == "hide", if matches!(at(3), "wall" | "called" | "wifi") { format!("{}\t{}\t", at(3), at(4)) } else { format!("{}\t", at(3)) }), if matches!(at(3), "wall" | "called" | "wifi") { "" } else { at(4) }),
            // Said in words; an agent changes the source and builds it again.
            "change" => {
                self.view.pop = None;
                let n = if at(2).is_empty() { self.view.apps.of(at(1)).map_or(at(1).to_string(), |a| a.name.clone()) } else { "this".into() };
                prompt(self, ask(&format!("Ask about {n}, or say what to change"), false, format!("change!\t{}\t{}\t", at(1), at(2))), "")
            }
            // A right click in an app made here that the app has no use for itself.
            "about" => {
                let id = at(1);
                let Some((w, x, y)) = self.under().filter(|u| self.desk == Desk::Me && workshop::made(id) && self.window(u.0).is_ok_and(|s| s.app_id == id)) else { return };
                let n = self.view.apps.of(id).map_or(id.to_string(), |a| a.name.clone());
                let mut v = vec![("Ask About This…".to_string(), format!("change\t{id}\t{w} {x} {y}")), (format!("Ask About {n}…"), format!("change\t{id}"))];
                if workshop::earlier(id) { v.push(("Go Back to the Last Version".into(), format!("revert\t{id}"))); }
                self.view.pop = Some(view::Pop { at: (self.mouse.0, self.mouse.1 - 6), items: v.into_iter().map(|(t, a)| (t, view::Act::Set(a))).collect() });
            }
            "revert" => { let (h, id) = (self.hub.clone(), at(1).to_string()); std::thread::spawn(move || { let t = match workshop::tool(&h, "", &json!({ "do": "undo", "name": id })) { Ok(_) => "This is the last version. Do it again for the newer one.".into(), Err(e) => e.to_string() }; let _ = h.ask(json!({ "cmd": "say", "who": "", "text": t })); }); }
            "change!" => {
                self.view.menu = None;
                let (id, q) = (at(1).to_string(), f[3..].join(" ").trim().to_string());
                if q.is_empty() || !workshop::made(&id) { return }
                let n = self.view.apps.of(&id).map_or(id.clone(), |a| a.name.clone());
                let p: Vec<i32> = at(2).split(' ').filter_map(|n| n.parse().ok()).collect();
                let sees = if let [w, x, y] = p[..] { Some((w as u32, x, y)) } else { self.z.iter().rev().find(|w| self.window(**w).is_ok_and(|s| s.app_id == id)).map(|w| (*w, -1, -1)) };
                // Whoever made it knows it best.
                let who = self.hub.agents.lock().unwrap().iter().filter(|(_, g)| g.app == id && g.boss.is_empty()).max_by_key(|(_, g)| (g.is == agent::Is::Working, g.when)).map(|(n, _)| n.clone());
                let source = if who.is_none() { workshop::brief(&id) } else { String::new() };
                self.put_to(who, None, format!("{n}: {q}"), format!("This is about the app {n}, made here, in ~/apps/{id}. If it is a question, answer it and change nothing; otherwise change the app with `app`. {source}"), id, sees);
            }
            "uninstall" if workshop::made(at(1)) => { let (h, id) = (self.hub.clone(), at(1).to_string()); std::thread::spawn(move || { if let Err(e) = workshop::tool(&h, "", &json!({ "do": "remove", "name": id })) { let _ = h.ask(json!({ "cmd": "say", "who": "", "text": e.to_string() })); } }); }
            "uninstall" => {
                let f = format!("/usr/share/applications/{}.desktop", at(1)); let p = crate::store::from(&[f.clone()]).remove(&f).unwrap_or_default();
                if p.is_empty() { self.view.say(format!("{} did not come from the store, so it cannot be removed here.", at(2))); } else { self.set(&format!("drop\t{p}")); }
            }
            "sure" => self.view.pop = Some(view::Pop { at: (self.mouse.0, self.mouse.1 - 6), items: vec![(at(1).into(), view::Act::Set(f[2..].join("\t"))), ("Cancel".into(), view::Act::Set("nothing".into()))] }),
            "person" => {
                let n = at(1);
                let mut v = vec![("Change Name…".to_string(), format!("ask\tThe name\t\tcalled\t{n}")), ("Change Password…".to_string(), format!("pass\t{n}")), ("Remove Password".into(), format!("passwd\t{n}\t"))];
                if settings::people().iter().any(|p| p.1 && p.0 == settings::me()) { v.push(if at(2) == "1" { ("Make Standard".into(), format!("admin\t{n}\t0")) } else { ("Make Administrator".into(), format!("admin\t{n}\t1")) }); }
                if n != settings::me() { let c = settings::called(n).unwrap_or(n.into()); v.push((format!("Remove {c} and Their Files…"), format!("sure\tRemove {c} for Good\tdeluser\t{n}"))); }
                self.view.pop = Some(view::Pop { at: (self.mouse.0, self.mouse.1 - 6), items: v.into_iter().map(|(t, a)| (t, view::Act::Set(a))).collect() });
            }
            "mypass" => { let n = settings::me(); self.set(&format!("pass\t{n}")) }
            "pass" => prompt(self, ask("The new password", true, format!("passwd\t{}\t", at(1))), ""),
            "new" => { let n = at(1).trim().to_lowercase(); prompt(self, ask(&format!("A password for {n}, or nothing"), true, format!("adduser\t{n}\t")), "") }
            "key" => self.source(&(at(1).into(), at(2).into()), "key", at(3)),
            "lock" => { self.view.menu = None; self.view.pop = None; self.view.lock = Some(view::Lock { who: settings::me(), pw: String::new(), wrong: false, busy: false }); }
            "who" => if let Some(l) = &mut self.view.lock { (l.who, l.wrong) = (at(1).into(), false); l.pw.clear(); },
            "out" => { let _ = std::fs::write("/run/dual/out", ""); std::process::exit(0) }
            "snap" => {
                (self.view.menu, self.view.pop, self.view.watch) = (None, None, false);
                let new = |kind, bar| Some(view::Shoot { kind, bar, copy: at(2) == "copy", from: None, slide: None });
                match at(1) {
                    "all" => self.capture(Shot::All, at(2) == "copy"),
                    "window" => self.view.shoot = new(1, false), "area" => self.view.shoot = new(2, false), "bar" => self.view.shoot = new(2, true),
                    "kind" => if let Some(s) = &mut self.view.shoot { s.kind = at(2).parse().unwrap_or(2); },
                    "copy" => if let Some(s) = &mut self.view.shoot { s.copy ^= true; },
                    _ => self.view.shoot = None,
                }
            }
            "copy" => match std::fs::read(at(1)) {
                Ok(b) => { let l = OnceLock::new(); let _ = l.set(b); let v = self.serial(); self.clips.insert(String::new(), (v, vec![("image/png".into(), Arc::new(l))])); self.view.say("Copied. Paste it anywhere.".into()); }
                Err(e) => self.view.say(e.to_string()),
            },
            "open" => { self.view.thumb = None; let _ = self.launch(&format!("chromium '--app=file://{}'", at(1).replace(' ', "%20")), Desk::Me, None, None); }
            "files" => { let d = at(1).rsplit_once('/').map_or("", |p| p.0); let _ = self.launch(&format!("pcmanfm '{d}'"), Desk::Me, None, None); }
            "trash" => { self.view.thumb = None; if let Err(e) = std::fs::remove_file(at(1)) { self.view.say(e.to_string()); } }
            "clock" => { if let Err(e) = settings::put("clock", at(1)) { self.view.say(e.to_string()); } self.view.reclock(); self.view.learn(self.hub.clone()); }
            "mode" => { let _ = settings::put("mode", at(1)); if at(1).is_empty() { let _ = settings::forget("mode"); } self.mode = true; self.view.learn(self.hub.clone()); }
            "wall" => {
                let (d, p) = (at(1), at(2).trim());
                if p.starts_with("http://") || p.starts_with("https://") {
                    self.view.say("Getting the picture…".into());
                    let (tx, wake, d, p) = (self.inbox.clone(), self.wake, d.to_string(), p.to_string());
                    std::thread::spawn(move || { let r = settings::apply(&format!("fetch\t{p}")); let q = match r { Ok(f) => json!({ "cmd": "set", "act": format!("wall\t{d}\t{f}") }), Err(e) => json!({ "cmd": "say", "text": e.to_string() }) }; let _ = tx.send((q, mpsc::channel().0)); unsafe { libc::write(wake, b"x".as_ptr().cast(), 1); } });
                    return;
                }
                let p = p.strip_prefix("~/").map_or(p.to_string(), |r| format!("{}/{r}", std::env::var("HOME").unwrap_or_default()));
                if paint::Canvas::open(&p).is_none() { return self.view.say(format!("{} is not a picture that can be opened.", p.rsplit('/').next().unwrap_or(""))) }
                if let Err(e) = settings::put(&format!("wall-{d}"), &p) { return self.view.say(e.to_string()) }
                self.view.paper();
                self.view.learn(self.hub.clone());
            }
            "lang" => { let _ = settings::put("lang", at(1)); crate::words::speak(at(1)); self.view.learn(self.hub.clone()); }
            "keys" => { self.keyboard(at(1)); self.view.learn(self.hub.clone()); }
            "nothing" => {}
            w => {
                if w == "tz" { std::env::set_var("TZ", at(1)); }
                if matches!(w, "update" | "drop" | "net" | "wifi") { self.view.say(match w { "update" => "Getting updates…", "drop" => "Removing…", _ => "Trying the new connection…" }.into()); }
                let (hub, act, facts) = (self.hub.clone(), act.to_string(), self.view.facts.clone());
                let (tx, w) = (self.inbox.clone(), w.to_string());
                std::thread::spawn(move || {
                    let (Ok(t) | Err(t)) = settings::apply(&act).map_err(|e| e.to_string());
                    let send = |q| { let _ = tx.send((q, mpsc::channel().0)); hub.poke(); };
                    if !t.is_empty() { send(json!({ "cmd": "say", "text": t })); }
                    if matches!(w.as_str(), "drop" | "update") { send(json!({ "cmd": "rescan" })); }
                    let now = settings::facts(); *facts.lock().unwrap() = now; hub.poke();
                });
            }
        }
    }
    /// Take the picture: everything, a piece of the screen, or one window by itself.
    pub fn capture(&mut self, what: Shot, copy: bool) {
        self.view.shoot = None;
        self.dirty = true;
        let mut pic = match what {
            Shot::Window(id) if self.desk == Desk::Agents => {
                let Ok(s) = self.window(id) else { return };
                let g = self.geo(s);
                let mut p = Canvas::new(g.2, g.3);
                self.paint(&mut p, s, -g.0 as f32, -g.1 as f32, 1.0, true);
                p
            }
            _ => {
                // Drawn once more, without the mouse and without this.
                let mut c = Canvas::new(self.size.0, self.size.1);
                self.bare = Some(if let Shot::Window(id) = what { id } else { 0 });
                self.draw(&mut c);
                self.bare = None;
                let (x, y, w, h) = match what {
                    Shot::All => (0, 0, c.w, c.h), Shot::Area(r) => r,
                    Shot::Window(id) => { let Ok(s) = self.window(id) else { return }; let g = self.geo(s); (s.rect.0, s.rect.1 - STRIP, g.2, g.3 + STRIP) }
                };
                let (x0, y0) = (x.clamp(0, c.w - 1), y.clamp(0, c.h - 1));
                c.cut(x0, y0, ((x + w).min(c.w) - x0).max(1), ((y + h).min(c.h) - y0).max(1))
            }
        };
        for p in &mut pic.px { *p |= 0xff000000; }
        if let (Shot::Window(_), Desk::Me) = (&what, self.desk) { let mut r = Canvas::new(pic.w, pic.h); r.stamp(&pic, 0, 0, 13, true); pic = r; }
        let done = Arc::new(OnceLock::new());
        if copy {
            self.clips.insert(String::new(), (self.serial, vec![("image/png".into(), done.clone())]));
            self.serial += 1;
            self.view.say("Copied. Paste it anywhere.".into());
            std::thread::spawn(move || done.set(pic.png()));
            return;
        }
        let dir = std::env::var("HOME").unwrap_or_default() + "/Pictures";
        let _ = std::fs::create_dir_all(&dir);
        let name = format!("{dir}/Screenshot {}", view::clock(c"%Y-%m-%d at %H.%M.%S"));
        let file = (1..100).map(|n| if n == 1 { format!("{name}.png") } else { format!("{name} ({n}).png") }).find_map(|p| match std::fs::File::create_new(&p) { Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => None, f => Some((f, p)) });
        match file {
            Some((Ok(mut f), path)) => {
                let k = (210.0 / pic.w as f32).min(140.0 / pic.h as f32).min(1.0);
                self.view.thumb = Some((pic.sized(((pic.w as f32 * k) as i32).max(8), ((pic.h as f32 * k) as i32).max(8)), path, Instant::now()));
                std::thread::spawn(move || if let Err(e) = f.write_all(&pic.png()) { eprintln!("saving a screenshot: {e}") });
            }
            Some((Err(e), _)) => self.view.say(format!("Could not save the screenshot: {e}")),
            None => {}
        }
    }
}
