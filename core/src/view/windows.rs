//! Windows on the screen, and the cursors of agents over them.
use super::*;

impl State {
    /// Windows on their way to their places. True while any of them is.
    pub(super) fn settle(&mut self, k: f32) -> bool {
        let (places, mut moving) = (self.places(), false);
        self.view.anims.retain(|id, _| places.iter().any(|p| p.id == *id));
        let hot: HashMap<u32, f32> = self.actors.values().fold(HashMap::new(), |mut m, a| { let k = (1.0 - (a.when.elapsed().as_secs_f32() - 1.5).max(0.0) / 3.0).max(0.0); let e = m.entry(a.window).or_insert(0.0f32); *e = e.max(k); m });
        for p in &places {
            let z = self.zoom == Some(p.id);
            let want = if self.desk == Desk::Me { 255.0 } else if self.zoom.is_some() { if z { 255.0 } else { 70.0 } } else { 175.0 + 80.0 * hot.get(&p.id).copied().unwrap_or(0.0) };
            let grown = if self.desk == Desk::Me { 1.0 } else { 0.86 };
            let a = self.view.anims.entry(p.id).or_insert_with(|| Anim { x: p.x as f32 + (1.0 - grown) * 300.0, y: p.y as f32 + 26.0, s: p.scale * grown, a: 0.0, dim: want });
            if self.desk == Desk::Me && a.a > 0.9 { (a.x, a.y) = (p.x as f32, p.y as f32); }
            let far = (p.x as f32 - a.x).abs() + (p.y as f32 - a.y).abs() + (p.scale - a.s).abs() * 900.0 + (1.0 - a.a) * 30.0 + (want - a.dim).abs() * 0.2;
            if far < 0.6 { *a = Anim { x: p.x as f32, y: p.y as f32, s: p.scale, a: 1.0, dim: want }; }
            else { a.x += (p.x as f32 - a.x) * k; a.y += (p.y as f32 - a.y) * k; a.s += (p.scale - a.s) * k; a.a += (1.0 - a.a) * k; a.dim += (want - a.dim) * k; moving = true; }
        }
        moving
    }
    /// Agents' cursors on their way, and their trails. True while there is any.
    pub(super) fn glide(&mut self, here: &[(String, (f32, f32))], k: f32) -> bool {
        let (now, mut moving) = (Instant::now(), false);
        for (n, to) in here {
            let a = self.actors.get_mut(n).unwrap();
            let color = a.color;
            let t = &mut a.trace;
            if t.new { t.pos = *to; t.new = false; }
            if t.ping && t.rung.elapsed() > Duration::from_millis(260) { t.rung = now; self.view.ripples.push(Ripple { x: to.0, y: to.1, color, from: now, size: 330.0 }); moving = true; }
            t.ping = false;
            t.pos = (t.pos.0 + (to.0 - t.pos.0) * k, t.pos.1 + (to.1 - t.pos.1) * k);
            if (t.pos.0 - to.0).abs() + (t.pos.1 - to.1).abs() < 0.7 { t.pos = *to; }
            let still = t.trail.back().is_some_and(|b| (b.0 - t.pos.0).abs() + (b.1 - t.pos.1).abs() < 0.5);
            if !still { t.trail.push_back((t.pos.0, t.pos.1, now)); }
            while t.trail.front().is_some_and(|f| f.2.elapsed() > Duration::from_millis(850)) { t.trail.pop_front(); }
            if !t.trail.is_empty() { moving = true; }
        }
        moving
    }
    /// Every window with its frame. One that did not change is put back as it was.
    pub(super) fn glazed(&mut self, c: &mut Canvas, soft: &Canvas, spots: &[Spot], whole: bool) {
        let mut cards = std::mem::take(&mut self.view.cards);
        let mut done = std::mem::take(&mut self.view.done);
        cards.retain(|id, _| spots.iter().any(|p| p.id == *id));
        done.retain(|id, _| cards.contains_key(id));
        let mut fresh = vec![];
        for p in spots.iter().rev() {
            let Ok(s) = self.window(p.id) else { continue };
            let g = self.geo(s);
            let (w, h) = (((g.2 as f32 * p.scale).round() as i32).max(1), ((g.3 as f32 * p.scale).round() as i32).max(1));
            let key = (self.vers.get(&p.id).copied().unwrap_or(0), w, h, p.scale.to_bits());
            if cards.get(&p.id).is_none_or(|k| k.0 != key) {
                // Only what is new, if the rest is there already.
                let new = self.news.get(&p.id).copied().flatten().map(|a| if p.scale == 1.0 || a.2 <= a.0 { a } else {
                    let (from, to) = (|v: i32| (v as f32 * p.scale) as i32 - 2, |v: i32| (v as f32 * p.scale) as i32 + 3);
                    (from(a.0), from(a.1), to(a.2), to(a.3))
                });
                let mut k = match (cards.remove(&p.id), new) { (Some((k, mut c)), Some(a)) if (k.1, k.2, k.3) == (key.1, key.2, key.3) => { c.only(Some(a)); c.each(|_, _| 0); c } _ => Canvas::new(w, h) };
                self.paint(&mut k, s, -g.0 as f32 * p.scale, -g.1 as f32 * p.scale, p.scale, false);
                k.only(None);
                fresh.push(p.id);
                cards.insert(p.id, (key, k));
            }
            let (a, dim) = self.view.anims.get(&p.id).map_or((1.0, 255.0), |a| (a.a, (a.dim / 8.0).round() * 8.0));
            let alpha = (a * 255.0) as u32;
            let mine = self.desk == Desk::Me;
            let focus = mine && self.mine == Some(p.id);
            let (x, y) = (p.x, p.y - STRIP);
            let full = mine && self.normal.contains_key(&p.id);
            // The light of everyone working here.
            let mut who: Vec<(&String, &Actor)> = self.actors.iter().filter(|(_, a)| !mine && a.window == p.id).collect();
            who.sort_by_key(|(n, _)| *n);
            let mut lights: Vec<(f32, f32, u32, f32)> = who.iter().map(|(_, a)| { let k = (1.0 - (a.when.elapsed().as_secs_f32() - 1.2).max(0.0) / 3.0).max(0.0); (a.trace.pos.0, a.trace.pos.1, a.color, (0.55 + 0.9 * k) * a_or(dim)) }).collect();
            if focus { lights.push((self.view.glow.0 as f32, self.view.glow.1 as f32, 0xdfe4ff, 0.42)); }
            if a > 0.5 { c.halo(x, y, w, h + STRIP, 13, if focus || !mine { 150 } else { 95 }, &lights); }
            // A window that did not change is put back as it was.
            let strip = self.view.menu.is_none() && (y..y + STRIP).contains(&self.mouse.1);
            let pill = self.pill(p);
            let same = format!("{pill:?} {key:?} {x} {y} {dim} {focus} {full} {} {:?} {:?}", s.title, who.iter().map(|w| w.0).collect::<Vec<_>>(), strip.then_some(self.mouse.0));
            let fits = a >= 1.0 && x >= 0 && y >= 0 && x + w <= c.w && y + h + STRIP <= c.h;
            let still = fits && done.get(&p.id).is_some_and(|d| d.0 == same);
            let kept = done.get(&p.id).filter(|_| still).and_then(|d| d.1.as_ref());
            // The round corners let through what is behind, so they are always drawn.
            let (r, b, all) = (x + w, p.y + h, c.clip);
            let parts = if kept.is_some() { vec![(x, y, x + 13, y + 13), (r - 13, y, r, y + 13), (x, b - 13, x + 13, b), (r - 13, b - 13, r, b)] } else { vec![(x, y, r, b)] };
            for q in parts {
                let on = |c: &mut Canvas, from: i32, to: i32, f: &dyn Fn(&mut Canvas)| { c.clip = (all.0.max(q.0), all.1.max(q.1).max(from), all.2.min(q.2), all.3.min(q.3).min(to)); if c.clip.0 < c.clip.2 && c.clip.1 < c.clip.3 { f(c) } };
                // Of the glass only the strip and the lower corners stay in sight, unless the window is fading.
                let glass = |c: &mut Canvas| c.glass(soft, x, y, w, h + STRIP, 13, DARK, 176, alpha);
                if alpha < 255 { on(c, y, b, &glass) } else { on(c, y, p.y + 13, &glass); on(c, (b - 13).max(p.y + 13), b, &glass); }
                on(c, y, b, &|c| { c.window(soft, &cards[&p.id].1, p.x, p.y, 12, dim as u32, alpha); c.rim(x, y, w, h + STRIP, 13, WHITE, if focus { 62 } else { 34 }); });
            }
            c.clip = all;
            if let Some(k) = kept { c.stamp(k, x, y, 13, false); self.paint_popups(c, s, p); continue }
            if a < 0.35 { continue }
            // The strip: icon, title, and who is here or the window's buttons.
            let ink = if focus || !mine { WHITE } else { SOFT };
            let app = self.view.apps.of(&s.app_id);
            let mut tx = x + 12;
            if let Some(i) = app.and_then(|a| self.view.apps.icon(a, 18)) { c.image(&i, tx, y + 8, 255.min(dim as u32 + 30)); tx += 27; }
            let mut right = x + w - 12;
            if mine || self.zoom == Some(p.id) {
                let over = |i: i32| self.view.menu.is_none() && (right - 34 * (i + 1)..right - 34 * i + 4).contains(&self.mouse.0) && (y..y + STRIP).contains(&self.mouse.1);
                for i in 0..3 {
                    let (bx, by) = (right - 34 * i - 15, y + STRIP / 2);
                    if over(i) { c.round(bx - 13, by - 11, 26, 22, 7, if i == 0 { 0xff5470 } else { WHITE }, if i == 0 { 220 } else { 40 }); }
                    let (fx, fy) = (bx as f32, by as f32);
                    match i {
                        0 => { c.line(fx - 4.0, fy - 4.0, fx + 4.0, fy + 4.0, 1.3, ink, 230); c.line(fx - 4.0, fy + 4.0, fx + 4.0, fy - 4.0, 1.3, ink, 230); }
                        1 => c.rim(bx - 5, by - 5, 10, 10, if full { 4 } else { 2 }, ink, 240),
                        _ => c.line(fx - 4.5, fy, fx + 4.5, fy, 1.3, ink, 230),
                    }
                }
                right -= 108;
                if let Some((r, t, busy)) = &pill {
                    c.round(r.0, r.1, r.2, r.3, 9, busy.unwrap_or(WHITE), if inside(*r, self.mouse) && strip { 70 } else if busy.is_some() { 44 } else { 22 });
                    let mut px = r.0 + 8;
                    if let Some(k) = busy { c.round(px, r.1 + 6, 7, 7, 3, *k, 255); px += 13; }
                    c.text(px as f32, r.1 + 14, Face::Medium, 11.5, ink, 235, &fit(Face::Medium, 11.5, t, (r.0 + r.2 - px - 7) as f32));
                    right = r.0;
                }
            } else {
                for (n, a) in who.iter().rev() {
                    let nw = width(Face::Medium, 11.5, n) as i32;
                    right -= nw + 18;
                    c.round(right, y + 9, nw + 12, 17, 8, a.color, 235);
                    c.text(right as f32 + 6.0, y + 21, Face::Medium, 11.5, 0x0b0c12, 255, n);
                }
            }
            // Beside what an agent is doing, a title that does not fit says nothing.
            if !pill.as_ref().is_some_and(|l| l.2.is_some()) || width(Face::Medium, 13.0, &s.title) < (right - tx - 8) as f32 { c.text(tx as f32, y + 22, Face::Medium, 13.0, ink, if focus { 255 } else { 215 }, &fit(Face::Medium, 13.0, &s.title, (right - tx - 5) as f32)); }
            if fits && whole { done.insert(p.id, (same, still.then(|| c.cut(x, y, w, h + STRIP)))); }
            self.paint_popups(c, s, p);
        }
        (self.view.cards, self.view.done) = (cards, done);
        for id in fresh { self.news.insert(id, Some((0, 0, 0, 0))); }
    }
    /// On an app made here: a button to have it changed, or who is changing it and what they are doing.
    pub fn pill(&self, p: &Spot) -> Option<(Rect, String, Option<u32>)> {
        let s = self.window(p.id).ok().filter(|s| s.desk == Desk::Me && self.desk == Desk::Me && crate::workshop::made(&s.app_id))?;
        let right = p.x + self.geo(s).2 - 114;
        let at = self.hub.agents.lock().unwrap().iter().find(|(_, g)| g.is == Is::Working && g.app == s.app_id).map(|(n, g)| (format!("{n}: {}", g.doing), self.actors.get(n).map_or(0x7aa2ff, |a| a.color)));
        let (t, c) = match at { Some((t, c)) => (t, Some(c)), None => (crate::words::tr("Ask").to_string(), None) };
        let w = (width(Face::Medium, 11.5, &t) as i32 + if c.is_some() { 32 } else { 16 }).min(right - p.x - 40).min(420);
        (w > 24).then_some(((right - w, p.y - STRIP + 8, w, 19), t, c))
    }
    pub(super) fn cursors(&self, c: &mut Canvas, here: &[(String, (f32, f32))]) {
        for (n, _) in here {
            let a = &self.actors[n];
            let t = &a.trace;
            for (p, q) in t.trail.iter().zip(t.trail.iter().skip(1)) {
                let k = |i: Instant| (1.0 - i.elapsed().as_secs_f32() / 0.85).max(0.0).powf(1.6);
                c.streak((p.0, p.1), (q.0, q.1), a.color, k(p.2), k(q.2));
            }
        }
        for (n, _) in here {
            let a = &self.actors[n];
            let (x, y) = a.trace.pos;
            c.arrow(x, y, a.color, 255);
            let w = width(Face::Bold, 12.0, n) as i32;
            c.round(x as i32 + 13, y as i32 + 17, w + 14, 20, 10, 0x0b0c12, 90);
            c.round(x as i32 + 12, y as i32 + 15, w + 14, 20, 10, a.color, 255);
            c.text(x + 19.0, y as i32 + 29, Face::Bold, 12.0, 0x0b0c12, 255, n);
        }
    }
    pub fn paint(&self, c: &mut Canvas, s: &Surf, x: f32, y: f32, scale: f32, popups: bool) {
        if let Some(b) = s.buf.as_ref().and_then(|b| b.data::<wire::Buf>()) {
            let m = b.pool.map.lock().unwrap();
            let len = (b.stride * b.h).max(0) as usize;
            if !m.0.is_null() && b.off + len <= m.1 {
                let px = unsafe { std::slice::from_raw_parts((m.0 as *const u8).add(b.off), len) };
                c.draw(&Pic { px, w: b.w, h: b.h, stride: b.stride, opaque: b.opaque }, x.round() as i32, y.round() as i32, scale);
            }
        }
        for k in self.kids(s) { if popups || k.pop.is_none() { let o = self.offset(k); self.paint(c, k, x + o.0 as f32 * scale, y + o.1 as f32 * scale, scale, popups); } }
    }
    fn paint_popups(&self, c: &mut Canvas, s: &Surf, p: &Spot) {
        let g = self.geo(s);
        self.paint_pop(c, s, p.x as f32 - g.0 as f32 * p.scale, p.y as f32 - g.1 as f32 * p.scale, p.scale);
    }
    fn paint_pop(&self, c: &mut Canvas, s: &Surf, x: f32, y: f32, k: f32) {
        for q in self.kids(s) { let o = self.offset(q); let (x, y) = (x + o.0 as f32 * k, y + o.1 as f32 * k); if q.pop.is_some() { self.paint(c, q, x, y, k, true); } else { self.paint_pop(c, q, x, y, k); } }
    }
}
