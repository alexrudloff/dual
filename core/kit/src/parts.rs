//! The parts every app is made of, so that all of them look and work alike.
use crate::*;
use std::time::Duration;
use egui::{pos2, vec2, Align2, Button, FontId, Rect, Response, Stroke};

/// The standard way to have an agent do a part of the work: a button in the agents' colour, a sign that one is at it, and once, when it is done, the answer. Keep the `Help` in the app.
pub type Help = Option<Work<Result<String, String>>>;
pub fn assist(ui: &mut Ui, help: &mut Help, button: &str, text: impl FnOnce() -> String) -> Option<String> {
    let Some(w) = help else {
        if ui.add(Button::new(RichText::new(button).color(AGENT)).stroke(Stroke::new(1.0, AGENT.gamma_multiply(0.5)))).clicked() { *help = Some(ask(ui, text())); }
        return None
    };
    let Some(r) = w.get().cloned() else { ui.horizontal(|ui| { ui.add(egui::Spinner::new().color(AGENT)); soft(ui, "An agent is at it"); }); return None };
    *help = None;
    r.map_err(|e| say(ui, &e)).ok()
}

/// The top of a window: what is done here, from the left, and in `right` the rest, from the right edge inwards.
pub fn toolbar<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R { ui.horizontal(f).inner }
pub fn right<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R { ui.with_layout(Layout::right_to_left(Align::Center), f).inner }
/// One of a few views or choices. True when another one was taken.
pub fn tabs(ui: &mut Ui, on: &mut usize, names: &[&str]) -> bool {
    let was = *on;
    egui::Frame::new().fill(CARD).corner_radius(12).inner_margin(3).show(ui, |ui| ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let (under, id) = (ui.painter().add(egui::Shape::Noop), ui.scope_id().with(names));
        for (i, n) in names.iter().enumerate() {
            let r = ui.add(Button::new(RichText::new(*n).color(if i == *on { WHITE } else { SOFT })).fill(Color32::TRANSPARENT).min_size(vec2(0.0, 28.0)));
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, i == was, *n));
            if i == was {
                let (x, w) = (ui.ctx().animate_value_with_time(id.with("x"), r.rect.left(), 0.12), ui.ctx().animate_value_with_time(id.with("w"), r.rect.width(), 0.12));
                ui.painter().set(under, egui::Shape::rect_filled(Rect::from_min_size(pos2(x, r.rect.top()), vec2(w, r.rect.height())), 10.0, ui.visuals().widgets.hovered.bg_fill));
            }
            if r.clicked() { *on = i; }
        }
    }));
    *on != was
}
/// A line of a list, as wide as there is room: what it is, and at the right something short about it.
pub fn row(ui: &mut Ui, on: bool, text: &str, more: &str) -> Response {
    let (r, a) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
    a.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, if more.is_empty() { text.to_string() } else { format!("{text}, {more}") }));
    let p = ui.painter();
    if on || a.hovered() || a.has_focus() { p.rect_filled(r, 10.0, if on { accent().gamma_multiply(0.45) } else { CARD }); }
    let m = p.text(r.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, more, FontId::proportional(13.0), SOFT);
    let mut j = egui::text::LayoutJob::single_section(text.into(), egui::TextFormat::simple(FontId::proportional(15.0), WHITE));
    j.wrap = egui::text::TextWrapping::truncate_at_width((m.left() - r.left() - 24.0).max(20.0));
    let g = p.layout_job(j);
    p.galley(pos2(r.left() + 12.0, r.center().y - g.size().y / 2.0), g, WHITE);
    a
}
/// A line of a list that can be taken away: `if entry(ui, "Lunch", "Food, 24 Dec", "$12.50") { gone = Some(i) }`.
pub fn entry(ui: &mut Ui, text: &str, about: &str, more: &str) -> bool {
    let gap = ui.spacing().item_spacing.x;
    ui.horizontal(|ui| {
        let (r, a) = ui.allocate_exact_size(vec2(ui.available_width() - 30.0 - gap, if about.is_empty() { 36.0 } else { 46.0 }), Sense::hover());
        a.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, [text, about, more].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ")));
        let p = ui.painter();
        let m = p.text(r.right_center(), Align2::RIGHT_CENTER, more, FontId::proportional(15.0), WHITE);
        let put = |t: &str, y: f32, size: f32, c| { let mut j = egui::text::LayoutJob::single_section(t.into(), egui::TextFormat::simple(FontId::proportional(size), c)); j.wrap = egui::text::TextWrapping::truncate_at_width((m.left() - r.left() - 12.0).max(20.0)); let g = p.layout_job(j); p.galley(pos2(r.left() + 2.0, y - g.size().y / 2.0), g, c); };
        put(text, if about.is_empty() { r.center().y } else { r.top() + 15.0 }, 15.0, WHITE);
        if !about.is_empty() { put(about, r.top() + 34.0, 12.5, SOFT); }
        let (r, x) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
        let x = x.on_hover_text("Delete");
        x.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Delete {text}")));
        if x.hovered() || x.has_focus() { ui.painter().rect_filled(r, 8.0, CARD); }
        let c = Stroke::new(1.6, if x.hovered() { RED } else { SOFT.gamma_multiply(0.6) });
        for k in [1.0, -1.0] { ui.painter().line_segment([r.center() + vec2(-4.5, -4.5 * k), r.center() + vec2(4.5, 4.5 * k)], c); }
        x.clicked()
    }).inner
}
/// A line of a form: its name, and the control. All names are equally wide, so the controls line up.
pub fn line<R>(ui: &mut Ui, name: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(vec2(110.0, 34.0), Layout::left_to_right(Align::Center), |ui| { ui.set_min_width(110.0); ui.add(egui::Label::new(RichText::new(name).color(SOFT)).truncate()); });
        ui.vertical(f).inner
    }).inner
}
/// On or off, said by its name. True when it was changed.
pub fn switch(ui: &mut Ui, on: &mut bool, name: &str) -> bool {
    ui.horizontal(|ui| {
        let (r, mut a) = ui.allocate_exact_size(vec2(44.0, 26.0), Sense::click());
        let l = ui.add(egui::Label::new(name).sense(Sense::click()));
        if a.clicked() || l.clicked() { *on = !*on; a.mark_changed(); }
        a.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, name));
        let k = ui.ctx().animate_bool_with_time(a.id, *on, 0.12);
        ui.painter().rect_filled(r, 13.0, ui.visuals().widgets.hovered.bg_fill.lerp_to_gamma(accent(), k));
        ui.painter().circle_filled(pos2(egui::lerp(r.left() + 13.0..=r.right() - 13.0, k), r.center().y), 9.5, WHITE);
        a.changed()
    }).inner
}
/// One of many, from a list that opens. True when another one was taken.
pub fn pick(ui: &mut Ui, name: &str, now: &mut String, all: &[&str]) -> bool {
    let was = now.clone();
    let r = egui::ComboBox::from_id_salt(name).selected_text(if now.is_empty() { name } else { now.as_str() }).show_ui(ui, |ui| for a in all { ui.selectable_value(now, a.to_string(), *a); });
    named(r.response, name);
    *now != was
}
/// A column at the left for what one chooses from. The rest of the window is what comes after.
pub fn side<R>(ui: &mut Ui, width: f32, f: impl FnOnce(&mut Ui) -> R) -> R { egui::Panel::left("side").exact_size(width).resizable(false).show_separator_line(false).frame(egui::Frame::new().inner_margin(egui::Margin { right: 16, ..Default::default() })).show(ui, f).inner }
/// A few numbers that matter, side by side: `&[("Spent", "€ 1,175"), ("Left", "€ 325")]`.
pub fn stats(ui: &mut Ui, all: &[(&str, &str)]) {
    let gap = ui.spacing().item_spacing.x;
    let w = (ui.available_width() + gap) / all.len().max(1) as f32 - gap;
    ui.horizontal(|ui| for (name, v) in all {
        let (r, a) = ui.allocate_exact_size(vec2(w, 74.0), Sense::hover());
        a.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{name}: {v}")));
        let p = ui.painter();
        p.rect_filled(r, 12.0, CARD);
        p.text(r.left_top() + vec2(14.0, 13.0), Align2::LEFT_TOP, name, FontId::proportional(12.5), SOFT);
        let wide = p.layout_no_wrap(v.to_string(), FontId::proportional(24.0), WHITE).size().x;
        p.text(r.left_bottom() + vec2(14.0, -11.0), Align2::LEFT_BOTTOM, v, FontId::proportional((24.0 * (w - 28.0) / wide.max(1.0)).clamp(12.0, 24.0)), WHITE);
    });
}
/// Bars, one for each name and number, as wide as there is room. The mouse shows the number.
pub fn bars(ui: &mut Ui, height: f32, all: &[(&str, f32)]) {
    let (r, a) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    a.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, all.iter().map(|(n, v)| format!("{n} {v}")).collect::<Vec<_>>().join(", ")));
    let (top, one, p) = (all.iter().fold(0f32, |m, x| m.max(x.1)).max(1e-9), r.width() / all.len().max(1) as f32, ui.painter());
    for (i, (name, v)) in all.iter().enumerate() {
        let x = r.left() + one * (i as f32 + 0.5);
        let (w, h) = ((one * 0.62).min(46.0), ((r.height() - 40.0) * (v / top)).max(3.0));
        let b = Rect::from_min_max(pos2(x - w / 2.0, r.bottom() - 20.0 - h), pos2(x + w / 2.0, r.bottom() - 20.0));
        let over = a.hover_pos().is_some_and(|m| (m.x - x).abs() < one / 2.0);
        p.rect_filled(b, (w / 4.0).min(7.0).min(h / 2.0), if over { accent().lerp_to_gamma(WHITE, 0.25) } else { accent() });
        if over { p.text(b.center_top() - vec2(0.0, 5.0), Align2::CENTER_BOTTOM, v, FontId::proportional(13.0), WHITE); }
        if one > 22.0 || i % (24.0 / one).ceil().max(1.0) as usize == 0 { p.text(pos2(x, r.bottom()), Align2::CENTER_BOTTOM, name, FontId::proportional(12.0), SOFT); }
    }
}
/// How something went over time: one line, lit from below.
pub fn trend(ui: &mut Ui, height: f32, all: &[f32]) {
    let (r, a) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    a.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("from {} to {}", all.first().unwrap_or(&0.0), all.last().unwrap_or(&0.0))));
    if all.len() < 2 { return }
    let (lo, hi) = all.iter().fold((f32::MAX, f32::MIN), |m, v| (m.0.min(*v), m.1.max(*v)));
    let at = |i: usize| pos2(r.left() + r.width() * i as f32 / (all.len() - 1) as f32, r.bottom() - 4.0 - (r.height() - 12.0) * (all[i] - lo) / (hi - lo).max(1e-9));
    let mut m = egui::Mesh::default();
    for i in 0..all.len() {
        m.colored_vertex(at(i), accent().gamma_multiply(0.35)); m.colored_vertex(pos2(at(i).x, r.bottom()), Color32::TRANSPARENT);
        if i > 0 { let k = 2 * i as u32; m.add_triangle(k - 2, k - 1, k); m.add_triangle(k - 1, k, k + 1); }
    }
    ui.painter().add(m);
    ui.painter().add(egui::Shape::line((0..all.len()).map(at).collect(), Stroke::new(2.0, accent())));
    if let Some(x) = a.hover_pos() {
        let i = ((x.x - r.left()) / r.width() * (all.len() - 1) as f32).round().clamp(0.0, all.len() as f32 - 1.0) as usize;
        ui.painter().circle_filled(at(i), 4.5, WHITE);
        ui.painter().text(pos2(at(i).x.clamp(r.left() + 24.0, r.right() - 24.0), r.top()), Align2::CENTER_TOP, all[i], FontId::proportional(13.0), WHITE);
    }
}
/// The parts of a whole: a ring, and what each part is beside it. `show` writes the numbers, such as `money`.
pub fn pie(ui: &mut Ui, height: f32, all: &[(&str, f64)], show: impl Fn(f64) -> String) {
    let (r, a) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    a.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, all.iter().map(|(n, v)| format!("{n}: {}", show(*v))).collect::<Vec<_>>().join(", ")));
    let (sum, p) = (all.iter().map(|x| x.1.max(0.0)).sum::<f64>(), ui.painter());
    if sum <= 0.0 { return }
    let (c, out) = (pos2(r.left() + height / 2.0, r.center().y), height / 2.0 - 2.0);
    let (at, mouse) = (|t: f64, d: f32| { let t = (t * std::f64::consts::TAU) as f32; c + vec2(t.sin(), -t.cos()) * d }, a.hover_pos().map(|m| m - c).filter(|m| (out * 0.62..=out).contains(&m.length())).map(|m| (m.x.atan2(-m.y) as f64 / std::f64::consts::TAU).rem_euclid(1.0)));
    let (mut from, mut mid) = (0.0, show(sum));
    let step = (height / all.len() as f32).min(24.0);
    for (i, (name, v)) in all.iter().enumerate() {
        let (to, colour) = (from + v.max(0.0) / sum, tint(i));
        // The gap between two parts is as wide everywhere.
        let gap = if all.len() > 1 { (1.5 / out as f64 / std::f64::consts::TAU).min((to - from) / 3.0) } else { 0.0 };
        let n = (((to - from) * 90.0).ceil() as usize).max(1);
        let ring: Vec<_> = (0..=n).map(|k| from + gap + (to - from - 2.0 * gap) * k as f64 / n as f64).collect();
        let mut m = egui::Mesh::default();
        // One soft edge at each side.
        for (k, t) in ring.iter().enumerate() {
            for (d, on) in [(out + 0.7, false), (out - 0.7, true), (out * 0.62 + 0.7, true), (out * 0.62 - 0.7, false)] { m.colored_vertex(at(*t, d), if on { colour } else { Color32::TRANSPARENT }); }
            if k > 0 { let o = 4 * k as u32; for j in 0..3 { m.add_triangle(o - 4 + j, o - 3 + j, o + j); m.add_triangle(o - 3 + j, o + j, o + 1 + j); } }
        }
        p.add(m);
        if mouse.is_some_and(|t| t >= from && t < to) { mid = format!("{:.0} %", (to - from) * 100.0); }
        let y = r.center().y + step * (i as f32 + 0.5 - all.len() as f32 / 2.0);
        p.circle_filled(pos2(r.left() + height + 18.0, y), 4.5, colour);
        let w = p.text(pos2(r.left() + height + 32.0, y), Align2::LEFT_CENTER, name, FontId::proportional(14.0), WHITE);
        p.text(pos2((w.right() + 90.0).max(r.left() + height + 190.0).min(r.right()), y), Align2::RIGHT_CENTER, show(*v), FontId::proportional(14.0), SOFT);
        from = to;
    }
    let wide = p.layout_no_wrap(mid.clone(), FontId::proportional(17.0), WHITE).size().x;
    p.text(c, Align2::CENTER_CENTER, mid, FontId::proportional((17.0 * out * 1.1 / wide).min(17.0)), WHITE);
}
/// How far something is, from 0 to 1.
pub fn progress(ui: &mut Ui, done: f32, name: &str) {
    let (r, a) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
    let k = ui.ctx().animate_value_with_time(a.id, done.clamp(0.0, 1.0), 0.2);
    a.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, format!("{name}: {:.0} %", done * 100.0)));
    ui.painter().rect_filled(r, 4.0, CARD);
    if k > 0.0 { ui.painter().rect_filled(Rect::from_min_size(r.min, vec2((r.width() * k).max(8.0), 8.0)), 4.0, accent()); }
}
/// What stands where there is nothing yet, and how to begin.
pub fn empty(ui: &mut Ui, text: &str, how: &str) { ui.add_space((ui.available_height() * 0.3).min(140.0)); ui.vertical_centered(|ui| { ui.label(RichText::new(text).size(17.0)); soft(ui, how); }); }
/// Asks before something is lost for good, while `open`. True once, when the person says yes.
pub fn sure(ui: &mut Ui, open: &mut bool, question: &str, yes: &str) -> bool {
    if !*open { return false }
    let mut ok = false;
    let m = egui::Modal::new(egui::Id::unique(("sure", question))).frame(egui::Frame::new().fill(CARD).corner_radius(16).inner_margin(20)).show(ui.ctx(), |ui| {
        ui.set_width(260.0);
        ui.label(RichText::new(question).size(17.0));
        ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ok = ui.add(Button::new(RichText::new(yes).color(BACK)).fill(RED)).clicked();
            if ui.button("Cancel").clicked() { *open = false; }
        }));
    });
    if ok || m.should_close() { *open = false; }
    ok
}
/// A short word at the bottom of the window that goes away by itself: "Copied", or what went wrong.
pub fn say(ui: &Ui, text: &str) { say_on(ui.ctx(), text) }
pub(crate) fn say_on(ctx: &egui::Context, text: &str) { let t = ctx.input(|i| i.time); ctx.data_mut(|d| d.insert_temp(egui::Id::unique("said"), (text.to_string(), t))); ctx.request_repaint(); }
pub(crate) fn said(ctx: &egui::Context) {
    let Some((text, from)) = ctx.data(|d| d.get_temp::<(String, f64)>(egui::Id::unique("said"))) else { return };
    let left = from + 3.0 - ctx.input(|i| i.time);
    if left <= 0.0 { return ctx.data_mut(|d| d.remove::<(String, f64)>(egui::Id::unique("said"))) }
    egui::Area::new(egui::Id::unique("said")).order(egui::Order::Foreground).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -16.0)).show(ctx, |ui| egui::Frame::new().fill(ui.visuals().widgets.active.bg_fill).corner_radius(12).inner_margin(egui::Margin::symmetric(16, 9)).show(ui, |ui| ui.label(&text)));
    ctx.request_repaint_after(Duration::from_secs_f64(left));
}

/// The one button that matters most.
pub fn main_button(ui: &mut Ui, text: &str) -> Response { ui.add(Button::new(RichText::new(text).color(on(accent()))).fill(accent())) }
/// A button of exactly this size, for a grid of them.
pub fn button_of(ui: &mut Ui, text: &str, w: f32, h: f32, fill: Color32) -> Response { ui.add_sized([w, h], Button::new(RichText::new(text).size(20.0)).fill(fill)) }
/// One number or result that matters, large and at the right.
pub fn big(ui: &mut Ui, text: &str) { let w = ui.available_width(); ui.allocate_ui_with_layout(vec2(w, 58.0), Layout::right_to_left(Align::Center), |ui| {
        // Long ones get smaller before they are cut.
        let wide = ui.painter().layout_no_wrap(text.into(), FontId::proportional(44.0), WHITE).size().x;
        ui.add(egui::Label::new(RichText::new(text).size((44.0 * w / wide.max(1.0)).clamp(18.0, 44.0))).truncate())
    }); }
/// Rows of buttons that fill the rest of the window. The same text twice in a row is one wide button; `colors` are for those that stand out. Returns the one pressed.
pub fn pad(ui: &mut Ui, rows: &[&[&str]], colors: &[(&str, Color32)]) -> Option<String> {
    let (gap, all) = (ui.spacing().item_spacing.x, ui.available_size());
    let h = ((all.y + gap) / rows.len() as f32 - gap).max(30.0);
    let mut hit = None;
    let (_, area) = ui.allocate_space(vec2(all.x, (h + gap) * rows.len() as f32 - gap));
    for (y, row) in rows.iter().enumerate() {
        let (one, mut x) = ((all.x + gap) / row.len() as f32, area.min.x);
        for same in row.chunk_by(|a, b| a == b) {
            let w = one * same.len() as f32;
            let r = egui::Rect::from_min_size(pos2(x, area.min.y + y as f32 * (h + gap)), vec2(w - gap, h));
            let fill = colors.iter().find(|c| c.0 == same[0]).map_or(ui.visuals().widgets.inactive.bg_fill, |c| c.1);
            // Lighter under the mouse, more so while pressed.
            let fill = if ui.rect_contains_pointer(r) { fill.lerp_to_gamma(WHITE, if ui.input(|i| i.pointer.primary_down()) { 0.28 } else { 0.12 }) } else { fill };
            if ui.put(r, Button::new(RichText::new(same[0]).size(20.0).color(on(fill))).fill(fill)).clicked() { hit = Some(same[0].to_string()); }
            x += w;
        }
    }
    hit
}
/// What was typed since the last frame while no field has the keyboard: characters as they are, and "Enter", "Backspace", "Escape", "Delete", "ArrowLeft" and so on by name.
pub fn typed(ui: &Ui) -> Vec<String> {
    if ui.ctx().egui_wants_keyboard_input() { return vec![] }
    ui.input(|i| i.events.iter().filter_map(|e| match e {
        egui::Event::Text(t) => Some(t.clone()),
        egui::Event::Key { key, pressed: true, .. } if matches!(key, Key::Enter | Key::Backspace | Key::Escape | Key::Delete | Key::Tab | Key::Home | Key::End | Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown) => Some(format!("{key:?}")),
        _ => None }).collect())
}
/// A line to type into; `name` is shown while it is empty, and is what agents call it.
pub fn field(ui: &mut Ui, text: &mut String, name: &str) -> Response { let w = ui.available_width().max(60.0).min(if ui.layout().is_horizontal() { 150.0 } else { ui.spacing().text_edit_width }); named(ui.add(TextEdit::singleline(text).hint_text(name).desired_width(w)), name) }
/// What agents call this control, where its text does not say.
pub fn named(r: Response, name: &str) -> Response { r.ctx.accesskit_node_builder(r.id, |b| b.set_label(name)); r }
pub fn title(ui: &mut Ui, text: &str) { ui.label(RichText::new(text).size(22.0).strong()); }
pub fn soft(ui: &mut Ui, text: &str) { ui.label(RichText::new(text).color(SOFT).size(13.0)); }
pub fn card<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R { egui::Frame::new().fill(CARD).corner_radius(12).inner_margin(14).show(ui, f).inner }
