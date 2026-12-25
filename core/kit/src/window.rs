//! The window: events in, frames out, drawn without a graphics card.
use crate::*;
use egui::{epaint::Primitive, pos2, vec2, TextureId};
use std::{collections::HashMap, num::NonZeroU32, sync::Arc, time::{Duration, Instant}};
use winit::{application::ApplicationHandler, dpi::LogicalSize, event::WindowEvent, event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy}, platform::wayland::WindowAttributesExtWayland, window::{Window, WindowId}};
type Seen = accesskit_winit::Event;
/// What reaches the window from elsewhere: whoever reads the screen, and whoever has the app do something.
enum Note { Seen(Seen), Do(Value, mpsc::Sender<Value>) }
impl From<Seen> for Note { fn from(e: Seen) -> Note { Note::Seen(e) } }

/// Open the window and run until it is closed.
pub fn run(name: &str, size: (u32, u32), mut app: impl App + 'static) {
    if can::command(&mut app) { return }
    let l = EventLoop::<Note>::with_user_event().build().expect("no screen");
    let ctx = egui::Context::default(); look(&ctx);
    let mut s = Shell { name: name.into(), size, app: Box::new(app), ctx, to: l.create_proxy(), on: None, tex: HashMap::new(), next: None, still: vec![] };
    let to = l.create_proxy();
    let door = can::listen(move |q, back| { let _ = to.send_event(Note::Do(q, back)); });
    l.run_app(&mut s).expect("the window failed");
    can::leave(door);
}
/// One frame, and how much room it needs.
fn frame(ctx: &egui::Context, i: egui::RawInput, app: &mut dyn App) -> (egui::FullOutput, egui::Vec2) {
    let mut need = vec2(0.0, 0.0);
    (ctx.run_ui(i, |ui| { egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(20)).show(ui, |ui| { app.ui(ui); need = ui.min_rect().max.to_vec2() + vec2(20.0, 20.0); });
        said(ui.ctx());
        // Every app has this: a right click it has no use for calls an agent to what is under the mouse.
        if ui.input(|i| i.pointer.secondary_clicked()) && !egui::Popup::is_any_open(ui.ctx()) { std::thread::spawn(|| { let _ = tell(json!({ "cmd": "set", "act": format!("about\t{}", id()) })); }); }
    }), need)
}
type Face = softbuffer::Surface<Arc<Window>, Arc<Window>>;
struct Shell { name: String, size: (u32, u32), app: Box<dyn App>, ctx: egui::Context, to: EventLoopProxy<Note>, on: Option<(Arc<Window>, Face, egui_winit::State, accesskit_winit::Adapter)>, tex: HashMap<TextureId, egui::ColorImage>, next: Option<Instant>, still: Vec<(u8, mpsc::Sender<Value>)> }

impl ApplicationHandler<Note> for Shell {
    fn resumed(&mut self, l: &ActiveEventLoop) {
        if self.on.is_some() { return }
        // The window opens large enough for what is in it: some widgets know their size only the second time.
        let (ctx, mut z) = (egui::Context::default(), vec2(self.size.0 as f32, self.size.1 as f32)); look(&ctx);
        for _ in 0..3 { let i = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), z)), ..Default::default() }; z = z.max(frame(&ctx, i, self.app.as_mut()).1.ceil()).min(vec2(1100.0, 760.0)); }
        let a = Window::default_attributes().with_title(&self.name).with_inner_size(LogicalSize::new(z.x, z.y)).with_min_inner_size(LogicalSize::new(240, 160)).with_visible(false).with_name(id(), "");
        let w = Arc::new(l.create_window(a).expect("no window"));
        let st = egui_winit::State::new(self.ctx.clone(), egui::ViewportId::ROOT, &w, Some(w.scale_factor() as f32), None, Some(4096));
        let seen = accesskit_winit::Adapter::with_event_loop_proxy(l, &w, self.to.clone());
        w.set_visible(true);
        // Whatever asks for a new frame from elsewhere, such as work that is done.
        let v = w.clone();
        self.ctx.set_request_repaint_callback(move |i| if i.delay.is_zero() { v.request_redraw() });
        let c = softbuffer::Context::new(w.clone()).expect("no picture");
        let f = softbuffer::Surface::new(&c, w.clone()).expect("no picture");
        w.request_redraw();
        self.on = Some((w, f, st, seen));
    }
    fn user_event(&mut self, _: &ActiveEventLoop, e: Note) {
        use accesskit_winit::WindowEvent::*;
        let e = match e { Note::Seen(e) => e, Note::Do(q, back) if q["still"].is_u64() => {
            // Whoever has just clicked wants to know when the window shows it. What was sent before this may only be read after it, so the second frame is sure to.
            if q["still"] != std::process::id() { let _ = back.send(json!({ "error": "another window" })); } else if let Some((w, ..)) = &self.on { self.still.push((2, back)); w.request_redraw(); }
            return
        } Note::Do(q, back) => {
            let (v, did) = can::call(self.app.as_mut(), &q);
            // The person sees who did what.
            if let Some(d) = did { say_on(&self.ctx, &match q["who"].as_str() { Some(w) if !w.is_empty() => format!("{w}: {d}"), _ => d }); if let Some((w, ..)) = &self.on { w.request_redraw(); } }
            let _ = back.send(v);
            return
        } };
        let Some((w, _, st, _)) = &mut self.on else { return };
        match e.window_event { InitialTreeRequested => self.ctx.enable_accesskit(), ActionRequested(r) => st.egui_input_mut().events.push(egui::Event::AccessKitActionRequest(r)), AccessibilityDeactivated => self.ctx.disable_accesskit() }
        w.request_redraw();
    }
    fn window_event(&mut self, l: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        let Some((w, _, st, seen)) = &mut self.on else { return };
        if matches!(e, WindowEvent::RedrawRequested) { return self.paint() }
        seen.process_event(w, &e);
        if st.on_window_event(w, &e).repaint || matches!(e, WindowEvent::Resized(_)) { w.request_redraw(); }
        if matches!(e, WindowEvent::CloseRequested) { l.exit(); }
    }
    fn about_to_wait(&mut self, l: &ActiveEventLoop) {
        if self.next.is_some_and(|t| t <= Instant::now()) { self.next = None; if let Some((w, ..)) = &self.on { w.request_redraw(); } }
        l.set_control_flow(self.next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}
impl Shell {
    fn paint(&mut self) {
        let Some((w, face, st, seen)) = &mut self.on else { return };
        let z = w.inner_size();
        let (Some(pw), Some(ph)) = (NonZeroU32::new(z.width), NonZeroU32::new(z.height)) else { return };
        let mut input = st.take_egui_input(w);
        let app = &mut self.app;
        let mut step = |i: egui::RawInput| {
            let asked = self.ctx.memory(|m| m.top_modal_layer().is_some());
            let next = egui::RawInput { events: vec![], ..i.clone() };
            let mut o = frame(&self.ctx, i, app.as_mut()).0;
            // A question that was just answered holds back what is under it for one more frame.
            if asked { o.append(frame(&self.ctx, next, app.as_mut()).0); }
            o
        };
        // An agent clicks and types faster than frames are drawn: every press and key is a step of its own, so that none is lost.
        let ends = |e: &egui::Event| matches!(e, egui::Event::PointerButton { .. } | egui::Event::Text(_) | egui::Event::Key { .. } | egui::Event::AccessKitActionRequest(_));
        let mut before: Option<egui::FullOutput> = None;
        while let Some(i) = input.events.iter().position(ends).filter(|i| i + 1 < input.events.len()) {
            let rest = input.events.split_off(i + 1);
            let o = step(input.clone());
            input.events = rest;
            match &mut before { Some(b) => b.append(o), None => before = Some(o) }
        }
        let mut out = step(input);
        if let Some(mut b) = before { b.append(out); out = b; }
        if let Some(t) = out.platform_output.accesskit_update.take() { seen.update_if_active(|| t); }
        st.handle_platform_output(w, std::mem::take(&mut out.platform_output));
        for (id, d) in std::mem::take(&mut out.textures_delta.set).into_iter().flat_map(|(id, l)| l.into_iter().map(move |d| (id, d))) {
            let egui::ImageData::Color(i) = d.image;
            match (d.pos, self.tex.get_mut(&id)) {
                (Some([x, y]), Some(t)) => { let ([w, _], [n, _]) = (t.resolution(), i.resolution()); for (r, l) in i.pixels().chunks_exact(n).enumerate() { t.pixels_mut()[(y + r) * w + x..][..n].copy_from_slice(l); } }
                _ => { self.tex.insert(id, (*i).clone()); }
            }
        }
        let delay = out.viewport_output.get(&egui::ViewportId::ROOT).map_or(Duration::MAX, |v| v.repaint_delay);
        self.next = if delay.is_zero() { w.request_redraw(); None } else { Instant::now().checked_add(delay) };
        if face.resize(pw, ph).is_err() { return }
        let Ok(mut b) = face.buffer_mut() else { return };
        // A little of the app's own colour falls in from the top.
        let (a, h) = (accent(), z.height as f32);
        for (y, row) in b.chunks_exact_mut(z.width as usize).enumerate() { let k = 0.10 * (1.0 - y as f32 / h).powi(2); let m = |f: u8, t: u8| (f as f32 + (t as f32 - f as f32) * k + 0.5) as u32; row.fill(m(BACK.r(), a.r()) << 16 | m(BACK.g(), a.g()) << 8 | m(BACK.b(), a.b())); }
        let s = out.pixels_per_point;
        for p in self.ctx.tessellate(out.shapes, s) {
            let r = p.clip_rect;
            let clip = [r.min.x, r.min.y, r.max.x, r.max.y].map(|v| (v * s).round().max(0.0) as i32);
            let clip = [clip[0], clip[1], clip[2].min(z.width as i32), clip[3].min(z.height as i32)];
            let Primitive::Mesh(m) = &p.primitive else { continue };
            let Some(t) = self.tex.get(&m.texture_id) else { continue };
            for i in m.indices.chunks_exact(3) { triangle(&mut b, z.width as i32, clip, t, m.texture_id == TextureId::default(), [i[0], i[1], i[2]].map(|i| { let v = m.vertices[i as usize]; (pos2(v.pos.x * s, v.pos.y * s), v.uv, v.color) })); }
        }
        for id in std::mem::take(&mut out.textures_delta.free) { self.tex.remove(&id); }
        w.pre_present_notify();
        let _ = b.present();
        self.still.retain_mut(|(n, back)| { *n -= 1; if *n == 0 { let _ = back.send(json!({ "ok": "still" })); } *n > 0 });
        if !self.still.is_empty() { w.request_redraw(); }
    }
}

/// One triangle, by rows. A pixel belongs to it when its middle is inside; neighbours share an edge without a gap or an overlap.
fn triangle(b: &mut [u32], w: i32, clip: [i32; 4], t: &egui::ColorImage, font: bool, v: [(egui::Pos2, egui::Pos2, Color32); 3]) {
    let [p, q, r] = v.map(|v| v.0);
    let area = (q.x - p.x) * (r.y - p.y) - (r.x - p.x) * (q.y - p.y);
    if area.abs() < 1e-6 { return }
    let (size, pixels) = (t.resolution(), t.pixels());
    let val = |v: &(egui::Pos2, egui::Pos2, Color32)| [v.1.x * size[0] as f32, v.1.y * size[1] as f32, v.2.r() as f32, v.2.g() as f32, v.2.b() as f32, v.2.a() as f32];
    let (a, c, d) = (val(&v[0]), val(&v[1]), val(&v[2]));
    let dx: [f32; 6] = std::array::from_fn(|i| ((c[i] - a[i]) * (r.y - p.y) - (d[i] - a[i]) * (q.y - p.y)) / area);
    let dy: [f32; 6] = std::array::from_fn(|i| ((d[i] - a[i]) * (q.x - p.x) - (c[i] - a[i]) * (r.x - p.x)) / area);
    let texel = |x: i32, y: i32| pixels[y.clamp(0, size[1] as i32 - 1) as usize * size[0] + x.clamp(0, size[0] as i32 - 1) as usize].to_array().map(|v| v as f32);
    let put = |o: &mut u32, k: [f32; 4]| {
        let i = 1.0 - k[3] / 255.0;
        let m = |c: f32, s: u32| ((c + ((*o >> s) & 255) as f32 * i + 0.5).min(255.0) as u32) << s;
        *o = m(k[0], 16) | m(k[1], 8) | m(k[2], 0);
    };
    let flat = v[0].1 == v[1].1 && v[1].1 == v[2].1 && v[0].2 == v[1].2 && v[1].2 == v[2].2;
    let (lo, hi) = (p.y.min(q.y).min(r.y), p.y.max(q.y).max(r.y));
    for y in ((lo - 0.5).ceil() as i32).max(clip[1])..((hi - 0.5).ceil() as i32).min(clip[3]) {
        let m = y as f32 + 0.5;
        let (mut l, mut e) = (f32::MAX, f32::MIN);
        for (s, f) in [(p, q), (q, r), (r, p)] {
            // Always from the top, so that both sides of an edge come to the same number.
            let (s, f) = if (s.y, s.x) <= (f.y, f.x) { (s, f) } else { (f, s) };
            if s.y <= m && m < f.y { let x = s.x + (f.x - s.x) * ((m - s.y) / (f.y - s.y)); l = l.min(x); e = e.max(x); }
        }
        let (l, e) = (((l - 0.5).ceil() as i32).max(clip[0]), ((e - 0.5).ceil() as i32).min(clip[2]));
        if l >= e { continue }
        let row = &mut b[(y * w + l) as usize..(y * w + e) as usize];
        let (ox, oy) = (l as f32 + 0.5 - p.x, m - p.y);
        let mut k: [f32; 6] = std::array::from_fn(|i| a[i] + dx[i] * ox + dy[i] * oy);
        if flat {
            let x = texel(k[0] as i32, k[1] as i32);
            let k: [f32; 4] = std::array::from_fn(|i| a[i + 2] * x[i] / 255.0);
            if k[3] >= 254.5 { row.fill((k[0] as u32) << 16 | (k[1] as u32) << 8 | k[2] as u32) } else if k != [0.0; 4] { for o in row { put(o, k) } }
            continue
        }
        for o in row {
            let x = if font { texel(k[0] as i32, k[1] as i32) } else {
                let (u, v) = (k[0] - 0.5, k[1] - 0.5); let (iu, iv) = (u.floor(), v.floor()); let (fu, fv) = (u - iu, v - iv);
                let g = [texel(iu as i32, iv as i32), texel(iu as i32 + 1, iv as i32), texel(iu as i32, iv as i32 + 1), texel(iu as i32 + 1, iv as i32 + 1)];
                std::array::from_fn(|i| (g[0][i] * (1.0 - fu) + g[1][i] * fu) * (1.0 - fv) + (g[2][i] * (1.0 - fu) + g[3][i] * fu) * fv)
            };
            put(o, std::array::from_fn(|i| k[i + 2] * x[i] / 255.0));
            for i in 0..6 { k[i] += dx[i]; }
        }
    }
}
