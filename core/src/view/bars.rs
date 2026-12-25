//! Around the windows: the bar, the dock, small menus, the monitor, taking pictures, and the lock.
use super::*;

impl State {
    /// The picture just taken waits in the corner for a moment.
    pub fn thumb(&mut self, c: &mut Canvas) -> bool {
        let Some((p, path, at)) = self.view.thumb.take() else { return false };
        let on = at.elapsed().as_secs_f32();
        let (x, y) = (c.w - p.w - 18 + ((1.0 - (on * 5.0).min(1.0)).powi(2) * 60.0) as i32, c.h - p.h - 18);
        let over = self.on((x, y, p.w, p.h));
        if on > 6.0 && !over { return false }
        c.halo(x - 3, y - 3, p.w + 6, p.h + 6, 9, 150, &[]);
        c.round(x - 3, y - 3, p.w + 6, p.h + 6, 9, WHITE, if over { 255 } else { 215 });
        c.round(x, y, p.w, p.h, 6, 0x23252f, 255);
        c.image(&p, x, y, 255);
        self.view.ui.push(((x, y, p.w, p.h), Hit::Set(format!("open\t{path}"))));
        self.view.thumb = Some((p, path, at));
        // While it only waits, a look twice a second is enough, which the clockwork of the bar already gives.
        on < 0.3 || on > 5.7
    }
    pub fn shoot(&mut self, c: &mut Canvas, soft: &Canvas) {
        self.view.ui.clear();
        let Some(s) = &self.view.shoot else { return };
        let (kind, bar, copy, from) = (s.kind, s.bar, s.copy, s.from);
        let (mx, my) = self.mouse;
        if let Some(f) = from {
            let (x, y, w, h) = (f.0.min(mx), f.1.min(my), (f.0 - mx).abs(), (f.1 - my).abs());
            for r in [(0, 0, c.w, y), (0, y + h, c.w, c.h - y - h), (0, y, x, h), (x + w, y, c.w - x - w, h)] { if r.2 > 0 && r.3 > 0 { c.round(r.0, r.1, r.2, r.3, 0, 0, 105); } }
            if w > 1 && h > 1 { c.rim(x - 1, y - 1, w + 2, h + 2, 0, WHITE, 255); }
        }
        if kind == 1 {
            if let Some(p) = self.under().and_then(|u| self.spots().into_iter().find(|p| p.id == u.0)) {
                if let Ok(s) = self.window(p.id) { let g = self.geo(s); let (w, h) = ((g.2 as f32 * p.scale) as i32, (g.3 as f32 * p.scale) as i32 + STRIP); c.round(p.x, p.y - STRIP, w, h, 13, 0x7aa2ff, 105); c.rim(p.x, p.y - STRIP, w, h, 13, 0xbfd2ff, 255); }
            }
        }
        let mut over = false;
        if bar && from.is_none() {
            let lines = [("Entire Screen", "snap\tkind\t0", kind == 0), ("Window", "snap\tkind\t1", kind == 1), ("Area", "snap\tkind\t2", kind == 2), ("Copy Only", "snap\tcopy", copy), ("Cancel", "snap\toff", false)];
            let w: i32 = lines.iter().map(|l| width(Face::Medium, 13.5, l.0) as i32 + 34).sum::<i32>() + 32;
            let (mut x, y) = ((c.w - w) / 2, c.h - 178);
            c.halo(x, y, w, 80, 17, 160, &[]); c.glass(soft, x, y, w, 80, 17, DARK, 205, 255); c.rim(x, y, w, 80, 17, WHITE, 60);
            over = self.on((x, y, w, 80));
            self.view.ui.push(((x, y, w, 80), Hit::Set("nothing".into())));
            let hint = ["Click anywhere to take it", "Click a window", "Drag over what you want. Space moves it"][kind.min(2) as usize];
            c.text(x as f32 + (w as f32 - width(Face::Text, 12.0, hint)) / 2.0, y + 67, Face::Text, 12.0, SOFT, 235, hint);
            x += 10;
            for (i, (t, a, on)) in lines.into_iter().enumerate() {
                if i == 3 { c.round(x + 5, y + 16, 1, 26, 0, WHITE, 60); x += 12; }
                let r = (x, y + 11, width(Face::Medium, 13.5, t) as i32 + 34, 36);
                if on || self.on(r) { c.round(r.0, r.1, r.2, r.3, 10, WHITE, if on { 56 } else { 22 }); }
                c.text(x as f32 + 17.0, y + 34, Face::Medium, 13.5, WHITE, if on { 255 } else { 200 }, t);
                self.view.ui.push((r, Hit::Set(a.into())));
                x += r.2;
            }
        }
        let (x, y) = (mx as f32, my as f32);
        if over { return c.arrow(x, y, 0xffffff, 255) }
        if kind == 2 {
            for (w, k, a) in [(3.4, 0, 150), (1.4, WHITE, 255)] { for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] { c.line(x + dx * 4.0, y + dy * 4.0, x + dx * 14.0, y + dy * 14.0, w, k, a); } }
            let t = from.map_or(format!("{mx}, {my}"), |f| format!("{} × {}", (f.0 - mx).abs(), (f.1 - my).abs()));
            let w = width(Face::Mono, 11.5, &t) as i32 + 14;
            let (tx, ty) = ((mx + 16).min(c.w - w - 4), (my + 16).min(c.h - 26));
            c.round(tx, ty, w, 21, 7, 0x0b0c12, 190); c.text(tx as f32 + 7.0, ty + 15, Face::Mono, 11.5, WHITE, 255, &t);
        } else {
            for (g, k) in [(2, 0x0b0c12), (0, 0xffffff)] { c.round(mx - 13 - g, my - 8 - g, 26 + g * 2, 18 + g * 2, 5 + g, k, 255); c.round(mx - 5 - g, my - 12 - g, 10 + g * 2, 8 + g, 3, k, 255); }
            c.round(mx - 6, my - 5, 12, 12, 6, 0x0b0c12, 255); c.round(mx - 3, my - 2, 6, 6, 3, 0x7aa2ff, 255);
        }
    }
    pub fn top(&mut self, c: &mut Canvas, soft: &Canvas) {
        let (x, y, w, h) = (10, 8, c.w - 20, 36);
        c.glass(soft, x, y, w, h, 11, DARK, 172, 255);
        c.rim(x, y, w, h, 11, WHITE, 36);
        // The mark: a few cursors, one flock.
        for (i, (dx, dy)) in [(0.0, 0.0), (9.0, 5.5), (2.0, 10.0)].iter().enumerate() {
            let (px, py) = (x as f32 + 14.0 + dx, y as f32 + 8.5 + dy);
            c.shape(&[(px, py), (px + 1.2, py + 8.6), (px + 3.4, py + 5.2), (px + 7.4, py + 4.4)], crate::COLORS[i], 255);
        }
        self.view.ui.push(((x, y, 40, h), Hit::Menu));
        let mut tx = x + 50;
        for (t, desk) in [("Me", Desk::Me), ("Agents", Desk::Agents)] {
            let tw = width(Face::Medium, 13.5, t) as i32 + 24;
            let r = (tx, y + 5, tw, h - 10);
            let on = self.desk == desk;
            if on || self.on(r) { c.round(r.0, r.1, r.2, r.3, 8, WHITE, if on { 38 } else { 16 }); }
            c.text(tx as f32 + 12.0, y + 23, Face::Medium, 13.5, if on { WHITE } else { SOFT }, 255, t);
            self.view.ui.push((r, Hit::Desk(desk)));
            tx += tw + 4;
        }
        let t = clock(if self.view.half { c"%a %e %b   %l:%M %p" } else { c"%a %e %b   %H:%M" });
        let cw = width(Face::Medium, 13.5, &t);
        c.text((c.w as f32 - cw) / 2.0, y + 23, Face::Medium, 13.5, WHITE, 255, &t);
        // Right: who is at work and how busy the machine is, in one place that opens.
        let end = x + w - 6;
        // A pulse; it turns red when the processor or the memory is nearly full.
        let rx = end - 32;
        let hot = self.view.load.iter().rev().take(3).all(|l| *l > 0.9) || self.view.mem.0 / self.view.mem.1 > 0.9;
        let pulse = [(0.0, 0.0), (5.0, 0.0), (8.0, -7.0), (12.0, 7.0), (15.0, 0.0), (20.0, 0.0)];
        for l in pulse.windows(2) { let (px, py) = (rx as f32, y as f32 + h as f32 / 2.0); c.line(px + l[0].0, py + l[0].1, px + l[1].0, py + l[1].1, 1.7, if hot { 0xff5470 } else { WHITE }, 235); }
        let r = (rx - 10, y + 5, end - rx + 10, h - 10);
        if self.view.watch || self.on(r) { c.round(r.0, r.1, r.2, r.3, 8, WHITE, if self.view.watch { 34 } else { 16 }); }
        self.view.ui.push((r, Hit::Watch));
        // Who is at work; it leads to them.
        let own: Vec<String> = self.hub.agents.lock().unwrap().keys().cloned().collect();
        let busy: Vec<String> = self.hub.agents.lock().unwrap().iter().filter(|(_, g)| g.is == Is::Working).map(|(n, _)| n.clone()).collect();
        let mut who: Vec<(&String, &Actor)> = self.actors.iter().filter(|(n, a)| busy.contains(n) || !own.contains(n) && a.when.elapsed() < Duration::from_secs(20)).collect();
        who.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
        if who.is_empty() { return }
        let t = if who.len() == 1 { who[0].0.clone() } else { format!("{} working", who.len()) };
        let dots = who.len().min(6) as i32 * 9 + 6;
        let pw = width(Face::Medium, 12.5, &t) as i32 + dots + 24;
        let r = (r.0 - pw - 4, y + 5, pw, h - 10);
        if self.on(r) { c.round(r.0, r.1, r.2, r.3, 8, WHITE, 16); }
        for (i, (_, a)) in who.iter().take(6).enumerate() { c.round(r.0 + 10 + i as i32 * 9, y + 13, 10, 10, 5, a.color, 255); }
        c.text((r.0 + 10 + dots) as f32, y + 23, Face::Medium, 12.5, WHITE, 235, &t);
        self.view.ui.push((r, Hit::Set("pane\t0".into())));
    }
    /// The dock's apps: the pinned ones, then whatever else is running. The number is how many windows are open.
    pub fn docked(&self) -> Vec<(App, Vec<u32>)> {
        let mut v: Vec<(App, Vec<u32>)> = self.view.dock.iter().filter_map(|p| self.view.apps.here.iter().find(|a| a.id == *p)).map(|a| (a.clone(), vec![])).collect();
        for s in self.windows(Desk::Me) {
            let a = self.view.apps.of(&s.app_id).cloned().unwrap_or(App { id: pin(&s.app_id).into(), name: s.title.clone(), ..Default::default() });
            if let Some(e) = v.iter_mut().find(|e| e.0.id == a.id) { e.1.push(s.id); } else { v.push((a, vec![s.id])); }
        }
        v
    }
    pub fn dock(&mut self, c: &mut Canvas, soft: &Canvas) {
        const S: i32 = 46;
        let mut list = self.docked();
        // An icon on the move leaves its place, and the others make room where it would land.
        let mut slot = None;
        if let Some(l) = self.view.lift.as_ref().filter(|l| l.away) {
            list.retain(|(a, _)| a.id != l.app.id);
            if self.mouse.1 > c.h - S - 32 - 24 {
                let kept = list.iter().filter(|(a, _)| self.view.dock.contains(&a.id)).count() as i32;
                let first = (c.w - ((list.len() as i32 + 2) * (S + 14) + 26)) / 2 + 14 + S + 14 + 12;
                slot = Some(((self.mouse.0 - first + 7) / (S + 14)).clamp(0, kept) as usize);
                list.insert(slot.unwrap(), (App::default(), vec![]));
            }
        }
        if let Some(l) = &mut self.view.lift { l.slot = slot; }
        let n = list.len() as i32 + 1;
        let w = n * (S + 14) + 14 + 12;
        let (x, y) = ((c.w - w) / 2, c.h - S - 32);
        c.halo(x, y, w, S + 20, 20, 110, &[]);
        c.glass(soft, x, y, w, S + 20, 20, DARK, 150, 255);
        c.rim(x, y, w, S + 20, 20, WHITE, 46);
        self.view.ui.push(((x, y, w, S + 20), Hit::Panel));
        let mut ix = x + 14;
        let r = (ix - 6, y, S + 12, S + 20);
        let up = if self.on(r) { 3 } else { 0 };
        for i in 0..9 { c.round(ix + 8 + i % 3 * 12, y + 18 - up + i / 3 * 12, 7, 7, 3, if i == 4 { 0x7aa2ff } else { WHITE }, 235); }
        if up > 0 { self.tip(c, soft, "Apps", ix + S / 2, y); }
        self.view.ui.push((r, Hit::Menu));
        ix += S + 14;
        c.round(ix - 1, y + 16, 1, S - 12, 0, WHITE, 50);
        ix += 12;
        for (a, wins) in list {
            if a.id.is_empty() { c.round(ix, y + 8, S, S, 13, WHITE, 26); ix += S + 14; continue }
            let r = (ix - 6, y, S + 12, S + 20);
            let up = if self.on(r) && self.view.menu.is_none() && self.view.pop.is_none() && self.view.lift.as_ref().is_none_or(|l| !l.away) { 4 } else { 0 };
            self.icon(c, &a, ix, y + 8 - up, S);
            if !wins.is_empty() {
                let on = wins.iter().any(|w| self.mine == Some(*w));
                let bw = if on { 18 } else { 5 };
                c.round(ix + (S - bw) / 2, y + S + 12, bw, 4, 2, if on { 0x7aa2ff } else { WHITE }, 235);
            }
            if up > 0 { self.tip(c, soft, &a.name, ix + S / 2, y); }
            self.view.ui.push((r, Hit::App(a.id)));
            ix += S + 14;
        }
    }
    /// What somebody has to say: a card in the corner. True while it comes or goes.
    pub fn note(&mut self, c: &mut Canvas, soft: &Canvas) -> bool {
        let mut moving = false;
        if let Some((t, who, at)) = &self.view.note {
            // A card in the corner, out of the way of the work. It stays long enough to read.
            let (on, stay) = (at.elapsed().as_secs_f32(), 4.0 + t.len() as f32 / 28.0);
            // Activity shows it already.
            if self.view.watch || self.bare.is_some() || self.desk == Desk::Agents && self.view.pane == 0 { } else if on < stay {
                let a = ((on * 6.0).min(1.0).min((stay - on) * 3.0) * 255.0) as u32;
                let mut lines = wrap(Face::Text, 14.0, t, 312.0);
                if lines.len() > 4 { lines.truncate(4); lines[3].push('…'); }
                let head = if who.is_empty() { 0 } else { 22 };
                let (w, h) = (348, 24 + head + lines.len() as i32 * 20);
                // Not over the buttons of a form, which are at the right.
                let aside = self.desk == Desk::Agents && self.view.pane == 3;
                let (x, y) = (if aside { 34 } else { c.w - w - 14 + ((1.0 - (on * 6.0).min(1.0)) * 24.0) as i32 }, if self.desk == Desk::Agents { c.h - h - 16 } else { TOP + 8 });
                c.halo(x, y, w, h, 16, 120 * a / 255, &[]);
                c.glass(soft, x, y, w, h, 16, DARK, 190, a);
                c.rim(x, y, w, h, 16, WHITE, 50 * a / 255);
                if !who.is_empty() {
                    let k = self.actors.get(who).map_or(0x7aa2ff, |a| a.color);
                    c.round(x + 18, y + 18, 9, 9, 4, k, a);
                    c.text(x as f32 + 34.0, y + 27, Face::Bold, 13.5, k, a, who);
                }
                for (i, l) in lines.iter().enumerate() { c.text(x as f32 + 18.0, y + 26 + head + i as i32 * 20, Face::Text, 14.0, WHITE, a, l.trim_end()); }
                self.view.ui.push(((x, y, w, h), Hit::Tab(1)));
                moving |= on < 0.2 || on > stay - 0.4;
            } else { self.view.note = None; }
        }
        moving
    }
    /// The right-click menu, and an icon being dragged.
    pub fn pop(&mut self, c: &mut Canvas, soft: &Canvas) {
        if let Some(p) = &self.view.pop {
            const H: i32 = 32;
            let w = p.items.iter().map(|i| width(Face::Medium, 13.5, &i.0) as i32).max().unwrap_or(0).clamp(130, 320) + 36;
            let h = p.items.len() as i32 * H + 12;
            let (x, y) = ((p.at.0 - w / 2).clamp(8, c.w - w - 8), (p.at.1 - h).max(TOP));
            c.halo(x, y, w, h, 13, 130, &[]);
            c.glass(soft, x, y, w, h, 13, DARK, 214, 255);
            c.rim(x, y, w, h, 13, WHITE, 60);
            self.view.ui.push(((x, y, w, h), Hit::Panel));
            for (i, (t, _)) in p.items.iter().enumerate() {
                let r = (x + 6, y + 6 + i as i32 * H, w - 12, H);
                let on = self.on(r);
                if on { c.round(r.0, r.1, r.2, r.3, 8, 0x7aa2ff, 255); }
                c.text((r.0 + 12) as f32, r.1 + 21, Face::Medium, 13.5, if on { 0x0b0c12 } else { WHITE }, 255, &fit(Face::Medium, 13.5, t, (w - 34) as f32));
                self.view.ui.push((r, Hit::Item(i)));
            }
        }
        let Some((app, drop)) = self.view.lift.as_ref().filter(|l| l.away).map(|l| (l.app.clone(), l.slot.is_none() && l.app.id != "" && self.view.dock.contains(&l.app.id))) else { return };
        let (mx, my) = self.mouse;
        self.icon(c, &app, mx - 23, my - 23, 46);
        if drop { self.tip(c, soft, "Remove", mx, my - 20); }
    }
    /// Press on an app's icon: a click when let go in place, or else a drag.
    pub fn lift(&mut self, app: App, hit: Hit) { self.view.lift = Some(Lift { app, hit, from: self.mouse, away: false, slot: None }); }
    pub fn lifting(&mut self) -> bool {
        let m = self.mouse;
        let Some(l) = &mut self.view.lift else { return false };
        if !l.away && !l.app.exec.is_empty() && self.desk == Desk::Me && (m.0 - l.from.0).abs().max((m.1 - l.from.1).abs()) > 7 { l.away = true; }
        true
    }
    pub fn tip(&self, c: &mut Canvas, soft: &Canvas, t: &str, x: i32, y: i32) {
        let w = width(Face::Medium, 13.0, t) as i32 + 24;
        c.glass(soft, x - w / 2, y - 42, w, 30, 9, DARK, 205, 255);
        c.text((x - w / 2 + 12) as f32, y - 22, Face::Medium, 13.0, WHITE, 255, t);
    }
    pub fn icon(&mut self, c: &mut Canvas, a: &App, x: i32, y: i32, s: i32) {
        if !a.act.is_empty() && !a.icon.is_empty() { if let Some(i) = self.view.apps.icon(a, s) { return c.image(&i, x, y, 255) } }
        if a.act.starts_with("set:") {
            // A dial.
            c.round(x + 1, y + 1, s - 2, s - 2, s * 28 / 100, 0x2a2f40, 255);
            for (i, k) in [(0, 0.62f32), (1, 0.34), (2, 0.55)] { let ly = y + s * (30 + 20 * i) / 100; c.round(x + s * 24 / 100, ly, s * 52 / 100, 2, 1, SOFT, 255); c.round(x + s * 24 / 100 + (s as f32 * 0.52 * k) as i32 - 3, ly - 3, 8, 8, 4, 0x7aa2ff, 255); }
            return;
        }
        if !a.act.is_empty() {
            // A prompt for commands, a cursor in the agent's colour for requests.
            let (k, cmd) = (a.act.strip_prefix("ask:").and_then(|n| self.actors.get(n)).map_or(0x7aa2ff, |a| a.color), matches!(a.act.as_str(), "run" | "term"));
            c.round(x + 1, y + 1, s - 2, s - 2, s * 28 / 100, if cmd { 0x2a2f40 } else { k }, 255);
            let (fx, fy, u) = (x as f32, y as f32, s as f32 / 42.0);
            if cmd { c.line(fx + 13.0 * u, fy + 14.0 * u, fx + 20.0 * u, fy + 21.0 * u, 2.4 * u, WHITE, 255); c.line(fx + 20.0 * u, fy + 21.0 * u, fx + 13.0 * u, fy + 28.0 * u, 2.4 * u, WHITE, 255); c.line(fx + 23.0 * u, fy + 29.0 * u, fx + 30.0 * u, fy + 29.0 * u, 2.4 * u, WHITE, 255); }
            else { c.shape(&[(fx + 13.0 * u, fy + 11.0 * u), (fx + 16.0 * u, fy + 31.0 * u), (fx + 21.5 * u, fy + 23.0 * u), (fx + 31.0 * u, fy + 21.0 * u)], 0x0b0c12, 255); }
            return;
        }
        if let Some(i) = self.view.apps.icon(a, s) { return c.image(&i, x, y, 255) }
        let k = a.name.bytes().fold(0usize, |h, b| h * 31 + b as usize) % crate::COLORS.len();
        c.round(x + 1, y + 1, s - 2, s - 2, s / 4, crate::COLORS[k], 255);
        let t = a.name.chars().next().unwrap_or('?').to_uppercase().to_string();
        let f = s as f32 * 0.5;
        c.text(x as f32 + (s as f32 - width(Face::Bold, f, &t)) / 2.0, y + (s as f32 * 0.68) as i32, Face::Bold, f, 0x0b0c12, 255, &t);
    }
    /// What drops down at the top right: how the machine is doing.
    pub fn watch(&mut self, c: &mut Canvas, soft: &Canvas) {
        let short = |n: u64| if n >= 1_000_000 { format!("{:.1}M", n as f32 / 1e6) } else if n >= 1000 { format!("{:.1}k", n as f32 / 1e3) } else { n.to_string() };
        let hub = self.hub.clone();
        let burn = hub.burn.lock().unwrap();
        let (w, h) = (400, 230);
        let (x, y) = (c.w - w - 10, TOP + 2);
        c.halo(x, y, w, h, 18, 150, &[]);
        c.glass(soft, x, y, w, h, 18, DARK, 196, 255);
        c.rim(x, y, w, h, 18, WHITE, 52);
        let hits = vec![((x, y, w, h), Hit::Panel)];
        // Tokens written in each of the last thirty 2-second steps.
        let mut flow = vec![0f32; 30];
        for (t, _, wrote, _) in burn.iter().rev().take_while(|b| b.0.elapsed() < Duration::from_secs(60)) { flow[29 - (t.elapsed().as_secs() / 2) as usize % 30] += *wrote as f32; }
        let minute: u64 = burn.iter().rev().take_while(|b| b.0.elapsed() < Duration::from_secs(60)).map(|b| b.1 + b.2).sum();
        let (read, wrote) = burn.iter().fold((0, 0), |a, b| (a.0 + b.1, a.1 + b.2));
        let load: Vec<f32> = self.view.load.iter().copied().collect();
        let (mem, disk) = (self.view.mem, self.view.disk);
        let cell = |c: &mut Canvas, i: i32, name: &str, big: &str, small: &str, bars: Option<(&[f32], u32)>, part: f32| {
            let (cx, cy) = (x + 14 + i % 2 * 189, y + 14 + i / 2 * 104);
            c.round(cx, cy, 183, 98, 13, WHITE, 15);
            c.text(cx as f32 + 14.0, cy + 22, Face::Medium, 12.0, SOFT, 235, name);
            let e = c.text(cx as f32 + 14.0, cy + 50, Face::Medium, 23.0, WHITE, 255, big);
            c.text(e + 7.0, cy + 50, Face::Text, 12.0, SOFT, 235, small);
            if let Some((v, k)) = bars { let top = v.iter().fold(0.0f32, |a, b| a.max(*b)).max(if i == 0 { 1.0 } else { 1e-6 }); for (j, b) in v.iter().enumerate() { let bh = (b / top * 26.0).ceil().max(1.0) as i32; c.round(cx + 14 + j as i32 * 155 / v.len() as i32, cy + 87 - bh, 3, bh, 1, k, if *b > 0.0 { 235 } else { 60 }); } }
            else { c.round(cx + 14, cy + 76, 155, 6, 3, WHITE, 34); c.round(cx + 14, cy + 76, (155.0 * part.clamp(0.04, 1.0)) as i32, 6, 3, if part > 0.9 { 0xff5470 } else { 0x7aa2ff }, 255); }
        };
        cell(c, 0, "Processor", &format!("{:.0}%", load.last().unwrap_or(&0.0) * 100.0), "", Some((&load, 0x7aa2ff)), 0.0);
        cell(c, 1, "Memory", &format!("{:.1}", mem.0), &format!("of {:.0} GB", mem.1), None, mem.0 / mem.1);
        cell(c, 2, "Tokens a minute", &short(minute), &format!("{} in all", short(read + wrote)), Some((&flow, 0x9df35e)), 0.0);
        cell(c, 3, "Storage free", &format!("{:.1}", disk.0), &format!("of {:.0} GB", disk.1), None, 1.0 - disk.0 / disk.1);
        drop(burn);
        self.view.ui.extend(hits);
    }
    /// The lock: a clock, a name and a line for the password.
    pub fn locked(&mut self, c: &mut Canvas, soft: &Canvas) {
        let Some(l) = &self.view.lock else { return };
        let w = c.w as usize; c.each(|i, _| crate::paint::times(soft.behind((i % w) as i32, (i / w) as i32), 170) | 0xff000000);
        let mid = |c: &mut Canvas, y: i32, f: Face, s: f32, k: u32, a: u32, t: &str| { let x = (c.w as f32 - width(f, s, t)) / 2.0; c.text(x, y, f, s, k, a, t); };
        let y = c.h / 2;
        mid(c, y - 90, Face::Thin, 170.0, WHITE, 245, clock(if self.view.half { c"%l:%M" } else { c"%H:%M" }).trim());
        mid(c, y - 40, Face::Text, 21.0, WHITE, 215, &clock(c"%A, %e %B"));
        mid(c, y + 62, Face::Medium, 18.0, WHITE, 255, &settings::called(&l.who).unwrap_or(l.who.clone()));
        let r = ((c.w - 320) / 2, y + 82, 320, 46);
        c.round(r.0, r.1, r.2, r.3, 23, 0x0b0c12, 110);
        c.rim(r.0, r.1, r.2, r.3, 23, if l.wrong { 0xff5470 } else { WHITE }, if l.wrong { 255 } else { 80 });
        if l.pw.is_empty() { mid(c, r.1 + 29, Face::Text, 15.0, if l.wrong { 0xff8fa3 } else { SOFT }, 255, if l.busy { "One moment" } else if l.wrong { "That is not it. Try again" } else if self.view.facts.lock().unwrap().get(3).is_some_and(|f| f.iter().any(|p| Some(&p.label) == settings::called(&l.who).as_ref() && p.value.ends_with("no password"))) { "Press Enter" } else { "Password, then Enter" }); }
        else { let n = l.pw.chars().count().min(26) as i32; for i in 0..n { c.round(c.w / 2 - n * 11 / 2 + i * 11 + 2, r.1 + 20, 7, 7, 3, WHITE, if l.busy { 120 } else { 255 }); } }
        // The others who have a place here.
        let who = l.who.clone();
        let all: Vec<(String, String)> = settings::people().into_iter().map(|p| p.0).filter(|p| *p != who).map(|p| (settings::called(&p).unwrap_or(p.clone()), p)).collect();
        let mut px = (c.w - all.iter().map(|(n, _)| width(Face::Medium, 14.0, n) as i32 + 40).sum::<i32>()) / 2;
        for (n, id) in all { let r = (px, y + 160, width(Face::Medium, 14.0, &n) as i32 + 32, 34); c.round(r.0, r.1, r.2, r.3, 17, WHITE, if self.on(r) { 56 } else { 24 }); c.text(r.0 as f32 + 16.0, r.1 + 22, Face::Medium, 14.0, WHITE, 230, &n); self.view.ui.push((r, Hit::Set(format!("who\t{id}")))); px += r.2 + 8; }
        let work = self.hub.agents.lock().unwrap().values().filter(|g| g.is == Is::Working).count();
        if work > 0 { mid(c, c.h - 50, Face::Text, 14.0, SOFT, 255, &format!("{work} agent{} at work", if work == 1 { "" } else { "s" })); }
    }
}
