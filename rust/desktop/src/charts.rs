use eframe::egui;
use egui::{Color32, Pos2, Rect, Stroke, Ui, Vec2};

use crate::theme::Tokens;

fn dashed_segment(painter: &egui::Painter, a: Pos2, b: Pos2, stroke: Stroke) {
    let total = a.distance(b);
    if total <= 0.0 {
        return;
    }
    let dir = (b - a) / total;
    let dash = 6.0;
    let gap = 5.0;
    let mut d = 0.0;
    while d < total {
        let end = (d + dash).min(total);
        painter.line_segment([a + dir * d, a + dir * end], stroke);
        d = end + gap;
    }
}

pub fn fmt_num(v: f64) -> String {
    if v.abs() >= 1000.0 {
        let s = format!("{:.0}", v / 1000.0);
        format!("{}rb", s.replace('.', ","))
    } else if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        let mut s = format!("{v:.1}");
        if s.ends_with(".0") {
            s.pop();
            s.pop();
        }
        s.replace('.', ",")
    }
}

pub fn trend_chart(ui: &mut Ui, t: &Tokens, labels: &[String], actual: &[f64], predicted: &[f64], height: f32) {
    let avail_w = ui.available_width().max(280.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, height), egui::Sense::hover());
    let painter = ui.painter().clone();
    let left = 44.0;
    let bottom = 24.0;
    let top = 10.0;
    let right = 10.0;
    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + left, rect.top() + top),
        Pos2::new(rect.right() - right, rect.bottom() - bottom),
    );
    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    for v in actual.iter().chain(predicted.iter()) {
        if v.is_finite() {
            min_v = min_v.min(*v);
            max_v = max_v.max(*v);
        }
    }
    if !min_v.is_finite() {
        min_v = 0.0;
        max_v = 1.0;
    }
    if (max_v - min_v).abs() < 1e-9 {
        max_v = min_v + 1.0;
    }
    let pad = (max_v - min_v) * 0.12;
    let lo = (min_v - pad).min(0.0f64.max(min_v - pad));
    let lo = if min_v >= 0.0 { (min_v - pad).max(0.0) } else { min_v - pad };
    let hi = max_v + pad;
    let _ = lo;
    let y_of = |v: f64| plot.bottom() - ((v - lo) / (hi - lo)) as f32 * plot.height();
    // horizontal dashed gridlines + y labels
    for i in 0..=4 {
        let val = lo + (hi - lo) * i as f64 / 4.0;
        let y = y_of(val);
        dashed_segment(&painter, Pos2::new(plot.left(), y), Pos2::new(plot.right(), y), Stroke::new(1.0, t.border));
        painter.text(
            Pos2::new(plot.left() - 6.0, y),
            egui::Align2::RIGHT_CENTER,
            fmt_num(val),
            egui::FontId::proportional(10.0),
            t.muted_light,
        );
    }
    let n = labels.len().max(actual.len()).max(predicted.len()).max(1);
    let x_of = |i: usize| -> f32 {
        if n <= 1 {
            plot.left() + plot.width() / 2.0
        } else {
            plot.left() + (i as f32 / (n - 1) as f32) * plot.width()
        }
    };
    // area fill under actual
    if actual.len() >= 2 {
        let mut pts: Vec<Pos2> = actual.iter().enumerate().map(|(i, v)| Pos2::new(x_of(i), y_of(*v))).collect();
        pts.push(Pos2::new(x_of(actual.len() - 1), plot.bottom()));
        pts.push(Pos2::new(x_of(0), plot.bottom()));
        // triangle fan fill (convex-safe)
        for w in pts.windows(3) {
            let tri = [w[0], w[1], w[2]];
            painter.add(egui::Shape::convex_polygon(tri.to_vec(), t.primary.gamma_multiply(0.10), Stroke::NONE));
        }
        for w in pts.windows(2) {
            painter.line_segment([w[0], w[1]], Stroke::new(2.4, t.primary));
        }
        for (i, v) in actual.iter().enumerate() {
            let p = Pos2::new(x_of(i), y_of(*v));
            painter.circle_filled(p, 4.0, t.surface);
            painter.circle_stroke(p, 4.0, Stroke::new(2.0, t.primary));
        }
    }
    if predicted.len() >= 2 {
        for i in 0..predicted.len() - 1 {
            dashed_segment(
                &painter,
                Pos2::new(x_of(i), y_of(predicted[i])),
                Pos2::new(x_of(i + 1), y_of(predicted[i + 1])),
                Stroke::new(2.1, t.accent),
            );
        }
        for (i, v) in predicted.iter().enumerate() {
            let p = Pos2::new(x_of(i), y_of(*v));
            painter.circle_filled(p, 4.0, t.surface);
            painter.circle_stroke(p, 4.0, Stroke::new(2.0, t.accent));
        }
    }
    let step = (n / 5).max(1);
    for (i, lab) in labels.iter().enumerate() {
        if i % step == 0 || i + 1 == n {
            painter.text(
                Pos2::new(x_of(i), plot.bottom() + 14.0),
                egui::Align2::CENTER_CENTER,
                lab.clone(),
                egui::FontId::proportional(10.0),
                t.muted_light,
            );
        }
    }
}

pub fn sparkline(ui: &mut Ui, t: &Tokens, values: &[f64], height: f32, color: Color32) {
    let w = ui.available_width().clamp(40.0, 120.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height), egui::Sense::hover());
    if values.len() < 2 {
        return;
    }
    let painter = ui.painter().clone();
    let min_v = values.iter().cloned().fold(f64::INFINITY, f64::min);
    let max_v = values.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let span = (max_v - min_v).abs().max(1e-9);
    let pts: Vec<Pos2> = values.iter().enumerate().map(|(i, v)| {
        let x = rect.left() + 2.0 + (i as f32 / (values.len() - 1) as f32) * (rect.width() - 4.0);
        let y = rect.bottom() - 3.0 - ((v - min_v) / span) as f32 * (rect.height() - 8.0);
        Pos2::new(x, y)
    }).collect();
    let mut area = pts.clone();
    area.push(Pos2::new(rect.left() + 2.0, rect.bottom() - 1.0));
    area.push(Pos2::new(rect.right() - 2.0, rect.bottom() - 1.0));
    for w3 in area.windows(3) {
        painter.add(egui::Shape::convex_polygon(w3.to_vec(), color.gamma_multiply(0.14), Stroke::NONE));
    }
    for w2 in pts.windows(2) {
        painter.line_segment([w2[0], w2[1]], Stroke::new(1.6, color));
    }
    let _ = t;
}

pub fn bar_chart(ui: &mut Ui, t: &Tokens, items: &[(String, f64)], height: f32) {
    let avail_w = ui.available_width().max(280.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, height), egui::Sense::hover());
    let painter = ui.painter().clone();
    let left = 44.0;
    let bottom = 26.0;
    let plot = Rect::from_min_max(Pos2::new(rect.left() + left, rect.top() + 8.0), Pos2::new(rect.right() - 8.0, rect.bottom() - bottom));
    let max_v = items.iter().map(|i| i.1).fold(0.0f64, f64::max).max(1.0);
    for i in 0..=4 {
        let val = max_v * i as f64 / 4.0;
        let y = plot.bottom() - (val / max_v) as f32 * plot.height();
        dashed_segment(&painter, Pos2::new(plot.left(), y), Pos2::new(plot.right(), y), Stroke::new(1.0, t.border));
        painter.text(Pos2::new(plot.left() - 6.0, y), egui::Align2::RIGHT_CENTER, fmt_num(val), egui::FontId::proportional(10.0), t.muted_light);
    }
    if items.is_empty() {
        return;
    }
    let slot = plot.width() / items.len() as f32;
    let bar_w = (slot * 0.62).max(4.0);
    for (i, (label, val)) in items.iter().enumerate() {
        let h = (val / max_v) as f32 * plot.height();
        let x = plot.left() + i as f32 * slot + (slot - bar_w) / 2.0;
        let bar = Rect::from_min_max(Pos2::new(x, plot.bottom() - h), Pos2::new(x + bar_w, plot.bottom()));
        painter.rect_filled(bar, egui::CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 }, t.primary);
        let short: String = label.chars().take(10).collect();
        painter.text(Pos2::new(x + bar_w / 2.0, plot.bottom() + 13.0), egui::Align2::CENTER_CENTER, short, egui::FontId::proportional(9.0), t.muted);
    }
}

pub fn horizontal_bars(ui: &mut Ui, t: &Tokens, items: &[(String, f64, String)]) {
    let max_v = items.iter().map(|i| i.1).fold(0.0f64, f64::max).max(1.0);
    for (label, val, val_text) in items {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(150.0, 18.0), egui::Sense::hover());
            ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, label.clone(), egui::FontId::proportional(12.0), t.text_soft);
            let avail = (ui.available_width() - 54.0).max(40.0);
            let (track, _) = ui.allocate_exact_size(Vec2::new(avail, 10.0), egui::Sense::hover());
            ui.painter().rect_filled(track, egui::CornerRadius::same(5), t.track);
            let fill_w = avail * (*val / max_v) as f32;
            if fill_w > 0.0 {
                let fill_rect = Rect::from_min_max(track.left_center().to_vec2().to_pos2(), Pos2::new(track.left() + fill_w, track.bottom()));
                let fill_rect = Rect::from_min_size(track.min, Vec2::new(fill_w, track.height()));
                ui.painter().rect_filled(fill_rect, egui::CornerRadius::same(5), t.primary);
            }
            ui.label(egui::RichText::new(val_text.clone()).size(12.0).color(t.muted));
        });
        ui.add_space(2.0);
    }
}

pub fn mini_bars(ui: &mut Ui, t: &Tokens, rows: &[(String, i64, Color32, f32)]) {
    // rows: (label, count, color, fraction 0..1)
    for (label, count, color, frac) in rows {
        ui.horizontal(|ui| {
            ui.label(RichText_new(label.clone(), 13.0, t.text_soft));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText_new(count.to_string(), 13.0, t.muted));
            });
        });
        let avail = ui.available_width();
        let (track, _) = ui.allocate_exact_size(Vec2::new(avail, 9.0), egui::Sense::hover());
        ui.painter().rect_filled(track, egui::CornerRadius::same(4), t.track);
        let fw = avail * frac.clamp(0.0, 1.0);
        if fw > 0.0 {
            let fr = Rect::from_min_size(track.min, Vec2::new(fw, track.height()));
            ui.painter().rect_filled(fr, egui::CornerRadius::same(4), *color);
        }
        ui.add_space(4.0);
    }
}

fn RichText_new(text: String, size: f32, color: Color32) -> egui::RichText {
    egui::RichText::new(text).size(size).color(color)
}

pub fn weather_chart(ui: &mut Ui, t: &Tokens, labels: &[String], temperatures: &[f64], rainfall: &[f64], height: f32) {
    let avail_w = ui.available_width().max(280.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, height), egui::Sense::hover());
    let painter = ui.painter().clone();
    if labels.is_empty() {
        painter.text(rect.center(), egui::Align2::CENTER_CENTER, "Belum ada data", egui::FontId::proportional(13.0), t.muted);
        return;
    }
    let left = 44.0;
    let right_m = 48.0;
    let top_m = 26.0;
    let bottom_m = 30.0;
    let plot = Rect::from_min_max(Pos2::new(rect.left() + left, rect.top() + top_m), Pos2::new(rect.right() - right_m, rect.bottom() - bottom_m));
    let max_rain = rainfall.iter().cloned().fold(0.0f64, f64::max) * 1.2;
    let max_rain = if max_rain <= 0.0 { 10.0 } else { max_rain };
    let min_temp = temperatures.iter().cloned().fold(0.0f64, f64::min) - 3.0;
    let max_temp = temperatures.iter().cloned().fold(0.0f64, f64::max) + 3.0;
    let temp_span = (max_temp - min_temp).max(1.0);
    for step in 0..=3 {
        let ratio = step as f32 / 3.0;
        let y = plot.top() + ratio * plot.height();
        dashed_segment(&painter, Pos2::new(plot.left(), y), Pos2::new(plot.right(), y), Stroke::new(1.0, t.border));
        let temp_val = max_temp - (step as f64 / 3.0) * temp_span;
        painter.text(Pos2::new(plot.left() - 8.0, y), egui::Align2::RIGHT_CENTER, format!("{temp_val:.0}\u{b0}"), egui::FontId::proportional(10.0), t.warning);
        let rain_val = max_rain * (1.0 - step as f64 / 3.0);
        let rain_label = if max_rain < 10.0 { format!("{rain_val:.1}") } else { format!("{rain_val:.0}") };
        painter.text(Pos2::new(plot.right() + 8.0, y), egui::Align2::LEFT_CENTER, rain_label, egui::FontId::proportional(10.0), t.info);
    }
    let count = labels.len().max(1);
    let slot = plot.width() / count as f32;
    let bar_w = (slot * 0.52).min(28.0).max(3.0);
    for (i, val) in rainfall.iter().enumerate() {
        let h = (*val / max_rain) as f32 * plot.height();
        let x = plot.left() + slot * i as f32 + (slot - bar_w) / 2.0;
        let bar = Rect::from_min_max(Pos2::new(x, plot.bottom() - h), Pos2::new(x + bar_w, plot.bottom()));
        painter.rect_filled(bar, egui::CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, t.info.gamma_multiply(0.6));
    }
    let points: Vec<Pos2> = temperatures.iter().enumerate().map(|(i, v)| {
        Pos2::new(plot.left() + slot * i as f32 + slot / 2.0, plot.bottom() - ((*v - min_temp) / temp_span) as f32 * plot.height())
    }).collect();
    for w in points.windows(2) {
        painter.line_segment([w[0], w[1]], Stroke::new(2.2, t.warning));
    }
    for p in &points {
        painter.circle_filled(*p, 3.2, t.surface);
        painter.circle_stroke(*p, 3.2, Stroke::new(1.8, t.warning));
    }
    let step = (count / 8).max(1);
    for (i, label) in labels.iter().enumerate() {
        if i % step != 0 && i + 1 != count {
            continue;
        }
        painter.text(Pos2::new(plot.left() + slot * i as f32 + slot / 2.0, plot.bottom() + 16.0), egui::Align2::CENTER_CENTER, label.clone(), egui::FontId::proportional(10.0), t.muted);
    }
    // legend
    painter.circle_filled(Pos2::new(plot.left(), rect.top() + 10.0), 3.5, t.warning);
    painter.text(Pos2::new(plot.left() + 9.0, rect.top() + 14.0), egui::Align2::LEFT_CENTER, "Suhu (\u{b0}C)", egui::FontId::proportional(11.0), t.muted);
    painter.circle_filled(Pos2::new(plot.left() + 88.0, rect.top() + 10.0), 3.5, t.info);
    painter.text(Pos2::new(plot.left() + 97.0, rect.top() + 14.0), egui::Align2::LEFT_CENTER, "Curah hujan (mm)", egui::FontId::proportional(11.0), t.muted);
}
