//! Requests from outside the display server: programs, agents and MCP, as JSON by the line.
use super::*;

impl State {
    pub fn launch(&mut self, cmd: &str, desk: Desk, actor: Option<String>, back: Option<Back>) -> Res<()> {
        use std::sync::atomic::{AtomicI32, Ordering::Relaxed};
        let mut c = crate::agent::sh(cmd);
        c.process_group(0).env("WAYLAND_DISPLAY", desk.name()).env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path=/run/dual/bus-{}", desk.name()))
            .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        let mut child = c.spawn()?;
        let (pid, end) = (Arc::new(AtomicI32::new(child.id() as i32)), Arc::new(AtomicI32::new(0)));
        self.launches.push(Launch { over: None, pid: pid.clone(), app: program(cmd).into(), actor, desk, back, when: Instant::now(), end: end.clone() });
        std::thread::spawn(move || {
            let t = Instant::now();
            let mut r = child.wait().ok().and_then(|s| s.code()).unwrap_or(0);
            // An app that hands over to its running self fails when that one is just closing: once more.
            if r != 0 && r != 127 && t.elapsed() < Duration::from_secs(2) {
                std::thread::sleep(Duration::from_millis(400));
                if let Ok(mut again) = c.spawn() { pid.store(again.id() as i32, Relaxed); r = again.wait().ok().and_then(|s| s.code()).unwrap_or(0); }
            }
            end.store(r, Relaxed);
        });
        Ok(())
    }
    pub fn actor(&mut self, name: &str) -> &mut Actor {
        let n = self.actors.len();
        self.actors.entry(name.into()).or_insert(Actor { color: COLORS[n % COLORS.len()], window: 0, at: (40, 40), when: Instant::now(), trace: Default::default() })
    }
    pub fn request(&mut self, q: &Value, back: &Back, c: &Canvas) -> Res<Option<Value>> {
        let id = q["window"].as_u64().unwrap_or(0) as u32;
        let desk = |k: &str, d| match q[k].as_str() { Some("me") => Desk::Me, Some("agents") => Desk::Agents, _ => d };
        Ok(Some(match q["cmd"].as_str().unwrap_or("") {
            "windows" => [Desk::Agents, Desk::Me].iter().flat_map(|d| self.windows(*d)).map(|s| {
                let g = self.geo(s);
                json!({ "window": s.id, "title": s.title, "over": s.over, "size": [g.2, g.3], "rect": s.rect, "front": s.desk == Desk::Me && self.mine == Some(s.id), "desk": s.desk.name(), "owner": s.owner, "app": s.app_id, "pid": s.res.client().and_then(|c| self.apps.get(&c.id())).map(|a| a.pid) }) }).collect(),
            "launch" => {
                let who = q["actor"].as_str().map(String::from);
                if let Some(n) = &who { self.actor(n); }
                let (cmd, d) = (q["command"].as_str().ok_or("`command` is missing")?, desk("desk", Desk::Agents));
                // An app by its name, too.
                let app = self.view.apps.here.iter().find(|a| a.id == cmd || a.name.eq_ignore_ascii_case(cmd)).map(|a| a.exec.clone());
                let cmd = app.as_deref().unwrap_or(cmd);
                // One app opens one window at a time, or nobody knows which is whose.
                if self.launches.iter().any(|l| l.back.is_some() && l.desk == d && program(cmd) == l.app) { self.held.push((q.clone(), back.clone())); return Ok(None) }
                self.launch(cmd, d, who, Some(back.clone()))?;
                if let Some(l) = self.launches.last_mut() { l.over = q["over"].as_u64().map(|w| w as u32); }
                return Ok(None)
            }
            "do" => {
                let client = self.window(id)?.res.client().ok_or("the app is gone")?.id();
                let ops = parse(q["ops"].as_array().ok_or("`ops` must be a list")?)?;
                let name = q["actor"].as_str().unwrap_or("someone").to_string();
                let a = self.actor(&name);
                // Whoever arrives brings the window forward.
                let came = a.window != id || a.when.elapsed() > Duration::from_secs(5);
                (a.window, a.when) = (id, Instant::now());
                if came { let n = self.serial() + (1 << 20); self.touched.insert(id, n); }
                self.dirty = true;
                self.apps.get_mut(&client).ok_or("the app takes no input")?.queue.push_back(Action { actor: name, window: id, ops, begun: false, back: back.clone() });
                self.pump(&client);
                return Ok(None)
            }
            "shot" => {
                let path = q["path"].as_str().unwrap_or("/tmp/shot.ppm");
                let pic = if id == 0 { c.ppm() } else {
                    let s = self.window(id)?;
                    let g = self.geo(s);
                    let mut p = Canvas::new(g.2, g.3);
                    self.paint(&mut p, s, -g.0 as f32, -g.1 as f32, 1.0, true);
                    p.ppm()
                };
                std::fs::write(path, pic)?;
                json!(path)
            }
            "close" => { if let Some(t) = &self.window(id)?.top { t.close(); } json!("ok") }
            "move" => { self.transfer(id, desk("desk", Desk::Agents))?; json!("ok") }
            "view" => { self.switch(desk("desk", Desk::Agents)); self.zoom = (id != 0).then_some(id); if id != 0 { self.view.pane = 1; } json!("ok") }
            "set" => { self.set(q["act"].as_str().unwrap_or("")); json!("ok") }
            // Their names: the ones made here, and the rest.
            "apps" => { self.view.apps.scan(); let (a, b): (Vec<_>, Vec<_>) = self.view.apps.here.iter().partition(|a| a.exec.contains("/apps/")); json!([a, b].map(|v| v.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", "))) }
            "rescan" => { self.view.apps.scan(); self.dirty = true; json!("ok") }
            "unlock" => {
                self.dirty = true;
                if let Some(l) = &mut self.view.lock {
                    l.busy = false;
                    if q["ok"] != true { l.wrong = true; l.pw.clear(); }
                    else if l.who == settings::me() { self.view.lock = None; }
                    else {
                        // Somebody else: the system starts again as them, after checking for itself.
                        use std::os::unix::fs::OpenOptionsExt;
                        std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open("/run/dual/next")?.write_all(format!("{}\n{}\n", l.who, l.pw).as_bytes())?;
                        std::process::exit(0)
                    }
                }
                json!("ok")
            }
            "planned" => { self.view.wait = None; self.dirty = true; json!("ok") }
            "poke" => { self.dirty = true; json!("ok") }
            "bye" => { self.actors.remove(q["actor"].as_str().unwrap_or("")); self.dirty = true; json!("ok") }
            "hello" => { let n = q["actor"].as_str().unwrap_or("someone").to_string(); self.actor(&n).when = Instant::now(); self.dirty = true; json!("ok") }
            "say" => { if self.view.menu.as_ref().is_none_or(|m| m.tab != 1) { let t = |k: &str| q[k].as_str().unwrap_or("").to_string(); self.view.note = Some((t("text"), t("who"), Instant::now())); } self.dirty = true; json!("ok") }
            "log" => self.hub.log.lock().unwrap().iter().map(|e| json!({ "who": e.who, "ask": e.ask, "out": e.out, "is": format!("{:?}", e.is), "took": e.took.as_secs_f32() })).collect(),
            "models" => self.hub.sources.lock().unwrap().iter().map(|s| json!({ "name": s.name, "kind": s.kind, "url": s.url, "model": s.model, "models": s.models, "up": s.up, "off": s.off, "main": s.main, "why": s.why })).collect(),
            "installed" => {
                let (pkg, name, why) = (q["pkg"].as_str().unwrap_or(""), q["name"].as_str().unwrap_or(""), q["error"].as_str().unwrap_or(""));
                self.view.busy.remove(pkg);
                self.view.apps.scan();
                self.view.say(if why.is_empty() { format!("{name} is ready") } else { format!("Could not install {name}: {why}") });
                self.search();
                self.dirty = true;
                json!("ok")
            }
            "stats" => json!({ "pane": self.view.pane, "tell": [self.view.to, self.view.tell], "part": self.view.part, "form": self.view.form.as_ref().map(|f| json!({ "kind": f.kind, "why": f.why, "at": f.at })), "jobs": self.hub.book.lock().unwrap().jobs.len(), "found": self.view.found(), "note": self.view.note.as_ref().map(|n| &n.0), "lock": self.view.lock.as_ref().map(|l| &l.who), "user": settings::me(), "facts": self.view.facts.lock().unwrap().iter().map(|p| p.iter().map(|l| json!([l.label, l.value, l.act])).collect::<Vec<_>>()).collect::<Vec<_>>(), "ui": self.view.ui.iter().map(|(r, h)| json!([r.0, r.1, r.2, r.3, format!("{h:?}")])).collect::<Vec<_>>(), "size": self.size, "ms": self.view.ms, "menu": self.view.menu.as_ref().map(|m| json!([m.q, m.sel, m.list.len(), m.tab, m.list.get(m.sel).map(|a| &a.act)])), "frames": self.frames, "desk": self.desk.name(), "zoom": self.zoom, "mouse": self.mouse, "spots": self.spots().iter().map(|p| json!([p.id, p.x, p.y, p.scale])).collect::<Vec<_>>() }),
            c => return Err(format!("unknown cmd {c:?}").into()),
        }))
    }
}

/// What a command starts, past any settings before it.
fn program(cmd: &str) -> &str { cmd.split(' ').find(|w| !w.contains('=')).unwrap_or("") }

/// `{"hover":[x,y]}`, `{"click":[x,y]}`, `{"double":[x,y]}`, `{"right":[x,y]}`, `{"drag":[x,y,x2,y2]}`, `{"scroll":[x,y,dx,dy]}`, `{"type":"text"}`, `{"key":"ctrl+s"}`, `{"put":[x,y,"text"]}`
pub fn parse(list: &[Value]) -> Res<VecDeque<Op>> {
    let mut o = VecDeque::new();
    for v in list {
        let (k, v) = v.as_object().and_then(|m| m.iter().next()).ok_or("each op is an object such as {\"click\":[x,y]}")?;
        let n = |i: usize| v[i].as_f64().map(|v| v as i32).ok_or_else(|| format!("`{k}` needs numbers"));
        let chord = |s: &str| keys::chord(s).map(|k| Op::Keys(vec![k], vec![])).ok_or_else(|| format!("unknown key {s:?}"));
        let mut click = |b, times| -> Res<()> { for _ in 0..times { o.push_back(Op::Button(n(0)?, n(1)?, b, true)); o.push_back(Op::Button(n(0)?, n(1)?, b, false)); } Ok(()) };
        match k.as_str() {
            "hover" => o.push_back(Op::Move(n(0)?, n(1)?)),
            "click" => click(0x110, 1)?, "double" => click(0x110, 2)?, "right" => click(0x111, 1)?,
            "drag" => {
                let (x, y, x2, y2) = (n(0)?, n(1)?, n(2)?, n(3)?);
                o.push_back(Op::Button(x, y, 0x110, true));
                for i in 1..=8 { o.push_back(Op::Move(x + (x2 - x) * i / 8, y + (y2 - y) * i / 8)); }
                o.push_back(Op::Button(x2, y2, 0x110, false));
            }
            "scroll" => o.push_back(Op::Scroll(n(0)?, n(1)?, n(2)?, n(3)?)),
            "key" => o.push_back(chord(v.as_str().ok_or("`key` needs text")?)?),
            "type" => o.extend(keys::text(v.as_str().ok_or("`type` needs text")?).into_iter().map(|(k, x)| Op::Keys(k, x))),
            "put" => {
                click(0x110, 1)?;
                o.push_back(chord("ctrl+a")?);
                let t = v[2].as_str().ok_or("`put` needs [x, y, text]")?;
                if t.is_empty() { o.push_back(chord("delete")?); }
                o.extend(keys::text(t).into_iter().map(|(k, x)| Op::Keys(k, x)));
            }
            _ => return Err(format!("unknown op {k:?}").into()),
        }
    }
    Ok(o)
}

pub fn parent(pid: i32) -> i32 {
    std::fs::read_to_string(format!("/proc/{pid}/stat")).ok().and_then(|s| s.rsplit(") ").next()?.split(' ').nth(1)?.parse().ok()).unwrap_or(0)
}

/// Commands come in over TCP, one JSON object per line, any number of connections. So does MCP.
pub fn listen(tx: mpsc::Sender<(Value, Back)>, wake: i32, hub: Arc<Hub>) -> Res<()> {
    let l = std::net::TcpListener::bind("0.0.0.0:7778")?;
    std::thread::spawn(move || for s in l.incoming().flatten() {
        let (tx, hub) = (tx.clone(), hub.clone());
        std::thread::spawn(move || -> Option<()> {
            let _ = s.set_nodelay(true);
            let w = Arc::new(std::sync::Mutex::new(s.try_clone().ok()?));
            let mut me = String::new();
            for line in BufReader::new(s).lines() {
                let q: Value = serde_json::from_str(&line.ok()?).unwrap_or_default();
                if q["cmd"] == "am" { me = q["name"].as_str().unwrap_or("").into(); continue }
                if q["jsonrpc"].is_string() {
                    if q["method"] == "initialize" { if let Some(r) = hub.mcp(&q, &mut me) { writeln!(w.lock().unwrap(), "{r}").ok()?; } continue }
                    // Calls made at the same time run at the same time.
                    let (hub, w, mut me) = (hub.clone(), w.clone(), me.clone());
                    std::thread::spawn(move || if let Some(r) = hub.mcp(&q, &mut me) { let _ = writeln!(w.lock().unwrap(), "{r}"); });
                    continue;
                }
                let r = if q["cmd"] == "ask" {
                    // From an app: a helper does it, and the answer is what it said.
                    match hub.start(&format!("{}\n\n[The app {} asks this for the person. Answer with the result itself, nothing around it.]", q["text"].as_str().unwrap_or(""), q["from"].as_str().unwrap_or("")), None, "", "", 0) { Ok(n) => json!({ "result": hub.answer(&n) }), Err(e) => json!({ "error": e.to_string() }) }
                } else if q["cmd"] == "run" {
                    match crate::agent::sh(q["command"].as_str().unwrap_or("")).output() {
                        Ok(o) => json!({ "out": String::from_utf8_lossy(&o.stdout), "err": String::from_utf8_lossy(&o.stderr), "code": o.status.code() }),
                        Err(e) => json!({ "error": e.to_string() }),
                    }
                } else {
                    let (back, got) = mpsc::channel();
                    tx.send((q, back)).ok()?;
                    unsafe { libc::write(wake, b"x".as_ptr().cast(), 1); }
                    got.recv().unwrap_or(json!({ "error": "the app closed before it was done" }))
                };
                writeln!(w.lock().unwrap(), "{r}").ok()?;
            }
            None
        });
    });
    Ok(())
}
