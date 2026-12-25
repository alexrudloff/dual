//! The language apps speak: the smallest part of Wayland that real programs need. Everything here only records what an
//! app said; what it means is decided in `main.rs`.
use crate::{Clip, Desk, Place, State, Surf};
use std::os::fd::{AsRawFd, OwnedFd};
use std::sync::{Arc, Mutex};
use wayland_protocols::xdg::shell::server::{xdg_popup::{self, XdgPopup}, xdg_positioner::{self, XdgPositioner, Anchor}, xdg_surface::{self, XdgSurface}, xdg_toplevel::{self, XdgToplevel}, xdg_wm_base::{self, XdgWmBase}};
use wayland_protocols::xdg::decoration::zv1::server::{zxdg_decoration_manager_v1::{self as zdm, ZxdgDecorationManagerV1}, zxdg_toplevel_decoration_v1::{self as zd, ZxdgToplevelDecorationV1}};
use wayland_protocols_plasma::server_decoration::server::{org_kde_kwin_server_decoration::{self as kd, OrgKdeKwinServerDecoration}, org_kde_kwin_server_decoration_manager::{self as kdm, OrgKdeKwinServerDecorationManager}};
use wayland_server::{backend::{ClientData, ClientId, DisconnectReason, ObjectId}, protocol::{wl_buffer::WlBuffer, wl_callback::WlCallback, wl_compositor::{self, WlCompositor}, wl_data_device::{self, WlDataDevice}, wl_data_device_manager::{self, WlDataDeviceManager}, wl_data_offer::{self, WlDataOffer}, wl_data_source::{self, WlDataSource},
    wl_keyboard::WlKeyboard, wl_output::{self, WlOutput}, wl_pointer::WlPointer, wl_region::WlRegion, wl_seat::{self, WlSeat}, wl_shm::{self, WlShm}, wl_shm_pool::{self, WlShmPool}, wl_subcompositor::{self, WlSubcompositor}, wl_subsurface::{self, WlSubsurface}, wl_surface::{self, WlSurface}},
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum};

pub struct Pool { fd: OwnedFd, pub map: Mutex<(*mut libc::c_void, usize)> }
unsafe impl Send for Pool {}
unsafe impl Sync for Pool {}
impl Pool {
    fn grow(&self, n: usize) {
        let mut m = self.map.lock().unwrap();
        unsafe {
            if !m.0.is_null() { libc::munmap(m.0, m.1); }
            let p = libc::mmap(std::ptr::null_mut(), n, libc::PROT_READ, libc::MAP_SHARED, self.fd.as_raw_fd(), 0);
            *m = if p == libc::MAP_FAILED { (std::ptr::null_mut(), 0) } else { (p, n) };
        }
    }
}
impl Drop for Pool { fn drop(&mut self) { let m = self.map.lock().unwrap(); if !m.0.is_null() { unsafe { libc::munmap(m.0, m.1); } } } }
pub struct Buf { pub pool: Arc<Pool>, pub off: usize, pub w: i32, pub h: i32, pub stride: i32, pub opaque: bool }

/// Which desktop an app belongs to is which socket it came in by.
pub struct Cd(pub Desk);
impl ClientData for Cd { fn initialized(&self, _: ClientId) {} fn disconnected(&self, _: ClientId, _: DisconnectReason) {} }

macro_rules! ignore { ($($i:ty),*) => { $(impl Dispatch<$i, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &$i, _: <$i as Resource>::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {} })* } }
ignore!(WlRegion, WlCallback, WlOutput, WlPointer, WlKeyboard, ZxdgToplevelDecorationV1, OrgKdeKwinServerDecoration);
macro_rules! global { ($($i:ty),*) => { $(impl GlobalDispatch<$i, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, r: New<$i>, _: &(), d: &mut DataInit<'_, Self>) { d.init(r, ()); } })* } }
global!(WlCompositor, WlSubcompositor, WlDataDeviceManager, ZxdgDecorationManagerV1);

impl GlobalDispatch<WlShm, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, r: New<WlShm>, _: &(), d: &mut DataInit<'_, Self>) {
        let s = d.init(r, ());
        s.format(wl_shm::Format::Argb8888); s.format(wl_shm::Format::Xrgb8888);
    }
}
impl GlobalDispatch<WlOutput, ()> for State {
    fn bind(st: &mut Self, _: &DisplayHandle, c: &Client, r: New<WlOutput>, _: &(), d: &mut DataInit<'_, Self>) {
        let o = d.init(r, ());
        o.geometry(0, 0, 340, 190, wl_output::Subpixel::None, "dual".into(), "desk".into(), wl_output::Transform::Normal);
        o.mode(wl_output::Mode::Current, 1920, 1080, 60000);
        if o.version() >= 2 { o.scale(1); o.done(); }
        st.output.insert(c.id(), o);
    }
}
impl GlobalDispatch<XdgWmBase, ()> for State {
    fn bind(st: &mut Self, dh: &DisplayHandle, c: &Client, r: New<XdgWmBase>, _: &(), d: &mut DataInit<'_, Self>) { let b = d.init(r, ()); st.app(c, dh).base = Some(b); }
}
impl GlobalDispatch<WlSeat, ()> for State {
    fn bind(st: &mut Self, dh: &DisplayHandle, c: &Client, r: New<WlSeat>, _: &(), d: &mut DataInit<'_, Self>) {
        let s = d.init(r, ());
        s.capabilities(wl_seat::Capability::Pointer | wl_seat::Capability::Keyboard);
        if s.version() >= 2 { s.name("own".into()); }
        st.app(c, dh);
    }
}
impl Dispatch<WlSeat, ()> for State {
    fn request(st: &mut Self, c: &Client, _: &WlSeat, r: wl_seat::Request, _: &(), dh: &DisplayHandle, d: &mut DataInit<'_, Self>) {
        match r {
            wl_seat::Request::GetPointer { id } => { let p = d.init(id, ()); st.app(c, dh).pointers.push(p); }
            wl_seat::Request::GetKeyboard { id } => {
                let k = d.init(id, ());
                if k.version() >= 4 { k.repeat_info(30, 400); }
                let map = st.app(c, dh).extra.clone();
                st.keymap(&k, map.as_deref());
                let n = st.serial();
                let a = st.app(c, dh);
                if let Some(f) = a.focus.as_ref().filter(|f| f.is_alive()) { k.enter(n, f, vec![]); k.modifiers(n, 0, 0, 0, 0); }
                a.keyboards.push(k);
            }
            _ => {}
        }
    }
}
impl Dispatch<WlDataDeviceManager, ()> for State {
    fn request(st: &mut Self, c: &Client, _: &WlDataDeviceManager, r: wl_data_device_manager::Request, _: &(), dh: &DisplayHandle, d: &mut DataInit<'_, Self>) {
        match r {
            wl_data_device_manager::Request::CreateDataSource { id } => { d.init(id, Mutex::default()); }
            wl_data_device_manager::Request::GetDataDevice { id, .. } => { let v = d.init(id, ()); let a = st.app(c, dh); a.devices.push(v); a.given = None; }
            _ => {}
        }
    }
}
impl Dispatch<WlDataSource, Mutex<Vec<String>>> for State {
    fn request(_: &mut Self, _: &Client, _: &WlDataSource, r: wl_data_source::Request, m: &Mutex<Vec<String>>, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let wl_data_source::Request::Offer { mime_type } = r { m.lock().unwrap().push(mime_type); }
    }
}
impl Dispatch<WlDataDevice, ()> for State {
    fn request(st: &mut Self, c: &Client, _: &WlDataDevice, r: wl_data_device::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        match r {
            wl_data_device::Request::SetSelection { source: Some(s), .. } => st.copied(&c.id(), s),
            // ponytail: no dragging between windows yet; say so, or the app waits for it to end.
            wl_data_device::Request::StartDrag { source: Some(s), .. } => s.cancelled(),
            _ => {}
        }
    }
}
/// Pasting: what was copied, as soon as all of it is here.
impl Dispatch<WlDataOffer, Clip> for State {
    fn request(st: &mut Self, c: &Client, _: &WlDataOffer, r: wl_data_offer::Request, clip: &Clip, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let wl_data_offer::Request::Receive { mime_type, fd } = r { if let Some((_, b)) = clip.iter().find(|c| c.0 == mime_type).cloned() { st.fetch(&c.id(), fd, b); } }
    }
}
impl Dispatch<WlCompositor, ()> for State {
    fn request(st: &mut Self, c: &Client, _: &WlCompositor, r: wl_compositor::Request, _: &(), _: &DisplayHandle, d: &mut DataInit<'_, Self>) {
        match r {
            wl_compositor::Request::CreateSurface { id } => {
                let s = d.init(id, ());
                st.next += 1;
                st.surfs.insert(s.id(), Surf { res: s, attach: None, harm: None, asked: vec![], frames: vec![], buf: None, parent: None, at: (0, 0), geo: (0, 0, 0, 0), grab: false, desk: c.get_data::<Cd>().map_or(Desk::Agents, |d| d.0), rect: (0, 0, 0, 0), owner: None, xdg: None, top: None, pop: None, popsize: (0, 0), told: false, id: st.next, over: None, title: String::new(), app_id: String::new() });
            }
            wl_compositor::Request::CreateRegion { id } => { d.init(id, ()); }
            _ => {}
        }
    }
}
impl Dispatch<WlSurface, ()> for State {
    fn request(st: &mut Self, _: &Client, s: &WlSurface, r: wl_surface::Request, _: &(), _: &DisplayHandle, d: &mut DataInit<'_, Self>) {
        match r {
            wl_surface::Request::Attach { buffer, .. } => if let Some(x) = st.surf(s) { x.attach = Some(buffer); },
            wl_surface::Request::Damage { x, y, width, height } | wl_surface::Request::DamageBuffer { x, y, width, height } => if let Some(q) = st.surf(s) { let (x, y) = (x.clamp(0, 16384), y.clamp(0, 16384)); q.harm = crate::paint::both(q.harm, (x, y, x + width.clamp(0, 16384), y + height.clamp(0, 16384))); },
            wl_surface::Request::Frame { callback } => { let c = d.init(callback, ()); if let Some(x) = st.surf(s) { x.asked.push(c); } }
            wl_surface::Request::Commit => st.commit(s),
            _ => {}
        }
    }
    fn destroyed(st: &mut Self, c: ClientId, s: &WlSurface, _: &()) {
        if let Some(x) = st.surfs.remove(&s.id()) { st.gone(x.id); }
        if let Some(a) = st.apps.get_mut(&c) {
            if a.at.as_ref() == Some(s) { a.at = None; }
            if a.focus.as_ref() == Some(s) { a.focus = None; }
        }
    }
}
impl Dispatch<WlSubcompositor, ()> for State {
    fn request(st: &mut Self, _: &Client, _: &WlSubcompositor, r: wl_subcompositor::Request, _: &(), _: &DisplayHandle, d: &mut DataInit<'_, Self>) {
        if let wl_subcompositor::Request::GetSubsurface { id, surface, parent } = r {
            d.init(id, surface.id());
            if let Some(s) = st.surf(&surface) { s.parent = Some(parent.id()); }
        }
    }
}
impl Dispatch<WlSubsurface, ObjectId> for State {
    fn request(st: &mut Self, _: &Client, _: &WlSubsurface, r: wl_subsurface::Request, s: &ObjectId, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let wl_subsurface::Request::SetPosition { x, y } = r { if let Some(s) = st.surfs.get_mut(s) { s.at = (x, y); } }
    }
}
impl Dispatch<WlShm, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &WlShm, r: wl_shm::Request, _: &(), _: &DisplayHandle, d: &mut DataInit<'_, Self>) {
        if let wl_shm::Request::CreatePool { id, fd, size } = r {
            let p = Arc::new(Pool { fd, map: Mutex::new((std::ptr::null_mut(), 0)) });
            p.grow(size.max(0) as usize);
            d.init(id, p);
        }
    }
}
impl Dispatch<WlShmPool, Arc<Pool>> for State {
    fn request(_: &mut Self, _: &Client, _: &WlShmPool, r: wl_shm_pool::Request, p: &Arc<Pool>, _: &DisplayHandle, d: &mut DataInit<'_, Self>) {
        match r {
            wl_shm_pool::Request::CreateBuffer { id, offset, width, height, stride, format } => { d.init(id, Buf { pool: p.clone(), off: offset.max(0) as usize, w: width, h: height, stride, opaque: format == WEnum::Value(wl_shm::Format::Xrgb8888) }); }
            wl_shm_pool::Request::Resize { size } => p.grow(size.max(0) as usize),
            _ => {}
        }
    }
}
impl Dispatch<WlBuffer, Buf> for State {
    fn request(_: &mut Self, _: &Client, _: &WlBuffer, _: <WlBuffer as Resource>::Request, _: &Buf, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}
impl Dispatch<XdgWmBase, ()> for State {
    fn request(st: &mut Self, c: &Client, _: &XdgWmBase, r: xdg_wm_base::Request, _: &(), _: &DisplayHandle, d: &mut DataInit<'_, Self>) {
        match r {
            xdg_wm_base::Request::CreatePositioner { id } => { let p = d.init(id, ()); st.places.insert(p.id(), Place::default()); }
            xdg_wm_base::Request::Pong { serial } => st.pong(&c.id(), serial),
            xdg_wm_base::Request::GetXdgSurface { id, surface } => { let x = d.init(id, surface.id()); if let Some(s) = st.surf(&surface) { s.xdg = Some(x); } }
            _ => {}
        }
    }
}
impl Dispatch<XdgPositioner, ()> for State {
    fn request(st: &mut Self, _: &Client, p: &XdgPositioner, r: xdg_positioner::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        use xdg_positioner::Request as R;
        let Some(q) = st.places.get_mut(&p.id()) else { return };
        match r {
            R::SetSize { width, height } => (q.w, q.h) = (width, height),
            R::SetAnchorRect { x, y, width, height } => q.rect = (x, y, width, height),
            R::SetAnchor { anchor: WEnum::Value(a) } => q.anchor = a as u32,
            R::SetGravity { gravity: WEnum::Value(g) } => q.gravity = g as u32,
            R::SetOffset { x, y } => q.off = (x, y),
            _ => {}
        }
    }
    fn destroyed(st: &mut Self, _: ClientId, p: &XdgPositioner, _: &()) { st.places.remove(&p.id()); }
}
/// -1, 0 or 1 along x and y, for an anchor or a gravity (they share numbering).
fn dir(v: u32) -> (i32, i32) {
    let any = |l: &[Anchor]| l.iter().any(|a| *a as u32 == v) as i32;
    use Anchor::*;
    (any(&[Right, TopRight, BottomRight]) - any(&[Left, TopLeft, BottomLeft]), any(&[Bottom, BottomLeft, BottomRight]) - any(&[Top, TopLeft, TopRight]))
}
impl Dispatch<XdgSurface, ObjectId> for State {
    fn request(st: &mut Self, _: &Client, _: &XdgSurface, r: xdg_surface::Request, sid: &ObjectId, _: &DisplayHandle, d: &mut DataInit<'_, Self>) {
        match r {
            xdg_surface::Request::GetToplevel { id } => { let t = d.init(id, sid.clone()); if let Some(s) = st.surfs.get_mut(sid) { s.top = Some(t); } }
            xdg_surface::Request::GetPopup { id, parent, positioner } => {
                let p = d.init(id, sid.clone());
                let q = st.places.get(&positioner.id()).copied().unwrap_or_default();
                let up = parent.and_then(|x| x.data::<ObjectId>().cloned());
                let ((ax, ay), (gx, gy)) = (dir(q.anchor), dir(q.gravity));
                let x = q.rect.0 + q.rect.2 * (ax + 1) / 2 + q.w * (gx - 1) / 2 + q.off.0;
                let y = q.rect.1 + q.rect.3 * (ay + 1) / 2 + q.h * (gy - 1) / 2 + q.off.1;
                if let Some(s) = st.surfs.get_mut(sid) { (s.pop, s.parent, s.at, s.popsize) = (Some(p), up, (x, y), (q.w, q.h)); }
            }
            xdg_surface::Request::SetWindowGeometry { x, y, width, height } => if let Some(s) = st.surfs.get_mut(sid) { s.geo = (x, y, width, height); },
            _ => {}
        }
    }
}
impl Dispatch<XdgToplevel, ObjectId> for State {
    fn request(st: &mut Self, _: &Client, _: &XdgToplevel, r: xdg_toplevel::Request, sid: &ObjectId, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        use xdg_toplevel::Request as R;
        let over = if let R::SetParent { parent } = &r { parent.as_ref().and_then(|p| st.surfs.get(p.data::<ObjectId>()?)).map(|s| s.id) } else { None };
        let Some(s) = st.surfs.get_mut(sid) else { return };
        let id = s.id;
        match r {
            R::SetParent { .. } => s.over = over,
            R::SetTitle { title } => { s.title = title; st.dirty = true; }
            R::SetAppId { app_id } => s.app_id = app_id,
            R::Move { .. } => st.grab(id, false),
            R::Resize { .. } => st.grab(id, true),
            R::SetMaximized | R::UnsetMaximized => st.maximize(id),
            _ => {}
        }
    }
    fn destroyed(st: &mut Self, _: ClientId, _: &XdgToplevel, sid: &ObjectId) { if let Some(s) = st.surfs.get_mut(sid) { s.top = None; s.told = false; let id = s.id; st.gone(id); } }
}
impl Dispatch<XdgPopup, ObjectId> for State {
    fn request(st: &mut Self, _: &Client, _: &XdgPopup, r: xdg_popup::Request, sid: &ObjectId, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let (xdg_popup::Request::Grab { .. }, Some(s)) = (r, st.surfs.get_mut(sid)) { s.grab = true; }
    }
    fn destroyed(st: &mut Self, _: ClientId, _: &XdgPopup, sid: &ObjectId) { st.dirty = true; if let Some(s) = st.surfs.get_mut(sid) { s.pop = None; s.parent = None; s.told = false; s.grab = false; } }
}

// Window strips are drawn here, the same for every app: ask apps to leave theirs out, in both dialects.
impl Dispatch<ZxdgDecorationManagerV1, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &ZxdgDecorationManagerV1, r: zdm::Request, _: &(), _: &DisplayHandle, d: &mut DataInit<'_, Self>) {
        if let zdm::Request::GetToplevelDecoration { id, .. } = r { d.init(id, ()).configure(zd::Mode::ServerSide); }
    }
}
impl GlobalDispatch<OrgKdeKwinServerDecorationManager, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, r: New<OrgKdeKwinServerDecorationManager>, _: &(), d: &mut DataInit<'_, Self>) { d.init(r, ()).default_mode(kdm::Mode::Server as u32); }
}
impl Dispatch<OrgKdeKwinServerDecorationManager, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &OrgKdeKwinServerDecorationManager, r: kdm::Request, _: &(), _: &DisplayHandle, d: &mut DataInit<'_, Self>) {
        if let kdm::Request::Create { id, .. } = r { d.init(id, ()).mode(kd::Mode::Server as u32); }
    }
}
