//! The tabs of the agents' desktop, and the record of everything.
use super::*;

impl State {
    /// The tabs of the agents' desktop, with a light that slides to the chosen one.
    pub fn tabs(&mut self, c: &mut Canvas, soft: &Canvas, k: f32) -> bool {
        let to = self.view.pane as f32;
        self.view.slide += (to - self.view.slide) * k;
        let moving = (to - self.view.slide).abs() > 0.004;
        if !moving { self.view.slide = to; }
        const W: i32 = 96;
        let (w, h) = (W * 4 + 8, 34);
        let (x, y) = ((c.w - w) / 2, TOP);
        c.halo(x, y, w, h, 12, 80, &[]);
        c.glass(soft, x, y, w, h, 12, DARK, 180, 255);
        c.rim(x, y, w, h, 12, WHITE, 40);
        c.round(x + 4 + (self.view.slide * W as f32) as i32, y + 4, W, h - 8, 9, WHITE, 44);
        for (i, t) in PANES.iter().enumerate() {
            let r = (x + 4 + i as i32 * W, y + 4, W, h - 8);
            let on = i == self.view.pane;
            c.text(r.0 as f32 + (W as f32 - width(Face::Medium, 13.0, t)) / 2.0, y + 22, Face::Medium, 13.0, if on || self.on(r) { WHITE } else { SOFT }, 255, t);
            self.view.ui.push((r, Hit::Set(format!("pane\t{i}"))));
        }
        moving
    }
    pub fn panel(&self, c: &mut Canvas, soft: &Canvas, (x, y, w, h): Rect) { c.halo(x, y, w, h, 18, 120, &[]); c.glass(soft, x, y, w, h, 18, DARK, 196, 255); c.rim(x, y, w, h, 18, WHITE, 48); }
    /// The one sheet that activity, traces and settings are on.
    pub fn sheet(&self, c: &mut Canvas, soft: &Canvas, (_, y, _, h): Rect) -> Rect { let w = c.w - 40; let r = ((c.w - w) / 2, y + 6, w, h - 20); self.panel(c, soft, r); r }
    /// Everything on record, to search through.
    pub fn traces(&mut self, c: &mut Canvas, soft: &Canvas, area: Rect) {
        let hub = self.hub.clone();
        let all = hub.traces.lock().unwrap();
        let (x, y, w, h) = self.sheet(c, soft, area);
        let kinds = ["Everything", "Decisions", "Actions", "Results", "Problems"];
        let key = format!("{}\n{}\n{}", self.view.find, self.view.sift, all.back().map_or(0, |t| t.n + 1));
        if self.view.found.0 != key {
            let words: Vec<String> = self.view.find.to_lowercase().split_whitespace().map(String::from).collect();
            let sift = self.view.sift;
            let v = (0..all.len()).rev().filter(|i| { let k = all[*i].kind.as_str(); (match sift { 0 => true, 1 => matches!(k, "thought" | "started" | "told"), 2 => matches!(k, "did" | "failed"), 3 => matches!(k, "done" | "stopped"), _ => k == "failed" }) && all[*i].has(&words) }).collect();
            self.view.found = (key, v);
        }
        // What to look for, and among what.
        c.round(x + 18, y + 16, w - 36, 38, 11, WHITE, 18);
        c.rim(x + 26 + 8, y + 27, 12, 12, 6, SOFT, 255); c.line((x + 44) as f32, (y + 37) as f32, (x + 49) as f32, (y + 42) as f32, 1.6, SOFT, 255);
        let q = self.view.find.clone();
        let e = c.text((x + 60) as f32, y + 41, Face::Text, 15.0, if q.is_empty() { SOFT } else { WHITE }, if q.is_empty() { 190 } else { 255 }, &if q.is_empty() { "Type to search what everyone decided and did".to_string() } else { q.clone() });
        c.round(if q.is_empty() { x + 57 } else { e as i32 + 2 }, y + 26, 2, 19, 0, 0x7aa2ff, 255);
        let mut bx = x + 18;
        for (i, t) in kinds.iter().enumerate() {
            let r = (bx, y + 64, width(Face::Medium, 12.5, t) as i32 + 24, 27);
            let on = self.view.sift == i;
            if on || self.on(r) { c.round(r.0, r.1, r.2, r.3, 9, WHITE, if on { 46 } else { 18 }); }
            c.text(r.0 as f32 + 12.0, r.1 + 18, Face::Medium, 12.5, if on { WHITE } else { SOFT }, 255, t);
            self.view.ui.push((r, Hit::Set(format!("sift\t{i}"))));
            bx += r.2 + 4;
        }
        let n = self.view.found.1.len();
        if !all.is_empty() { let bw = width(Face::Medium, 13.0, "Clear…") as i32 + 30; let mut hits = vec![]; self.button(c, &mut hits, x + w - 18 - bw, y + 62, "Clear…", "sure\tClear the Whole Record\tf-forget".into(), 0); self.view.ui.extend(hits); }
        let t = if n == all.len() { format!("{n}") } else { format!("{n} of {}", all.len()) };
        c.text((x + w - 100) as f32 - width(Face::Mono, 12.0, &t), y + 82, Face::Mono, 12.0, SOFT, 230, &t);
        c.round(x + 18, y + 100, w - 36, 1, 0, WHITE, 34);
        let (top, end) = (y + 106, y + h - 12);
        const ROW: i32 = 27;
        let body = |t: &crate::agent::Trace| -> Vec<String> {
            let mut v = vec![];
            for l in if t.what.contains('\n') || width(Face::Text, 13.0, &t.what) > (w - 320) as f32 { t.what.lines().collect::<Vec<_>>() } else { vec![] }.into_iter().chain(t.more.lines()) { v.extend(wrap(Face::Mono, 12.0, &l.replace('\t', "    "), (w - 110) as f32)); if v.len() > 60 { v.push("…".into()); break } }
            v
        };
        let open = self.view.open;
        let more: Vec<String> = open.and_then(|n| all.iter().find(|t| t.n == n)).map_or(vec![], body);
        let long = self.view.found.1.len() as i32 * ROW + if more.is_empty() { 0 } else { more.len() as i32 * 17 + 14 };
        self.view.roll = self.view.roll.clamp(0, (long - (end - top)).max(0));
        let mut ty = top - self.view.roll;
        let today = clock(c"%F");
        let mut hits = vec![];
        for i in &self.view.found.1 {
            let t = &all[*i];
            let on = open == Some(t.n);
            if ty >= end { break }
            if ty + ROW > top {
                let r = (x + 12, ty.max(top), w - 24, (ty + ROW).min(end) - ty.max(top));
                if ty >= top - 2 && ty + 19 < end {
                    if on || self.on(r) { c.round(x + 12, ty, w - 24, ROW, 7, WHITE, if on { 30 } else { 16 }); }
                    let day = clock_at(t.at as i64, c"%F");
                    c.text((x + 22) as f32, ty + 18, Face::Mono, 11.5, SOFT, 215, &if day == today { clock_at(t.at as i64, c"%H:%M:%S") } else { clock_at(t.at as i64, c"%e %b %H:%M") });
                    let k = self.actors.get(&t.who).map_or(if t.who == "You" { WHITE } else { 0x7aa2ff }, |a| a.color);
                    c.round(x + 114, ty + 10, 7, 7, 3, k, 255);
                    c.text((x + 128) as f32, ty + 18, Face::Medium, 13.0, k, 255, &fit(Face::Medium, 13.0, &t.who, 76.0));
                    c.text((x + 208) as f32, ty + 18, Face::Text, 12.0, match t.kind.as_str() { "failed" => 0xff5470, "done" => 0x9df35e, "thought" => 0xb18cff, "stopped" => 0xffc247, _ => SOFT }, 255, &t.kind);
                    let took = if t.ms >= 1000 { format!("{:.1} s", t.ms as f32 / 1000.0) } else if t.ms > 0 { format!("{} ms", t.ms) } else { String::new() };
                    let took = if on && !t.on.is_empty() { format!("{}  {took}", t.on) } else { took };
                    c.text((x + w - 24) as f32 - width(Face::Mono, 11.5, &took), ty + 18, Face::Mono, 11.5, SOFT, 200, &took);
                    c.text((x + 270) as f32, ty + 18, Face::Text, 13.0, WHITE, if t.kind == "thought" { 205 } else { 245 }, &fit(Face::Text, 13.0, t.what.lines().next().unwrap_or(""), (w - 360) as f32));
                }
                hits.push((r, Hit::Set(format!("trace\t{}", t.n))));
            }
            ty += ROW;
            if on && !more.is_empty() {
                ty += 4;
                for l in &more { if ty >= top - 2 && ty + 16 < end { c.text((x + 50) as f32, ty + 13, Face::Mono, 12.0, 0xc8cee4, 235, l); } ty += 17; }
                ty += 10;
            }
        }
        if n == 0 { c.text((x + 24) as f32, top + 26, Face::Text, 14.0, SOFT, 235, if all.is_empty() { "Nothing yet. Whatever agents decide and do is kept here." } else { "Nothing like that on record." }); }
        drop(all);
        self.view.ui.extend(hits);
    }
    /// The link to a first agent, ending at a point: to the first start if there is nothing to think with yet.
    pub fn create(&self, (right, y): (i32, i32), size: f32, c: &mut Canvas) -> (Rect, Hit) {
        let t = "Create one now";
        let w = width(Face::Medium, size, t) as i32;
        let r = (right - w - 6, y - size as i32 - 5, w + 12, size as i32 + 14);
        let k = if self.on(r) { 0x9fbcff } else { WHITE };
        c.text((right - w) as f32, y, Face::Medium, size, k, 255, t);
        c.round(right - w, y + 4, w, 1, 0, k, 170);
        (r, if self.hub.sources.lock().unwrap().iter().any(|s| s.ready()) { Hit::Set("f-new\tagent".into()) } else { Hit::Set("f-hello".into()) })
    }
}
