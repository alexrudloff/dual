//! What pages are put together from: buttons, switches, choices, fields and rows.
use crate::paint::lines as lines_of;
use super::*;

pub const BLUE: u32 = 0x3d6bff;
pub const GOOD: u32 = 0x9df35e;
pub const BAD: u32 = 0xff5470;

pub type Hits = Vec<(Rect, Hit)>;
pub fn hit(a: String) -> Hit { Hit::Set(a) }

impl State {
    /// `kind`: 0 plain, 1 the main one, 2 takes something away. Returns its width.
    pub fn button(&self, c: &mut Canvas, hits: &mut Hits, x: i32, y: i32, t: &str, act: String, kind: u8) -> i32 {
        let r = (x, y, width(Face::Medium, 13.0, t) as i32 + 30, 32);
        let on = self.on(r);
        match kind { 1 => c.round(r.0, r.1, r.2, r.3, 10, if on { 0x5680ff } else { BLUE }, 255), 2 => c.round(r.0, r.1, r.2, r.3, 10, BAD, if on { 150 } else { 62 }), _ => c.round(r.0, r.1, r.2, r.3, 10, WHITE, if on { 54 } else { 28 }) }
        c.text(x as f32 + 15.0, y + 21, Face::Medium, 13.0, WHITE, 250, t);
        hits.push((r, hit(act))); r.2
    }
    pub fn toggle(&self, c: &mut Canvas, hits: &mut Hits, x: i32, y: i32, on: bool, act: String) {
        let r = (x, y, 40, 23);
        c.round(r.0, r.1, r.2, r.3, 11, if on { BLUE } else { WHITE }, if on { 255 } else { 50 });
        c.round(if on { x + 20 } else { x + 3 }, y + 3, 17, 17, 8, WHITE, 255);
        hits.push(((x - 6, y - 6, 52, 35), hit(act)));
    }
    /// Choices next to each other, over as many lines as they need. Returns the height.
    pub fn chips(&self, c: &mut Canvas, hits: &mut Hits, (x, y, w): (i32, i32, i32), all: &[(String, String, bool)]) -> i32 {
        let (mut bx, mut by) = (x, y);
        for (t, act, on) in all {
            let r = width(Face::Medium, 13.0, t) as i32 + 24;
            if bx + r > x + w && bx > x { bx = x; by += 34; }
            let q = (bx, by, r, 29);
            c.round(q.0, q.1, q.2, q.3, 9, if *on { BLUE } else { WHITE }, if *on { 235 } else if self.on(q) { 46 } else { 22 });
            c.text(bx as f32 + 12.0, by + 19, Face::Medium, 13.0, if *on { WHITE } else { 0xd3d7e6 }, 255, t);
            hits.push((q, hit(act.clone())));
            bx += r + 6;
        }
        by + 29 - y
    }
    /// A place to type, `lines` high at least. Returns the height.
    pub fn field(&self, c: &mut Canvas, hits: &mut Hits, (x, y, w): (i32, i32, i32), v: &str, on: bool, hint: &str, lines: i32, act: String) -> i32 {
        let mut l: Vec<String> = if v.is_empty() { vec![] } else { v.split('\n').flat_map(|p| if p.is_empty() { vec![String::new()] } else { let mut l = lines_of(Face::Text, 14.0, p, (w - 28) as f32); let gone = p.len() - p.trim_end().len(); if let Some(e) = l.last_mut() { *e += &" ".repeat(gone); } l }).collect() };
        if l.len() > 9 { l.drain(..l.len() - 9); }
        let h = lines.max(l.len() as i32) * 20 + 16;
        c.round(x, y, w, h, 10, 0x000000, if on { 110 } else { 70 });
        c.rim(x, y, w, h, 10, if on { 0x7aa2ff } else { WHITE }, if on { 255 } else if self.on((x, y, w, h)) { 80 } else { 40 });
        let (mut ex, mut ey) = (x as f32 + 14.0, y + 8);
        if l.is_empty() { for (i, t) in wrap(Face::Text, 14.0, hint, (w - 28) as f32).iter().take(lines as usize).enumerate() { c.text(ex, y + 23 + i as i32 * 20, Face::Text, 14.0, SOFT, 150, t); } }
        for (i, t) in l.iter().enumerate() { ey = y + 8 + i as i32 * 20; ex = c.raw(x as f32 + 14.0, ey + 15, Face::Text, 14.0, WHITE, 255, t); }
        if on { c.round(ex as i32 + 1, ey, 2, 19, 0, 0x7aa2ff, 255); }
        hits.push(((x, y, w, h), hit(act))); h
    }
    /// What stands on a page: lighter under the mouse, and most of all when it is the one that is open.
    pub fn slab(&self, c: &mut Canvas, q: Rect, on: bool) {
        c.round(q.0, q.1, q.2, q.3, 13, WHITE, if on { 40 } else if self.on(q) { 32 } else { 18 });
        c.rim(q.0, q.1, q.2, q.3, 13, if on { 0x7aa2ff } else { WHITE }, if on { 220 } else { 26 });
    }
    /// Its state, as a light at the left.
    pub fn lamp(&self, c: &mut Canvas, q: Rect, color: u32, a: u32) { c.round(q.0 + 18, q.1 + 17, 9, 9, 4, color, a); }
    /// Where the rows of a list are that fit in here, however far it is scrolled.
    pub fn rows(&mut self, (x, y, w, h): Rect, n: usize) -> Vec<(usize, Rect)> {
        const EACH: i32 = 74;
        self.view.roll = self.view.roll.min((n as i32 * EACH - h).max(0));
        (0..n).map(|i| (i, (x, y + i as i32 * EACH - self.view.roll, w, EACH - 8))).filter(|(_, q)| q.1 >= y - 2 && q.1 + q.3 <= y + h + 4).collect()
    }
}
