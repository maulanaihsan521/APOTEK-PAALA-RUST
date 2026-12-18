use eframe::egui;
use egui::{Color32, Margin, RichText, Stroke, Ui};

use crate::icons::IconStore;
use chrono::Datelike;
use serde_json::Value;

use crate::theme::Tokens;

pub fn card_frame(t: &Tokens, padding: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(t.surface)
        .stroke(Stroke::new(1.0, t.border))
        .corner_radius(egui::CornerRadius::same(14))
        .inner_margin(Margin::same(padding))
        .shadow(egui::Shadow { offset: [0, 4], blur: 18, spread: 0, color: t.shadow.gamma_multiply(0.12) })
}

pub fn soft_frame(t: &Tokens, padding: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(t.surface_alt)
        .stroke(Stroke::new(1.0, t.border))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(Margin::same(padding))
}

pub fn icon_box(ui: &mut Ui, store: &mut IconStore, t: &Tokens, name: &str, fg: Color32, bg: Color32, size: f32, icon_px: f32) {
    let frame = egui::Frame::new().fill(bg).corner_radius(egui::CornerRadius::same((size / 3.0).round() as u8));
    let inner = (size - icon_px) / 2.0;
    frame.inner_margin(Margin::same(inner as i8)).show(ui, |ui| {
        store.show(ui, name, fg, icon_px);
    });
}

pub fn tone_colors(t: &Tokens, tone: &str) -> (Color32, Color32) {
    match tone {
        "info" => (t.info, t.info_bg),
        "warning" => (t.warning, t.warning_bg),
        "accent" => (t.accent, t.accent_soft),
        "purple" => (t.purple, t.purple_bg),
        "success" => (t.success, t.success_bg),
        "danger" => (t.danger, t.danger_bg),
        _ => (t.primary, t.primary_soft),
    }
}

pub fn kpi_card(
    ui: &mut Ui,
    store: &mut IconStore,
    t: &Tokens,
    label: &str,
    icon_name: &str,
    tone: &str,
    value: &str,
    hint: &str,
    delta: Option<f64>,
) {
    let (fg, bg) = tone_colors(t, tone);
    card_frame(t, 0).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            let stripe_h = 118.0;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(4.0, stripe_h), egui::Sense::hover());
            ui.painter().rect_filled(rect, egui::CornerRadius { nw: 14, ne: 0, sw: 14, se: 0 }, fg);
            ui.vertical(|ui| {
                ui.set_min_width(180.0);
                let inner = egui::Margin::same(16);
                let _ = inner;
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    icon_box(ui, store, t, icon_name, fg, bg, 40.0, 18.0);
                    ui.add_space(4.0);
                    ui.label(RichText::new(label).size(13.0).color(t.muted));
                });
                ui.add_space(8.0);
                ui.label(RichText::new(value.to_string()).size(28.0).strong().color(t.text));
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    if let Some(d) = delta {
                        let positive = d >= 0.0;
                        let arrow = if positive { "\u{2191}" } else { "\u{2193}" };
                        let (dbg, dfg) = if positive { (t.success_bg, t.success) } else { (t.danger_bg, t.danger_text) };
                        let txt = format!("{arrow} {:.1}%", d.abs()).replace('.', ",");
                        egui::Frame::new().fill(dbg).corner_radius(egui::CornerRadius::same(8)).inner_margin(Margin::symmetric(6, 2)).show(ui, |ui| {
                            ui.label(RichText::new(txt).size(11.0).strong().color(dfg));
                        });
                        ui.add_space(4.0);
                    }
                    ui.label(RichText::new(hint.to_string()).size(12.0).color(t.muted_light));
                });
                ui.add_space(4.0);
            });
        });
    });
}

pub fn stat_tile(ui: &mut Ui, store: &mut IconStore, t: &Tokens, label: &str, icon_name: &str, tone: &str, value: &str, sub: &str) {
    let (fg, bg) = tone_colors(t, tone);
    let fg = if tone == "warning" { t.warning_text } else { fg };
    soft_frame(t, 14).show(ui, |ui| {
        ui.horizontal(|ui| {
            icon_box(ui, store, t, icon_name, fg, bg, 40.0, 17.0);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(label.to_string()).size(12.0).color(t.muted_light));
                ui.label(RichText::new(value.to_string()).size(20.0).strong().color(t.text));
                if !sub.is_empty() {
                    ui.label(RichText::new(sub.to_string()).size(12.0).color(t.muted_light));
                }
            });
        });
    });
}

pub fn section_header(ui: &mut Ui, store: &mut IconStore, t: &Tokens, title: &str, subtitle: &str, icon_name: Option<&str>) {
    ui.horizontal(|ui| {
        if let Some(icon) = icon_name {
            icon_box(ui, store, t, icon, t.primary, t.primary_soft, 38.0, 18.0);
            ui.add_space(4.0);
        }
        ui.vertical(|ui| {
            ui.label(RichText::new(title.to_string()).size(17.0).strong().color(t.text));
            if !subtitle.is_empty() {
                ui.label(RichText::new(subtitle.to_string()).size(13.0).color(t.muted));
            }
        });
    });
}

pub fn segmented_f32(ui: &mut Ui, t: &Tokens, options: &[(&str, &str)], selected: &mut String) -> bool {
    let mut changed = false;
    egui::Frame::new().fill(t.segment_bg).corner_radius(egui::CornerRadius::same(9)).inner_margin(Margin::same(3)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            for (val, label) in options {
                let is_sel = selected == *val;
                let fill = if is_sel { t.surface } else { Color32::TRANSPARENT };
                let text_color = if is_sel { t.primary } else { t.muted };
                let btn = egui::Button::new(RichText::new(*label).color(text_color).size(13.5))
                    .fill(fill)
                    .stroke(Stroke::NONE)
                    .corner_radius(egui::CornerRadius::same(7));
                if ui.add(btn).clicked() {
                    if !is_sel {
                        *selected = val.to_string();
                        changed = true;
                    }
                }
            }
        });
    });
    changed
}

pub fn segmented_i64(ui: &mut Ui, t: &Tokens, options: &[(i64, &str)], selected: &mut i64) -> bool {
    let mut s = selected.to_string();
    let owned: Vec<(String, &str)> = options.iter().map(|(v, l)| (v.to_string(), *l)).collect();
    let refs: Vec<(&str, &str)> = owned.iter().map(|(v, l)| (v.as_str(), *l)).collect();
    let changed = segmented_f32(ui, t, &refs, &mut s);
    if changed {
        *selected = s.parse().unwrap_or(*selected);
    }
    changed
}

pub fn search_input(ui: &mut Ui, store: &mut IconStore, t: &Tokens, placeholder: &str, text: &mut String) {
    egui::Frame::new().fill(t.input_bg).stroke(Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(9)).inner_margin(Margin::symmetric(10, 7)).show(ui, |ui| {
        ui.horizontal(|ui| {
            store.show(ui, "search", t.muted, 15.0);
            ui.add(egui::TextEdit::singleline(text).hint_text(placeholder).frame(egui::Frame::NONE).text_color(t.text).desired_width(f32::INFINITY));
        });
    });
}

#[derive(Clone, Copy, PartialEq)]
pub enum BtnVariant {
    Primary,
    Secondary,
    Outline,
    Ghost,
    Danger,
    DangerSoft,
}

pub fn themed_button(ui: &mut Ui, t: &Tokens, text: &str, variant: BtnVariant, min_height: f32) -> bool {
    let (fill, stroke_c, fg) = match variant {
        BtnVariant::Primary => (t.primary, t.primary, Color32::WHITE),
        BtnVariant::Secondary => (t.primary_soft, t.primary_soft, t.primary),
        BtnVariant::Outline => (t.surface, t.border, t.text),
        BtnVariant::Ghost => (Color32::TRANSPARENT, Color32::TRANSPARENT, t.muted),
        BtnVariant::Danger => (t.danger, t.danger, Color32::WHITE),
        BtnVariant::DangerSoft => (t.danger_bg, t.danger_bg, t.danger_text),
    };
    let btn = egui::Button::new(RichText::new(text.to_string()).color(fg).strong())
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke_c))
        .corner_radius(egui::CornerRadius::same(9))
        .min_size(egui::vec2(0.0, min_height));
    ui.add(btn).clicked()
}

pub fn icon_button(ui: &mut Ui, store: &mut IconStore, t: &Tokens, icon_name: &str, tooltip: &str, size: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, egui::CornerRadius::same(11), t.surface);
    painter.rect_stroke(rect, egui::CornerRadius::same(11), Stroke::new(1.0, if resp.hovered() { t.primary } else { t.border }), egui::StrokeKind::Inside);
    if let Some(tex) = store.texture(ui.ctx(), icon_name, t.text_soft, 19) {
        let ir = egui::Rect::from_center_size(rect.center(), egui::vec2(19.0, 19.0));
        ui.put(ir, egui::Image::new((tex.id(), egui::vec2(19.0, 19.0))));
    }
    resp.on_hover_text(tooltip).clicked()
}

pub fn badge(ui: &mut Ui, t: &Tokens, text: &str, tone: &str) {
    let (fg, bg) = tone_colors(t, tone);
    egui::Frame::new().fill(bg).corner_radius(egui::CornerRadius::same(11)).inner_margin(Margin::symmetric(9, 4)).show(ui, |ui| {
        ui.label(RichText::new(text.to_string()).size(12.0).strong().color(fg));
    });
}

pub fn avatar(ui: &mut Ui, t: &Tokens, initials: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let painter = ui.painter();
    painter.circle_filled(rect.center(), size / 2.0, t.secondary);
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, initials, egui::FontId::proportional(12.0), Color32::WHITE);
}

pub fn initials_of(name: &str) -> String {
    let parts: Vec<&str> = name.split_whitespace().collect();
    match parts.len() {
        0 => "P".to_string(),
        1 => parts[0].chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "P".to_string()),
        _ => parts.iter().take(2).filter_map(|w| w.chars().next()).map(|c| c.to_uppercase().collect::<String>()).collect(),
    }
}

pub fn draw_table(ui: &mut Ui, t: &Tokens, id: &str, headers: &[&str], widths: &[f32], rows: &[Vec<String>]) {
    if rows.is_empty() {
        ui.label(RichText::new("(tidak ada data)").color(t.muted));
        return;
    }
    let avail = (ui.max_rect().width() - 16.0).max(200.0);
    let total_w: f32 = widths.iter().sum();
    let colw: Vec<f32> = widths.iter().map(|w| avail * w / total_w).collect();
    egui::Frame::new().fill(t.table_header).corner_radius(egui::CornerRadius::same(8)).inner_margin(Margin::symmetric(8, 8)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            for (i, h) in headers.iter().enumerate() {
                let w = colw.get(i).copied().unwrap_or(120.0);
                crate::widgets::fixed_cell(ui, egui::vec2(w, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label(RichText::new(*h).size(12.0).strong().color(t.muted));
                });
            }
        });
    });
    let _ = id;
    for (ri, row) in rows.iter().enumerate() {
        let fill = if ri % 2 == 1 { t.surface_alt } else { Color32::TRANSPARENT };
        egui::Frame::new().fill(fill).inner_margin(Margin::symmetric(8, 7)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                for (i, cell) in row.iter().enumerate() {
                    let w = colw.get(i).copied().unwrap_or(120.0);
                    let strong = i == 0;
                    let cell_text = cell.clone();
                    crate::widgets::fixed_cell(ui, egui::vec2(w, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let mut rt = RichText::new(cell_text).size(13.0).color(if strong { t.text } else { t.text_soft });
                        if strong { rt = rt.strong(); }
                        ui.label(rt);
                    });
                }
            });
        });
        let rect = ui.available_rect_before_wrap();
        let _ = rect;
        ui.separator();
    }
}

// ---------- Indonesian number/date formatting (mirrors desktop utils.py) ----------

pub fn fmt_int_dots(n: i64) -> String {
    let sign = if n < 0 { "-" } else { "" };
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    format!("{sign}{out}")
}

pub fn fmt_number_id(v: f64, decimals: usize) -> String {
    if decimals == 0 {
        fmt_int_dots(v.round_ties_even() as i64)
    } else {
        let s = format!("{v:.decimals$}", decimals = decimals);
        let iv = s.split('.').next().unwrap_or("");
        let frac = s.split('.').nth(1).unwrap_or("");
        let neg = iv.starts_with('-');
        let digits = iv.trim_start_matches('-');
        let grouped = fmt_int_dots(digits.parse::<i64>().unwrap_or(0));
        format!("{}{grouped},{frac}", if neg { "-" } else { "" })
    }
}

pub fn fmt_value_number(v: &Value, decimals: usize) -> String {
    match v {
        Value::Null => "\u{2014}".to_string(),
        Value::Number(n) => fmt_number_id(n.as_f64().unwrap_or(0.0), decimals),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub fn rupiah_id(v: f64, decimals: usize) -> String {
    format!("Rp {}", fmt_number_id(v, decimals))
}

pub fn compact_rupiah_id(v: f64) -> String {
    let sign = if v < 0.0 { "-" } else { "" };
    let a = v.abs();
    if a >= 1_000_000_000_000.0 {
        format!("{sign}Rp {} T", fmt_number_id(a / 1_000_000_000_000.0, 1))
    } else if a >= 1_000_000_000.0 {
        format!("{sign}Rp {} M", fmt_number_id(a / 1_000_000_000.0, 1))
    } else if a >= 1_000_000.0 {
        format!("{sign}Rp {} jt", fmt_number_id(a / 1_000_000.0, 1))
    } else if a >= 1_000.0 {
        format!("{sign}Rp {}", fmt_number_id(a / 1000.0, 0))
    } else {
        format!("{sign}Rp {}", fmt_number_id(a, 0))
    }
}

pub fn percent_id(v: &Value, decimals: usize) -> String {
    match v {
        Value::Number(n) => format!("{}%", fmt_number_id(n.as_f64().unwrap_or(0.0), decimals)),
        _ => "\u{2014}".to_string(),
    }
}

const MONTHS_ID: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];

pub fn parse_iso_date(s: &str) -> Option<chrono::NaiveDate> {
    let head = s.get(..10)?;
    chrono::NaiveDate::parse_from_str(head, "%Y-%m-%d").ok()
}

pub fn fmt_date_id(s: &str) -> String {
    match parse_iso_date(s) {
        Some(d) => format!("{:02} {} {}", d.day(), MONTHS_ID[(d.month() - 1) as usize], d.year()),
        None => "\u{2014}".to_string(),
    }
}

pub fn fmt_datetime_id(s: &str) -> String {
    let date_part = s.get(..10).unwrap_or("");
    let time_part = if s.len() > 11 { &s[11..16.min(s.len())] } else { "" };
    if date_part.is_empty() {
        return "\u{2014}".to_string();
    }
    let d = fmt_date_id(date_part);
    if time_part.is_empty() {
        d
    } else {
        format!("{d} \u{2014} {time_part}")
    }
}

pub fn relative_time_id(s: &str) -> String {
    let Some(dt) = parse_iso_datetime(s) else { return "\u{2014}".to_string() };
    let now = chrono::Utc::now().naive_utc();
    let secs = (now - dt).num_seconds();
    if secs < 60 {
        "baru saja".to_string()
    } else if secs < 3600 {
        format!("{} menit lalu", secs / 60)
    } else if secs < 86400 {
        format!("{} jam lalu", secs / 3600)
    } else if secs < 86400 * 30 {
        format!("{} hari lalu", secs / 86400)
    } else {
        fmt_date_id(s)
    }
}

pub fn parse_iso_datetime(s: &str) -> Option<chrono::NaiveDateTime> {
    let clean = s.replace('T', " ").replace('Z', "");
    let clean = clean.trim();
    for fmt in ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M"] {
        if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(clean, fmt) {
            return Some(dt);
        }
    }
    parse_iso_date(clean).map(|d| d.and_hms_opt(0, 0, 0).unwrap_or_default())
}

/// Allocate an exact-size cell and run `add_contents` in a child ui over it.
/// (egui 0.38's `allocate_ui_with_layout` advances the cursor by the content's
/// min rect only, which collapses fixed-size table cells.)
pub fn fixed_cell<R>(
    ui: &mut Ui,
    size: egui::Vec2,
    layout: egui::Layout,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    add_contents(&mut child)
}

/// Force the enclosing frame's min-rect to the full available width so
/// shrink-wrapping cards stretch like the PySide originals.
pub fn expand_width(ui: &mut Ui) {
    let w = ui.available_width();
    if w > 0.0 {
        ui.allocate_exact_size(egui::vec2(w, 0.0), egui::Sense::hover());
    }
}
