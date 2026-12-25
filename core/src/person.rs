//! The person's mouse and keyboard.
use super::*;

impl State {
    /// The window under the mouse and the point on it; above 0 is its strip.
    pub fn under(&self) -> Option<(u32, i32, i32)> {
        let (mx, my) = self.mouse;
        self.spots().into_iter().find_map(|p| {
            let s = self.window(p.id).ok()?;
            let (x, y, g) = (((mx - p.x) as f32 / p.scale) as i32, ((my - p.y) as f32 / p.scale).floor() as i32, self.geo(s));
            (mx >= p.x && my >= p.y - STRIP && x < g.2 && y < g.3 || self.hit(s, x + g.0, y + g.1).is_some_and(|h| h.0 != s.res)).then_some((p.id, x, y))
        })
    }
    pub fn local(&self, id: u32) -> Option<(i32, i32)> { self.spots().iter().find(|p| p.id == id).map(|p| (((self.mouse.0 - p.x) as f32 / p.scale) as i32, ((self.mouse.1 - p.y) as f32 / p.scale) as i32)) }
    pub fn human(&mut self, id: u32, op: Op) {
        let Some(c) = self.window(id).ok().and_then(|s| s.res.client()).map(|c| c.id()) else { return };
        let Some(a) = self.apps.get_mut(&c) else { return };
        // Only the newest position matters.
        if let (Op::Move(..), Some((i, Op::Move(..)))) = (&op, a.human.back()) { if *i == id { a.human.pop_back(); } }
        if let Op::Button(_, _, _, d) = op { a.held = d; }
        a.human.push_back((id, op));
        self.pump(&c);
    }
    /// Nothing at this point answers to the mouse but an app.
    pub fn still(&self, m: (i32, i32)) -> bool {
        let v = &self.view;
        self.desk == Desk::Me && v.menu.is_none() && v.pop.is_none() && !v.watch && v.shoot.is_none() && v.lock.is_none() && v.form.is_none() && self.grab.is_none() && v.lift.is_none()
            && m.1 > TOP + 4 && m.1 < self.size.1 - view::DOCK - 70 && !v.ui.iter().any(|(r, _)| view::inside(*r, m))
            && !self.seats.values().any(|p| self.window(p.id).is_ok_and(|s| { let g = self.geo(s); let near = 60; view::inside((p.x - 4, p.y - STRIP - 4, g.2 + 8, STRIP + 8), m) || (self.mine == Some(p.id) && view::inside((p.x - near, p.y - STRIP - near, g.2 + near * 2, g.3 + STRIP + near * 2), m) && !view::inside((p.x + near, p.y + near, g.2 - near * 2, g.3 - near * 2), m)) }))
    }
    pub fn mouse_moved(&mut self) {
        // Over an app or the wallpaper only the pointer itself is drawn again.
        let (from, to) = (std::mem::replace(&mut self.pointed, self.mouse), self.mouse);
        if !self.dirty && self.still(from) && self.still(to) { for p in [from, to] { self.hurt = paint::both(self.hurt, (p.0 - 6, p.1 - 6, p.0 + 22, p.1 + 30)); } } else { self.dirty = true; }
        self.moved = true;
        if let Some(s) = &mut self.view.shoot {
            if let (Some(f), Some(l)) = (&mut s.from, &mut s.slide) { *f = (f.0 + self.mouse.0 - l.0, f.1 + self.mouse.1 - l.1); *l = self.mouse; }
            return
        }
        if self.view.lock.is_some() || self.lifting() || self.view.pop.is_some() { return }
        if self.view.menu.is_some() { return }
        if let Some((id, resize, from, r)) = self.grab {
            let (dx, dy) = (self.mouse.0 - from.0, self.mouse.1 - from.1);
            if let Some(s) = self.window_mut(id) { s.rect = if resize { (r.0, r.1, (r.2 + dx).max(200), (r.3 + dy).max(120)) } else { (r.0 + dx, (r.1 + dy).max(TOP + STRIP), r.2, r.3) }; }
            if resize { self.resized = Some(id); }
            return;
        }
        if self.desk == Desk::Agents && self.zoom.is_none() { return } // looking at the wall touches nothing
        if let Some(id) = self.down { if let Some((x, y)) = self.local(id) { self.human(id, Op::Move(x, y)); } }
        else if let Some((id, x, y)) = self.under().filter(|u| u.2 >= 0) { self.human(id, Op::Move(x, y)); }
    }
    pub fn mouse_button(&mut self, b: u32, down: bool) {
        if let Some((kind, copy, from)) = self.view.shoot.as_ref().map(|s| (s.kind, s.copy || self.mods & 4 != 0, s.from)) {
            self.dirty = true;
            let (mx, my) = self.mouse;
            if !down {
                let Some(f) = from else { return };
                let r = (f.0.min(mx), f.1.min(my), (f.0 - mx).abs(), (f.1 - my).abs());
                if r.2 > 3 && r.3 > 3 { self.capture(Shot::Area(r), copy) } else if let Some(s) = &mut self.view.shoot { s.from = None; }
                return
            }
            if b == 0x111 { self.view.shoot = None; return }
            if let Some(Hit::Set(a)) = self.view.ui.iter().rev().find(|(r, _)| mx >= r.0 && my >= r.1 && mx < r.0 + r.2 && my < r.1 + r.3).map(|h| h.1.clone()) { return self.set(&a) }
            match kind {
                0 => self.capture(Shot::All, copy),
                1 => if let Some((id, ..)) = self.under() { self.capture(Shot::Window(id), copy) },
                _ => if let Some(s) = &mut self.view.shoot { s.from = Some((mx, my)); },
            }
            return
        }
        if !down {
            if let Some(l) = self.view.lift.take() {
                self.dirty = true;
                if !l.away { return self.pressed_on(l.hit) }
                // Dropped in the dock: it stays there. Dropped anywhere else: out of the dock.
                if l.slot.is_some() || matches!(l.hit, Hit::App(_)) { self.view.keep(&l.app.id, l.slot); }
                return;
            }
            if self.grab.take().is_some() { self.down = None; return }
            if let Some(id) = self.down.take() { if let Some((x, y)) = self.local(id) { self.human(id, Op::Button(x, y, b, false)); } }
            return;
        }
        self.pressed = self.mouse;
        if self.view.lock.is_some() { let (mx, my) = self.mouse; if let Some(Hit::Set(a)) = self.view.ui.iter().rev().find(|(r, _)| mx >= r.0 && my >= r.1 && mx < r.0 + r.2 && my < r.1 + r.3).map(|h| h.1.clone()) { self.set(&a); } return }
        let (mx, my) = self.mouse;
        if let Some(h) = self.view.ui.iter().rev().find(|(r, _)| mx >= r.0 && my >= r.1 && mx < r.0 + r.2 && my < r.1 + r.3).map(|h| h.1.clone()) {
            if let (Hit::Set(a), 0x111) = (&h, b) { if let Some(p) = a.strip_prefix("open\t") {
                self.view.pop = Some(view::Pop { at: (mx, my - 6), items: [("Open", "open\t"), ("Copy", "copy\t"), ("Show in Files", "files\t"), ("Set as Wallpaper", "wall\tme\t"), ("Delete", "trash\t")].map(|(t, a)| (t.to_string(), view::Act::Set(format!("{a}{p}")))).to_vec() });
                self.dirty = true;
                return
            } }
            let row = |i: usize| self.view.menu.as_ref().and_then(|m| m.list.get(i)).cloned();
            let app = match &h { Hit::App(id) => self.docked().into_iter().find(|a| a.0.id == *id), Hit::Row(i) => row(*i).map(|a| (a, vec![])), _ => None };
            if !matches!(h, Hit::Item(_)) { self.view.pop = None; }
            self.dirty = true;
            return match app { Some((a, wins)) if b == 0x111 => self.options(a, wins, matches!(h, Hit::Row(_))), Some((a, _)) => self.lift(a, h), None => self.pressed_on(h) }
        }
        if self.view.pop.take().is_some() || std::mem::take(&mut self.view.watch) { self.dirty = true; return }
        if self.view.menu.take().is_some() { self.dirty = true; return }
        let Some((id, x, y)) = self.under() else {
            // Just outside the lower right corner of the front window: resize it. On the wall: back out.
            if self.desk == Desk::Agents { self.zoom = None; self.dirty = true; return }
            if let Some((id, r)) = self.z.last().and_then(|w| self.window(*w).ok()).map(|s| (s.id, s.rect)) {
                let (x, y) = (mx - r.0 - r.2, my - r.1 - r.3);
                if x.max(y) >= 0 && x < 14 && y < 14 && x > -r.2 && y > -r.3 { self.down = Some(id); self.grab(id, true); return }
            }
            if b == 0x111 { self.view.pop = Some(view::Pop { at: (mx, my + 6 + 32 * 4), items: [("Change Wallpaper…", "page\t0"), ("Settings…", "page\t6"), ("Take a Screenshot", "snap\tbar"), ("Lock", "lock")].map(|(t, a)| (t.to_string(), view::Act::Set(a.into()))).into() }); self.dirty = true; }
            return;
        };
        if self.desk == Desk::Agents && self.zoom != Some(id) { self.zoom = if self.zoom.is_some() { None } else { Some(id) }; self.dirty = true; return }
        if self.desk == Desk::Me { self.front(id); }
        if y < 0 && self.window(id).ok().and_then(|s| self.hit(s, x + self.geo(s).0, y + self.geo(s).1)).is_none_or(|h| self.surfs.get(&h.0.id()).is_some_and(|s| s.top.is_some())) { return self.strip(id) }
        self.down = Some(id);
        self.human(id, Op::Button(x, y, b, true));
    }
    /// The strip above a window: its buttons, and dragging it.
    pub fn strip(&mut self, id: u32) {
        let Some(p) = self.spots().into_iter().find(|p| p.id == id) else { return };
        let Ok(s) = self.window(id) else { return };
        if let Some((_, _, busy)) = self.pill(&p).filter(|l| view::inside(l.0, self.mouse)) {
            let id = s.app_id.clone();
            return if busy.is_some() { self.pressed_on(Hit::Tab(1)) } else { self.set(&format!("change\t{id}")) }
        }
        let right = p.x + (self.geo(s).2 as f32 * p.scale) as i32 - 12;
        match (right - self.mouse.0).div_euclid(34) {
            0 => if let Some(t) = &s.top { t.close(); },
            _ if self.desk == Desk::Agents => { self.zoom = None; self.dirty = true; }
            1 => self.maximize(id),
            2 => { self.hidden.insert(id); self.mine = None; self.dirty = true; self.human(id, Op::Leave); if let Some(w) = self.z.iter().rev().find(|w| !self.hidden.contains(w)).copied() { self.front(w); } }
            _ => {
                let again = self.last_press.0 == id && self.last_press.1.elapsed() < Duration::from_millis(350);
                self.last_press = (id, Instant::now());
                if again { return self.maximize(id) }
                self.normal.remove(&id);
                self.down = Some(id);
                self.grab(id, false);
            }
        }
    }
    /// What a right click on an app offers.
    pub fn options(&mut self, a: apps::App, wins: Vec<u32>, listed: bool) {
        use view::Act;
        let mut items: Vec<(String, Act)> = wins.iter().filter_map(|w| Some((self.window(*w).ok()?.title.clone(), Act::Front(*w)))).collect();
        if !a.exec.is_empty() {
            items.push((if wins.is_empty() { "Open" } else { "New Window" }.into(), Act::Open(a.exec.clone())));
            let (n, id) = (a.name.clone(), a.id.clone());
            items.push(if self.view.dock.contains(&a.id) { ("Remove from Dock".into(), Act::Unkeep(a.id)) } else { ("Keep in Dock".into(), Act::Keep(a.id)) });
            if workshop::made(&id) { items.push((format!("Ask About {n}…"), Act::Set(format!("change\t{id}")))); }
            if wins.is_empty() { items.push((format!("Uninstall {n}…"), Act::Set(format!("sure\tUninstall {n}\tuninstall\t{id}\t{n}")))); }
        }
        if !wins.is_empty() { items.push(("Quit".into(), Act::Quit(wins))); }
        if items.is_empty() { return } // not installed
        let (x, y) = self.mouse;
        self.view.pop = Some(view::Pop { at: (x, if listed { y - 6 } else { self.size.1 - 90 }), items });
    }
    pub fn pressed_on(&mut self, h: Hit) {
        self.dirty = true;
        match h {
            Hit::Desk(d) => if d != self.desk { self.switch(d) } else { self.zoom = None },
            Hit::Menu => { self.view.watch = false; if self.view.menu.take().is_none() { self.open_menu("") } }
            Hit::Row(i) => self.choose(i),
            Hit::Panel => {}
            Hit::Tab(2) => { self.view.menu = None; self.set("pane\t3"); }
            Hit::Tab(t) => { self.view.watch = false; if self.view.menu.is_none() { self.open_menu(""); } if let Some(m) = &mut self.view.menu { (m.tab, m.scroll) = (t, 0); m.q.clear(); m.ask = None; } self.search(); if t == 1 { self.view.note = None; } if t == 2 { self.look_for_models(); } if t == 3 { self.view.learn(self.hub.clone()); } }
            Hit::Watch => self.view.watch ^= true,
            Hit::Page(p) => if let Some(m) = &mut self.view.menu { (m.page, m.scroll) = (p, 0); },
            Hit::Set(a) => self.set(&a),
            Hit::Stop(i) => self.hub.halt(i),
            Hit::Halt(n) => self.hub.stop(&n),
            Hit::Source(kind, url) => self.source_menu(kind, url),
            Hit::Item(i) => {
                use view::Act;
                match self.view.pop.take().and_then(|p| p.items.into_iter().nth(i)).map(|i| i.1) {
                    Some(Act::Front(w)) => { self.view.menu = None; self.front(w) }
                    Some(Act::Open(run)) => { self.view.menu = None; let _ = self.launch(&run, Desk::Me, None, None); }
                    Some(Act::Keep(id)) => self.view.keep(&id, Some(usize::MAX)),
                    Some(Act::Unkeep(id)) => self.view.keep(&id, None),
                    Some(Act::Set(a)) => self.set(&a),
                    Some(Act::Source(id, what)) => self.source(&id, &what, ""),
                    Some(Act::Quit(w)) => for w in w { if let Some(t) = self.window(w).ok().and_then(|s| s.top.as_ref()) { t.close(); } },
                    None => {}
                }
            }
            Hit::App(id) => {
                self.view.menu = None;
                // Its windows, one after another; or start it.
                let mut w: Vec<u32> = self.windows(Desk::Me).iter().filter(|s| self.view.apps.of(&s.app_id).map_or(s.app_id == id, |a| a.id == id)).map(|s| s.id).collect();
                w.sort_by_key(|w| self.z.iter().position(|z| z == w));
                if let Some(w) = w.first() { self.front(*w) } else if let Some(run) = self.view.apps.here.iter().find(|a| a.id == id).map(|a| a.exec.clone()) { let _ = self.launch(&run, Desk::Me, None, None); }
            }
        }
    }
    pub fn typing(&self) -> bool { self.view.menu.is_some() || self.meeting() || (self.desk == Desk::Agents && self.zoom.is_none() && self.view.pane != 1) }
    /// What was copied, if this key pastes it.
    fn clipping(&self, key: u32) -> Option<String> {
        if keys::letter(key) != 'v' || self.mods & 68 == 0 { return None }
        self.clips.get("").and_then(|c| c.1.iter().find(|t| t.0.starts_with("text/plain") || t.0 == "UTF8_STRING")).and_then(|t| t.1.get()).map(|b| String::from_utf8_lossy(b).trim().to_string())
    }
    /// A key for the form on the agents' settings, or for the line above the schedules.
    pub fn typed(&mut self, key: u32, ch: Option<char>) {
        let paste = self.clipping(key);
        let (shift, ctrl) = (self.mods & 1 != 0, self.mods & 68 != 0);
        let v = &mut self.view;
        if let Some(f) = &mut v.form {
            f.why.clear();
            let long = matches!(f.at, "about" | "what");
            match key { 1 if f.first() => return, 103 | 108 if f.lists() => return self.step_along(key == 108), 1 => return v.form = None, 15 => return f.round(shift), 28 if !(long && shift) => return self.set("f-save"), _ => {} }
            let at = f.at;
            if let Some(t) = f.f.iter_mut().find(|x| x.0 == at).map(|x| &mut x.1) { match key { 28 => t.push('\n'), _ => edit(t, key, ch, ctrl, paste) } if f.lists() && at == "q" { self.sought(); } }
            return
        }
        match key {
            1 => v.quick.clear(),
            15 => { let n = (v.pane + if shift { 3 } else { 1 }) % 4; self.set(&format!("pane\t{n}")) }
            28 => self.set("f-quick"),
            _ => edit(&mut v.quick, key, ch, ctrl, paste),
        }
    }
    /// Typing at the lock.
    pub fn unlock(&mut self, key: u32, ch: Option<char>) {
        let (tx, wake) = (self.inbox.clone(), self.wake);
        let Some(l) = self.view.lock.as_mut().filter(|l| !l.busy) else { return };
        self.dirty = true;
        match key {
            14 => { l.pw.pop(); }
            1 => l.pw.clear(),
            28 => {
                l.busy = true;
                let (who, pw) = (l.who.clone(), l.pw.clone());
                std::thread::spawn(move || { let ok = settings::check(&who, &pw); let _ = tx.send((json!({ "cmd": "unlock", "ok": ok }), mpsc::channel().0)); unsafe { libc::write(wake, b"x".as_ptr().cast(), 1); } });
            }
            _ => if let Some(c) = ch { l.pw.push(c); l.wrong = false; }
        }
    }
    /// What the person types with this key, accents put together.
    fn char(&mut self, key: u32) -> Option<char> {
        let mut c = keys::char(key, self.mods & 1 != 0, self.mods & 128 != 0)?;
        if keys::accent(c) { self.dead = Some(c); return None }
        if self.mods & 2 << 8 != 0 { c = c.to_uppercase().next().unwrap_or(c); }
        Some(self.dead.take().map_or(c, |d| keys::compose(d, c)))
    }
    pub fn key(&mut self, key: u32, down: bool) {
        let m = match key { 42 | 54 => 1, 29 | 97 => 4, 100 if keys::altgr() => 128, 56 | 100 => 8, 125 | 126 => 64, _ => 0 };
        // Ctrl+` flips between the desktops; Super alone, or Ctrl+Space, opens the menu.
        if key == 41 && self.mods & 4 != 0 && self.view.lock.is_none() { if down { self.switch(if self.desk == Desk::Me { Desk::Agents } else { Desk::Me }); } return }
        if self.view.lock.is_some() { if m != 0 { if down { self.mods |= m } else { self.mods &= !m } } else if down { let c = self.char(key); self.unlock(key, c); } return }
        if keys::letter(key) == 'l' && self.mods & 64 != 0 { self.tapped = false; if down { self.set("lock"); } return }
        // As on a Mac: Cmd+Shift+3, 4 and 5, with Ctrl to copy instead. The Mac around us may take those, so Ctrl+Shift does it too, and Print.
        let cmd = self.mods & 64 != 0;
        if key == 99 || (matches!(key, 4..=6) && self.mods & 1 != 0 && self.mods & 68 != 0) {
            self.tapped = false;
            let what = match key { 4 => "all", 5 => "area", 6 => "bar", _ if self.mods & 1 != 0 => "area", _ => "all" };
            if down { self.set(&format!("snap\t{what}\t{}", if self.mods & 4 != 0 && (cmd || key == 99) { "copy" } else { "" })); }
            return
        }
        if let Some(s) = self.view.shoot.as_mut().filter(|_| m == 0) {
            self.dirty = true;
            match key {
                1 if down => self.view.shoot = None,
                28 if down && s.kind == 0 => { let c = s.copy; self.capture(Shot::All, c) }
                // Space turns to windows and back; while dragging, it moves the whole area.
                57 if s.from.is_some() => s.slide = down.then_some(self.mouse),
                57 if down => s.kind = if s.kind == 1 { 2 } else { 1 },
                _ => {}
            }
            return
        }
        if m == 64 { if down { self.tapped = true } else if std::mem::take(&mut self.tapped) { self.mods &= !64; return self.pressed_on(Hit::Menu) } } else if down { self.tapped = false; }
        if key == 57 && self.mods & 4 != 0 { if down { self.pressed_on(Hit::Menu); } return }
        if m != 0 { if down { self.mods |= m } else { self.mods &= !m } }
        if key == 58 && down { self.mods ^= 2 << 8; } // caps lock
        let ch = if down && self.mods & 76 == 0 { self.char(key) } else { None };
        if self.meeting() { if down && m == 0 { self.dirty = true; self.typed(key, ch); } return }
        if self.view.watch && down && key == 1 { self.view.watch = false; self.dirty = true; return }
        if self.view.pop.is_some() && down { self.view.pop = None; self.dirty = true; if key == 1 { return } }
        if let Some(m) = &mut self.view.menu {
            if !down { return }
            self.dirty = true;
            // Only the Apps page is a grid; on Activity, up brings back what was typed last.
            if key == 15 { m.tab = if self.mods & 1 != 0 { m.tab + 3 } else { m.tab + 1 } % 4; m.scroll = 0; m.ask = None; m.q.clear(); if m.tab == 2 { m.tab = if self.mods & 1 != 0 { 1 } else { 3 }; } let t = m.tab; self.search(); return self.pressed_on(Hit::Tab(t)) }
            if keys::letter(key) == 'c' && self.mods & 4 != 0 { let i = self.hub.log.lock().unwrap().iter().rposition(|e| e.is == agent::Is::Working); if let Some(i) = i { self.hub.halt(i); } return }
            if key == 103 && m.tab == 1 && m.q.is_empty() { if let Some(e) = self.hub.log.lock().unwrap().last() { m.q = e.ask.clone(); } return self.search() }
            if m.tab == 3 && m.ask.is_none() && m.q.is_empty() && matches!(key, 103 | 108) { m.page = (m.page + if key == 108 { 1 } else { settings::PAGES.len() - 1 }) % settings::PAGES.len(); m.scroll = 0; return }
            let step = if m.ask.is_none() && m.q.trim().is_empty() { 7 } else { 1 };
            let last = m.list.len().saturating_sub(1);
            match key {
                1 if m.ask.as_ref().is_some_and(|k| k.act.starts_with("change!") || self.desk == Desk::Agents && self.view.pane == 3) => self.view.menu = None,
                1 if m.ask.is_some() => { m.ask = None; m.q.clear(); self.search() }
                1 => self.view.menu = None,
                // Something chosen from a list, unless an address or path was typed; or what was typed.
                28 if m.ask.is_some() && (m.list.is_empty() || m.q.contains("//") || m.q.starts_with(['/', '~'])) => { let (t, k) = (std::mem::take(&mut m.q), m.ask.take().unwrap()); self.search(); self.set(&format!("{}{}", k.act, t.replace('\t', " "))); if self.staffed() || self.starting() { self.view.menu = None; } }
                28 => { let i = m.sel; self.choose(i) }
                108 => m.sel = (m.sel + step).min(last), 103 => m.sel = m.sel.saturating_sub(step),
                106 => m.sel = (m.sel + 1).min(last), 105 => m.sel = m.sel.saturating_sub(1),
                14 => { m.q.pop(); self.search() }
                _ => if let Some(c) = ch { m.q.push(c); self.search() }
            }
            return;
        }
        if self.desk == Desk::Agents && self.zoom.is_none() && down {
            let v = &mut self.view;
            self.dirty = true;
            match key {
                _ if v.pane == 3 && (v.form.is_some() || v.part == 1) => return self.typed(key, ch),
                15 => { let n = (v.pane + if self.mods & 1 != 0 { 3 } else { 1 }) % 4; return self.set(&format!("pane\t{n}")) }
                // The line on Activity: whatever is typed is for a new agent, or the one chosen with the arrows.
                1 if v.pane == 0 => if v.tell.is_empty() { v.to.clear() } else { v.tell.clear() },
                28 if v.pane == 0 && self.mods & 1 == 0 => return self.set("tell"),
                103 | 105 | 106 | 108 if v.pane == 0 => {
                    let n = v.crew.len() + 1;
                    let i = v.crew.iter().position(|c| *c == v.to).map_or(0, |i| i + 1);
                    v.to = match (i + if key > 105 { 1 } else { n - 1 }) % n { 0 => String::new(), i => v.crew[i - 1].clone() };
                }
                _ if v.pane == 0 => { let (ctrl, paste) = (self.mods & 68 != 0, self.clipping(key)); let t = &mut self.view.tell; if key == 28 { t.push('\n') } else { edit(t, key, ch, ctrl, paste) } }
                1 if v.pane == 2 => { v.find.clear(); v.open = None; v.roll = 0; }
                14 if v.pane == 2 => { v.find.pop(); v.roll = 0; }
                _ => if let (Some(c), 2) = (ch, v.pane) { v.find.push(c); v.roll = 0; }
            }
            return
        }
        if let Some(id) = if self.desk == Desk::Me { self.mine } else { self.zoom } { self.human(id, Op::Key(key, down, self.mods)); }
        else if let (Some(c), Desk::Me) = (ch.filter(|c| *c != ' '), self.desk) { self.open_menu(&c.to_string()); }
    }
    pub fn wheel(&mut self, dx: i32, dy: i32) {
        if self.view.lock.is_some() { return }
        if self.meeting() { self.view.roll = (self.view.roll - dy).max(0); self.dirty = true; return }
        if self.desk == Desk::Agents && self.view.menu.is_none() && self.view.pane != 1 { self.view.roll = (self.view.roll - dy * 48).max(0); self.dirty = true; return }
        if let Some(m) = &mut self.view.menu.as_mut().filter(|m| m.tab > 0 && m.q.is_empty() && m.ask.is_none()) { m.scroll = (m.scroll - dy * 48).max(0); self.dirty = true; return }
        if let Some(m) = &mut self.view.menu { m.sel = (m.sel as i32 + dy * if m.q.trim().is_empty() { 7 } else { 1 }).clamp(0, m.list.len().max(1) as i32 - 1) as usize; self.dirty = true; return }
        if self.desk == Desk::Agents && self.zoom.is_none() { return }
        if let Some((id, x, y)) = self.under().filter(|u| u.2 >= 0) { self.human(id, Op::Scroll(x, y, dx, dy)); }
    }
}

/// Typing into a line of text, at its end.
pub fn edit(t: &mut String, key: u32, ch: Option<char>, ctrl: bool, paste: Option<String>) {
    match key {
        14 if ctrl => { let n = t.trim_end().rfind(char::is_whitespace).map_or(0, |i| i + 1); t.truncate(n); }
        14 => { t.pop(); }
        _ => if let Some(p) = paste { t.push_str(&p) } else if let Some(c) = ch { t.push(c) }
    }
}
