//! Windows come, change, move between the desktops and go.
use super::*;

impl State {
    /// Do not let an app that hangs, or has gone, keep anyone waiting.
    pub fn sweep(&mut self, dh: &DisplayHandle) {
        self.apps.retain(|_, a| a.client.get_credentials(dh).is_ok());
        let late: Vec<ClientId> = self.apps.iter().filter(|(_, a)| a.waiting.is_some_and(|(_, t)| t.elapsed() > Duration::from_secs(4))).map(|(c, _)| c.clone()).collect();
        for c in late {
            if let Some(a) = self.apps.get_mut(&c) { a.waiting = None; if let Some(b) = a.done.take() { let _ = b.send(json!({ "error": "the app is not responding" })); } }
            self.pump(&c);
        }
        for l in &mut self.launches { let e = l.end.load(std::sync::atomic::Ordering::Relaxed); if e != 0 { if let Some(b) = l.back.take() { let _ = b.send(json!({ "error": format!("{} ended without a window ({})", l.app, if e == 127 { "there is no such program or app".into() } else { format!("exit code {e}") }) })); } } }
        for l in &mut self.launches { if l.when.elapsed() > Duration::from_secs(20) { if let Some(b) = l.back.take() { let _ = b.send(json!({ "error": "no window opened" })); } } }
        self.launches.retain(|l| l.back.is_some() || l.when.elapsed() < Duration::from_secs(60));
    }
    pub fn configure(&mut self, id: u32) {
        let n = self.serial();
        let active = self.mine == Some(id);
        // No two of the agents' windows are equally wide, so that one app's windows can be told apart in what it says about them.
        if self.window_mut(id).is_some_and(|s| s.desk == Desk::Agents && s.rect.2 == 0) {
            let taken: Vec<i32> = self.surfs.values().filter(|s| s.top.is_some() && s.desk == Desk::Agents).map(|s| s.rect.2).collect();
            let w = (0..).map(|k| AGENT_SIZE.0 - k).find(|w| !taken.contains(w)).unwrap_or(AGENT_SIZE.0);
            if let Some(s) = self.window_mut(id) { s.rect = (0, 0, w, AGENT_SIZE.1); }
        }
        let Some(s) = self.window_mut(id) else { return };
        let (Some(t), Some(x)) = (&s.top, &s.xdg) else { return };
        // Agents' windows are always active. "Tiled" makes apps drop their shadows; "maximized" would too, but apps
        // remember that one, and would then open maximized for the person.
        let mut st: Vec<u32> = if active || s.desk == Desk::Agents { vec![4] } else { vec![] };
        if t.version() >= 2 { st.extend([5, 6, 7, 8]); }
        t.configure(s.rect.2, s.rect.3, st.iter().flat_map(|x| x.to_ne_bytes()).collect());
        x.configure(n);
        s.told = true;
    }
    pub fn commit(&mut self, res: &WlSurface) {
        let n = self.serial();
        let desk = self.desk;
        let out = res.client().and_then(|c| self.output.get(&c.id()).cloned());
        let Some(s) = self.surf(res) else { return };
        s.frames.append(&mut s.asked);
        let harm = s.harm.take();
        let (mut shown, mut same, id, on) = (false, true, s.id, s.desk);
        if let Some(b) = s.attach.take() {
            shown = s.buf.is_none() && b.is_some();
            let size = |b: &Option<WlBuffer>| b.as_ref().and_then(|b| b.data::<wire::Buf>()).map(|b| (b.w, b.h));
            same = size(&s.buf) == size(&b);
            // The old buffer was on display until now.
            if let Some(o) = s.buf.take() { if o.is_alive() && b.as_ref() != Some(&o) { o.release(); } }
            s.buf = b;
        }
        let mut tell = false;
        if !s.told && s.xdg.is_some() {
            if s.top.is_some() {
                // For the person an app picks its own size: no size means that.
                if on == Desk::Me { s.rect = (0, 0, 0, 0); }
                tell = true;
            } else if let (Some(p), Some(x)) = (&s.pop, &s.xdg) { p.configure(s.at.0, s.at.1, s.popsize.0, s.popsize.1); x.configure(n); s.told = true; }
        }
        let top = s.top.is_some();
        // What changed, as a piece of the window it belongs to.
        let mut piece = None;
        if let Some((w, dx, dy)) = self.root(res).map(|r| { let g = self.geo(r.0); (r.0.id, r.1 - g.0, r.2 - g.1) }) {
            *self.vers.entry(w).or_default() += 1;
            piece = harm.filter(|_| same && !shown).map(|a| (a.0 + dx, a.1 + dy, a.2 + dx, a.3 + dy));
            let n = self.news.entry(w).or_insert(Some((0, 0, 0, 0)));
            *n = match (*n, piece) { (Some(a), Some(b)) => paint::both(Some(a).filter(|a| a.2 > a.0), b), _ => None };
        }
        if tell { self.configure(id); }
        if on == desk {
            // Most of what happens is one window drawing itself again.
            let here = if shown || !(desk == Desk::Me || self.view.pane == 1) { None } else { self.root(res).filter(|r| r.0.pop.is_none()).map(|r| r.0.id).and_then(|w| self.seat(w)) };
            match here { Some(a) if self.surfs.get(&res.id()).is_some_and(|s| s.pop.is_none()) => {
                let k = self.root(res).and_then(|r| self.seats.get(&r.0.id)).map_or(1.0, |p| p.scale);
                let a = piece.filter(|_| k == 1.0).map_or(a, |p| (a.0 + 2 + p.0, a.1 + 2 + p.1, (a.0 + 2 + p.2).min(a.2), (a.1 + 2 + p.3).min(a.3)));
                self.hurt = paint::both(self.hurt, a) } _ => self.dirty = true }
        }
        if shown {
            if let Some(o) = out { res.enter(&o); }
            if top { self.opened(id); }
        }
    }
    pub fn opened(&mut self, id: u32) {
        let Some((desk, c)) = self.window(id).ok().and_then(|s| Some((s.desk, s.res.client()?.id()))) else { return };
        // An app that was installed a moment ago.
        if self.window(id).is_ok_and(|s| self.view.apps.of(&s.app_id).is_none()) { self.view.apps.scan(); }
        // Whose is it? The launch its process came from, or else the oldest one still waiting: a running app opens windows for later launches.
        let mut pid = self.apps.get(&c).map_or(0, |a| a.pid);
        let (mut i, mut over) = (None, None);
        while pid > 1 && i.is_none() { i = self.launches.iter().position(|l| l.pid.load(std::sync::atomic::Ordering::Relaxed) == pid && l.back.is_some()); pid = parent(pid); }
        // What a window asks is not what was launched.
        let asks = self.window(id).is_ok_and(|s| s.over.is_some());
        if let Some(i) = i.or_else(|| self.launches.iter().position(|l| l.desk == desk && l.back.is_some())).filter(|_| !asks) {
            over = self.launches[i].over;
            let (who, back) = (self.launches[i].actor.clone(), self.launches[i].back.take());
            if let Some(b) = back { let _ = b.send(json!({ "window": id })); }
            if let Some(s) = self.window_mut(id) { s.owner = who; }
        }
        if desk == Desk::Me {
            if self.window(id).is_ok_and(|s| s.owner.is_some()) { self.aside(); }
            let ((_, _, w, h), f, n) = (self.window(id).map_or((0, 0, 0, 0), |s| self.geo(s)), self.full(), self.z.len() as i32 % 8 - 1);
            let (w, h) = (w.clamp(200, f.2), h.clamp(80, f.3));
            // In the middle, each a little further than the last.
            let r = ((f.0 + (f.2 - w) / 2 + n * 44).clamp(f.0, f.0 + f.2 - w), (f.1 + (f.3 - h) / 2 + n * 34).clamp(f.1, f.1 + f.3 - h), w, h);
            if let Some(s) = self.window_mut(id) { s.rect = r; }
            // In place of an older one: where that was, as large if it was maximized, and in front only if that was.
            let Some((o, at, t)) = over.and_then(|o| { let s = self.window(o).ok().filter(|s| s.desk == Desk::Me)?; Some((o, s.rect, s.top.clone())) }) else { self.z.push(id); self.front(id); return };
            let small = self.normal.get(&o).copied();
            if let Some(s) = self.window_mut(id) { let p = small.unwrap_or(at); s.rect = (p.0.clamp(f.0, f.0 + f.2 - w), p.1.clamp(f.1, f.1 + f.3 - h), w, h); }
            let i = self.z.iter().position(|w| *w == o).unwrap_or(self.z.len());
            self.z.insert(i, id);
            if self.hidden.contains(&o) { self.hidden.insert(id); }
            if small.is_some() { self.maximize(id); }
            if self.mine == Some(o) { self.front(id); } else { self.configure(id); }
            if let Some(t) = t { t.close(); }
        }
    }
    /// What the person asked for is here: the line they asked on makes room, unless they are typing the next thing.
    fn aside(&mut self) { if self.desk == Desk::Me && self.view.menu.as_ref().is_some_and(|m| m.tab == 1 && m.q.is_empty() && m.ask.is_none()) { self.view.menu = None; } }
    pub fn gone(&mut self, id: u32) {
        self.dirty = true;
        self.z.retain(|w| *w != id);
        self.hidden.remove(&id); self.vers.remove(&id); self.news.remove(&id); self.touched.remove(&id); self.normal.remove(&id);
        if self.zoom == Some(id) { self.zoom = None; }
        if self.down == Some(id) { self.down = None; }
        if self.grab.is_some_and(|g| g.0 == id) { self.grab = None; }
        if self.mine == Some(id) { self.mine = None; if let Some(w) = self.z.iter().rev().find(|w| !self.hidden.contains(w)).copied() { self.front(w); } }
    }
    /// Bring one of the person's windows to the front and give it their keyboard.
    pub fn front(&mut self, id: u32) {
        self.dirty = true;
        self.hidden.remove(&id);
        self.z.retain(|w| *w != id);
        self.z.push(id);
        let old = self.mine.replace(id);
        if old == Some(id) { return }
        if let Some(o) = old { self.human(o, Op::Leave); self.configure(o); }
        self.configure(id);
        if let Some((c, s)) = self.window(id).ok().and_then(|s| Some((s.res.client()?.id(), s.res.clone()))) { self.focus(&c, &s); }
    }
    pub fn grab(&mut self, id: u32, resize: bool) {
        if self.down != Some(id) || self.desk != Desk::Me { return }
        let Some(s) = self.window_mut(id) else { return };
        let (r, c) = (s.rect, s.res.client().map(|c| c.id()));
        self.grab = Some((id, resize, self.pressed, r)); // apps notice a drag late
        self.mouse_moved();
        let n = self.serial();
        if let Some(a) = c.and_then(|c| self.apps.get_mut(&c)) { // the app does not see the rest of this drag
            a.held = false;
            if let Some(o) = a.at.take().filter(|o| o.is_alive()) { for p in &a.pointers { p.leave(n, &o); if p.version() >= 5 { p.frame(); } } }
        }
    }
    pub fn maximize(&mut self, id: u32) {
        let full = self.full();
        if self.window(id).is_err() { return } // not on opening
        let was = self.normal.remove(&id);
        let Some(s) = self.window_mut(id).filter(|s| s.desk == Desk::Me && s.buf.is_some()) else { return };
        let old = s.rect;
        s.rect = was.unwrap_or(full);
        if was.is_none() { self.normal.insert(id, old); }
        self.configure(id);
        self.dirty = true;
    }
    pub fn switch(&mut self, d: Desk) {
        if let Some(id) = if self.desk == Desk::Me { self.mine } else { self.zoom } { self.human(id, Op::Leave); }
        self.view.turned(); self.view.menu = None; self.view.pop = None; self.view.lift = None;
        self.desk = d; self.zoom = None; self.down = None; self.grab = None; self.dirty = true;
    }
    pub fn transfer(&mut self, id: u32, d: Desk) -> Res<()> {
        self.window(id)?;
        self.gone(id);
        if let Some(s) = self.window_mut(id) { s.desk = d; if d == Desk::Agents { s.rect = (0, 0, 0, 0); } else { s.rect = (160, 120, 1100, 700); } }
        if d == Desk::Me { self.aside(); self.z.push(id); self.front(id); } else { self.configure(id); }
        Ok(())
    }
    /// Where a window is now, its edge included. None while things move.
    pub fn seat(&self, w: u32) -> Option<paint::Area> { let s = self.window(w).ok()?; if s.rect.2 == 0 { return None } let g = self.geo(s); let p = self.seats.get(&w).copied()?; Some((p.x - 2, p.y - 2, p.x + (g.2 as f32 * p.scale) as i32 + 3, p.y + (g.3 as f32 * p.scale) as i32 + 3)) }
}
