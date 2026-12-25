//! Input for apps: whole actions, queued per app, sent when the app has finished the one before.
use super::*;

impl State {
    pub fn focus(&mut self, c: &ClientId, s: &WlSurface) {
        let n = self.serial();
        let Some(a) = self.apps.get_mut(c) else { return };
        if a.focus.as_ref() == Some(s) { return }
        for k in &a.keyboards {
            if let Some(o) = a.focus.as_ref().filter(|o| o.is_alive()) { k.leave(n, o); }
            k.enter(n, s, vec![]);
            k.modifiers(n, 0, 0, 0, 0);
        }
        a.focus = Some(s.clone());
    }
    /// Put this app's pointer at a point of a window.
    pub fn point(&mut self, c: &ClientId, id: u32, x: i32, y: i32) -> Res<()> {
        let (n, t) = (self.serial(), self.now());
        let w = self.window(id)?;
        let g = self.geo(w);
        let (x, y) = (x + g.0, y + g.1);
        let a = &self.apps[c];
        // While a button is held, everything goes to where it went down.
        let hold = if a.held { a.at.as_ref().and_then(|s| self.root(s).map(|(_, ox, oy)| (s.clone(), x - ox, y - oy))) } else { None };
        let (s, sx, sy) = hold.or_else(|| self.hit(w, x, y)).ok_or_else(|| format!("nothing there; the window is {}x{}, so that is out of sight. Use its name or id instead of a position", g.2, g.3))?;
        let a = self.apps.get_mut(c).ok_or("the app is gone")?;
        for p in &a.pointers {
            if a.at.as_ref() != Some(&s) {
                if let Some(o) = a.at.as_ref().filter(|o| o.is_alive()) { p.leave(n, o); }
                p.enter(n, &s, sx as f64, sy as f64);
            } else { p.motion(t, sx as f64, sy as f64); }
            if p.version() >= 5 { p.frame(); }
        }
        a.at = Some(s);
        Ok(())
    }
    /// The keyboard this app has to have now: the person's, or an agent's with these characters.
    fn speak(&mut self, c: &ClientId, want: Option<&[char]>) {
        let (now, plain) = (&self.apps[c].extra, keys::mine() == "us");
        let new = match want { None => now.is_some() && !plain, Some(x) => now.is_none() && !plain || !x.is_empty() && now.as_deref() != Some(x) };
        if new { self.respeak(c, want); }
    }
    pub fn respeak(&mut self, c: &ClientId, want: Option<&[char]>) {
        for k in &self.apps[c].keyboards { self.keymap(k, want); }
        if let Some(a) = self.apps.get_mut(c) { a.extra = want.map(|x| x.to_vec()); }
    }
    pub fn perform(&mut self, c: &ClientId, id: u32, op: &Op) -> Res<()> {
        let root = self.window(id)?.res.clone();
        let (n, t) = (self.serial(), self.now());
        match op {
            Op::Move(x, y) => self.point(c, id, *x, *y)?,
            Op::Button(x, y, b, down) => {
                self.point(c, id, *x, *y)?;
                if *down {
                    self.focus(c, &root);
                    // A press outside an open menu closes it.
                    let inside = self.apps[c].at.as_ref().and_then(|s| self.surfs.get(&s.id())).is_some_and(|s| s.pop.is_some() || s.parent.is_some());
                    let mut open: Vec<&Surf> = self.surfs.values().filter(|s| s.grab && s.res.client().is_some_and(|k| k.id() == *c)
                        // Someone else may have a menu open in another window of this app.
                        && (s.desk == Desk::Me || self.root(&s.res).is_some_and(|r| r.0.id == id))).collect();
                    open.sort_by_key(|s| std::cmp::Reverse(s.id));
                    if !inside { for s in open { if let Some(p) = &s.pop { p.popup_done(); } } }
                }
                for p in &self.apps[c].pointers {
                    p.button(n, t, *b, if *down { ButtonState::Pressed } else { ButtonState::Released });
                    if p.version() >= 5 { p.frame(); }
                }
            }
            Op::Scroll(x, y, dx, dy) => {
                self.point(c, id, *x, *y)?;
                for p in &self.apps[c].pointers {
                    if p.version() >= 5 { p.axis_source(AxisSource::Wheel); }
                    for (ax, d) in [(Axis::VerticalScroll, *dy), (Axis::HorizontalScroll, *dx)] { if d != 0 {
                        if p.version() >= 5 { p.axis_discrete(ax, d); }
                        p.axis(t, ax, d as f64 * 15.0);
                    } }
                    if p.version() >= 5 { p.frame(); }
                }
            }
            Op::Keys(list, extra) => {
                self.focus(c, &root);
                self.speak(c, Some(extra));
                for k in &self.apps[c].keyboards {
                    let mut held = 0;
                    for (key, mods) in list {
                        if *mods != held { k.modifiers(n, *mods, 0, 0, 0); held = *mods; }
                        k.key(n, t, *key, KeyState::Pressed);
                        k.key(n, t, *key, KeyState::Released);
                    }
                    if held != 0 { k.modifiers(n, 0, 0, 0, 0); }
                }
            }
            Op::Key(key, down, mods) => {
                self.focus(c, &root);
                self.speak(c, None);
                for k in &self.apps[c].keyboards {
                    k.modifiers(n, *mods & 0xff, 0, *mods >> 8, 0);
                    k.key(n, t, *key, if *down { KeyState::Pressed } else { KeyState::Released });
                }
            }
            Op::Leave => if let Some(a) = self.apps.get_mut(c) {
                if let Some(o) = a.focus.take().filter(|o| o.is_alive()) { for k in &a.keyboards { k.leave(n, &o); } }
            },
        }
        Ok(())
    }
    /// Give an app its next piece of input, if it has finished the last one.
    pub fn pump(&mut self, c: &ClientId) {
        loop {
            let Some(a) = self.apps.get_mut(c) else { return };
            if a.waiting.is_some() { return }
            let busy = a.queue.front().is_some_and(|q| q.begun);
            let (id, op, mut back) = if let Some((id, op)) = if busy { None } else { a.human.pop_front() } { if !matches!(op, Op::Move(..) | Op::Leave) { a.by.clear(); } (id, op, None) }
                else if a.held && !busy { return }
                else if let Some(q) = a.queue.front_mut() {
                    q.begun = true;
                    if a.by != q.actor { a.by = q.actor.clone(); }
                    let (id, op) = (q.window, q.ops.pop_front());
                    if let Some(Op::Button(x, y, ..) | Op::Move(x, y) | Op::Scroll(x, y, ..)) = op { if let Some(who) = self.actors.get_mut(&q.actor) { who.at = (x, y); who.trace.ping |= matches!(op, Some(Op::Button(_, _, _, true))); } }
                    let back = if q.ops.is_empty() { a.queue.pop_front().map(|q| q.back) } else { None };
                    let Some(op) = op else { if let Some(b) = back { let _ = b.send(json!("ok")); } continue };
                    (id, op, back)
                } else { return };
            if !matches!(op, Op::Move(..) | Op::Leave) { self.hand(c); }
            if let Err(e) = self.perform(c, id, &op) {
                // The rest of an action makes no sense once a part of it failed.
                if let Some(a) = self.apps.get_mut(c) { if a.queue.front().is_some_and(|q| q.begun) { back = a.queue.pop_front().map(|q| q.back); } }
                if let Some(b) = back { let _ = b.send(json!({ "error": e.to_string() })); }
                continue;
            }
            let n = self.serial();
            let Some(a) = self.apps.get_mut(c) else { return };
            if let (Op::Keys(k, _), true) = (&op, a.base.is_some()) { if k.iter().any(|(k, m)| matches!(k, 45..=47) && m & 4 != 0) { a.paste = Some(Instant::now()); } }
            if let Some(b) = &a.base { b.ping(n); a.waiting = Some((n, Instant::now())); a.done = back; }
            else if let Some(b) = back { let _ = b.send(json!("ok")); }
        }
    }
    pub fn pong(&mut self, c: &ClientId, n: u32) {
        let Some(a) = self.apps.get_mut(c) else { return };
        if a.waiting.is_none_or(|(m, _)| m != n) { return }
        if a.paste.is_some() { return } // `pasted` goes on from here
        a.waiting = None;
        if let Some(b) = a.done.take() { let _ = b.send(json!("ok")); }
        self.pump(c);
    }
}
