//! How it all looks: two wallpapers, windows of glass, and agents as light on them.
use crate::agent::Is;
use crate::apps::{App, Apps};
use crate::paint::{fit, width, wrap, Canvas, Face, Pic};
use crate::{wire, Actor, Desk, Rect, Spot, State, Surf};
use crate::settings::{self, Facts, PAGES};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use wayland_server::Resource;
use std::time::{Duration, Instant};

mod bars; mod holo; mod setup; mod menu; mod panes; mod parts; mod windows;
pub mod form; pub mod staff;

/// Room for the top bar, the strip above a window, and the dock.
pub const TOP: i32 = 52;
/// The agents' desktop has tabs below the bar.
pub const TABS: i32 = 46;
pub const PANES: [&str; 4] = ["Activity", "Windows", "Traces", "Settings"];
pub const STRIP: i32 = 34;
pub const DOCK: i32 = 84;
const DARK: u32 = 0x12141c;
const WHITE: u32 = 0xf4f5fa;
const SOFT: u32 = 0xa9aec0;
const PINNED: [&str; 4] = ["chromium", "xfce4-terminal", "org.xfce.mousepad", "pcmanfm"];

#[derive(Clone, PartialEq, Debug)]
pub enum Hit { Desk(Desk), Menu, App(String), Row(usize), Item(usize), Panel, Tab(u8), Stop(usize), Halt(String), Source(String, String), Page(usize), Set(String), Watch }
#[derive(Clone, Debug)]
pub enum Act { Front(u32), Open(String), Keep(String), Unkeep(String), Quit(Vec<u32>), Source((String, String), String), Set(String) }
/// A right-click menu: where its lower middle is, and its lines.
pub struct Pop { pub at: (i32, i32), pub items: Vec<(String, Act)> }
/// An app icon being pressed, which may become a drag. `slot` is where in the dock it would land.
pub struct Lift { pub app: App, pub hit: Hit, from: (i32, i32), pub away: bool, pub slot: Option<usize> }
/// Choosing what to take a picture of. `kind`: 0 everything, 1 a window, 2 an area, from where the drag began.
pub struct Shoot { pub kind: u8, pub bar: bool, pub copy: bool, pub from: Option<(i32, i32)>, pub slide: Option<(i32, i32)> }
struct Anim { x: f32, y: f32, s: f32, a: f32, dim: f32 }
struct Ripple { x: f32, y: f32, color: u32, from: Instant, size: f32 }
pub struct Menu { pub q: String, pub sel: usize, pub list: Vec<App>, open: f32,
    /// Which page: 0 apps, 1 activity, 2 agents, 3 settings, and which page of those.
    pub tab: u8, pub scroll: i32, pub page: usize, pub ask: Option<Ask> }
/// The line asks for something: what, whether to hide it, and what to do with it (it goes at the end).
#[derive(Clone)]
pub struct Ask { pub hint: String, pub hide: bool, pub act: String }
/// The screen is locked: agents go on, but the person has to say who they are.
pub struct Lock { pub who: String, pub pw: String, pub wrong: bool, pub busy: bool }
pub struct View {
    /// The wallpaper of the desktop that shows and its soft copy, and which that is. The other one's is not kept: loading it takes a frame or two, in the dark of arriving there.
    wall: Canvas, soft: Canvas, worn: Option<usize>, pub apps: Apps, pub menu: Option<Menu>, pub pop: Option<Pop>, pub lift: Option<Lift>, pub dock: Vec<String>, anims: HashMap<u32, Anim>, cards: HashMap<u32, ((u64, i32, i32, u32), Canvas)>, done: HashMap<u32, (String, Option<Canvas>)>, ripples: Vec<Ripple>,
    pub ui: Vec<(Rect, Hit)>, last: Instant, enter: f32, load: VecDeque<f32>, cpu: (u64, u64), mem: (f32, f32), disk: (f32, f32), pub watch: bool,
    /// The agents' desktop: which tab, where its slider is, how far it is scrolled, what is looked for in the traces, which kind, and which one is open.
    pub pane: usize, slide: f32, pub roll: i32, pub find: String, pub sift: usize, pub open: Option<u64>, found: (String, Vec<usize>), reactor: holo::Loop,
    /// Settings: which part, what is being filled in, what is typed for a schedule, and since when that is being made.
    pub part: usize, pub form: Option<form::Form>, pub quick: String,
    /// What is typed on Activity, for whom (nobody: a new agent), and who there is to choose from.
    pub tell: String, pub to: String, pub crew: Vec<String>, pub wait: Option<Instant>, looks: HashMap<String, ((u64, i32, i32), Canvas)>,
    /// Where the light of the front window comes from: the mouse, when all was last drawn.
    glow: (i32, i32), pub shoot: Option<Shoot>, pub thumb: Option<(Canvas, String, Instant)>, pub busy: HashSet<String>, pub note: Option<(String, String, Instant)>, pub ms: f32,
    pub lock: Option<Lock>, pub facts: Arc<Mutex<Facts>>, pub nets: Arc<Mutex<Option<settings::Nets>>>, walls: Arc<Mutex<Vec<(String, Option<Arc<Canvas>>)>>>, half: bool,
}
/// Light and motion that go with an agent.
pub struct Trace { pos: (f32, f32), trail: VecDeque<(f32, f32, Instant)>, pub ping: bool, rung: Instant, new: bool }
impl Default for Trace { fn default() -> Trace { Trace { pos: (0.0, 0.0), trail: VecDeque::new(), ping: false, rung: Instant::now(), new: true } } }

impl View {
    pub fn new() -> View {
        let mut apps = Apps::default();
        apps.scan();
        View { wall: Canvas::new(0, 0), soft: Canvas::new(0, 0), worn: None, apps, glow: (0, 0), menu: None, pop: None, lift: None, dock: std::fs::read_to_string(dock_file()).map_or_else(|_| PINNED.map(String::from).to_vec(), |t| t.lines().map(String::from).collect()), anims: HashMap::new(), cards: HashMap::new(), done: HashMap::new(), ripples: vec![], ui: vec![], last: Instant::now(), enter: 1.0, load: VecDeque::from(vec![0.0; 30]), cpu: (0, 0), mem: (0.0, 1.0), disk: (0.0, 1.0), watch: false, pane: 0, slide: 0.0, roll: 0, find: String::new(), sift: 0, open: None, found: Default::default(), reactor: Default::default(), part: 0, form: None, quick: String::new(), tell: String::new(), to: String::new(), crew: vec![], wait: None, looks: HashMap::new(), shoot: None, thumb: None, busy: HashSet::new(), note: None, ms: 0.0, lock: None, facts: Default::default(), nets: Default::default(), walls: Default::default(), half: settings::get("clock").as_deref() == Some("12") }
    }
    /// The wallpaper changed.
    pub fn paper(&mut self) { self.worn = None; self.done.clear(); }
    pub fn resize(&mut self) { self.paper(); self.turned(); }
    pub fn reclock(&mut self) { self.half = settings::get("clock").as_deref() == Some("12"); }
    /// Learn again what the settings are, off the main loop.
    pub fn learn(&self, hub: Arc<crate::agent::Hub>) {
        let (facts, walls) = (self.facts.clone(), self.walls.clone());
        std::thread::spawn(move || {
            let f = settings::facts(); *facts.lock().unwrap() = f; hub.poke();
            let have = walls.lock().unwrap().clone();
            let now: Vec<_> = settings::walls().into_iter().map(|p| (p.clone(), have.iter().find(|h| h.0 == p).and_then(|h| h.1.clone()))).collect();
            *walls.lock().unwrap() = now.clone(); hub.poke();
            let new: Vec<_> = now.iter().filter(|n| n.1.is_none()).map(|n| &n.0).collect();
            for four in new.chunks(4) { std::thread::scope(|s| for p in four { let (walls, hub) = (&walls, &hub); s.spawn(move || {
                let small = Canvas::open(p).map(|c| Arc::new(c.filling(156, 92)));
                let mut w = walls.lock().unwrap();
                match small { Some(c) => if let Some(e) = w.iter_mut().find(|e| e.0 == **p) { e.1 = Some(c); }, None => w.retain(|e| e.0 != **p) }
                drop(w); hub.poke();
            }); }); }
        });
    }
    /// Put an app in the dock at a place, or at the end, or (`None`) take it out.
    pub fn keep(&mut self, id: &str, at: Option<usize>) {
        let was = self.dock.iter().position(|d| d == id);
        // Places count the dock without the app that is moving.
        self.dock.retain(|d| d != id);
        if let Some(i) = at { self.dock.insert(i.min(self.dock.len()), id.into()); }
        if self.dock.iter().position(|d| d == id) != was || was.is_none() {
            let f = dock_file();
            if let Some(d) = std::path::Path::new(&f).parent() { let _ = std::fs::create_dir_all(d); }
            if let Err(e) = std::fs::write(&f, self.dock.join("\n")) { self.say(format!("The dock could not be saved: {e}")); }
        }
    }
    pub fn found(&self) -> usize { self.found.1.len() }
    pub fn turned(&mut self) { self.anims.clear(); self.ripples.clear(); self.enter = 0.0; }
    pub fn say(&mut self, s: String) { self.note = Some((s, String::new(), Instant::now())); }
    /// Once every two seconds: how busy the machine is.
    pub fn measure(&mut self) {
        let t = std::fs::read_to_string("/proc/stat").unwrap_or_default();
        let v: Vec<u64> = t.lines().next().unwrap_or("").split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
        if v.len() < 5 { return }
        let (all, idle) = (v.iter().sum::<u64>(), v[3] + v[4]);
        let (da, di) = (all.saturating_sub(self.cpu.0), idle.saturating_sub(self.cpu.1));
        self.cpu = (all, idle);
        self.load.pop_front();
        self.load.push_back(1.0 - di as f32 / da.max(1) as f32);
        let m = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let g = |k: &str| m.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)?.parse::<f32>().ok()).unwrap_or(1.0);
        const GB: f32 = 1048576.0;
        self.mem = ((g("MemTotal") - g("MemAvailable")) / GB, g("MemTotal") / GB);
        let mut d: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c"/".as_ptr(), &mut d) } == 0 { let k = d.f_frsize as f32 / 1e9; self.disk = (d.f_bavail as f32 * k, d.f_blocks as f32 * k); }
    }
}
fn wall(name: &str, w: i32, h: i32) -> Canvas {
    settings::get(&format!("wall-{name}")).and_then(|p| Canvas::open(&p)).or_else(|| Canvas::open(&format!("/usr/share/dual/{name}.png"))).map_or_else(|| { let mut c = Canvas::new(w, h); c.px.fill(0xff141833); c }, |c| if (c.w, c.h) == (w, h) { c } else { c.filling(w, h) })
}
fn dock_file() -> String { std::env::var("HOME").unwrap_or_default() + "/.config/dual/dock" }
pub fn clock(f: &std::ffi::CStr) -> String { clock_at(unsafe { libc::time(std::ptr::null_mut()) }, f) }
pub fn clock_at(t: i64, f: &std::ffi::CStr) -> String {
    let mut b = [0u8; 64];
    let n = unsafe { let mut tm = std::mem::zeroed(); libc::localtime_r(&t, &mut tm); libc::strftime(b.as_mut_ptr().cast(), 64, f.as_ptr(), &tm) };
    String::from_utf8_lossy(&b[..n]).into_owned()
}
fn pin(id: &str) -> &str { if id.starts_with("chrom") { "chromium" } else { id } }

impl State {

    /// Where every window belongs, topmost first.
    fn places(&self) -> Vec<Spot> {
        if self.desk == Desk::Me { return self.z.iter().rev().filter(|w| !self.hidden.contains(w)).filter_map(|id| self.window(*id).ok()).map(|s| Spot { id: s.id, x: s.rect.0, y: s.rect.1, scale: 1.0 }).collect() }
        if self.view.pane != 1 { return vec![] }
        let top = TOP + TABS;
        let (w, h) = (self.size.0, self.size.1 - top);
        let all = self.windows(Desk::Agents);
        let n = all.len() as i32;
        if n == 0 { return vec![] }
        // The number of columns that shows the windows largest; then they spread out and overlap a little.
        let cols = (1..=n).max_by_key(|c| { let r = (n + c - 1) / c; (w / c * 800).min((h / r - STRIP) * 1200) }).unwrap_or(1);
        let rows = (n + cols - 1) / cols;
        let (cw, ch) = (w as f32 / cols as f32, h as f32 / rows as f32);
        let mut v: Vec<(u32, Spot)> = all.into_iter().enumerate().map(|(i, s)| {
            let g = self.geo(s);
            let i = i as i32;
            let r = |k: u32| (s.id.wrapping_mul(2654435761).rotate_left(k * 7) % 1000) as f32 / 1000.0 - 0.5;
            let loose = if n > 2 { 1.0 } else { 0.0 };
            let k: f32 = ((cw / g.2.max(1) as f32).min((ch - STRIP as f32) / g.3.max(1) as f32) * (0.95 + loose * (0.36 + r(1) * 0.30))).min(1.0);
            // The last row may be short: centre it.
            let short = if i / cols == rows - 1 { (rows * cols - n) as f32 * cw / 2.0 } else { 0.0 };
            let (ww, wh) = (g.2 as f32 * k, g.3 as f32 * k + STRIP as f32);
            let x = (i % cols) as f32 * cw + short + (cw - ww) / 2.0 + loose * r(2) * cw * 0.30;
            let y = top as f32 + (i / cols) as f32 * ch + (ch - wh) / 2.0 + loose * r(3) * ch * 0.22;
            (*self.touched.get(&s.id).unwrap_or(&s.id), Spot { id: s.id, x: x.clamp(14.0, (w as f32 - ww - 14.0).max(14.0)) as i32, y: y.clamp(top as f32, ((h + top) as f32 - wh - 14.0).max(top as f32)) as i32 + STRIP, scale: k })
        }).collect();
        v.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
        let mut v: Vec<Spot> = v.into_iter().map(|s| s.1).collect();
        if let Some(s) = self.zoom.and_then(|z| self.window(z).ok()) {
            let g = self.geo(s);
            let k = ((w - 160) as f32 / g.2.max(1) as f32).min((h - STRIP - 40) as f32 / g.3.max(1) as f32).min(1.0);
            let (ww, wh) = ((g.2 as f32 * k) as i32, (g.3 as f32 * k) as i32);
            v.retain(|p| p.id != s.id);
            v.insert(0, Spot { id: s.id, x: (w - ww) / 2, y: top + STRIP + (h - STRIP - wh) / 2, scale: k });
        }
        v
    }
    /// Where the mouse finds them: a person's windows are where they belong at once, the wall's where they are drawn.
    pub fn spots(&self) -> Vec<Spot> { if self.desk == Desk::Me { self.places() } else { self.drawn() } }
    /// Where they are drawn right now, on their way there.
    fn drawn(&self) -> Vec<Spot> {
        self.places().into_iter().map(|p| self.view.anims.get(&p.id).map_or(p, |a| Spot { id: p.id, x: a.x.round() as i32, y: a.y.round() as i32, scale: a.s })).collect()
    }

    pub fn draw(&mut self, c: &mut Canvas) {
        self.frames += 1;
        let t0 = Instant::now();
        let dt = self.view.last.elapsed().as_secs_f32().min(0.05);
        self.view.last = t0;
        let ease = |ms: f32| ease(dt, ms);
        let mut moving = false;
        let d = (self.desk == Desk::Agents) as usize;
        let mut wall = std::mem::replace(&mut self.view.wall, Canvas::new(0, 0));
        let mut soft = std::mem::replace(&mut self.view.soft, Canvas::new(0, 0));
        if self.view.worn.replace(d) != Some(d) { wall = self::wall(["me", "agents"][d], c.w, c.h); soft = wall.blurred(14); }
        c.copy(&wall);
        let whole = c.clip == (0, 0, c.w, c.h);
        if whole { self.view.glow = self.mouse; }

        self.view.enter += (1.0 - self.view.enter) * ease(120.0);
        moving |= self.settle(ease(95.0));
        let mut spots = self.drawn();
        if let Some(id) = self.bare.filter(|i| *i > 0) { spots.retain(|p| p.id == id); }

        self.seats = if moving || self.bare.is_some() { HashMap::new() } else { spots.iter().map(|p| (p.id, *p)).collect() };
        // Ripples run over the wallpaper, under the windows.
        self.view.ripples.retain(|r| r.from.elapsed() < Duration::from_millis(1500));
        let cover: Vec<Rect> = spots.iter().filter(|p| self.view.anims.get(&p.id).is_some_and(|a| a.a >= 1.0)).filter_map(|p| { let g = self.geo(self.window(p.id).ok()?); Some((p.x, p.y - STRIP + 13, (g.2 as f32 * p.scale) as i32, (g.3 as f32 * p.scale) as i32 + STRIP - 26)) }).collect();
        for r in &self.view.ripples {
            let t = r.from.elapsed().as_secs_f32() / 1.5;
            c.ripple(&wall, &cover, r.x, r.y, 20.0 + r.size * (1.0 - (1.0 - t).powi(2)), (1.0 - t).powf(1.4), r.color);
            moving = true;
        }

        // Agents' cursors glide to where they last acted, on the window as it is now.
        let here: Vec<(String, (f32, f32))> = self.actors.iter().filter_map(|(n, a)| spots.iter().find(|s| s.id == a.window).map(|p| (n.clone(), (p.x as f32 + a.at.0 as f32 * p.scale, p.y as f32 + a.at.1 as f32 * p.scale)))).collect();
        moving |= self.glide(&here, ease(105.0));
        self.glazed(c, &soft, &spots, whole);
        if self.bare.is_some_and(|i| i > 0) { (self.view.wall, self.view.soft) = (wall, soft); return }

        self.cursors(c, &here);

        self.view.ui.clear();
        if self.desk == Desk::Me {
            if spots.is_empty() && self.view.menu.is_none() {
                c.text(84.0, c.h - 250, Face::Thin, 210.0, WHITE, 240, clock(if self.view.half { c"%l:%M" } else { c"%H:%M" }).trim());
                c.text(98.0, c.h - 196, Face::Text, 24.0, WHITE, 215, &clock(c"%A, %e %B"));
                c.text(98.0, c.h - 160, Face::Text, 15.0, WHITE, 150, "Just start typing to ask for anything or open an app");
            }
            self.dock(c, &soft);
        } else if self.view.pane != 1 {
            let area = (0, TOP + TABS, c.w, c.h - TOP - TABS);
            match self.view.pane { 0 => moving |= self.activity_pane(c, &soft, area, dt), 2 => self.traces(c, &soft, area), _ => self.staff(c, &soft, area) }
        } else if spots.is_empty() && self.view.menu.is_none() {
            let none = self.hub.agents.lock().unwrap().is_empty();
            let (t, y) = (if none { "No agents yet" } else { "No windows open" }, c.h / 2);
            c.text((c.w as f32 - width(Face::Thin, 54.0, t)) / 2.0, y, Face::Thin, 54.0, WHITE, 235, t);
            if none { let q = self.create(((c.w + width(Face::Medium, 16.0, "Create one now") as i32) / 2, y + 44), 16.0, c); self.view.ui.push(q); }
        }
        self.top(c, &soft);
        if self.desk == Desk::Agents { moving |= self.tabs(c, &soft, ease(70.0)); }
        if self.menu(c, &soft, ease(75.0)) { moving = true; }
        if self.view.watch { self.watch(c, &soft); }
        if self.bare.is_none() { moving |= self.thumb(c); }
        self.pop(c, &soft);
        moving |= self.note(c, &soft);
        if self.meeting() { self.view.ui.clear(); self.setup(c, &soft); }
        if self.view.lock.is_some() { self.view.ui.clear(); self.locked(c, &soft); }
        if self.bare.is_none() {
            if self.view.shoot.is_some() { self.shoot(c, &soft); } else { c.arrow(self.mouse.0 as f32, self.mouse.1 as f32, 0xffffff, 255); }
        }
        // Arriving on a desktop: up from the dark.
        if self.view.enter < 0.985 { let k = (self.view.enter * 255.0) as u32; c.each(|_, p| crate::paint::times(p, k) | 0xff000000); moving = true; }
        (self.view.wall, self.view.soft) = (wall, soft);
        // Lights fade for a while after the last action.
        self.dirty |= moving || self.actors.values().any(|a| self.window(a.window).is_ok_and(|s| s.desk == self.desk) && a.when.elapsed() < Duration::from_millis(4600));
        self.view.ms = self.view.ms * 0.9 + t0.elapsed().as_secs_f32() * 100.0;
    }

    fn on(&self, r: Rect) -> bool { inside(r, self.mouse) }
    /// Something on the screen changes with time alone.
    pub fn living(&self) -> bool { let v = &self.view; self.desk == Desk::Agents && v.pane != 1 || v.watch || v.note.is_some() || v.thumb.is_some() || v.menu.is_some() || v.form.is_some() || v.lock.is_some() }

    /// The largest a person's window gets.
    pub fn full(&self) -> Rect { (10, TOP + STRIP, self.size.0 - 20, self.size.1 - TOP - STRIP - DOCK - 4) }
}
pub fn inside(r: Rect, m: (i32, i32)) -> bool { m.0 >= r.0 && m.1 >= r.1 && m.0 < r.0 + r.2 && m.1 < r.1 + r.3 }
/// How far to go in this frame, for something that takes about `ms`.
fn ease(dt: f32, ms: f32) -> f32 { 1.0 - (-dt * 1000.0 / ms).exp() }
fn a_or(dim: f32) -> f32 { (dim / 255.0).max(0.35) }
