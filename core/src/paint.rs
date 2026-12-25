//! Drawing, by the CPU, on premultiplied ARGB pixels.
use crate::words::tr;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont, VariableFont};
use std::collections::HashMap;
use std::{os::fd::AsRawFd, sync::{LazyLock, Mutex}};

/// `clip` is what is drawn on: from x and y, up to x and y. The rest stays as it is.
pub struct Canvas { pub w: i32, pub h: i32, pub px: Vec<u32>, pub clip: Area }
/// A piece of the screen by its corners: x, y, and the x and y just past it.
pub type Area = (i32, i32, i32, i32);
/// The smallest piece that holds both.
pub fn both(a: Option<Area>, b: Area) -> Option<Area> { Some(a.map_or(b, |a| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))) }
/// Pixels of an app's buffer.
pub struct Pic<'a> { pub px: &'a [u8], pub w: i32, pub h: i32, pub stride: i32, pub opaque: bool }

/// The colours apps are themed with. Exactly these turn to glass: (colour, how much of it stays).
const GLASS: [(u32, u32); 2] = [(0xff12141c, 188), (0xff1b1e29, 206)];

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face { Text, Medium, Bold, Thin, Mono }
struct Glyph { x: i32, y: i32, w: i32, a: Vec<u8> }
struct Fonts { faces: [FontRef<'static>; 5], glyphs: HashMap<(Face, char, u32, u8), Glyph> }
static FONTS: LazyLock<Mutex<Fonts>> = LazyLock::new(|| {
    // Mapped, so that the weights share one file and none of it is a copy.
    let map = |p: &str| -> &'static [u8] {
        let f = std::fs::File::open(p).unwrap_or_else(|e| panic!("{p}: {e}")); let n = f.metadata().map_or(0, |m| m.len() as usize);
        unsafe { let m = libc::mmap(std::ptr::null_mut(), n, libc::PROT_READ, libc::MAP_PRIVATE, f.as_raw_fd(), 0); assert!(m != libc::MAP_FAILED, "{p} cannot be mapped"); std::slice::from_raw_parts(m.cast(), n) }
    };
    let load = |b, w: f32| { let mut f = FontRef::try_from_slice(b).expect("a font"); f.set_variation(b"wght", w); f };
    let (inter, mono) = (map("/usr/share/fonts/truetype/inter-vf/InterVariable.ttf"), map("/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf"));
    Mutex::new(Fonts { faces: [load(inter, 430.0), load(inter, 560.0), load(inter, 680.0), load(inter, 200.0), load(mono, 420.0)], glyphs: HashMap::new() })
});
fn scale(f: &FontRef, size: f32) -> PxScale { PxScale::from(size * f.height_unscaled() / f.units_per_em().unwrap_or(1000.0)) }

pub fn over(d: u32, s: u32) -> u32 {
    let a = s >> 24;
    if a == 255 { return s }
    if a == 0 { return d }
    s.wrapping_add(times(d, 255 - a))
}
/// The same without a branch: for whole rows.
fn on(d: u32, s: u32) -> u32 { let k = 255 - (s >> 24); s.wrapping_add(times(d, k + (k >> 7))) }
/// Every channel times k/255.
pub fn times(c: u32, k: u32) -> u32 {
    let rb = (((c & 0xff00ff) * k + 0x800080) >> 8) & 0xff00ff;
    let ag = (((c >> 8) & 0xff00ff) * k + 0x800080) & 0xff00ff00;
    rb | ag
}
/// Colour c at strength a (0 to 255), premultiplied.
pub fn ink(c: u32, a: u32) -> u32 { times(0xff000000 | c, a + (a >> 7).min(1) * (a < 255) as u32) }
fn add(d: u32, c: u32, k: u32) -> u32 {
    let f = |s: u32| ((d >> s & 255) + ((c >> s & 255) * k >> 8)).min(255) << s;
    0xff000000 | f(16) | f(8) | f(0)
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Canvas { Self::of(w, h, vec![0; (w.max(1) * h.max(1)) as usize]) }
    fn of(w: i32, h: i32, px: Vec<u32>) -> Canvas { Canvas { w, h, px, clip: (0, 0, w, h) } }
    /// Draw only here from now on; None is everywhere.
    pub fn only(&mut self, a: Option<Area>) { let f = (0, 0, self.w, self.h); self.clip = a.map_or(f, |a| (a.0.clamp(0, f.2), a.1.clamp(0, f.3), a.2.clamp(0, f.2), a.3.clamp(0, f.3))); }
    /// Every pixel anew: f gets where it is and what is there.
    pub fn each(&mut self, f: impl Fn(usize, u32) -> u32) { let c = self.clip; for y in c.1..c.3 { for i in (y * self.w + c.0) as usize..(y * self.w + c.2.max(c.0)) as usize { self.px[i] = f(i, self.px[i]); } } }
    /// The same as another of this size.
    pub fn copy(&mut self, p: &Canvas) { let c = self.clip; for y in c.1..c.3 { let r = (y * self.w + c.0) as usize..(y * self.w + c.2.max(c.0)) as usize; self.px[r.clone()].copy_from_slice(&p.px[r]); } }
    /// A picture file: PNG, JPEG or WebP.
    pub fn open(path: &str) -> Option<Canvas> {
        let i = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?.into_rgba8();
        let px = i.pixels().map(|p| { let [r, g, b, a] = p.0; let c = times(0xff000000 | (r as u32) << 16 | (g as u32) << 8 | b as u32, a as u32); (c & 0xffffff) | (a as u32) << 24 }).collect();
        Some(Canvas::of(i.width() as i32, i.height() as i32, px))
    }
    pub fn from_ppm(b: &[u8]) -> Option<Canvas> {
        let i = b.windows(5).position(|w| w == b" 255\n")? + 5;
        let mut n = std::str::from_utf8(&b[..i]).ok()?.split_whitespace().skip(1).map_while(|n| n.parse().ok());
        Some(Self::of(n.next()?, n.next()?, b[i..].chunks_exact(3).map(|p| 0xff000000 | (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32).collect()))
    }
    pub fn png(&self) -> Vec<u8> {
        use image::ImageEncoder;
        // Colours are stored already multiplied by their strength; files want them whole.
        let b: Vec<u8> = self.px.iter().flat_map(|p| { let a = p >> 24; let f = |s: u32| ((p >> s & 255) * 255 / a.max(1)).min(255) as u8; [f(16), f(8), f(0), a as u8] }).collect();
        let mut o = vec![];
        let _ = image::codecs::png::PngEncoder::new(&mut o).write_image(&b, self.w as u32, self.h as u32, image::ExtendedColorType::Rgba8);
        o
    }
    /// The middle of the picture, as large as fills w by h.
    pub fn filling(&self, w: i32, h: i32) -> Canvas {
        let (kw, kh) = if self.w * h > self.h * w { (self.h * w / h, self.h) } else { (self.w, self.w * h / w) };
        let c = if (kw, kh) == (self.w, self.h) { self.sized(w, h) } else { self.cut((self.w - kw) / 2, (self.h - kh) / 2, kw.max(1), kh.max(1)).sized(w, h) };
        Canvas { px: c.px.iter().map(|p| crate::paint::over(0xff101218, *p) | 0xff000000).collect(), ..c }
    }
    pub fn pic(&self) -> Pic<'_> { Pic { px: unsafe { std::slice::from_raw_parts(self.px.as_ptr().cast(), self.px.len() * 4) }, w: self.w, h: self.h, stride: self.w * 4, opaque: false } }
    /// The same picture at another size.
    pub fn sized(&self, w: i32, h: i32) -> Canvas {
        let mut c = Canvas::new(w, h);
        let (kx, ky) = (self.w as f32 / w as f32, self.h as f32 / h as f32);
        let n = kx.max(ky).ceil().clamp(4.0, 8.0) as i32;
        for y in 0..h { for x in 0..w {
            let mut s = [0u32; 4];
            for j in 0..n { for i in 0..n {
                let (sx, sy) = (((x as f32 + (i as f32 + 0.5) / n as f32) * kx) as i32, ((y as f32 + (j as f32 + 0.5) / n as f32) * ky) as i32);
                let p = self.px[(sy.min(self.h - 1) * self.w + sx.min(self.w - 1)) as usize];
                for (k, v) in s.iter_mut().enumerate() { *v += p >> (k * 8) & 255; }
            } }
            c.px[(y * w + x) as usize] = s.iter().enumerate().map(|(k, v)| (v / (n * n) as u32) << (k * 8)).sum();
        } }
        c
    }
    /// A soft copy, for glass: three box blurs each way at a quarter of the size. It stays at half, which nobody can see; `behind` reads it.
    pub fn blurred(&self, r: i32) -> Canvas {
        let mut s = self.sized(self.w / 4, self.h / 4);
        for pass in 0..6 {
            let (n, m, step, line) = if pass % 2 == 0 { (s.w, s.h, 1, s.w) } else { (s.h, s.w, s.w, 1) };
            let src = s.px.clone();
            for l in 0..m {
                let at = |i: i32| src[(l * line + i.clamp(0, n - 1) * step) as usize];
                let mut sum = [0i32; 3];
                for i in -r..=r { for (k, v) in sum.iter_mut().enumerate() { *v += (at(i) >> (k * 8) & 255) as i32; } }
                for i in 0..n {
                    s.px[(l * line + i * step) as usize] = 0xff000000 | sum.iter().enumerate().map(|(k, v)| ((v / (2 * r + 1)) as u32) << (k * 8)).sum::<u32>();
                    let (a, b) = (at(i + r + 1), at(i - r));
                    for (k, v) in sum.iter_mut().enumerate() { *v += (a >> (k * 8) & 255) as i32 - (b >> (k * 8) & 255) as i32; }
                }
            }
        }
        // Back up smoothly.
        let mut c = Canvas::new((self.w + 1) / 2, (self.h + 1) / 2);
        for y in 0..c.h { for x in 0..c.w {
            let (fx, fy) = ((x * 128).min((s.w - 2) * 256), (y * 128).min((s.h - 2) * 256));
            let (i, u, v) = (((fy >> 8) * s.w + (fx >> 8)) as usize, (fx & 255) as u32, (fy & 255) as u32);
            let (p, q) = (s.px[i], s.px[i + 1]); let (t, z) = (s.px[i + s.w as usize], s.px[i + s.w as usize + 1]);
            let f = |k: u32| { let g = |c: u32| c >> k & 255; ((g(p) * (256 - u) + g(q) * u) * (256 - v) + (g(t) * (256 - u) + g(z) * u) * v) >> 16 };
            c.px[(y * c.w + x) as usize] = 0xff000000 | f(16) << 16 | f(8) << 8 | f(0);
        } }
        c
    }

    /// Of a soft copy: what is behind this point of the screen.
    pub fn behind(&self, x: i32, y: i32) -> u32 { self.px[((y >> 1) * self.w + (x >> 1)) as usize] }
    /// The same for part of a row. Each point of a soft copy is two wide.
    fn row_behind(&self, y: i32, x0: i32, x1: i32, to: &mut Vec<u32>) {
        to.clear(); if x0 >= x1 { return }
        let from = &self.px[((y >> 1) * self.w) as usize..][(x0 >> 1) as usize..=(x1 - 1 >> 1) as usize];
        if x0 & 1 == 1 { to.push(from[0]); }
        to.extend(from[(x0 & 1) as usize..].iter().flat_map(|c| [*c, *c])); to.truncate((x1 - x0) as usize);
    }
    fn dot(&mut self, x: i32, y: i32, c: u32) { let k = self.clip; if x >= k.0 && y >= k.1 && x < k.2 && y < k.3 { let d = &mut self.px[(y * self.w + x) as usize]; *d = over(*d, c); } }

    /// Rows of a rounded rectangle: calls f(y, x0, x1) for whole pixels and g(x, y, coverage) for the edge ones.
    fn rows(x: i32, y: i32, w: i32, h: i32, r: i32, mut f: impl FnMut(i32, i32, i32), mut g: impl FnMut(i32, i32, u32)) {
        let r = r.min(w / 2).min(h / 2);
        for j in 0..h {
            let e = if j < r { r - j } else if j >= h - r { j - (h - r) + 1 } else { 0 };
            if e == 0 { f(y + j, x, x + w); continue }
            let mut inset = 0;
            for i in 0..r {
                let (dx, dy) = (r as f32 - i as f32 - 0.5, e as f32 - 0.5);
                let a = ((r as f32 - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0) * 255.0) as u32;
                if a < 255 { inset = i + 1; if a > 0 { g(x + i, y + j, a); g(x + w - 1 - i, y + j, a); } } else { break }
            }
            f(y + j, x + inset, x + w - inset);
        }
    }
    pub fn round(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32, a: u32) {
        let s = ink(c, a);
        let me = std::cell::RefCell::new(self);
        Self::rows(x, y, w, h, r, |y, x0, x1| {
            let me = &mut **me.borrow_mut();
            let k = me.clip;
            if y < k.1 || y >= k.3 { return }
            for d in &mut me.px[(y * me.w + x0.clamp(k.0, k.2)) as usize..(y * me.w + x1.clamp(k.0, k.2)) as usize] { *d = over(*d, s); }
        }, |x, y, k| me.borrow_mut().dot(x, y, times(s, k)));
    }
    /// A sheet of dark glass over the wallpaper, with a light upper edge.
    pub fn glass(&mut self, soft: &Canvas, x: i32, y: i32, w: i32, h: i32, r: i32, tint: u32, k: u32, a: u32) {
        let me = std::cell::RefCell::new((self, vec![]));
        let t = ink(tint, k);
        Self::rows(x, y, w, h, r, |y, x0, x1| {
            let (me, row) = &mut *me.borrow_mut();
            let k = me.clip;
            if y < k.1 || y >= k.3 { return }
            let (x0, x1) = (x0.max(k.0), x1.min(k.2)); if x0 >= x1 { return }
            soft.row_behind(y, x0, x1, row);
            let to = &mut me.px[(y * me.w + x0) as usize..(y * me.w + x1) as usize];
            if a >= 255 { for (d, b) in to.iter_mut().zip(&*row) { *d = on(*b, t); } } else { for (d, b) in to.iter_mut().zip(&*row) { *d = on(*d, times(on(*b, t), a)); } }
        }, |x, y, c| { let me = &mut me.borrow_mut().0; let k = me.clip; if x >= k.0 && y >= k.1 && x < k.2 && y < k.3 { me.dot(x, y, times(on(soft.behind(x, y), t), c * a / 255)) } });
    }
    /// A hairline around a rounded rectangle, brighter at the top.
    pub fn rim(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32, a: u32) {
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        for j in 0..h {
            let k = a * (h * 2 - j) as u32 / (h * 2) as u32;
            let edge = j < r || j >= h - r;
            for i in (0..if edge { r.max(1) } else { 1 }).chain(if edge { w - r.max(1) } else { w - 1 }..w) {
                let (dx, dy) = ((i as f32 + 0.5 - cx).abs() - (cx - r as f32), (j as f32 + 0.5 - cy).abs() - (cy - r as f32));
                let d = if dx > 0.0 && dy > 0.0 { (dx * dx + dy * dy).sqrt() } else { dx.max(dy) } - r as f32 + 0.5;
                let v = (1.0 - d.abs()).clamp(0.0, 1.0);
                if v > 0.0 { self.dot(x + i, y + j, ink(c, (k as f32 * v) as u32)); }
            }
            if j == 0 || j == h - 1 { for i in r.max(1)..w - r.max(1) { self.dot(x + i, y + j, ink(c, k)); } }
        }
    }
    /// What lies around a window: its shadow, and the light of everyone near its edge, which mixes.
    pub fn halo(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, dark: u32, lights: &[(f32, f32, u32, f32)]) {
        const G: i32 = 34;
        // How much stays and how much light falls, at this distance from the edge.
        let fall: Vec<(u32, f32)> = (0..=G * 4).map(|i| { let d = i as f32 / 4.0; let end = (1.0 - d / G as f32).max(0.0); ((255.0 - dark as f32 * end * end) as u32, if d < 1.5 { 1.0 } else { 0.42 * (-d / 9.0).exp() * end }) }).collect();
        let most = lights.iter().fold(0.0f32, |m, l| m.max(l.3));
        let (n, k) = (w + 2 * G, self.clip);
        // One row of it. Beside the straight part of the window all rows are the same.
        let (mut stays, mut falls, mut same) = (vec![256u32; n as usize], vec![0.0f32; n as usize], false);
        for j in (y - G).max(k.1)..(y + h + G).min(k.3) {
            let inside = j >= y + r && j < y + h - r;
            if !(inside && same) {
                let dy = (j as f32 + 0.5 - y as f32 - h as f32 / 2.0).abs() - (h as f32 / 2.0 - r as f32);
                let at = |i: i32| {
                    let dx = ((i - G) as f32 + 0.5 - w as f32 / 2.0).abs() - (w as f32 / 2.0 - r as f32);
                    let d = if dx > 0.0 && dy > 0.0 { (dx * dx + dy * dy).sqrt() } else { dx.max(dy) } - r as f32;
                    if d > -0.5 && d < G as f32 { fall[(d.max(0.0) * 4.0) as usize] } else { (256, 0.0) }
                };
                let side = (G + r).min(n / 2);
                for i in (0..side).chain(n - side..n) { let (a, b) = at(i); (stays[i as usize], falls[i as usize]) = (a, b); }
                let (a, b) = if inside { (256, 0.0) } else { at(n / 2) };
                stays[side as usize..(n - side) as usize].fill(a); falls[side as usize..(n - side) as usize].fill(b);
                same = inside;
            }
            // Not what the window covers.
            let hole = if inside { (x, x + w) } else if j >= y && j < y + h { (x + r, x + w - r) } else { (x, x) };
            for (from, to) in [(x - G, hole.0), (hole.1, x + w + G)] {
                let (from, to) = (from.max(k.0), to.min(k.2)); if from >= to { continue }
                let (px, own) = (&mut self.px[(j * self.w + from) as usize..(j * self.w + to) as usize], (from - x + G) as usize..(to - x + G) as usize);
                for (p, s) in px.iter_mut().zip(&stays[own.clone()]) { *p = times(*p, *s) | 0xff000000; }
                if most < 0.01 { continue }
                let (mut at, mut top, mut mix) = (i32::MIN, 0.0f32, 0);
                for ((p, li), i) in px.iter_mut().zip(&falls[own]).zip(from..) { if li * most > 0.01 {
                    // The nearest agent wins, neighbours blend; together they never burn out to white. It changes slowly, so once for four pixels.
                    if at != i & !3 {
                        at = i & !3; top = 0.0;
                        let (mut sum, mut rgb) = (0.0, [0.0f32; 3]);
                        for (lx, ly, c, s) in lights {
                            let (ax, ay) = (at as f32 - lx, j as f32 - ly);
                            let near = 1.0 / (1.0 + (ax * ax + ay * ay) / 60000.0);
                            let w = s * near * near;
                            (sum, top) = (sum + w, top.max(s * near));
                            for (k, v) in rgb.iter_mut().enumerate() { *v += (c >> (k * 8) & 255) as f32 * w; }
                        }
                        let f = |k: usize| ((rgb[k] / sum) as u32) << (k * 8); mix = f(0) | f(1) | f(2);
                    }
                    if li * top > 0.01 { *p = add(*p, mix, (li * top * 256.0) as u32); }
                } }
            }
        }
    }
    /// A window's picture. Themed backgrounds become glass over the wallpaper; `dim` darkens; the corners are round.
    pub fn window(&mut self, soft: &Canvas, p: &Canvas, x: i32, y: i32, r: i32, dim: u32, a: u32) {
        let me = std::cell::RefCell::new((self, vec![]));
        // Without a branch, so that many pixels are done at once.
        let shade = |s: u32, b: u32| { let s = times(s, if s == GLASS[0].0 { GLASS[0].1 } else if s == GLASS[1].0 { GLASS[1].1 } else { 256 }); on(b, s) };
        let fade = |o: u32| { let o = if dim < 255 { times(o, dim) | 0xff000000 } else { o }; if a < 255 { times(o, a) } else { o } };
        Self::rows(x, y, p.w, p.h, r, |yy, x0, x1| {
            let (me, row) = &mut *me.borrow_mut();
            let k = me.clip;
            if yy < k.1 || yy >= k.3 { return }
            let (x0, x1) = (x0.max(k.0), x1.min(k.2)); if x0 >= x1 { return }
            soft.row_behind(yy, x0, x1, row);
            let from = &p.px[((yy - y) * p.w + x0 - x) as usize..][..(x1 - x0) as usize];
            for (b, s) in row.iter_mut().zip(from) { *b = shade(*s, *b); }
            let to = &mut me.px[(yy * me.w + x0) as usize..(yy * me.w + x1) as usize];
            if dim >= 255 && a >= 255 { to.copy_from_slice(row); } else { for (d, s) in to.iter_mut().zip(&*row) { *d = on(*d, fade(*s)); } }
        }, |xx, yy, k| {
            let me = &mut me.borrow_mut().0;
            let c = me.clip;
            if xx < c.0 || yy < c.1 || xx >= c.2 || yy >= c.3 { return }
            let s = fade(shade(p.px[((yy - y) * p.w + xx - x) as usize], soft.behind(xx, yy))); me.dot(xx, yy, times(s, k));
        });
    }

    /// A copy of a piece of the picture, and putting one back with round corners.
    pub fn cut(&self, x: i32, y: i32, w: i32, h: i32) -> Canvas {
        let mut c = Canvas::new(w, h);
        for j in 0..h { let (a, b) = ((j * w) as usize, ((y + j) * self.w + x) as usize); c.px[a..a + w as usize].copy_from_slice(&self.px[b..b + w as usize]); }
        c
    }
    /// Another picture, with round corners. Without `edge` the half pixels of those are left alone.
    pub fn stamp(&mut self, p: &Canvas, x: i32, y: i32, r: i32, edge: bool) {
        let me = std::cell::RefCell::new(self);
        Self::rows(x, y, p.w, p.h, r, |yy, x0, x1| {
            let me = &mut **me.borrow_mut();
            let k = me.clip;
            let (x0, x1) = (x0.max(k.0), x1.min(k.2));
            if yy < k.1 || yy >= k.3 || x0 >= x1 { return }
            let (a, b, n) = ((yy * me.w + x0) as usize, ((yy - y) * p.w + x0 - x) as usize, (x1 - x0) as usize);
            me.px[a..a + n].copy_from_slice(&p.px[b..b + n]);
        }, |xx, yy, k| if edge { me.borrow_mut().dot(xx, yy, times(p.px[((yy - y) * p.w + xx - x) as usize], k)) });
    }

    /// Text with its baseline at y; returns where it ended.
    pub fn text(&mut self, x: f32, y: i32, face: Face, size: f32, c: u32, a: u32, s: &str) -> f32 { self.raw(x, y, face, size, c, a, &tr(s)) }
    /// The same, but not put into the person's language: what somebody typed.
    pub fn raw(&mut self, x: f32, y: i32, face: Face, size: f32, c: u32, a: u32, s: &str) -> f32 {
        let mut fonts = FONTS.lock().unwrap();
        let Fonts { faces, glyphs } = &mut *fonts;
        let f = &faces[face as usize];
        let sc = scale(f, size);
        let (sf, mut x, mut prev) = (f.as_scaled(sc), x, None);
        for ch in s.chars() {
            let id = f.glyph_id(ch);
            if let Some(p) = prev { x += sf.kern(p, id); }
            let q = ((x.fract() + 1.0).fract() * 4.0) as u8;
            let g = glyphs.entry((face, ch, (size * 4.0) as u32, q)).or_insert_with(|| {
                let Some(o) = f.outline_glyph(id.with_scale_and_position(sc, ab_glyph::point(q as f32 / 4.0, 0.0))) else { return Glyph { x: 0, y: 0, w: 0, a: vec![] } };
                let b = o.px_bounds();
                let (w, h) = (b.width() as i32, b.height() as i32);
                let mut v = vec![0; (w * h) as usize];
                o.draw(|x, y, k| if let Some(p) = v.get_mut((y as i32 * w + x as i32) as usize) { *p = (k.clamp(0.0, 1.0) * 255.0) as u8 });
                Glyph { x: b.min.x as i32, y: b.min.y as i32, w, a: v }
            });
            let (gx, gy, clip) = (x.floor() as i32 + g.x, y + g.y, self.clip);
            if gx < clip.2 && gx + g.w > clip.0 && gy < clip.3 && y + size as i32 > clip.1 { for (i, k) in g.a.iter().enumerate().filter(|(_, k)| **k > 0) { self.dot(gx + i as i32 % g.w, gy + i as i32 / g.w, ink(c, *k as u32 * a / 255)); } }
            x += sf.h_advance(id);
            prev = Some(id);
        }
        x
    }
    /// Draw an app's pixels at x,y; `scale` ≤ 1 shrinks them.
    pub fn draw(&mut self, p: &Pic, x: i32, y: i32, scale: f32) {
        let scale = scale.min(1.0);
        let solid = if p.opaque { 0xff000000 } else { 0 };
        let at = |sx: i32, sy: i32| { let i = (sy * p.stride + sx * 4) as usize; u32::from_ne_bytes([p.px[i], p.px[i + 1], p.px[i + 2], p.px[i + 3]]) | solid };
        let (w, h) = ((p.w as f32 * scale).round() as i32, (p.h as f32 * scale).round() as i32);
        let step = 1.0 / scale;
        let k = self.clip;
        for dy in y.max(k.1)..(y + h).min(k.3) {
            let row = (dy * self.w) as usize;
            for dx in x.max(k.0)..(x + w).min(k.2) {
                let s = if scale >= 1.0 { at(dx - x, dy - y) } else {
                    // The average of what this pixel covers. Flat areas keep their exact colour, which glass depends on.
                    let (fx, fy) = ((dx - x) as f32 * step, (dy - y) as f32 * step);
                    let (x0, y0) = (fx as i32, fy as i32);
                    let (x1, y1) = (((fx + step * 0.5) as i32).min(p.w - 1), ((fy + step * 0.5) as i32).min(p.h - 1));
                    let q = [at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1)];
                    if q[0] == q[1] && q[0] == q[2] && q[0] == q[3] { q[0] } else {
                        let rb: u32 = q.iter().map(|c| (c & 0xff00ff) >> 2 & 0x3f003f).sum(); let ag: u32 = q.iter().map(|c| (c >> 8 & 0xff00ff) >> 2 & 0x3f003f).sum();
                        rb + 0x020002 | ag << 8 | solid
                    }
                };
                let d = &mut self.px[row + dx as usize];
                *d = over(*d, s);
            }
        }
    }
    pub fn image(&mut self, p: &Canvas, x: i32, y: i32, a: u32) {
        for j in 0..p.h { for i in 0..p.w { let s = p.px[(j * p.w + i) as usize]; if s >> 24 > 0 { self.dot(x + i, y + j, if a < 255 { times(s, a) } else { s }); } } }
    }
    /// A filled shape given by its corners, with smooth edges.
    pub fn shape(&mut self, pts: &[(f32, f32)], c: u32, a: u32) {
        let (lo, hi) = pts.iter().fold(((f32::MAX, f32::MAX), (f32::MIN, f32::MIN)), |(l, h), p| ((l.0.min(p.0), l.1.min(p.1)), (h.0.max(p.0), h.1.max(p.1))));
        for y in lo.1 as i32 - 1..=hi.1 as i32 + 1 { for x in lo.0 as i32 - 1..=hi.0 as i32 + 1 {
            let mut n = 0;
            for s in 0..16 {
                let (px, py) = (x as f32 + (s % 4) as f32 / 4.0 + 0.125, y as f32 + (s / 4) as f32 / 4.0 + 0.125);
                let mut inside = false;
                for (i, p) in pts.iter().enumerate() { let q = pts[(i + 1) % pts.len()]; if (p.1 > py) != (q.1 > py) && px < (q.0 - p.0) * (py - p.1) / (q.1 - p.1) + p.0 { inside = !inside; } }
                n += inside as u32;
            }
            if n > 0 { self.dot(x, y, ink(c, n * a / 16)); }
        } }
    }
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: u32, a: u32) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = (dx * dx + dy * dy).max(0.001);
        for y in y0.min(y1) as i32 - 3..=y0.max(y1) as i32 + 3 { for x in x0.min(x1) as i32 - 3..=x0.max(x1) as i32 + 3 {
            let (px, py) = (x as f32 + 0.5 - x0, y as f32 + 0.5 - y0);
            let t = ((px * dx + py * dy) / len).clamp(0.0, 1.0);
            let d = ((px - dx * t).powi(2) + (py - dy * t).powi(2)).sqrt();
            let k = (w / 2.0 + 0.5 - d).clamp(0.0, 1.0);
            if k > 0.0 { self.dot(x, y, ink(c, (k * a as f32) as u32)); }
        } }
    }
    /// A streak of light between two points, brighter towards the second.
    pub fn streak(&mut self, p: (f32, f32), q: (f32, f32), c: u32, k0: f32, k1: f32) {
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let n = dx.abs().max(dy.abs()).ceil().max(1.0);
        let flat = dx.abs() >= dy.abs();
        for i in 0..n as i32 {
            let t = i as f32 / n;
            let (x, y, k) = (p.0 + dx * t, p.1 + dy * t, k0 + (k1 - k0) * t);
            for o in -7..=7i32 {
                let v = (1.35 - (o as f32).abs()).max(0.0) * 0.9 + 0.20 * (-(o * o) as f32 / 14.0).exp();
                let (gx, gy) = if flat { (x as i32, y as i32 + o) } else { (x as i32 + o, y as i32) };
                self.dot(gx, gy, ink(c, (v * k * 255.0).min(255.0) as u32));
            }
        }
    }
    /// A mouse arrow with its tip at x,y.
    pub fn arrow(&mut self, x: f32, y: f32, c: u32, a: u32) {
        let s = |g: f32| [(0.0, 0.0), (0.0, 17.5), (4.4, 13.6), (7.6, 20.4), (10.6, 19.0), (7.5, 12.5), (13.2, 12.2)].map(|(u, v): (f32, f32)| { let (dx, dy) = (u - 5.0, v - 10.0); let l = (dx * dx + dy * dy).sqrt(); (x + u + dx / l * g, y + v + dy / l * g) });
        self.shape(&s(3.0), 0x000000, a * 70 / 255);
        self.shape(&s(1.4), 0x0b0c12, a);
        self.shape(&s(0.0), c, a);
    }
    /// A ring of water: the wallpaper bends where it passes. `cover` is where windows will hide it.
    pub fn ripple(&mut self, wall: &Canvas, cover: &[(i32, i32, i32, i32)], cx: f32, cy: f32, r: f32, k: f32, c: u32) {
        const B: f32 = 26.0;
        // Across the ring: how far it pushes, and how it catches the light.
        let wave: Vec<(f32, f32, f32)> = (0..=208).map(|i| { let u = i as f32 / 104.0 - 1.0; let e = (1.0 - u * u).powi(2) * k; ((u * 4.2).sin() * 15.0 * e, (u * 4.2).cos() * e, e) }).collect();
        let k0 = self.clip;
        for y in ((cy - r - B) as i32).max(k0.1)..((cy + r + B) as i32 + 1).min(k0.3) {
            let dy = y as f32 - cy;
            let out = ((r + B).powi(2) - dy * dy).max(0.0).sqrt();
            let hole = ((r - B).max(0.0).powi(2) - dy * dy).max(0.0).sqrt();
            for (from, to) in if hole > 0.0 { [(cx - out, cx - hole), (cx + hole, cx + out)] } else { [(cx - out, cx + out), (0.0, 0.0)] } {
                let (mut x, to) = ((from as i32).max(k0.0), (to as i32).min(k0.2));
                while x < to {
                    if let Some(w) = cover.iter().find(|w| x >= w.0 && x < w.0 + w.2 && y >= w.1 && y < w.1 + w.3) { x = w.0 + w.2; continue }
                    // A run of open pixels.
                    let end = cover.iter().filter(|w| w.0 > x && y >= w.1 && y < w.1 + w.3).map(|w| w.0).min().unwrap_or(to).min(to);
                    for x in x..end {
                        let dx = x as f32 - cx;
                        let d = (dx * dx + dy * dy).sqrt().max(1.0);
                        let Some((push, cos, e)) = wave.get(((d - r + B) * 4.0) as usize) else { continue };
                        let (sx, sy) = (((x as f32 - dx / d * push) as i32).clamp(0, self.w - 1), ((y as f32 - dy / d * push) as i32).clamp(0, self.h - 1));
                        // Light catches the side of the wave that faces up and left.
                        let lit = (-(dx + dy) / d * cos).max(0.0);
                        self.px[(y * self.w + x) as usize] = add(wall.px[(sy * self.w + sx) as usize], c, ((lit * 0.55 + e * 0.13) * 256.0) as u32);
                    }
                    x = end;
                }
            }
        }
    }
    pub fn ppm(&self) -> Vec<u8> {
        let mut v = format!("P6 {} {} 255\n", self.w, self.h).into_bytes();
        v.extend(self.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        v
    }
}
pub fn width(face: Face, size: f32, s: &str) -> f32 { wide(face, size, &tr(s)) }
pub fn wide(face: Face, size: f32, s: &str) -> f32 {
    let fonts = FONTS.lock().unwrap();
    let f = &fonts.faces[face as usize];
    let sf = f.as_scaled(scale(f, size));
    s.chars().map(|c| sf.h_advance(f.glyph_id(c))).sum()
}
/// A text as lines that fit.
pub fn wrap(face: Face, size: f32, s: &str, w: f32) -> Vec<String> { lines(face, size, &tr(s), w) }
pub fn lines(face: Face, size: f32, s: &str, w: f32) -> Vec<String> {
    let mut out = vec![];
    for l in s.lines() {
        let mut cur = String::new();
        for word in l.split_inclusive(' ') {
            if !cur.is_empty() && wide(face, size, &cur) + wide(face, size, word.trim_end()) > w { out.push(std::mem::take(&mut cur)); }
            cur.push_str(word);
            // A word longer than the line, such as an address.
            while wide(face, size, cur.trim_end()) > w {
                let mut n = cur.chars().count() - 1;
                while n > 1 && wide(face, size, &cur.chars().take(n).collect::<String>()) > w { n -= 1; }
                let rest = cur.chars().skip(n).collect(); out.push(cur.chars().take(n).collect()); cur = rest;
            }
        }
        out.push(cur);
    }
    out
}
/// As much of a text as fits.
pub fn fit(face: Face, size: f32, s: &str, w: f32) -> String {
    let s = &*tr(s);
    if wide(face, size, s) <= w { return s.into() }
    let mut t: String = s.into();
    while !t.is_empty() && wide(face, size, &t) > w - size { t.pop(); }
    t.trim_end().to_string() + "…"
}
