use eframe::egui;
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Tokens {
    pub bg: egui::Color32,
    pub surface: egui::Color32,
    pub surface_alt: egui::Color32,
    pub surface_soft: egui::Color32,
    pub text: egui::Color32,
    pub text_soft: egui::Color32,
    pub muted: egui::Color32,
    pub muted_light: egui::Color32,
    pub border: egui::Color32,
    pub border_strong: egui::Color32,
    pub primary: egui::Color32,
    pub primary_hover: egui::Color32,
    pub primary_dark: egui::Color32,
    pub primary_soft: egui::Color32,
    pub secondary: egui::Color32,
    pub accent: egui::Color32,
    pub accent_soft: egui::Color32,
    pub success: egui::Color32,
    pub success_bg: egui::Color32,
    pub warning: egui::Color32,
    pub warning_text: egui::Color32,
    pub warning_bg: egui::Color32,
    pub danger: egui::Color32,
    pub danger_text: egui::Color32,
    pub danger_bg: egui::Color32,
    pub info: egui::Color32,
    pub info_text: egui::Color32,
    pub info_bg: egui::Color32,
    pub purple: egui::Color32,
    pub purple_bg: egui::Color32,
    pub sidebar_top: egui::Color32,
    pub sidebar_bottom: egui::Color32,
    pub sidebar_text: egui::Color32,
    pub sidebar_muted: egui::Color32,
    pub sidebar_active: egui::Color32,
    pub sidebar_hover: egui::Color32,
    pub input_bg: egui::Color32,
    pub table_header: egui::Color32,
    pub hover: egui::Color32,
    pub selected: egui::Color32,
    pub segment_bg: egui::Color32,
    pub track: egui::Color32,
    pub scroll: egui::Color32,
    pub shadow: egui::Color32,
}

const fn c(hex: u32) -> egui::Color32 {
    egui::Color32::from_rgb(((hex >> 16) & 0xFF) as u8, ((hex >> 8) & 0xFF) as u8, (hex & 0xFF) as u8)
}

pub const LIGHT: Tokens = Tokens {
    bg: c(0xF5F8FA), surface: c(0xFFFFFF), surface_alt: c(0xF8FBFC), surface_soft: c(0xF1F7F5),
    text: c(0x18343D), text_soft: c(0x3E5B64), muted: c(0x718096), muted_light: c(0x93A3AC),
    border: c(0xE3EBEF), border_strong: c(0xD3E0E5), primary: c(0x087F6B), primary_hover: c(0x076B5A),
    primary_dark: c(0x0B5F52), primary_soft: c(0xE7F6F0), secondary: c(0x0B5F52), accent: c(0x20B58A),
    accent_soft: c(0xDDF4EB), success: c(0x16A36A), success_bg: c(0xE8F7F0), warning: c(0xF2A93B),
    warning_text: c(0xA97412), warning_bg: c(0xFEF4E2), danger: c(0xE55353), danger_text: c(0xC14343),
    danger_bg: c(0xFDECEC), info: c(0x3985D6), info_text: c(0x2F73B9), info_bg: c(0xEAF3FC),
    purple: c(0x8B5CF6), purple_bg: c(0xF1ECFE), sidebar_top: c(0x0B5F52), sidebar_bottom: c(0x073B33),
    sidebar_text: c(0xDCEDE8), sidebar_muted: c(0x8FBBB0), sidebar_active: c(0x108C76), sidebar_hover: c(0x145E52),
    input_bg: c(0xF8FBFC), table_header: c(0xF5F8FA), hover: c(0xF0F7F5), selected: c(0xE6F5F0),
    segment_bg: c(0xEDF2F4), track: c(0xEDF2F5), scroll: c(0xC9D6D3), shadow: c(0x102E28),
};

pub const DARK: Tokens = Tokens {
    bg: c(0x0E1A18), surface: c(0x152622), surface_alt: c(0x1A2D28), surface_soft: c(0x17302B),
    text: c(0xE9F3F0), text_soft: c(0xC4D8D3), muted: c(0x9AAFA9), muted_light: c(0x7E948E),
    border: c(0x263D37), border_strong: c(0x314C45), primary: c(0x1FA98D), primary_hover: c(0x25BA9C),
    primary_dark: c(0x0B5F52), primary_soft: c(0x153B33), secondary: c(0x7FD3BC), accent: c(0x2FC79C),
    accent_soft: c(0x153B33), success: c(0x38C78A), success_bg: c(0x14382C), warning: c(0xF4B454),
    warning_text: c(0xF4C579), warning_bg: c(0x382F1C), danger: c(0xF17878), danger_text: c(0xF49A9A),
    danger_bg: c(0x3A2222), info: c(0x64A8E8), info_text: c(0x8CC2F2), info_bg: c(0x1C2F42),
    purple: c(0xA98BF9), purple_bg: c(0x2A2340), sidebar_top: c(0x0A2B25), sidebar_bottom: c(0x071F1B),
    sidebar_text: c(0xD7E9E4), sidebar_muted: c(0x88A9A1), sidebar_active: c(0x117F6B), sidebar_hover: c(0x123E36),
    input_bg: c(0x1A2D28), table_header: c(0x1A2D28), hover: c(0x1C332D), selected: c(0x1D3F37),
    segment_bg: c(0x20362F), track: c(0x2A403A), scroll: c(0x3B544D), shadow: c(0x000000),
};

pub fn tokens(dark: bool) -> Tokens {
    if dark { DARK } else { LIGHT }
}

pub fn font_scale_factor(scale: &str) -> f32 {
    match scale {
        "small" => 0.92,
        "large" => 1.1,
        _ => 1.0,
    }
}

pub fn load_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let segoe = std::path::Path::new(r"C:\Windows\Fonts\segoeui.ttf");
    if let Ok(bytes) = std::fs::read(segoe) {
        fonts.font_data.insert("SegoeUI".to_string(), Arc::new(egui::FontData::from_owned(bytes)));
        fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "SegoeUI".to_string());
    }
    let consola = std::path::Path::new(r"C:\Windows\Fonts\consola.ttf");
    if let Ok(bytes) = std::fs::read(consola) {
        fonts.font_data.insert("Consolas".to_string(), Arc::new(egui::FontData::from_owned(bytes)));
        fonts.families.entry(egui::FontFamily::Monospace).or_default().insert(0, "Consolas".to_string());
    }
    ctx.set_fonts(fonts);
}

fn make_style(dark: bool, scale: f32) -> egui::Style {
    let t = tokens(dark);
    let mut style = egui::Style::default();
    let sz = |v: f32| egui::FontId::new(v * scale, egui::FontFamily::Proportional);
    style.text_styles = [
        (egui::TextStyle::Heading, sz(28.0)),
        (egui::TextStyle::Body, sz(15.0)),
        (egui::TextStyle::Button, sz(15.0)),
        (egui::TextStyle::Small, sz(13.0)),
        (egui::TextStyle::Monospace, egui::FontId::new(13.0 * scale, egui::FontFamily::Monospace)),
    ].into_iter().collect();
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = t.bg;
    v.window_fill = t.surface;
    v.faint_bg_color = t.surface_alt;
    v.extreme_bg_color = t.input_bg;
    v.override_text_color = Some(t.text);
    v.selection.bg_fill = t.primary;
    v.selection.stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    v.hyperlink_color = t.primary;
    v.text_cursor.stroke = egui::Stroke::new(1.5, t.primary);
    let stroke = egui::Stroke::new(1.0, t.border);
    let stroke_strong = egui::Stroke::new(1.0, t.border_strong);
    v.widgets.noninteractive.bg_fill = t.surface;
    v.widgets.noninteractive.weak_bg_fill = t.surface_alt;
    v.widgets.noninteractive.bg_stroke = stroke;
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, t.text);
    v.widgets.inactive.bg_fill = t.surface;
    v.widgets.inactive.weak_bg_fill = t.input_bg;
    v.widgets.inactive.bg_stroke = stroke;
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, t.text);
    v.widgets.hovered.bg_fill = t.hover;
    v.widgets.hovered.bg_stroke = stroke_strong;
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, t.primary);
    v.widgets.active.bg_fill = t.primary;
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, t.primary);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    v.widgets.open.bg_fill = t.selected;
    v.widgets.open.bg_stroke = stroke_strong;
    v.selection.bg_fill = t.primary;
    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
    style.spacing.window_margin = egui::Margin::same(0);
    style
}

pub fn apply(ctx: &egui::Context, dark: bool, scale: f32) {
    // egui keeps a separate style per theme; set both so widgets render
    // with our tokens regardless of the detected system theme, and force
    // the active theme to follow the app's own light/dark setting.
    ctx.set_style_of(egui::Theme::Light, make_style(false, scale));
    ctx.set_style_of(egui::Theme::Dark, make_style(true, scale));
    ctx.set_theme(if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
}

pub fn hex_color(color: egui::Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b())
}

pub fn lerp_color(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    egui::Color32::from_rgb(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()))
}
