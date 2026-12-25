//! Activity: a small reactor, rendered in Blender (share/reactor.py), that runs while there is work, and beside it what everyone is doing.
use super::*;

const COLD: u32 = 0x49c6ff;

/// Pictures of light on black, one after another, unpacked as they are needed.
#[derive(Default)]
pub struct Loop { time: f32, spin: f32, all: Vec<u8>, at: Vec<(usize, usize)>, now: Option<usize>, w: usize, h: usize, px: Vec<u8> }
impl Loop {
    fn open() -> Loop {
        let all = std::fs::read("/usr/share/dual/reactor.loop").unwrap_or_default();
        let n = |i: usize| all.get(i * 4..i * 4 + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
        let mut o = 4 + n(0) * 4;
        let at = (0..n(0)).map(|i| { let l = n(i + 1); o += l; (o - l, o) }).filter(|r| r.1 <= all.len()).collect();
        Loop { at, all, ..Loop::default() }
    }
    fn show(&mut self, i: usize) {
        if self.at.is_empty() { return }
        let i = i % self.at.len();
        if self.now == Some(i) { return }
        if let Ok(p) = image::load_from_memory_with_format(&self.all[self.at[i].0..self.at[i].1], image::ImageFormat::Jpeg) { let p = p.into_luma8(); (self.w, self.h) = (p.width() as usize, p.height() as usize); self.px = p.into_raw(); }
        self.now = Some(i);
    }
    /// Add the light to a place, `w` wide, in a colour that goes white where it is brightest.
    fn shine(&self, c: &mut Canvas, x: f32, y: f32, w: f32, color: u32, a: f32) {
        if self.w == 0 { return }
        let lut: Vec<u32> = (0..256).map(|v| { let v = v as f32 / 255.0; let f = |s: u32| (((color >> s & 255) as f32 / 255.0 * v.powf(1.15) * 1.05 + v.powf(3.2) * 0.8).min(1.0) * a * 255.0) as u32; f(16) << 16 | f(8) << 8 | f(0) }).collect();
        let k = self.w as f32 / w;
        let (iw, ih) = (w as i32, (self.h as f32 / k) as i32);
        let (x, y) = (x as i32, y as i32);
        let step = (k * 256.0) as usize;
        for j in (c.clip.1 - y).max(0)..ih.min(c.clip.3 - y) {
            let sy = (j as usize * step).min((self.h - 2) << 8);
            let (r, fy) = (sy >> 8, sy & 255);
            let (up, down) = (&self.px[r * self.w..(r + 1) * self.w], &self.px[(r + 1) * self.w..(r + 2) * self.w]);
            let row = &mut c.px[((y + j) * c.w) as usize..((y + j + 1) * c.w) as usize];
            for i in (c.clip.0 - x).max(0)..iw.min(c.clip.2 - x) {
                let sx = (i as usize * step).min((self.w - 2) << 8);
                let (q, fx) = (sx >> 8, sx & 255);
                let v = ((up[q] as usize * (256 - fx) + up[q + 1] as usize * fx) * (256 - fy) + (down[q] as usize * (256 - fx) + down[q + 1] as usize * fx) * fy) >> 16;
                if v < 3 { continue }
                let (d, s) = (&mut row[(x + i) as usize], lut[v]);
                let f = |b: u32| ((*d >> b & 255) + (s >> b & 255)).min(255) << b;
                *d = 0xff000000 | f(16) | f(8) | f(0);
            }
        }
    }
}

fn short(n: u64) -> String { if n >= 1_000_000 { format!("{:.1}M", n as f32 / 1e6) } else if n >= 1000 { format!("{:.1}k", n as f32 / 1e3) } else { n.to_string() } }

impl State {
    /// Returns whether it is in motion.
    pub(super) fn activity_pane(&mut self, c: &mut Canvas, soft: &Canvas, area: Rect, dt: f32) -> bool {
        // The prompt has a place of its own between the tabs and the sheet.
        const PROMPT: i32 = 70;
        let r = self.sheet(c, soft, (area.0, area.1 + PROMPT, area.2, area.3 - PROMPT));
        let hub = self.hub.clone();
        let kept: Vec<String> = hub.book.lock().unwrap().agents.iter().map(|k| k.name.clone()).collect();
        let (agents, burn, all) = (hub.agents.lock().unwrap(), hub.burn.lock().unwrap(), hub.traces.lock().unwrap());
        let t = crate::agent::now();
        // Those at work first, then whoever finished last; programs from outside while they are around.
        // Helpers leave the picture ten minutes after they are done.
        let mut who: Vec<(&String, Option<&crate::agent::Agent>)> = agents.iter().filter(|(n, g)| g.is == Is::Working || g.when.elapsed().as_secs() < 600 || kept.contains(n)).map(|(n, g)| (n, Some(g))).collect();
        who.extend(self.actors.iter().filter(|(n, a)| !agents.contains_key(*n) && a.when.elapsed().as_secs() < 120).map(|(n, _)| (n, None)));
        let works = |n: &String, g: &Option<&crate::agent::Agent>| g.map_or(self.actors.get(n).is_some_and(|a| a.when.elapsed().as_secs() < 10), |g| g.is == Is::Working);
        who.sort_by_key(|(n, g)| (!works(n, g), g.map(|g| std::cmp::Reverse(g.when)), n.to_string()));
        // Teams go under whoever leads them.
        let boss = |g: &Option<&crate::agent::Agent>| g.map(|g| g.boss.clone()).filter(|b| !b.is_empty() && agents.contains_key(b));
        let mut rows: Vec<(&String, Option<&crate::agent::Agent>, i32, Option<usize>)> = vec![];
        let mut next: Vec<(usize, i32, Option<usize>)> = who.iter().enumerate().rev().filter(|(_, w)| boss(&w.1).is_none()).map(|(i, _)| (i, 0, None)).collect();
        while let Some((i, deep, up)) = next.pop() {
            let me = rows.len();
            rows.push((who[i].0, who[i].1, deep, up));
            if deep < 6 { next.extend(who.iter().enumerate().rev().filter(|(_, w)| boss(&w.1).as_ref() == Some(who[i].0)).map(|(j, _)| (j, deep + 1, Some(me)))); }
        }
        let busy = who.iter().filter(|(n, g)| works(n, g)).count();

        // Whoever can be told something; the one that was picked may have left.
        self.view.crew = rows.iter().filter(|r| r.1.is_some()).map(|r| r.0.clone()).collect();
        if !self.view.crew.contains(&self.view.to) { self.view.to.clear(); }

        let left = if r.2 < 700 { 0 } else { 300 };
        let mut core = (0.0, 0.0);
        let mut time = 0.0;
        let mut spinning = false;
        if left > 0 {
            let mut l = std::mem::take(&mut self.view.reactor);
            if l.all.is_empty() { l = Loop::open(); }
            // It speeds up with the work, and runs down after it.
            let want = if busy > 0 || all.back().is_some_and(|e| t - e.at < 2.0) { 1.4 + busy.min(8) as f32 * 0.25 } else { 0.0 };
            l.spin += (want - l.spin) * (1.0 - (-dt / if want > l.spin { 0.35 } else { 1.1 }).exp());
            if want == 0.0 && l.spin < 0.02 { l.spin = 0.0; }
            l.time += dt * l.spin;
            l.show((l.time * 30.0) as usize);
            let size = 240.min(r.3 - 130);
            let (cx, y) = ((r.0 + left / 2) as f32 + 6.0, r.1 + (r.3 - size - 84) / 2);
            l.shine(c, cx - size as f32 / 2.0, y as f32, size as f32, 0x2fb4ff, 0.42 + 0.55 * l.spin.min(1.0));
            core = (cx + size as f32 * 0.47, y as f32 + size as f32 / 2.0);
            time = l.time;
            spinning = l.spin > 0.0;
            self.view.reactor = l;
            let minute: u64 = burn.iter().rev().take_while(|b| b.0.elapsed().as_secs() < 60).map(|b| b.1 + b.2).sum();
            let mid = |c: &mut Canvas, y: i32, f: Face, s: f32, k: u32, t: &str| { c.text(cx - width(f, s, t) / 2.0, y, f, s, k, 250, t); };
            mid(c, y + size + 40, Face::Thin, 38.0, WHITE, &short(minute));
            mid(c, y + size + 62, Face::Text, 12.5, SOFT, "tokens in the last minute");
        }

        let (x, w) = (r.0 + left + if left > 0 { 70 } else { 22 }, r.2 - left - if left > 0 { 96 } else { 44 });
        let (top, end) = (r.1 + 44, r.1 + r.3 - 14);
        // Rows are as tall as there is room for; what an agent sees goes at the right end, its last minute before that.
        const ROW: i32 = 58;
        let tall = ((end - top) / rows.len().max(1) as i32).clamp(ROW, 104);
        let ph = tall - 14;
        let pw = if w > 760 { ph * 8 / 5 } else { 0 };
        let lw = if w > 760 { (w - pw - 20) / 2 } else { w / 3 };
        let lx = x + w - lw - if pw > 0 { pw + 22 } else { 0 };
        if !rows.is_empty() { for s in 0..=6 {
            let gx = lx + lw * s / 6;
            c.round(gx, top - 6, 1, end - top, 0, WHITE, if s == 6 { 44 } else { 14 });
            let v = if s == 6 { "now".into() } else { format!("{} s", 60 - s * 10) };
            c.text(gx as f32 - width(Face::Mono, 10.5, &v) / 2.0, top - 14, Face::Mono, 10.5, SOFT, 200, &v);
        } }
        self.view.roll = self.view.roll.clamp(0, (rows.len() as i32 * tall - (end - top)).max(0));
        // Few of them fan out around the reactor's height.
        let first = if left > 0 { top.max(core.1 as i32 - rows.len() as i32 * tall / 2) } else { top } - self.view.roll;
        let dot = |i: usize| ((x + rows[i].2 * 26 + 4) as f32, (first + i as i32 * tall + tall / 2 - 13) as f32);
        // The lines: light runs out to those who think, and back from those who act.
        for (i, (n, g, _, up)) in rows.iter().enumerate() {
            let q = dot(i);
            if q.1 < top as f32 || q.1 > end as f32 || (up.is_none() && left == 0) { continue }
            let on = works(n, g);
            let color = self.actors.get(*n).map_or(COLD, |a| a.color);
            let p = up.map_or(core, |u| { let p = dot(u); (p.0, (p.1 + 9.0).max(top as f32)) });
            let q = (q.0 - 9.0, q.1);
            let at = |t: f32| { let u = 1.0 - t; let (a, b) = if up.is_some() { ((p.0, q.1), (p.0, q.1)) } else { ((p.0 + (q.0 - p.0) * 0.55, p.1), (p.0 + (q.0 - p.0) * 0.45, q.1)) };
                let f = |p: f32, a: f32, b: f32, q: f32| u * u * u * p + 3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t * q; (f(p.0, a.0, b.0, q.0), f(p.1, a.1, b.1, q.1)) };
            let mut draw = |from: f32, to: f32, n: i32, w: f32, a: u32| for k in 0..n { let (s, e) = (at(from + (to - from) * k as f32 / n as f32), at(from + (to - from) * (k + 1) as f32 / n as f32)); c.line(s.0, s.1, e.0, e.1, w, color, a); };
            draw(0.0, 1.0, 20, 1.2, if on { 120 } else { 42 });
            if on {
                let f = (time * 0.4 + i as f32 * 0.31).fract() * 1.2 - 0.1;
                let f = if g.is_some_and(|g| g.doing == "Thinking") { f } else { 1.0 - f };
                draw((f - 0.09).clamp(0.0, 1.0), (f + 0.09).clamp(0.0, 1.0), 6, 2.6, 255);
            }
        }
        let mut hits = vec![];
        let mut looks = std::mem::take(&mut self.view.looks);
        let wins = self.windows(Desk::Agents);
        looks.retain(|n, _| rows.iter().any(|r| r.0 == n));
        for (i, (n, g, deep, _)) in rows.iter().enumerate() {
            let y = first + i as i32 * tall;
            let (x, w) = (x + deep * 26, w - deep * 26);
            if y < top - 4 || y + tall > end + 4 { continue }
            let on = works(n, g);
            let a = if on { 255 } else { 150 };
            let color = self.actors.get(*n).map_or(COLD, |a| a.color);
            let q = (x - 10, y, w + 20, tall - 4);
            let my = y + tall / 2 - 29;
            let picked = **n == self.view.to;
            if picked { c.round(q.0, q.1, q.2, q.3, 10, color, 26); c.rim(q.0, q.1, q.2, q.3, 10, color, 120); } else if self.on(q) { c.round(q.0, q.1, q.2, q.3, 10, WHITE, 16); }
            c.round(x, my + 12, 9, 9, 4, color, a);
            let e = c.text((x + 20) as f32, my + 21, Face::Bold, 14.5, color, a, n);
            // Names are used again: only what this one did counts.
            let first = all.iter().rev().find(|e| e.who == **n && e.kind == "started").map_or((0, 0.0), |e| (e.n, e.at));
            let (what, on_what, tokens) = match g {
                Some(g) => (match g.is { Is::Working if g.doing == "Thinking" => all.iter().rev().take(200).find(|e| e.who == **n && e.kind == "thought" && e.n > first.0).map_or("Thinking".into(), |e| e.what.split_whitespace().collect::<Vec<_>>().join(" ")), Is::Working => g.doing.clone(), _ => g.result.lines().next().filter(|l| !l.is_empty()).unwrap_or(match g.is { Is::Done if g.task.is_empty() => "Ready", Is::Done => "Done", Is::Failed => "Failed", _ => "Stopped" }).to_string() }, if g.src.model.is_empty() { g.src.name.clone() } else { g.src.model.clone() }, match g.tokens.0 + g.tokens.1 { 0 => String::new(), n => short(n) }),
                None => (if on { "Working in a window" } else { "Quiet" }.to_string(), "from outside".into(), String::new()),
            };
            // On the left who it is, to talk to; on the right what they did, to look into.
            let me = (q.0, q.1, lx - 12 - q.0, q.3);
            let ask = g.is_some() && self.on(me);
            hits.push((q, Hit::Set(format!("seek\t{n}"))));
            if g.is_some() { hits.push((me, Hit::Set(format!("to\t{}", if picked { "" } else { n.as_str() })))); }
            // Each thing it did is a block, as long as it took; the mouse on one says what it was, a click opens it.
            let room = (lx - 24) as f32;
            let mut said = (what, WHITE);
            let mid = y + tall / 2 - 3;
            c.round(lx, mid, lw, 1, 0, WHITE, 34);
            let since = first.0;
            // All the time it was at work, thinking included.
            if first.1 > 0.0 && g.is_some() {
                let last = if on { t } else { all.iter().rev().take(400).find(|e| e.who == **n).map_or(t, |e| e.at) };
                let f = |at: f64| lx + (lw as f64 * (1.0 - (t - at) / 60.0)).max(0.0) as i32;
                if f(last) > f(first.1) { c.round(f(first.1), mid - 3, f(last) - f(first.1), 7, 3, color, if on { 80 } else { 46 }); }
            }
            let bh = (tall / 4).min(20);
            for e in all.iter().rev().take(400).take_while(|e| t - e.at < 60.0 && e.n >= since).filter(|e| e.who == **n) {
                let end = lx as f32 + lw as f32 * (1.0 - (t - e.at) as f32 / 60.0);
                let long = (e.ms as f32 / 60_000.0 * lw as f32).max(4.0).min(end - lx as f32 + 4.0);
                if matches!(e.kind.as_str(), "done") { continue }
                let b = ((end - long) as i32, mid - bh / 2, long as i32, bh);
                let hot = self.on((b.0 - 2, b.1 - 4, b.2 + 4, b.3 + 8));
                let k = if e.kind == "failed" { 0xff5470 } else { color };
                c.round(b.0, b.1, b.2, b.3, 2, if hot { WHITE } else { k }, if e.kind == "thought" && !hot { 110 } else { 230 });
                if b.2 > 60 { c.text((b.0 + 7) as f32, mid + 4, Face::Medium, 11.0, 0x0b0f1c, 255, &fit(Face::Medium, 11.0, &e.what, (b.2 - 14) as f32)); }
                if hot { said = (e.what.split_whitespace().collect::<Vec<_>>().join(" "), k); }
                hits.push(((b.0 - 2, b.1 - 4, b.2 + 4, b.3 + 8), Hit::Set(format!("trace\t{}\tgo", e.n))));
            }
            let tw = if tokens.is_empty() { 0.0 } else { width(Face::Text, 12.0, &format!("{tokens} tokens")) + 14.0 };
            c.text(e + 9.0, my + 21, Face::Text, 12.0, if ask && !picked { WHITE } else { SOFT }, a * 9 / 10, &fit(Face::Text, 12.0, if ask && !picked { "Click to message" } else { &on_what }, room - tw - e - 9.0));
            if tw > 0.0 { c.text(room - tw + 14.0, my + 21, Face::Text, 12.0, SOFT, a * 9 / 10, &format!("{tokens} tokens")); }
            c.text((x + 20) as f32, my + 41, Face::Text, 13.0, said.1, a * 19 / 20, &fit(Face::Text, 13.0, &said.0, room - (x + 20) as f32));
            // What it is looking at, live: its window around its cursor, large enough to read.
            if let Some((s, at)) = self.actors.get(*n).filter(|_| pw > 0).and_then(|a| wins.iter().find(|s| s.id == a.window).map(|s| (s, a.at))) {
                let g = self.geo(s);
                let k = (pw as f32 / g.2.max(1) as f32).clamp(0.62, 1.0);
                let (vw, vh) = (pw.min((g.2 as f32 * k) as i32).max(1), ph.min((g.3 as f32 * k) as i32).max(1));
                let from = |at: i32, all: i32, v: i32| ((at as f32 * k) as i32 - v / 2).clamp(0, ((all as f32 * k) as i32 - v).max(0));
                let (ox, oy) = (from(at.0 as i32, g.2, vw), from(at.1 as i32, g.3, vh));
                let key = (self.vers.get(&s.id).copied().unwrap_or(0), ox * 10_000 + vw, oy * 10_000 + vh);
                if looks.get(*n).is_none_or(|t| t.0 != key) { let mut p = Canvas::new(vw, vh); self.paint(&mut p, s, -g.0 as f32 * k - ox as f32, -g.1 as f32 * k - oy as f32, k, false); p.arrow((at.0 as f32 * k) - ox as f32, (at.1 as f32 * k) - oy as f32, color, 255); looks.insert(n.to_string(), (key, p)); }
                let v = (x + w - pw + (pw - vw) / 2, y + (tall - 4 - vh) / 2, vw, vh);
                c.round(v.0, v.1, vw, vh, 5, 0x0b0f1c, 235);
                c.image(&looks[*n].1, v.0, v.1, if on { 255 } else { 150 });
                c.rim(v.0 - 1, v.1 - 1, vw + 2, vh + 2, 6, color, if self.on(v) { 255 } else if on { 170 } else { 60 });
                hits.push((v, Hit::Set(format!("window\t{}", s.id))));
            }
        }
        let none = who.is_empty();
        drop((agents, burn, all));
        self.view.looks = looks;
        if none {
            let y = r.1 + r.3 / 2;
            let t = "No agents yet";
            c.text(x as f32 + (w as f32 - width(Face::Medium, 16.0, t)) / 2.0, y - 8, Face::Medium, 16.0, WHITE, 240, t);
            let q = self.create((x + (w + width(Face::Medium, 14.0, "Create one now") as i32) / 2, y + 18), 14.0, c);
            self.view.ui.push(q);
        }
        self.view.ui.extend(hits);
        self.prompt(c, soft, area.1 + 4);
        busy > 0 || spinning
    }
}
