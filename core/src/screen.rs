//! The real screen: two frame buffers, shown in turn.
use crate::{paint::{both, Area, Canvas}, Res};
use drm::buffer::Buffer;
use drm::control::{dumbbuffer::DumbBuffer, connector, crtc, framebuffer, Device as Control, PageFlipFlags};
use std::os::fd::{AsFd, BorrowedFd};

struct Card(std::fs::File);
impl AsFd for Card { fn as_fd(&self) -> BorrowedFd<'_> { self.0.as_fd() } }
impl drm::Device for Card {}
impl Control for Card {}

struct Buf { fb: framebuffer::Handle, dumb: DumbBuffer, map: &'static mut [u8], pitch: usize,
    /// What has changed since this one was shown.
    old: Option<Area> }
pub struct Screen { card: Card, crtc: crtc::Handle, bufs: Vec<Buf>, next: usize }

impl Screen {
    pub fn open(want: Option<&str>) -> Res<(Screen, Canvas)> {
        let card = Card(std::fs::File::options().read(true).write(true).open("/dev/dri/card0")?);
        let crtc = *card.resource_handles()?.crtcs().first().ok_or("no crtc")?;
        let mut s = Screen { card, crtc, bufs: vec![], next: 1 };
        let c = s.size(want)?;
        Ok((s, c))
    }
    /// Change to a size such as "1920x1080", or to the one the screen likes best.
    pub fn size(&mut self, want: Option<&str>) -> Res<Canvas> {
        let card = &self.card;
        let con = card.resource_handles()?.connectors().iter().filter_map(|c| card.get_connector(*c, true).ok()).find(|c| c.state() == connector::State::Connected).ok_or("no screen")?;
        let all = con.modes();
        // A window that has just been opened may be tiny. The picture is made to fit it, so take the smallest there is room to work on.
        let best = || all.first().filter(|m| m.size().0 >= 1000 && m.size().1 >= 600).or(all.iter().filter(|m| m.size().0 >= 1280 && m.size().1 >= 720).min_by_key(|m| m.size().0 as u32 * m.size().1 as u32)).or(all.first());
        let mode = *all.iter().find(|m| Some(format!("{}x{}", m.size().0, m.size().1).as_str()) == want).or_else(best).ok_or("the screen has no modes")?;
        let (w, h) = mode.size();
        let make = || -> Res<Buf> {
            let mut dumb = card.create_dumb_buffer((w as u32, h as u32), drm::buffer::DrmFourcc::Xrgb8888, 32)?;
            let fb = card.add_framebuffer(&dumb, 24, 32)?;
            let pitch = dumb.pitch() as usize;
            let map = &mut **Box::leak(Box::new(card.map_dumb_buffer(&mut dumb)?));
            // The map lives until `munmap` below, not as long as the borrow.
            let map = unsafe { std::slice::from_raw_parts_mut(map.as_mut_ptr(), map.len()) };
            Ok(Buf { fb, dumb, map, pitch, old: Some((0, 0, w as i32, h as i32)) })
        };
        let new = vec![make()?, make()?];
        card.set_crtc(self.crtc, Some(new[0].fb), (0, 0), &[con.handle()], Some(mode))?;
        for b in std::mem::replace(&mut self.bufs, new) {
            let _ = card.destroy_framebuffer(b.fb);
            unsafe { libc::munmap(b.map.as_mut_ptr().cast(), b.map.len()); }
            let _ = card.destroy_dumb_buffer(b.dumb);
        }
        self.next = 1;
        Ok(Canvas::new(w as i32, h as i32))
    }

    /// This piece has changed.
    pub fn changed(&mut self, a: Area) { for b in &mut self.bufs { b.old = both(b.old, a); } }
    /// False while the previous frame is still on its way out.
    pub fn show(&mut self, c: &Canvas) -> bool {
        let Buf { fb, map, pitch, old, .. } = &mut self.bufs[self.next];
        if let Some((x0, y0, x1, y1)) = old.take() {
            for y in y0 as usize..y1 as usize {
                let row = &c.px[y * c.w as usize + x0 as usize..y * c.w as usize + x1 as usize];
                let src = unsafe { std::slice::from_raw_parts(row.as_ptr().cast::<u8>(), row.len() * 4) };
                map[y * *pitch + x0 as usize * 4..][..src.len()].copy_from_slice(src);
            }
        }
        let ok = self.card.page_flip(self.crtc, *fb, PageFlipFlags::empty(), None).is_ok();
        if ok { self.next ^= 1; }
        ok
    }
}
