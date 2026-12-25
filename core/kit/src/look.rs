//! The look: fonts, spacing, colours, and the one colour that is the app's own.
use crate::*;
use egui::{vec2, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};
use std::sync::{Arc, OnceLock};

pub const BACK: Color32 = Color32::from_rgb(14, 17, 31);
pub const CARD: Color32 = Color32::from_rgb(25, 30, 50);
pub const WHITE: Color32 = Color32::from_rgb(242, 244, 255);
pub const SOFT: Color32 = Color32::from_rgb(154, 163, 191);
pub const BLUE: Color32 = Color32::from_rgb(61, 107, 255);
pub const GREEN: Color32 = Color32::from_rgb(130, 232, 92);
pub const RED: Color32 = Color32::from_rgb(255, 107, 129);
/// What agents do is this colour.
pub const AGENT: Color32 = Color32::from_rgb(122, 162, 255);

/// The app's own colour: that of its icon. Buttons that matter, what is chosen and charts have it.
pub fn accent() -> Color32 {
    static C: OnceLock<Color32> = OnceLock::new();
    *C.get_or_init(|| {
        let icon = std::env::current_exe().ok().and_then(|p| std::fs::read_to_string(p.with_file_name("icon.svg")).ok()).unwrap_or_default();
        icon.split("fill=\"").skip(1).find_map(|t| Color32::from_hex(t.split('"').next()?).ok()).filter(|c| c.to_array()[..3].iter().any(|v| *v < 200)).unwrap_or(BLUE)
    })
}
/// Colours that can be told apart, for the parts of a chart: the app's own first.
pub fn tint(i: usize) -> Color32 {
    const T: [Color32; 7] = [Color32::from_rgb(92, 141, 255), Color32::from_rgb(255, 178, 84), Color32::from_rgb(92, 214, 158), Color32::from_rgb(196, 132, 255), Color32::from_rgb(255, 118, 140), Color32::from_rgb(86, 204, 230), Color32::from_rgb(226, 214, 110)];
    let own = accent(); let far = |a: Color32| (0..3).map(|k| (a[k] as i32 - own[k] as i32).abs()).sum::<i32>() > 150;
    if i == 0 { return own }
    let rest: Vec<_> = T.into_iter().filter(|c| far(*c)).collect(); rest[(i - 1) % rest.len()]
}
/// White or dark, whichever can be read on this colour.
pub fn on(c: Color32) -> Color32 { if 0.3 * c.r() as f32 + 0.59 * c.g() as f32 + 0.11 * c.b() as f32 > 150.0 { BACK } else { WHITE } }

pub(crate) fn look(ctx: &egui::Context) {
    let mut f = FontDefinitions::empty();
    for (n, p, to) in [("inter", "/usr/share/fonts/truetype/inter-vf/InterVariable.ttf", FontFamily::Proportional), ("mono", "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf", FontFamily::Monospace), ("more", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", FontFamily::Proportional)] {
        let Ok(b) = std::fs::read(p) else { continue };
        f.font_data.insert(n.into(), Arc::new(FontData::from_owned(b)));
        f.families.entry(to).or_default().push(n.into());
    }
    if f.font_data.contains_key("more") { f.families.entry(FontFamily::Monospace).or_default().push("more".into()); }
    ctx.set_fonts(f);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.text_styles = [(TextStyle::Heading, 22.0), (TextStyle::Body, 15.0), (TextStyle::Button, 15.0), (TextStyle::Small, 12.5)].map(|(t, z)| (t, FontId::proportional(z))).into();
        s.text_styles.insert(TextStyle::Monospace, FontId::monospace(14.0));
        s.spacing.item_spacing = vec2(10.0, 10.0);
        s.spacing.button_padding = vec2(14.0, 8.0);
        s.spacing.interact_size.y = 34.0;
        s.spacing.text_edit_width = 260.0;
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        (v.panel_fill, v.window_fill, v.extreme_bg_color, v.override_text_color) = (BACK, CARD, Color32::from_rgb(8, 10, 20), Some(WHITE));
        v.selection.bg_fill = accent().gamma_multiply(0.6); v.slider_trailing_fill = true; v.hyperlink_color = Color32::from_rgb(122, 162, 255); v.error_fg_color = RED;
        for (w, c) in [(&mut v.widgets.noninteractive, 25), (&mut v.widgets.inactive, 38), (&mut v.widgets.hovered, 52), (&mut v.widgets.active, 66), (&mut v.widgets.open, 52)] {
            (w.bg_fill, w.weak_bg_fill) = (Color32::from_rgb(c, c + 5, c + 26), Color32::from_rgb(c, c + 5, c + 26));
            (w.corner_radius, w.expansion, w.bg_stroke, w.fg_stroke) = (10.into(), 0.0, Stroke::NONE, Stroke::new(1.5, WHITE));
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(42, 48, 74));
    });
}
