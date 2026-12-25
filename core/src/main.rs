//! Dual: a computer for many actors at once.
//!
//! The unit of work is a whole action ("click there and type this"), not mouse moves on a shared device. Actions queue
//! per app, reach it unbroken and in order, and are done when the app says so. Hence no locks, no active window and no
//! stacking for agents: any number of them work anywhere, in one window or many.
//! A desktop is only a way of looking: "me" overlaps and has a focus, for one person; "agents" is a live wall.
mod a11y; mod agent; mod apps; mod keys; mod jobs; mod workshop;
mod clips; mod doing; mod door; mod init; mod input; mod person; mod windows;
mod mcp; mod models; mod paint; mod settings; mod skills; mod screen; mod setup; mod store; mod tools; mod view; mod wire; mod words;
use agent::Hub;
use door::{listen, parent};
use paint::Canvas;
use screen::Screen;
use view::{Hit, View, STRIP, TOP};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::{fs::OpenOptionsExt, process::CommandExt};
use std::sync::{atomic::{AtomicUsize, Ordering}, mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use wayland_protocols::xdg::shell::server::{xdg_popup::XdgPopup, xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel, xdg_wm_base::XdgWmBase};
use wayland_server::{backend::{ClientId, ObjectId}, protocol::{wl_buffer::WlBuffer, wl_callback::WlCallback, wl_compositor::WlCompositor, wl_data_device::WlDataDevice, wl_data_device_manager::WlDataDeviceManager, wl_data_offer::WlDataOffer, wl_data_source::WlDataSource, wl_keyboard::{KeyState, KeymapFormat, WlKeyboard},
    wl_output::WlOutput, wl_pointer::{Axis, AxisSource, ButtonState, WlPointer}, wl_seat::WlSeat, wl_shm::WlShm, wl_subcompositor::WlSubcompositor, wl_surface::WlSurface}, Client, Display, DisplayHandle, ListeningSocket, Resource};

pub type Res<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
pub const AGENT_SIZE: (i32, i32) = (1200, 800);
/// One vivid colour per agent.
pub const COLORS: [u32; 8] = [0xff5d8f, 0x37d5ff, 0x9df35e, 0xffc247, 0xb18cff, 0xff8a4c, 0x4df0c0, 0xf26bff];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Desk { Me, Agents }
impl Desk { fn name(self) -> &'static str { if self == Desk::Me { "me" } else { "agents" } } }
pub type Rect = (i32, i32, i32, i32);
type Back = mpsc::Sender<Value>;

pub struct Surf {
    res: WlSurface, attach: Option<Option<WlBuffer>>, asked: Vec<WlCallback>, frames: Vec<WlCallback>, buf: Option<WlBuffer>,
    /// Popups and subsurfaces: what they belong to, and where on it.
    parent: Option<ObjectId>, at: (i32, i32),
    /// What of it is new since the last commit.
    harm: Option<paint::Area>,
    /// The part of the picture that is the window, without shadows.
    geo: Rect,
    grab: bool, desk: Desk, rect: Rect, owner: Option<String>,
    xdg: Option<XdgSurface>, top: Option<XdgToplevel>, pop: Option<XdgPopup>, popsize: (i32, i32), told: bool, id: u32, over: Option<u32>, title: String, app_id: String,
}

#[derive(Clone, Debug)]
pub enum Op {
    Move(i32, i32), Button(i32, i32, u32, bool), Scroll(i32, i32, i32, i32),
    /// Whole key presses, and the extra characters they need.
    Keys(Vec<(u32, u32)>, Vec<char>),
    /// One key going down or up, with the modifiers held: a person's.
    Key(u32, bool, u32), Leave,
}
struct Action { actor: String, window: u32, ops: VecDeque<Op>, begun: bool, back: Back }

pub struct App {
    pid: i32, client: Client, pointers: Vec<WlPointer>, keyboards: Vec<WlKeyboard>, base: Option<XdgWmBase>, at: Option<WlSurface>, focus: Option<WlSurface>,
    /// Its keyboard now: the person's, or an agent's with these characters.
    extra: Option<Vec<char>>,
    /// Agents' actions wait here. A person's input goes ahead of them, between two actions.
    queue: VecDeque<Action>, human: VecDeque<(u32, Op)>, waiting: Option<(u32, Instant)>, done: Option<Back>,
    /// A person is holding a mouse button in this app.
    held: bool,
    /// The clipboard: who uses the app now, whose copy it was given last, and its own if that still counts.
    by: String, given: Option<(String, u32)>, src: Option<WlDataSource>, devices: Vec<WlDataDevice>,
    /// An agent's copy or paste that the app may not be done with: since when, when it last spoke of it, and how many pieces are on their way.
    paste: Option<Instant>, asked: Option<Instant>, flying: Arc<AtomicUsize>,
}
/// Something copied, in each form the app offers it; the bytes follow.
pub type Clip = Vec<(String, Arc<OnceLock<Vec<u8>>>)>;
pub enum Shot { All, Area(Rect), Window(u32) }
#[derive(Default, Clone, Copy)]
pub struct Place { w: i32, h: i32, rect: Rect, anchor: u32, gravity: u32, off: (i32, i32) }
pub struct Actor { color: u32, window: u32, at: (i32, i32), when: Instant, trace: view::Trace }
struct Launch { /// The window it takes the place of.
    over: Option<u32>, pid: Arc<std::sync::atomic::AtomicI32>, app: String, actor: Option<String>, desk: Desk, back: Option<Back>, when: Instant, end: Arc<std::sync::atomic::AtomicI32> }
/// Where a window is on the screen right now.
#[derive(Clone, Copy)]
pub struct Spot { id: u32, x: i32, y: i32, scale: f32 }

pub struct State {
    surfs: HashMap<ObjectId, Surf>, apps: HashMap<ClientId, App>, places: HashMap<ObjectId, Place>, output: HashMap<ClientId, WlOutput>, serial: u32, next: u32, t0: Instant,
    /// All is to be drawn again, or only this piece.
    dirty: bool, hurt: Option<paint::Area>, seats: HashMap<u32, Spot>,
    /// Per window, what its picture lacks; None is all of it.
    news: HashMap<u32, Option<paint::Area>>, pointed: (i32, i32),
    actors: HashMap<String, Actor>, launches: Vec<Launch>, frames: u64,
    size: (i32, i32), desk: Desk, zoom: Option<u32>,
    /// The person's windows, bottom first, the one with their keyboard, and sizes to return to.
    z: Vec<u32>, mine: Option<u32>, normal: HashMap<u32, Rect>,
    mouse: (i32, i32), pressed: (i32, i32), mods: u32,
    /// An accent that waits for its letter.
    dead: Option<char>, down: Option<u32>, grab: Option<(u32, bool, (i32, i32), Rect)>, resized: Option<u32>,
    /// While a screenshot is drawn: 0, or the only window to be on it.
    bare: Option<u32>,
    /// What everyone copied last, and which copy it was. The person's is under "".
    clips: HashMap<String, (u32, Clip)>,
    /// Whether the screen's size is to change.
    mode: bool,
    /// Launches waiting for the app to finish the one before.
    held: Vec<(Value, Back)>, looked: Instant, hidden: HashSet<u32>, view: View, moved: bool, last_press: (u32, Instant), tapped: bool, inbox: mpsc::Sender<(Value, Back)>, wake: i32, hub: Arc<Hub>,
    /// How often each window changed, and when an agent last came to it, as a count.
    vers: HashMap<u32, u64>, touched: HashMap<u32, u32>,
}

impl State {
    pub fn serial(&mut self) -> u32 { self.serial += 1; self.serial }
    fn now(&self) -> u32 { self.t0.elapsed().as_millis() as u32 }
    pub fn surf(&mut self, s: &WlSurface) -> Option<&mut Surf> { self.surfs.get_mut(&s.id()) }
    fn window(&self, id: u32) -> Res<&Surf> { self.surfs.values().find(|s| s.id == id && s.top.is_some() && s.buf.is_some()).ok_or_else(|| format!("no window {id}").into()) }
    fn window_mut(&mut self, id: u32) -> Option<&mut Surf> { self.surfs.values_mut().find(|s| s.id == id) }
    fn windows(&self, d: Desk) -> Vec<&Surf> { let mut v: Vec<_> = self.surfs.values().filter(|s| s.desk == d && s.top.is_some() && s.buf.is_some()).collect(); v.sort_by_key(|s| s.id); v }
    pub fn app(&mut self, c: &Client, dh: &DisplayHandle) -> &mut App {
        self.apps.entry(c.id()).or_insert_with(|| App { pid: c.get_credentials(dh).map_or(0, |c| c.pid), client: c.clone(), pointers: vec![], keyboards: vec![], base: None, at: None, focus: None,
            extra: None, queue: VecDeque::new(), human: VecDeque::new(), waiting: None, done: None, held: false, by: String::new(), given: None, src: None, devices: vec![], paste: None, asked: None, flying: Arc::default() })
    }
    pub fn keymap(&self, k: &WlKeyboard, extra: Option<&[char]>) {
        let m = keys::map(extra);
        let fd = unsafe { OwnedFd::from_raw_fd(libc::memfd_create(c"keys".as_ptr(), 0)) };
        let mut f = std::fs::File::from(fd);
        if f.write_all(m.as_bytes()).is_ok() { k.keymap(KeymapFormat::XkbV1, f.as_fd(), m.len() as u32); }
    }

    // ---- what is where ----

    fn size(&self, s: &Surf) -> (i32, i32) { s.buf.as_ref().and_then(|b| b.data::<wire::Buf>()).map_or((0, 0), |b| (b.w, b.h)) }
    /// The window proper, for apps that say; the whole picture for the rest.
    fn geo(&self, s: &Surf) -> Rect { if s.geo.2 > 0 { s.geo } else { let (w, h) = self.size(s); (0, 0, w, h) } }
    /// Where a popup or subsurface sits on the picture of its parent.
    fn offset(&self, s: &Surf) -> (i32, i32) {
        if s.pop.is_none() { return s.at }
        let p = s.parent.as_ref().and_then(|p| self.surfs.get(p)).map_or((0, 0, 0, 0), |p| p.geo);
        (s.at.0 + p.0 - s.geo.0, s.at.1 + p.1 - s.geo.1)
    }
    fn kids(&self, s: &Surf) -> Vec<&Surf> {
        let id = s.res.id();
        let mut v: Vec<&Surf> = self.surfs.values().filter(|k| k.parent.as_ref() == Some(&id) && k.buf.is_some()).collect();
        v.sort_by_key(|k| (k.pop.is_some(), k.id));
        v
    }
    /// The surface at a point of `s`, topmost first, and the point on it.
    fn hit(&self, s: &Surf, x: i32, y: i32) -> Option<(WlSurface, i32, i32)> {
        for k in self.kids(s).into_iter().rev() { let o = self.offset(k); if let Some(h) = self.hit(k, x - o.0, y - o.1) { return Some(h) } }
        let (w, h) = self.size(s);
        (x >= 0 && y >= 0 && x < w && y < h).then(|| (s.res.clone(), x, y))
    }
    /// The window a surface belongs to, and where the surface sits on it.
    fn root(&self, s: &WlSurface) -> Option<(&Surf, i32, i32)> {
        let (mut s, mut x, mut y) = (self.surfs.get(&s.id())?, 0, 0);
        while let Some(p) = &s.parent { let o = self.offset(s); (x, y) = (x + o.0, y + o.1); s = self.surfs.get(p)?; }
        Some((s, x, y))
    }
    fn time(&self) -> i64 { unsafe { libc::time(std::ptr::null_mut()) as i64 } }
}

/// The person's mouse and keyboard, in the order things happen. The kernel keeps only the last 64 events of each,
/// so they are taken at once here: however busy the rest is, no letter is lost and no button stays down.
fn hands(poke: i32) -> Res<mpsc::Receiver<(u16, u32, i32)>> {
    let open = |p: &str| std::fs::File::options().read(true).custom_flags(libc::O_NONBLOCK).open(p);
    let mut devs = [open("/dev/input/human-pointer")?, open("/dev/input/human-keyboard")?];
    let (to, from) = mpsc::channel();
    std::thread::spawn(move || loop {
        let mut fds = [0, 1].map(|i| libc::pollfd { fd: devs[i].as_raw_fd(), events: libc::POLLIN, revents: 0 });
        unsafe { libc::poll(fds.as_mut_ptr(), 2, -1); }
        for d in &mut devs {
            let mut b = [0u8; 24 * 64];
            while let Ok(n) = d.read(&mut b) {
                if n == 0 { break }
                for e in b[..n].chunks_exact(24) { if to.send((u16::from_ne_bytes([e[16], e[17]]), u16::from_ne_bytes([e[18], e[19]]) as u32, i32::from_ne_bytes([e[20], e[21], e[22], e[23]]))).is_err() { return } }
            }
        }
        if fds.iter().any(|f| f.revents & libc::POLLIN == 0 && f.revents != 0) { return }
        unsafe { libc::write(poke, [1u8].as_ptr().cast(), 1); }
    });
    Ok(from)
}

fn main() -> Res<()> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(r) = init::as_told(&args) { return r }
    if args.get(1).is_some_and(|a| a == "mcp") { return mcp::bridge(args.get(2).map_or("guest", |s| s)) }
    // `dual wallpaper FILE`, for the file manager.
    if let (Some("wallpaper"), Some(f)) = (args.get(1).map(|s| s.as_str()), args.get(2)) { writeln!(std::net::TcpStream::connect("127.0.0.1:7778")?, "{}", json!({ "cmd": "set", "act": format!("wall\tme\t{}", std::fs::canonicalize(f)?.display()) }))?; return Ok(()) }
    // Pictures are large and short-lived: what is freed goes back at once.
    unsafe { libc::mallopt(libc::M_ARENA_MAX, 2); libc::mallopt(libc::M_MMAP_THRESHOLD, 256 << 10); libc::mallopt(libc::M_TRIM_THRESHOLD, 256 << 10); }
    words::speak(&settings::get("lang").unwrap_or_default());
    keys::choose(&settings::get("keys").unwrap_or_default());
    // A message bus per desktop, or an app started on one opens its window on the other.
    for d in ["me", "agents"] {
        if let Err(e) = std::process::Command::new("dbus-daemon").args(["--config-file=/etc/dual/bus.conf", "--nofork", "--nosyslog", &format!("--address=unix:path=/run/dual/bus-{d}")]).env("WAYLAND_DISPLAY", format!("/run/dual/{d}")).spawn() { eprintln!("no message bus: {e}"); }
    }
    let mut display: Display<State> = Display::new()?;
    let mut dh = display.handle();
    dh.create_global::<State, WlCompositor, ()>(5, ());
    dh.create_global::<State, WlSubcompositor, ()>(1, ());
    dh.create_global::<State, WlShm, ()>(1, ());
    dh.create_global::<State, WlSeat, ()>(7, ());
    dh.create_global::<State, WlOutput, ()>(3, ());
    dh.create_global::<State, WlDataDeviceManager, ()>(3, ());
    dh.create_global::<State, XdgWmBase, ()>(3, ());
    dh.create_global::<State, wayland_protocols::xdg::decoration::zv1::server::zxdg_decoration_manager_v1::ZxdgDecorationManagerV1, ()>(1, ());
    dh.create_global::<State, wayland_protocols_plasma::server_decoration::server::org_kde_kwin_server_decoration_manager::OrgKdeKwinServerDecorationManager, ()>(1, ());
    let doors = [(ListeningSocket::bind("me")?, Desk::Me), (ListeningSocket::bind("agents")?, Desk::Agents)];
    let (mut screen, mut canvas) = Screen::open(settings::get("mode").as_deref())?;
    let mut size = (canvas.w, canvas.h);
    let mut pipe = [0i32; 2];
    if unsafe { libc::pipe(pipe.as_mut_ptr()) } != 0 { return Err("pipe failed".into()) }
    let (inbox, rx) = mpsc::channel::<(Value, Back)>();
    let hands = hands(pipe[1])?;
    let hub = Hub::new(inbox.clone(), pipe[1]);
    listen(inbox.clone(), pipe[1], hub.clone())?;

    let mut st = State { surfs: HashMap::new(), apps: HashMap::new(), places: HashMap::new(), output: HashMap::new(), serial: 0, next: 0, t0: Instant::now(), dirty: true, hurt: None, seats: HashMap::new(), news: HashMap::new(), pointed: (0, 0), actors: HashMap::new(), launches: vec![], frames: 0,
        size, desk: Desk::Me, zoom: None, z: vec![], mine: None, normal: HashMap::new(), mouse: (size.0 / 2, size.1 / 2), pressed: (0, 0), mods: 0, dead: None, down: None, grab: None, resized: None, held: vec![], bare: None, clips: HashMap::new(), mode: false, looked: Instant::now(), hidden: HashSet::new(), view: View::new(), moved: false, last_press: (0, Instant::now()), tapped: false, inbox, wake: pipe[1], hub, vers: HashMap::new(), touched: HashMap::new() };
    st.begin();
    if std::env::var("DUAL_LOCK").is_ok_and(|l| l == "1") { st.set("lock"); }
    let (mut beat, mut tidy) = (Instant::now(), Instant::now());
    const FRAME: Duration = Duration::from_millis(16);
    // Drawn, but not on the screen yet.
    let mut late = false;
    let mut minute = 0;
    loop {
        display.flush_clients()?;
        let due = st.dirty || st.hurt.is_some() || late || st.apps.values().any(|a| a.paste.is_some()) || st.surfs.values().any(|s| !s.frames.is_empty());
        let wait = if due { FRAME.saturating_sub(beat.elapsed()).as_millis() as i32 } else { 1000 };
        let mut fds = [display.as_fd().as_raw_fd(), doors[0].0.as_raw_fd(), doors[1].0.as_raw_fd(), pipe[0]].map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 });
        unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, wait); }
        for (l, d) in &doors { while let Some(s) = l.accept()? { dh.insert_client(s, Arc::new(wire::Cd(*d)))?; } }
        display.dispatch_clients(&mut st)?;
        if fds[3].revents != 0 { let mut b = [0u8; 256]; unsafe { libc::read(pipe[0], b.as_mut_ptr().cast(), 256); } }
        let held = std::mem::take(&mut st.held);
        for (q, back) in held.into_iter().chain(std::iter::from_fn(|| rx.try_recv().ok())) {
            match st.request(&q, &back, &canvas) { Ok(None) => {} Ok(Some(v)) => { let _ = back.send(v); } Err(e) => { let _ = back.send(json!({ "error": e.to_string() })); } }
        }
        let mut moved = false;
        for (ty, code, v) in hands.try_iter() {
            match (ty, code) {
                (3, 0) => { st.mouse.0 = (v as i64 * (size.0 - 1) as i64 / 32767) as i32; moved = true; }
                (3, 1) => { st.mouse.1 = (v as i64 * (size.1 - 1) as i64 / 32767) as i32; moved = true; }
                (2, 8) => st.wheel(0, -v), (2, 6) => st.wheel(v, 0),
                (1, _) => {
                    // What is pressed goes where the pointer is by then.
                    if std::mem::take(&mut moved) { st.mouse_moved(); }
                    match (code, v) {
                        (0x110..=0x117, _) => st.mouse_button(code, v == 1),
                        // What is held down repeats, where we are typed into; apps do that by themselves.
                        (_, 2) => if st.typing() { st.key(code, true) },
                        _ => st.key(code, v == 1),
                    }
                }
                _ => {}
            }
        }
        if moved { st.mouse_moved(); }
        if tidy.elapsed() > Duration::from_secs(2) { tidy = Instant::now(); st.sweep(&dh); st.view.measure(); let m = st.time() / 60; if m != std::mem::replace(&mut minute, m) || st.living() { st.dirty = true; } st.signed_in(); st.look_for_nets(); if (st.staffed() || st.view.form.as_ref().is_some_and(|f| f.kind == "hello")) && st.looked.elapsed() > Duration::from_secs(4) { st.look_for_models(); } }
        if beat.elapsed() >= FRAME {
            beat = Instant::now();
            if let Some(id) = st.resized.take() { st.configure(id); }
            if st.apps.values().any(|a| a.paste.is_some()) { st.pasted(); }
            if std::mem::take(&mut st.mode) {
                canvas = screen.size(settings::get("mode").as_deref())?;
                size = (canvas.w, canvas.h);
                st.size = size;
                st.mouse = (st.mouse.0.min(size.0 - 1), st.mouse.1.min(size.1 - 1));
                st.view.resize();
                let full = st.full();
                for id in st.normal.keys().copied().collect::<Vec<_>>() { if let Some(s) = st.window_mut(id) { s.rect = full; } st.configure(id); }
                for s in st.surfs.values_mut().filter(|s| s.desk == Desk::Me && s.top.is_some()) { s.rect.0 = s.rect.0.clamp(0, (size.0 - 200).max(0)); s.rect.1 = s.rect.1.clamp(TOP + STRIP, (size.1 - 160).max(TOP + STRIP)); }
                st.dirty = true;
            }
            let hurt = st.hurt.take();
            if std::mem::take(&mut st.dirty) || hurt.is_some_and(|a| a.2 - a.0 >= size.0 && a.3 - a.1 >= size.1) { canvas.only(None); } else if hurt.is_some() { canvas.only(hurt); } else { canvas.only(Some((0, 0, 0, 0))); }
            if canvas.clip.2 > canvas.clip.0 { st.draw(&mut canvas); screen.changed(canvas.clip); late = true; }
            canvas.only(None);
            if late && screen.show(&canvas) { late = false; }
            let t = st.now();
            for s in st.surfs.values_mut() { for c in s.frames.drain(..) { c.done(t); } }
        }
    }
}
