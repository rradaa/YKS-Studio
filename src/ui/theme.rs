use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Frame, Margin, Stroke, Visuals};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(9, 9, 11);
pub const CARD: Color32 = Color32::from_rgb(18, 18, 22);
pub const SURFACE: Color32 = Color32::from_rgb(24, 24, 29);
pub const BORDER: Color32 = Color32::from_rgb(39, 39, 46);
pub const TEXT: Color32 = Color32::from_rgb(244, 244, 245);
pub const MUTED: Color32 = Color32::from_rgb(161, 161, 170);
pub const ACCENT: Color32 = Color32::from_rgb(129, 140, 248);
pub const GREEN: Color32 = Color32::from_rgb(52, 211, 153);
pub const AMBER: Color32 = Color32::from_rgb(251, 191, 36);
pub const ROSE: Color32 = Color32::from_rgb(251, 113, 133);

pub fn setup_theme_and_fonts(ctx: &egui::Context) {
    // Türkçe karakterler (ğ, ü, ş, ı, İ, ö, ç) için Windows sistem fontunu yükle
    let mut fonts = FontDefinitions::default();
    for path in [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("turkish_sans".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "turkish_sans".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("turkish_sans".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);

    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = CARD;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.window_corner_radius = CornerRadius::same(16);
    visuals.extreme_bg_color = Color32::from_rgb(13, 13, 16);
    visuals.faint_bg_color = SURFACE;
    visuals.widgets.noninteractive.bg_fill = CARD;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.bg_fill = SURFACE;
    visuals.widgets.inactive.weak_bg_fill = SURFACE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(10);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(36, 36, 44);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(36, 36, 44);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(10);
    visuals.widgets.active.bg_fill = Color32::from_rgb(48, 48, 60);
    visuals.widgets.active.corner_radius = CornerRadius::same(10);
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(99, 102, 241, 80);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    ctx.set_style(style);
}

pub fn card_frame() -> Frame {
    Frame::NONE
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(16))
}

pub fn stat_card(ui: &mut egui::Ui, title: &str, value: &str, subtitle: &str, value_color: Color32) {
    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(egui::RichText::new(title).size(11.5).color(MUTED));
        ui.add_space(6.0);
        ui.label(egui::RichText::new(value).size(24.0).strong().color(value_color));
        ui.add_space(2.0);
        ui.label(egui::RichText::new(subtitle).size(11.0).color(MUTED));
    });
}
