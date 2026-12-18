use eframe::egui;
use egui::{Color32, RichText, Ui};
use chrono::Datelike;
use serde_json::{Value, json};

use crate::charts;
use crate::theme::Tokens;
use crate::widgets::{self, BtnVariant};
use crate::pages::{combo_field, date_button, download_export, export_path, field_label, urlenc, SalesState, StockState, WeatherState};
use crate::DesktopApp;

pub fn fmt_date_short(s: &str) -> String {
    match widgets::parse_iso_date(s) {
        Some(d) => {
            const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];
            format!("{:02} {}", d.day(), M[(d.month() - 1) as usize])
        }
        None => "—".to_string(),
    }
}

pub fn fnum(v: &Value, decimals: usize) -> String {
    widgets::fmt_value_number(v, decimals)
}

pub fn long_client() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(620))
        .build()
        .unwrap_or_default()
}

// ---------------- Prediction ----------------

#[derive(Default)]
pub struct PredictionState {
    pub medicines: Vec<Value>,
    pub medicine_id: String,
    pub model: String,
    pub horizon: i64,
    pub auto_date: bool,
    pub start_date: String,
    pub latest: Value,
    pub series: Value,
    pub history: Vec<Value>,
    pub notice: String,
    pub notice_tone: String,
    pub attempted: bool,
}

impl PredictionState {
    pub fn new() -> Self {
        PredictionState {
            model: "auto".to_string(),
            horizon: 4,
            auto_date: true,
            start_date: "2026-01-05".to_string(),
            ..Default::default()
        }
    }
    pub fn load_prediction(app: &mut DesktopApp) {
        if app.prediction.medicines.is_empty() {
            if let Some(v) = app.get_json("/api/predictions/options") {
                let arr = v.as_array().cloned().unwrap_or_else(|| {
                    v.get("medicines").and_then(|x| x.as_array()).cloned().unwrap_or_default()
                });
                app.prediction.medicines = arr;
            }
            if app.prediction.medicine_id.is_empty() {
                if let Some(first) = app.prediction.medicines.first() {
                    if let Some(id) = first.get("id").and_then(|v| v.as_i64()) {
                        app.prediction.medicine_id = id.to_string();
                    }
                }
            }
        }
        if app.prediction.medicine_id.is_empty() {
            return;
        }
        let mid = app.prediction.medicine_id.clone();
        app.prediction.attempted = true;
        match app.get_json(&format!("/api/predictions/latest?medicine_id={mid}")) {
            Some(v) => {
                app.prediction.latest = v;
                app.prediction.notice.clear();
            }
            None => {
                app.prediction.latest = Value::Null;
            }
        }
        if let Some(s) = app.get_json(&format!("/api/predictions/series?medicine_id={mid}&weeks=52")) {
            app.prediction.series = s;
        }
        if let Some(h) = app.get_json(&format!("/api/predictions/history?medicine_id={mid}&limit=10")) {
            app.prediction.history = h.as_array().cloned().unwrap_or_else(|| {
                h.get("items").and_then(|x| x.as_array()).cloned().unwrap_or_default()
            });
        }
    }
    fn run(app: &mut DesktopApp) {
        let Ok(mid) = app.prediction.medicine_id.parse::<i64>() else {
            app.show_toast("Pilih obat terlebih dahulu.", "error");
            return;
        };
        let mut payload = json!({
            "medicine_id": mid,
            "horizon_weeks": app.prediction.horizon,
            "model_name": app.prediction.model,
            "save": true,
        });
        if !app.prediction.auto_date && !app.prediction.start_date.is_empty() {
            payload["start_date"] = json!(app.prediction.start_date);
        }
        app.prediction.notice = "Menjalankan model prediksi...".to_string();
        app.prediction.notice_tone = "info".to_string();
        let client = long_client();
        let token = app.token.clone().unwrap_or_default();
        match client.post(format!("{}/api/predictions/run", app.base_url)).header("Authorization", format!("Bearer {token}")).json(&payload).send() {
            Ok(r) if r.status().is_success() => {
                let name = r.json::<Value>().ok()
                    .and_then(|v| v.get("medicine").and_then(|m| m.get("name")).and_then(|x| x.as_str()).map(|s| s.to_string()))
                    .unwrap_or_else(|| "Obat".to_string());
                app.show_toast(&format!("Prediksi {name} berhasil dibuat."), "success");
                app.prediction.notice.clear();
                PredictionState::load_prediction(app);
            }
            Ok(r) => {
                let status = r.status().as_u16();
                let detail = r.json::<Value>().ok().and_then(|v| v.get("detail").and_then(|d| d.as_str()).map(|s| s.to_string())).unwrap_or_default();
                app.prediction.notice = if detail.is_empty() { format!("Prediksi gagal (HTTP {status}).") } else { detail };
                app.prediction.notice_tone = "danger".to_string();
            }
            Err(e) => {
                app.prediction.notice = format!("Prediksi gagal: {e}");
                app.prediction.notice_tone = "danger".to_string();
            }
        }
    }
    fn train_all(app: &mut DesktopApp) {
        app.prediction.notice = "Melatih semua model...".to_string();
        app.prediction.notice_tone = "info".to_string();
        let client = long_client();
        let token = app.token.clone().unwrap_or_default();
        match client.post(format!("{}/api/predictions/train-all", app.base_url)).header("Authorization", format!("Bearer {token}")).send() {
            Ok(r) if r.status().is_success() => {
                app.show_toast("Semua model selesai dilatih.", "success");
                app.prediction.notice.clear();
                PredictionState::load_prediction(app);
            }
            Ok(r) => {
                app.prediction.notice = format!("Pelatihan gagal (HTTP {}).", r.status().as_u16());
                app.prediction.notice_tone = "danger".to_string();
            }
            Err(e) => {
                app.prediction.notice = format!("Pelatihan gagal: {e}");
                app.prediction.notice_tone = "danger".to_string();
            }
        }
    }
}

pub const MODEL_LABELS: [(&str, &str); 4] = [
    ("auto", "Otomatis (WAPE terkecil)"),
    ("random_forest", "Random Forest Regression"),
    ("decision_tree", "Decision Tree Regression"),
    ("linear_regression", "Linear Regression"),
];

pub fn model_label(name: &str) -> String {
    MODEL_LABELS.iter().find(|(k, _)| *k == name).map(|(_, l)| l.to_string()).unwrap_or_else(|| name.to_string())
}

pub fn render_prediction(app: &mut DesktopApp, ui: &mut Ui) {
    let t = app.tokens(ui.ctx());
    if !app.prediction.notice.is_empty() {
        let (msg, tone) = (app.prediction.notice.clone(), app.prediction.notice_tone.clone());
        app.banner(ui, &t, &msg, if tone.is_empty() { "info" } else { &tone });
        ui.add_space(6.0);
    }
    let is_admin = app.is_admin();
    widgets::card_frame(&t, 14).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(9.0, 0.0);
            crate::widgets::fixed_cell(ui, egui::vec2(300.0, 58.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                let mut opts: Vec<(String, String)> = Vec::new();
                for m in &app.prediction.medicines {
                    if let (Some(id), Some(name)) = (m.get("id").and_then(|v| v.as_i64()), m.get("name").and_then(|v| v.as_str())) {
                        let unit = m.get("unit").and_then(|v| v.as_str()).unwrap_or("");
                        opts.push((id.to_string(), format!("{name} · {unit}")));
                    }
                }
                let before = app.prediction.medicine_id.clone();
                combo_field(ui, &t, "Obat", &opts, &mut app.prediction.medicine_id);
                if app.prediction.medicine_id != before {
                    PredictionState::load_prediction(app);
                }
            });
            crate::widgets::fixed_cell(ui, egui::vec2(240.0, 58.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                let opts: Vec<(String, String)> = MODEL_LABELS.iter().map(|(k, l)| (k.to_string(), l.to_string())).collect();
                combo_field(ui, &t, "Model", &opts, &mut app.prediction.model);
            });
            crate::widgets::fixed_cell(ui, egui::vec2(170.0, 58.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                let opts: Vec<(String, String)> = vec![
                    ("2".to_string(), "2 Pekan".to_string()),
                    ("4".to_string(), "4 Pekan".to_string()),
                    ("8".to_string(), "8 Pekan".to_string()),
                    ("12".to_string(), "12 Pekan".to_string()),
                ];
                let mut hs = app.prediction.horizon.to_string();
                if combo_field(ui, &t, "Horizon", &opts, &mut hs) {
                    app.prediction.horizon = hs.parse().unwrap_or(4);
                    PredictionState::load_prediction(app);
                }
            });
            ui.vertical(|ui| {
                field_label(ui, &t, "Tanggal mulai");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut app.prediction.start_date).desired_width(110.0).hint_text("YYYY-MM-DD"));
                    ui.checkbox(&mut app.prediction.auto_date, "Otomatis");
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.vertical(|ui| {
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        if widgets::themed_button(ui, &t, "Jalankan Prediksi", BtnVariant::Primary, 40.0) {
                            PredictionState::run(app);
                        }
                        if is_admin && widgets::themed_button(ui, &t, "Latih Semua", BtnVariant::Outline, 40.0) {
                            PredictionState::train_all(app);
                        }
                    });
                });
            });
        });
    });
    ui.add_space(6.0);
    let latest = app.prediction.latest.clone();
    let series = app.prediction.series.clone();
    let available = latest.get("available").and_then(|v| v.as_bool()).unwrap_or(false);
    if app.prediction.attempted && !available {
        let msg = latest.get("message").and_then(|v| v.as_str()).unwrap_or("Belum ada hasil prediksi untuk obat ini. Jalankan analisis terlebih dahulu.").to_string();
        app.banner(ui, &t, &msg, "info");
        ui.add_space(6.0);
    }
    let medicine = latest.get("medicine").cloned().unwrap_or(Value::Null);
    let unit = medicine.get("unit").and_then(|v| v.as_str()).unwrap_or("unit").to_string();
    let forecast: Vec<Value> = latest.get("forecast").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let metrics = latest.get("metrics").cloned().unwrap_or(Value::Null);
    let model_name = latest.get("model_name").and_then(|v| v.as_str()).unwrap_or("random_forest").to_string();
    let model_metric = metrics.get(&model_name).cloned().unwrap_or(Value::Null);
    let total: f64 = forecast.iter().filter_map(|f| f.get("predicted").and_then(|v| v.as_f64())).sum();
    let average = if series.get("available").and_then(|v| v.as_bool()).unwrap_or(false) {
        Some(series.get("average").and_then(|v| v.as_f64()).unwrap_or(0.0))
    } else { None };
    let avail = ui.available_width();
    let tw = (avail - 36.0) / 4.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);
        let tiles = [
            ("Rata-rata historis", "chart-column", "primary",
             average.map(|a| format!("{} {unit}", widgets::fmt_number_id(a, 0))).unwrap_or_else(|| "—".to_string()),
             format!("{} pekan aktif", series.get("active_weeks").and_then(|v| v.as_i64()).unwrap_or(0))),
            ("Total prakiraan", "trending-up", "accent",
             if available { format!("{} {unit}", widgets::fmt_number_id(total, 0)) } else { "—".to_string() },
             format!("{} pekan mulai {}", latest.get("horizon_weeks").and_then(|v| v.as_i64()).unwrap_or(4), widgets::fmt_date_id(latest.get("start_date").and_then(|v| v.as_str()).unwrap_or("")))),
            ("WAPE", "target", "warning",
             widgets::percent_id(model_metric.get("wape").unwrap_or(&Value::Null), 2),
             format!("MAE {} · RMSE {}", fnum(model_metric.get("mae").unwrap_or(&Value::Null), 2), fnum(model_metric.get("rmse").unwrap_or(&Value::Null), 2))),
            ("Akurasi indikatif", "badge-check", "success",
             widgets::percent_id(model_metric.get("accuracy_indikatif").unwrap_or(&Value::Null), 2),
             "100% \u{2212} WAPE".to_string()),
        ];
        for (label, icon, tone, value, sub) in tiles {
            crate::widgets::fixed_cell(ui, egui::vec2(tw, 96.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(tw);
                widgets::stat_tile(ui, &mut app.icons, &t, label, icon, tone, &value, &sub);
            });
        }
    });
    ui.add_space(6.0);
    // forecast chart + feature importance
    let avail_w = (ui.max_rect().width() - 16.0).max(200.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);
        crate::widgets::fixed_cell(ui, egui::vec2((avail_w - 12.0) * 0.62, 380.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            widgets::card_frame(&t, 17).show(ui, |ui| {
                ui.horizontal(|ui| {
                    widgets::section_header(ui, &mut app.icons, &t, "Grafik Prakiraan", "Historis aktual dan hasil prakiraan ke depan.", Some("chart-column"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if available {
                            widgets::badge(ui, &t, "MODEL AKTUAL", "success");
                        }
                    });
                });
                ui.add_space(6.0);
                let hist: Vec<Value> = if series.get("available").and_then(|v| v.as_bool()).unwrap_or(false) {
                    let mut h = series.get("history").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                    let n = h.len();
                    if n > 16 { h = h[n - 16..].to_vec(); }
                    h
                } else { Vec::new() };
                let mut labels: Vec<String> = hist.iter().map(|h| fmt_date_short(h.get("week").and_then(|v| v.as_str()).unwrap_or(""))).collect();
                let actual: Vec<f64> = hist.iter().map(|h| h.get("demand").and_then(|v| v.as_f64()).unwrap_or(0.0)).collect();
                let fc_vals: Vec<f64> = forecast.iter().map(|f| f.get("predicted").and_then(|v| v.as_f64()).unwrap_or(0.0)).collect();
                for f in &forecast {
                    labels.push(fmt_date_short(f.get("date").and_then(|v| v.as_str()).unwrap_or("")));
                }
                let mut predicted = actual.clone();
                predicted.extend(fc_vals.iter().copied());
                if labels.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(60.0);
                        ui.label(RichText::new("Belum ada data").color(t.muted));
                    });
                } else {
                    charts::trend_chart(ui, &t, &labels, &actual, &predicted, 285.0);
                }
                // forecast table
                if !forecast.is_empty() {
                    ui.add_space(4.0);
                    let rows: Vec<Vec<String>> = forecast.iter().enumerate().map(|(i, f)| vec![
                        format!("Pekan {}", f.get("week_number").and_then(|v| v.as_i64()).unwrap_or(i as i64 + 1)),
                        widgets::fmt_date_id(f.get("date").and_then(|v| v.as_str()).unwrap_or("")),
                        format!("{} {unit}", fnum(f.get("predicted").unwrap_or(&Value::Null), 0)),
                        fnum(f.get("lower_bound").unwrap_or(&Value::Null), 0),
                        fnum(f.get("upper_bound").unwrap_or(&Value::Null), 0),
                    ]).collect();
                    widgets::draw_table(ui, &t, "forecast", &["Periode", "Tanggal", "Prediksi", "Batas bawah", "Batas atas"], &[120.0, 160.0, 140.0, 120.0, 120.0], &rows);
                }
            });
        });
        crate::widgets::fixed_cell(ui, egui::vec2((avail_w - 12.0) * 0.38, 380.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            widgets::card_frame(&t, 17).show(ui, |ui| {
                widgets::section_header(ui, &mut app.icons, &t, "Kontribusi Fitur", "Faktor terpenting pada model terbaru.", Some("brain"));
                ui.add_space(6.0);
                let feats: Vec<(String, f64, String)> = latest.get("feature_importance").and_then(|v| v.as_array()).map(|a| {
                    a.iter().take(9).map(|f| (
                        f.get("label").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        f.get("importance").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        format!("{}%", widgets::fmt_number_id(f.get("importance").and_then(|v| v.as_f64()).unwrap_or(0.0) * 100.0, 1)),
                    )).collect()
                }).unwrap_or_default();
                if feats.is_empty() {
                    ui.label(RichText::new("Belum ada data kontribusi fitur.").color(t.muted));
                } else {
                    charts::horizontal_bars(ui, &t, &feats);
                }
                ui.add_space(6.0);
                ui.label(RichText::new("Kontribusi fitur dari model terbaru. Cuaca dan pola musiman dapat memengaruhi permintaan.").size(12.0).color(t.muted_light));
                ui.add_space(10.0);
                widgets::section_header(ui, &mut app.icons, &t, "Informasi Model", "", Some("info"));
                ui.add_space(6.0);
                let requested = latest.get("params").and_then(|p| p.get("requested_model")).and_then(|v| v.as_str()).unwrap_or(&model_name).to_string();
                let info_rows: Vec<(String, String)> = vec![
                    ("Obat".to_string(), medicine.get("name").and_then(|v| v.as_str()).unwrap_or("-").to_string()),
                    ("Model".to_string(), format!("{}{}", model_label(&model_name), if requested == "auto" { " · dipilih otomatis" } else { "" })),
                    ("Periode latih".to_string(), format!("{} – {}", widgets::fmt_date_id(latest.get("train_start").and_then(|v| v.as_str()).unwrap_or("")), widgets::fmt_date_id(latest.get("train_end").and_then(|v| v.as_str()).unwrap_or("")))),
                    ("Ukuran data".to_string(), format!("{} / {} baris", widgets::fmt_int_dots(latest.get("train_size").and_then(|v| v.as_i64()).unwrap_or(0)), widgets::fmt_int_dots(latest.get("test_size").and_then(|v| v.as_i64()).unwrap_or(0)))),
                    ("MAE / RMSE".to_string(), format!("{} / {} {unit}", fnum(model_metric.get("mae").unwrap_or(&Value::Null), 2), fnum(model_metric.get("rmse").unwrap_or(&Value::Null), 2))),
                    ("WAPE / MAPE".to_string(), format!("{} / {}", widgets::percent_id(model_metric.get("wape").unwrap_or(&Value::Null), 2), widgets::percent_id(model_metric.get("mape").unwrap_or(&Value::Null), 2))),
                    ("Horizon".to_string(), format!("{} pekan", latest.get("horizon_weeks").and_then(|v| v.as_i64()).unwrap_or(4))),
                    ("Dibuat".to_string(), widgets::fmt_datetime_id(latest.get("created_at").and_then(|v| v.as_str()).unwrap_or(""))),
                ];
                for (k, v) in &info_rows {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{k}:")).size(12.0).color(t.muted));
                        ui.label(RichText::new(v.clone()).size(12.0).color(t.text));
                    });
                }
                if let Some(run_id) = latest.get("id").and_then(|v| v.as_i64()) {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if widgets::themed_button(ui, &t, "Ekspor CSV", BtnVariant::Outline, 36.0) {
                            download_export(app, &format!("/api/predictions/{run_id}/export?fmt=csv"), "Prediksi.csv");
                        }
                        if widgets::themed_button(ui, &t, "Ekspor XLSX", BtnVariant::Ghost, 36.0) {
                            download_export(app, &format!("/api/predictions/{run_id}/export?fmt=xlsx"), "Prediksi.xlsx");
                        }
                    });
                }
            });
        });
    });
    ui.add_space(6.0);
    // backtest + comparison
    let avail_w = (ui.max_rect().width() - 16.0).max(200.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);
        crate::widgets::fixed_cell(ui, egui::vec2((avail_w - 12.0) * 0.55, 300.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            widgets::card_frame(&t, 17).show(ui, |ui| {
                widgets::section_header(ui, &mut app.icons, &t, "Uji Balik (Backtest)", "Aktual vs prediksi pada data uji terakhir.", Some("history"));
                ui.add_space(6.0);
                let bt: Vec<Value> = latest.get("backtest").and_then(|v| v.as_array()).map(|a| {
                    let n = a.len();
                    if n > 20 { a[n - 20..].to_vec() } else { a.clone() }
                }).unwrap_or_default();
                if bt.is_empty() {
                    ui.label(RichText::new("Belum ada data backtest.").color(t.muted));
                } else {
                    let labels: Vec<String> = bt.iter().map(|b| fmt_date_short(b.get("week").and_then(|v| v.as_str()).unwrap_or(""))).collect();
                    let act: Vec<f64> = bt.iter().map(|b| b.get("actual").and_then(|v| v.as_f64()).unwrap_or(0.0)).collect();
                    let pred: Vec<f64> = bt.iter().map(|b| b.get("predicted").and_then(|v| v.as_f64()).unwrap_or(0.0)).collect();
                    charts::trend_chart(ui, &t, &labels, &act, &pred, 220.0);
                }
            });
        });
        crate::widgets::fixed_cell(ui, egui::vec2((avail_w - 12.0) * 0.45, 300.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            widgets::card_frame(&t, 17).show(ui, |ui| {
                widgets::section_header(ui, &mut app.icons, &t, "Perbandingan Model", "Metrik ketiga model pada data uji.", Some("chart-column"));
                ui.add_space(6.0);
                let mut rows: Vec<Vec<String>> = Vec::new();
                let mut best_wape = f64::INFINITY;
                for name in ["random_forest", "decision_tree", "linear_regression"] {
                    if let Some(m) = metrics.get(name) {
                        if let Some(w) = m.get("wape").and_then(|v| v.as_f64()) {
                            if w < best_wape { best_wape = w; }
                        }
                    }
                }
                for name in ["random_forest", "decision_tree", "linear_regression"] {
                    if let Some(m) = metrics.get(name) {
                        let star = if name == model_name { "  \u{2605}" } else { "" };
                        let wape_txt = widgets::percent_id(m.get("wape").unwrap_or(&Value::Null), 2);
                        rows.push(vec![
                            format!("{}{star}", model_label(name)),
                            fnum(m.get("mae").unwrap_or(&Value::Null), 2),
                            fnum(m.get("rmse").unwrap_or(&Value::Null), 2),
                            wape_txt,
                        ]);
                    }
                }
                let _ = best_wape;
                if rows.is_empty() {
                    ui.label(RichText::new("Belum ada data perbandingan.").color(t.muted));
                } else {
                    widgets::draw_table(ui, &t, "comparison", &["Model", "MAE", "RMSE", "WAPE"], &[260.0, 120.0, 120.0, 120.0], &rows);
                }
            });
        });
    });
    ui.add_space(6.0);
    widgets::card_frame(&t, 16).show(ui, |ui| {
        widgets::section_header(ui, &mut app.icons, &t, "Riwayat Prediksi", "Jejak analisis terakhir untuk obat ini.", Some("history"));
        ui.add_space(6.0);
        let rows: Vec<Vec<String>> = app.prediction.history.iter().map(|r| {
            let m = r.get("metrics").and_then(|x| x.get(r.get("model_name").and_then(|v| v.as_str()).unwrap_or(""))).cloned().unwrap_or(Value::Null);
            let status = r.get("status").and_then(|v| v.as_str()).unwrap_or("-");
            let status_lower = status.to_lowercase();
            let status_label = match status_lower.as_str() {
                "completed" => "Selesai",
                "failed" => "Gagal",
                "running" => "Diproses",
                other => other,
            };
            vec![
                widgets::fmt_datetime_id(r.get("created_at").and_then(|v| v.as_str()).unwrap_or("")),
                r.get("medicine_name").and_then(|v| v.as_str()).unwrap_or("-").to_string(),
                r.get("model_label").and_then(|v| v.as_str()).unwrap_or("-").to_string(),
                format!("{} pekan", r.get("horizon_weeks").and_then(|v| v.as_i64()).unwrap_or(0)),
                widgets::percent_id(m.get("wape").unwrap_or(&Value::Null), 2),
                status_label.to_string(),
            ]
        }).collect();
        if rows.is_empty() {
            ui.label(RichText::new("Belum ada riwayat prediksi.").color(t.muted));
        } else {
            widgets::draw_table(ui, &t, "pred_history", &["Waktu", "Obat", "Model", "Horizon", "WAPE", "Status"], &[200.0, 240.0, 240.0, 120.0, 120.0, 120.0], &rows);
        }
    });
    let _ = urlenc;
    let _ = date_button;
    let _ = export_path;
}


// ---------------- Procurement ----------------

#[derive(Default)]
pub struct ProcurementState {
    pub loaded: bool,
    pub current: Value,
    pub history: Vec<Value>,
    pub selected_id: i64,
    pub notice: String,
}

impl ProcurementState {
    pub fn new() -> Self {
        ProcurementState::default()
    }
    pub fn load_procurement(app: &mut DesktopApp) {
        if app.procurement.selected_id > 0 {
            if let Some(v) = app.get_json(&format!("/api/procurement/{}", app.procurement.selected_id)) {
                app.procurement.current = v;
            }
        }
        if matches!(app.procurement.current, Value::Null) || app.procurement.current.get("id").is_none() {
            if let Some(v) = app.get_json("/api/procurement/latest") {
                app.procurement.current = v;
                app.procurement.selected_id = app.procurement.current.get("id").and_then(|x| x.as_i64()).unwrap_or(0);
            }
        }
        ProcurementState::refresh_history(app);
        app.procurement.loaded = true;
    }
    pub fn refresh_history(app: &mut DesktopApp) {
        if let Some(v) = app.get_json("/api/procurement") {
            app.procurement.history = v.as_array().cloned().unwrap_or_else(|| {
                v.get("items").and_then(|x| x.as_array()).cloned().unwrap_or_default()
            });
        }
    }
    pub fn select(app: &mut DesktopApp, id: i64) {
        app.procurement.selected_id = id;
        if let Some(v) = app.get_json(&format!("/api/procurement/{id}")) {
            app.procurement.current = v;
        }
    }
    fn act(app: &mut DesktopApp, path: &str, ok_msg: &str) {
        match app.post_json(path, &json!({})) {
            (200, _) => {
                app.show_toast(ok_msg, "success");
                ProcurementState::load_procurement(app);
            }
            (status, resp) => {
                let detail = DesktopApp::detail_of(&resp);
                app.show_toast(&if detail.is_empty() { format!("Aksi gagal (HTTP {status}).") } else { detail }, "error");
            }
        }
    }
}

pub fn procurement_status_label(status: &str) -> (&'static str, &'static str) {
    match status {
        "approved" => ("Disetujui", "success"),
        "cancelled" => ("Dibatalkan", "info"),
        _ => ("Draf", "warning"),
    }
}

pub fn render_procurement(app: &mut DesktopApp, ui: &mut Ui) {
    let t = app.tokens(ui.ctx());
    if !app.procurement.notice.is_empty() {
        let msg = app.procurement.notice.clone();
        app.banner(ui, &t, &msg, "danger");
        ui.add_space(6.0);
    }
    let is_admin = app.is_admin();
    let current = app.procurement.current.clone();
    let has_current = current.get("id").is_some();
    if !has_current {
        widgets::card_frame(&t, 17).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(30.0);
                widgets::icon_box(ui, &mut app.icons, &t, "clipboard-list", t.primary, t.primary_soft, 64.0, 30.0);
                ui.add_space(10.0);
                ui.label(RichText::new("Belum ada rekomendasi").size(18.0).strong().color(t.text));
                ui.label(RichText::new("Rekomendasi dihitung dari hasil prediksi terbaru. Jalankan prediksi terlebih dahulu bila belum tersedia.").color(t.muted));
                ui.add_space(12.0);
                if is_admin && widgets::themed_button(ui, &t, "Buat Rekomendasi", BtnVariant::Primary, 40.0) {
                    app.dialog = Some(Dialog::GenerateProcurement(GenerateProcForm::default()));
                }
                ui.add_space(30.0);
            });
        });
        render_procurement_history(app, ui, &t);
        return;
    }
    let status = current.get("status").and_then(|v| v.as_str()).unwrap_or("draft").to_string();
    let (status_label, status_tone) = procurement_status_label(&status);
    let assumptions = current.get("assumptions").cloned().unwrap_or(Value::Null);
    let lead = assumptions.get("lead_time_days").and_then(|v| v.as_i64()).unwrap_or(7);
    let safety = assumptions.get("safety_stock_days").and_then(|v| v.as_i64()).unwrap_or(14);
    let rounding = assumptions.get("rounding_unit").and_then(|v| v.as_i64()).unwrap_or(1);
    let fs = current.get("forecast_start").and_then(|v| v.as_str()).unwrap_or("");
    let fe = current.get("forecast_end").and_then(|v| v.as_str()).unwrap_or("");
    let window = if !fs.is_empty() && !fe.is_empty() {
        format!(" Data prakiraan: {} – {}.", widgets::fmt_date_id(fs), widgets::fmt_date_id(fe))
    } else { String::new() };
    let banner_text = format!(
        "Formula: prakiraan permintaan + stok pengaman + kebutuhan selama waktu tunggu (lead time) \u{2212} stok fisik. Asumsi aktif: waktu tunggu {lead} hari, stok pengaman {safety} hari, pembulatan {rounding} unit. Angka adalah usulan yang dapat disesuaikan Admin.{window}"
    );
    app.banner(ui, &t, &banner_text, "info");
    ui.add_space(6.0);
    // tiles
    let items: Vec<Value> = current.get("items").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let total_items = current.get("total_items").and_then(|v| v.as_i64()).unwrap_or(items.len() as i64);
    let total_units = current.get("total_units").and_then(|v| v.as_i64()).unwrap_or_else(|| items.iter().filter_map(|i| i.get("final_qty").and_then(|v| v.as_i64())).sum());
    let period_hint = if !fs.is_empty() && !fe.is_empty() {
        format!("{} – {}", widgets::fmt_date_id(fs), widgets::fmt_date_id(fe))
    } else {
        format!("Dibuat {}", widgets::fmt_date_id(current.get("created_at").and_then(|v| v.as_str()).unwrap_or("")))
    };
    let avail = (ui.max_rect().width() - 16.0).max(200.0);
    let tw = (avail - 36.0) / 4.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);
        let tiles = [
            ("Status", "clipboard-check", status_tone, status_label.to_string(), format!("Kode {}", current.get("code").and_then(|v| v.as_str()).unwrap_or("-"))),
            ("Periode", "calendar-days", "info", format!("{} pekan", current.get("period_weeks").and_then(|v| v.as_i64()).unwrap_or(4)), period_hint),
            ("Jumlah item", "boxes", "primary", format!("{} item", widgets::fmt_int_dots(total_items)), format!("{} unit total", widgets::fmt_int_dots(total_units))),
            ("Estimasi biaya", "wallet", "accent", widgets::rupiah_id(current.get("total_estimated_cost").and_then(|v| v.as_f64()).unwrap_or(0.0), 0), "perkiraan biaya pembelian".to_string()),
        ];
        for (label, icon, tone, value, sub) in tiles {
            crate::widgets::fixed_cell(ui, egui::vec2(tw, 96.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(tw);
                widgets::stat_tile(ui, &mut app.icons, &t, label, icon, tone, &value, &sub);
            });
        }
    });
    ui.add_space(6.0);
    widgets::card_frame(&t, 16).show(ui, |ui| {
        ui.horizontal(|ui| {
            let hw = (ui.max_rect().width() - 470.0).max(320.0);
            crate::widgets::fixed_cell(ui, egui::vec2(hw, 46.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                widgets::section_header(ui, &mut app.icons, &t,
                    &format!("Rekomendasi {}", current.get("code").and_then(|v| v.as_str()).unwrap_or("-")),
                    &format!("Dibuat {} · diperbarui {}", widgets::fmt_datetime_id(current.get("created_at").and_then(|v| v.as_str()).unwrap_or("")), widgets::fmt_datetime_id(current.get("updated_at").and_then(|v| v.as_str()).unwrap_or(""))),
                    Some("clipboard-list"));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                widgets::badge(ui, &t, status_label, status_tone);
                ui.add_space(6.0);
                if is_admin && status == "draft" {
                    if widgets::themed_button(ui, &t, "Setujui", BtnVariant::Primary, 38.0) {
                        let id = current.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                        ProcurementState::act(app, &format!("/api/procurement/{id}/approve"), "Rekomendasi disetujui.");
                    }
                }
                if is_admin && status != "approved" && status != "cancelled" {
                    if widgets::themed_button(ui, &t, "Batalkan", BtnVariant::DangerSoft, 38.0) {
                        let id = current.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                        ProcurementState::act(app, &format!("/api/procurement/{id}/cancel"), "Rekomendasi dibatalkan.");
                    }
                }
                if is_admin && widgets::themed_button(ui, &t, "Buat Baru", BtnVariant::Outline, 38.0) {
                    app.dialog = Some(Dialog::GenerateProcurement(GenerateProcForm::default()));
                }
                if widgets::themed_button(ui, &t, "Excel", BtnVariant::Ghost, 38.0) {
                    if let Some(id) = current.get("id").and_then(|v| v.as_i64()) {
                        download_export(app, &format!("/api/procurement/{id}/export?fmt=xlsx"), "Rekomendasi_Pengadaan.xlsx");
                    }
                }
                if widgets::themed_button(ui, &t, "CSV", BtnVariant::Ghost, 38.0) {
                    if let Some(id) = current.get("id").and_then(|v| v.as_i64()) {
                        download_export(app, &format!("/api/procurement/{id}/export?fmt=csv"), "Rekomendasi_Pengadaan.csv");
                    }
                }
            });
        });
        ui.add_space(6.0);
        let rec_id = current.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        let widths: Vec<f32> = vec![320.0, 110.0, 120.0, 120.0, 130.0, 130.0, 140.0];
        let total_w: f32 = widths.iter().sum();
        let avail_w = (ui.max_rect().width() - 16.0).max(200.0);
        let colw: Vec<f32> = widths.iter().map(|w| avail_w * w / total_w).collect();
        let headers = ["Nama Obat", "Stok Fisik", "Prediksi", "Stok Pengaman", "Saran Sistem", "Final", "Subtotal"];
        egui::Frame::new().fill(t.table_header).corner_radius(egui::CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(8, 8)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                for (i, h) in headers.iter().enumerate() {
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[i], 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(RichText::new(*h).size(12.0).strong().color(t.muted));
                    });
                }
            });
        });
        let mut detail_item: Option<Value> = None;
        let mut edit_item: Option<Value> = None;
        if items.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(20.0);
                ui.label(RichText::new("Tidak ada item pada rekomendasi ini.").color(t.muted));
                ui.add_space(20.0);
            });
        }
        for (ri, item) in items.iter().enumerate() {
            let fill = if ri % 2 == 1 { t.surface_alt } else { Color32::TRANSPARENT };
            egui::Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("-").to_string();
                    let code = item.get("code").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let unit = item.get("unit").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[0], 36.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.label(RichText::new(name.clone()).size(13.0).strong().color(t.text));
                        ui.label(RichText::new(format!("{code} · {unit}")).size(11.0).color(t.muted_light));
                    });
                    let vals: Vec<String> = vec![
                        widgets::fmt_int_dots(item.get("current_stock").and_then(|v| v.as_i64()).unwrap_or(0)),
                        widgets::fmt_number_id(item.get("predicted_demand").and_then(|v| v.as_f64()).unwrap_or(0.0), 0),
                        widgets::fmt_int_dots(item.get("safety_stock").and_then(|v| v.as_i64()).unwrap_or(0)),
                        widgets::fmt_int_dots(item.get("recommended_qty").and_then(|v| v.as_i64()).unwrap_or(0)),
                        widgets::fmt_int_dots(item.get("final_qty").and_then(|v| v.as_i64()).unwrap_or(0)),
                        widgets::rupiah_id(item.get("subtotal").and_then(|v| v.as_f64()).unwrap_or(0.0), 0),
                    ];
                    for (i, cell) in vals.iter().enumerate() {
                        let strong = i >= 4;
                        crate::widgets::fixed_cell(ui, egui::vec2(colw[i + 1], 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let mut rt = RichText::new(cell.clone()).size(13.0).color(if i == 4 { t.primary } else if i == 1 { t.info_text } else { t.text_soft });
                            if strong { rt = rt.strong(); }
                            ui.label(rt);
                        });
                    }
                });
                ui.horizontal(|ui| {
                    ui.add_space(avail_w - 220.0);
                    let urgency = item.get("urgency").and_then(|v| v.as_str()).unwrap_or("");
                    let (ulabel, utone) = urgency_badge(urgency);
                    widgets::badge(ui, &t, ulabel, utone);
                    ui.add_space(6.0);
                    if ui.add(egui::Button::new("Detail").frame(false)).clicked() {
                        detail_item = Some(item.clone());
                    }
                    if is_admin && status == "draft" {
                        ui.add_space(6.0);
                        if ui.add(egui::Button::new(RichText::new("Ubah").color(t.primary)).frame(false)).clicked() {
                            edit_item = Some(item.clone());
                        }
                    }
                });
            });
            ui.separator();
        }
        if let Some(item) = detail_item {
            app.dialog = Some(Dialog::ProcurementItem(item));
        }
        if let Some(item) = edit_item {
            app.dialog = Some(Dialog::ProcurementEdit(ProcurementEditForm::from_item(rec_id, &item)));
        }
        ui.add_space(6.0);
        let mut footer = format!("{} item · total {} unit · estimasi {}.", widgets::fmt_int_dots(total_items), widgets::fmt_int_dots(total_units), widgets::rupiah_id(current.get("total_estimated_cost").and_then(|v| v.as_f64()).unwrap_or(0.0), 0));
        if let Some(notes) = current.get("notes").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            footer.push_str(&format!(" Catatan: {notes}"));
        }
        ui.label(RichText::new(footer).size(12.0).color(t.muted_light));
    });
    ui.add_space(6.0);
    render_procurement_history(app, ui, &t);
}

pub fn urgency_badge(urgency: &str) -> (&'static str, &'static str) {
    match urgency {
        "kritis" => ("Kritis", "danger"),
        "tinggi" => ("Tinggi", "warning"),
        "sedang" => ("Sedang", "info"),
        "rendah" => ("Rendah", "success"),
        _ => ("Netral", "info"),
    }
}

fn render_procurement_history(app: &mut DesktopApp, ui: &mut Ui, t: &Tokens) {
    widgets::card_frame(t, 16).show(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::section_header(ui, &mut app.icons, t, "Riwayat Rekomendasi", "Rekomendasi sebelumnya; klik baris untuk membuka.", Some("history"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if app.is_admin() && widgets::themed_button(ui, t, "Buat Rekomendasi", BtnVariant::Primary, 38.0) {
                    app.dialog = Some(Dialog::GenerateProcurement(GenerateProcForm::default()));
                }
            });
        });
        ui.add_space(6.0);
        let mut open_id: Option<i64> = None;
        let rows: Vec<Value> = app.procurement.history.clone();
        if rows.is_empty() {
            ui.label(RichText::new("Belum ada riwayat rekomendasi.").color(t.muted));
        }
        for (ri, rec) in rows.iter().enumerate() {
            let id = rec.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            let is_sel = app.procurement.selected_id == id;
            let fill = if is_sel { t.selected } else if ri % 2 == 1 { t.surface_alt } else { Color32::TRANSPARENT };
            let resp = egui::Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(8, 7)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (label, tone) = procurement_status_label(rec.get("status").and_then(|v| v.as_str()).unwrap_or("draft"));
                    widgets::badge(ui, t, label, tone);
                    ui.add_space(4.0);
                    ui.label(RichText::new(rec.get("code").and_then(|v| v.as_str()).unwrap_or("-").to_string()).strong().color(t.text));
                    ui.add_space(8.0);
                    ui.label(RichText::new(widgets::fmt_datetime_id(rec.get("created_at").and_then(|v| v.as_str()).unwrap_or(""))).color(t.muted));
                    ui.add_space(8.0);
                    ui.label(RichText::new(format!("{} pekan", rec.get("period_weeks").and_then(|v| v.as_i64()).unwrap_or(4))).color(t.text_soft));
                    ui.add_space(8.0);
                    ui.label(RichText::new(widgets::rupiah_id(rec.get("total_estimated_cost").and_then(|v| v.as_f64()).unwrap_or(0.0), 0)).color(t.text_soft));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new("Buka").frame(false)).clicked() {
                            open_id = Some(id);
                        }
                    });
                });
            });
            if resp.response.clicked() {
                open_id = Some(id);
            }
            ui.separator();
        }
        if let Some(id) = open_id {
            ProcurementState::select(app, id);
        }
    });
}

// ---------------- Reports ----------------

#[derive(Default)]
pub struct ReportsState {
    pub types: Vec<(String, String)>,
    pub report_type: String,
    pub use_range: bool,
    pub start: String,
    pub end: String,
    pub report: Value,
    pub notice: String,
    pub loaded: bool,
}

impl ReportsState {
    pub fn new() -> Self {
        ReportsState { report_type: "sales".to_string(), ..Default::default() }
    }
    fn params(app: &DesktopApp) -> String {
        let mut parts = vec![format!("type={}", urlenc(&app.reports.report_type))];
        if app.reports.use_range && !app.reports.start.is_empty() {
            parts.push(format!("start={}", app.reports.start));
        }
        if app.reports.use_range && !app.reports.end.is_empty() {
            parts.push(format!("end={}", app.reports.end));
        }
        parts.join("&")
    }
    pub fn load_reports(app: &mut DesktopApp) {
        if !app.reports.loaded && app.reports.types.is_empty() {
            if let Some(v) = app.get_json("/api/reports/types") {
                let arr = v.as_array().cloned().unwrap_or_default();
                app.reports.types = arr.iter().filter_map(|x| {
                    let value = x.get("value").and_then(|v| v.as_str())?;
                    let label = x.get("label").and_then(|v| v.as_str()).unwrap_or(value);
                    Some((value.to_string(), label.to_string()))
                }).collect();
                if app.reports.types.is_empty() {
                    app.reports.types = vec![("sales".to_string(), "Laporan Penjualan".to_string())];
                }
                if !app.reports.types.iter().any(|(v, _)| *v == app.reports.report_type) {
                    app.reports.report_type = app.reports.types.first().map(|(v, _)| v.clone()).unwrap_or_else(|| "sales".to_string());
                }
            }
        }
        let q = ReportsState::params(app);
        match app.get_json(&format!("/api/reports/summary?{q}")) {
            Some(v) => {
                app.reports.report = v;
                app.reports.notice.clear();
                app.reports.loaded = true;
            }
            None => {
                app.reports.notice = "Gagal memuat laporan.".to_string();
            }
        }
    }
    fn export(app: &mut DesktopApp, fmt: &str, fallback: &str) {
        let q = ReportsState::params(app);
        download_export(app, &format!("/api/reports/export?{q}&fmt={fmt}"), fallback);
    }
}

pub const REPORT_TILE_ICONS: [(&str, &str); 6] = [
    ("chart-column", "primary"),
    ("boxes", "info"),
    ("receipt-text", "accent"),
    ("wallet", "warning"),
    ("pill", "purple"),
    ("badge-check", "success"),
];

pub fn render_reports(app: &mut DesktopApp, ui: &mut Ui) {
    let t = app.tokens(ui.ctx());
    if !app.reports.notice.is_empty() {
        let msg = app.reports.notice.clone();
        app.banner(ui, &t, &msg, "danger");
        ui.add_space(6.0);
    }
    widgets::card_frame(&t, 14).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(9.0, 0.0);
            crate::widgets::fixed_cell(ui, egui::vec2(320.0, 58.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                let opts = if app.reports.types.is_empty() {
                    vec![("sales".to_string(), "Laporan Penjualan".to_string())]
                } else {
                    app.reports.types.clone()
                };
                let before = app.reports.report_type.clone();
                combo_field(ui, &t, "Jenis laporan", &opts, &mut app.reports.report_type);
                if app.reports.report_type != before {
                    ReportsState::load_reports(app);
                }
            });
            ui.vertical(|ui| {
                field_label(ui, &t, "Periode");
                let label = if app.reports.use_range {
                    format!("  {} – {}", widgets::fmt_date_id(&app.reports.start.clone()), widgets::fmt_date_id(&app.reports.end.clone()))
                } else {
                    "  Semua periode".to_string()
                };
                if date_button(ui, &mut app.icons, &t, &label) {
                    app.dialog = Some(Dialog::DateRange(DateRangeForm {
                        title: "Filter Periode Laporan".to_string(),
                        start: app.reports.start.clone(),
                        end: app.reports.end.clone(),
                        target: DateTarget::Reports,
                    }));
                }
            });
            if app.reports.use_range {
                ui.vertical(|ui| {
                    ui.add_space(20.0);
                    if widgets::themed_button(ui, &t, "Reset", BtnVariant::Ghost, 34.0) {
                        app.reports.use_range = false;
                        app.reports.start.clear();
                        app.reports.end.clear();
                        ReportsState::load_reports(app);
                    }
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.vertical(|ui| {
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        if widgets::themed_button(ui, &t, "PDF", BtnVariant::Primary, 40.0) {
                            ReportsState::export(app, "pdf", "Laporan.pdf");
                        }
                        if widgets::themed_button(ui, &t, "Excel", BtnVariant::Outline, 40.0) {
                            ReportsState::export(app, "xlsx", "Laporan.xlsx");
                        }
                        if widgets::themed_button(ui, &t, "CSV", BtnVariant::Ghost, 40.0) {
                            ReportsState::export(app, "csv", "Laporan.csv");
                        }
                    });
                });
            });
        });
    });
    ui.add_space(6.0);
    let report = app.reports.report.clone();
    if report.is_null() || report.get("title").is_none() {
        ui.label(RichText::new("Laporan belum siap. Tunggu proses pemuatan selesai.").color(t.muted));
        return;
    }
    let banner_text = format!(
        "{} · {} · dibuat {}",
        report.get("title").and_then(|v| v.as_str()).unwrap_or("Laporan"),
        report.get("meta").and_then(|m| m.get("Periode")).and_then(|v| v.as_str()).unwrap_or("seluruh periode"),
        widgets::fmt_datetime_id(report.get("generated_at").and_then(|v| v.as_str()).unwrap_or(""))
    );
    app.banner(ui, &t, &banner_text, "info");
    ui.add_space(6.0);
    // tiles: 5 summary + period, in a 3x2 grid like the original
    let summary: Vec<Value> = report.get("summary").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let avail = (ui.max_rect().width() - 16.0).max(200.0);
    let tile_w = (avail - 24.0) / 3.0;
    for row in 0..2 {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);
            for col in 0..3 {
                let i = row * 3 + col;
                let (icon_name, tone) = REPORT_TILE_ICONS[i.min(REPORT_TILE_ICONS.len() - 1)];
                crate::widgets::fixed_cell(ui, egui::vec2(tile_w, 104.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(tile_w);
                    if i < 5 {
                        if i < summary.len() {
                            let pair = &summary[i];
                            let label = pair.get(0).and_then(|v| v.as_str()).unwrap_or("-").to_string();
                            let value = value_to_string(pair.get(1).unwrap_or(&Value::Null));
                            widgets::stat_tile(ui, &mut app.icons, &t, &label, icon_name, tone, &value, "");
                        } else {
                            widgets::stat_tile(ui, &mut app.icons, &t, "—", icon_name, tone, "—", "");
                        }
                    } else {
                        let start = report.get("start").and_then(|v| v.as_str()).unwrap_or("");
                        let end = report.get("end").and_then(|v| v.as_str()).unwrap_or("");
                        let (value, sub) = if !start.is_empty() && !end.is_empty() {
                            let same_year = start.get(..4) == end.get(..4);
                            (
                                if same_year { end.get(..4).unwrap_or("").to_string() } else { format!("{} \u{2013} {}", start.get(..4).unwrap_or(""), end.get(..4).unwrap_or("")) },
                                format!("{} \u{2013} {}", widgets::fmt_date_id(start), widgets::fmt_date_id(end)),
                            )
                        } else {
                            ("Seluruh data".to_string(), "Semua tanggal tersedia".to_string())
                        };
                        widgets::stat_tile(ui, &mut app.icons, &t, "Periode laporan", icon_name, tone, &value, &sub);
                    }
                });
            }
        });
        ui.add_space(6.0);
    }
    widgets::card_frame(&t, 17).show(ui, |ui| {
        widgets::section_header(ui, &mut app.icons, &t, "Grafik Laporan", "Nilai teratas pada laporan ini.", Some("chart-column"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::badge(ui, &t, "DATA AKTUAL", "success");
        });
        ui.add_space(6.0);
        let chart: Vec<Value> = report.get("chart").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        if chart.is_empty() {
            ui.label(RichText::new("Laporan ini tidak menyediakan grafik nilai.").color(t.muted));
        } else {
            let items: Vec<(String, f64)> = chart.iter().filter_map(|c| {
                if let Some(arr) = c.as_array() {
                    let label = arr.get(0).map(value_to_string).unwrap_or_default();
                    let value = arr.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0);
                    Some((label, value))
                } else { None }
            }).collect();
            charts::bar_chart(ui, &t, &items, 300.0);
            ui.label(RichText::new("Grafik nilai teratas pada laporan ini. Data aktual Apotek Pahala.").size(12.0).color(t.muted_light));
        }
    });
    ui.add_space(6.0);
    widgets::card_frame(&t, 16).show(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::section_header(ui, &mut app.icons, &t, "Rincian Laporan", "Seluruh baris data laporan aktif.", Some("file-text"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let count = report.get("rows").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                ui.label(RichText::new(format!("{} baris data", widgets::fmt_int_dots(count as i64))).size(12.0).color(t.muted_light));
            });
        });
        ui.add_space(6.0);
        let columns: Vec<String> = report.get("columns").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
        let rows_raw: Vec<Value> = report.get("rows").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        if columns.is_empty() {
            ui.label(RichText::new("Tidak ada baris data pada periode ini.").color(t.muted));
        } else {
            let rows: Vec<Vec<String>> = rows_raw.iter().map(|r| {
                columns.iter().enumerate().map(|(i, _)| {
                    let v = r.get(i).cloned().unwrap_or(Value::Null);
                    format_report_cell(&v)
                }).collect()
            }).collect();
            let headers: Vec<&str> = columns.iter().map(|c| c.as_str()).collect();
            let widths: Vec<f32> = vec![360.0; columns.len()];
            widgets::draw_table(ui, &t, "report_table", &headers, &widths, &rows);
            let count = rows.len();
            ui.add_space(4.0);
            ui.label(RichText::new(if count > 0 {
                format!("{} baris ditampilkan. Ekspor Excel memuat seluruh data; PDF dibatasi 80 baris.", widgets::fmt_int_dots(count as i64))
            } else {
                "Tidak ada baris data pada periode ini.".to_string()
            }).size(12.0).color(t.muted_light));
        }
        // meta chips + notes
        if let Some(meta) = report.get("meta").and_then(|v| v.as_object()) {
            if !meta.is_empty() {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    for (k, v) in meta {
                        widgets::badge(ui, &t, &format!("{k}: {}", value_to_string(v)), "info");
                    }
                });
            }
        }
        if let Some(notes) = report.get("notes").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            ui.add_space(6.0);
            ui.label(RichText::new(notes.to_string()).size(12.0).color(t.muted));
        }
    });
    let _ = export_path;
}

pub fn value_to_string(v: &Value) -> String {
    match v {
        Value::Null => "—".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                widgets::fmt_int_dots(i)
            } else if let Some(f) = n.as_f64() {
                widgets::fmt_number_id(f, 2).trim_end_matches('0').trim_end_matches(',').to_string()
            } else {
                n.to_string()
            }
        }
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub fn format_report_cell(v: &Value) -> String {
    match v {
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                widgets::fmt_int_dots(i)
            } else if let Some(f) = n.as_f64() {
                let s = widgets::fmt_number_id(f, 2);
                s.trim_end_matches('0').trim_end_matches(',').to_string()
            } else {
                n.to_string()
            }
        }
        _ => value_to_string(v),
    }
}


// ---------------- Settings ----------------

#[derive(Default)]
pub struct SettingsState {
    pub loaded: bool,
    pub tab: String,
    pub settings: Value,
    pub users: Vec<Value>,
    pub notice: String,
    pub notice_tone: String,
    pub profile_name: String,
    pub profile_email: String,
    pub model_primary: String,
    pub trees: String,
    pub depth: String,
    pub leaf: String,
    pub test_pct: String,
    pub horizon: String,
    pub random_state: String,
    pub jobs: String,
    pub weather_scenario: String,
    pub proc_lead: String,
    pub proc_safety: String,
    pub proc_review: String,
    pub proc_rounding: String,
    pub proc_horizon: String,
}

fn gi(v: &Value, k: &str, def: i64) -> i64 {
    v.get(k).and_then(|x| x.as_i64()).unwrap_or(def)
}
fn gs(v: &Value, k: &str, def: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or(def).to_string()
}

impl SettingsState {
    pub fn new() -> Self {
        SettingsState {
            tab: "profile".to_string(),
            model_primary: "auto".to_string(),
            horizon: "4".to_string(),
            jobs: "-1".to_string(),
            weather_scenario: "normal_iklim".to_string(),
            proc_horizon: "4".to_string(),
            ..Default::default()
        }
    }
    pub fn load_settings(app: &mut DesktopApp) {
        if app.settings.loaded {
            return;
        }
        let Some(v) = app.get_json("/api/settings") else {
            app.settings.notice = "Gagal memuat pengaturan.".to_string();
            app.settings.notice_tone = "danger".to_string();
            return;
        };
        let settings = v.get("settings").cloned().unwrap_or_else(|| v.clone());
        app.settings.settings = settings.clone();
        let profile = settings.get("profile").cloned().unwrap_or(Value::Null);
        app.settings.profile_name = gs(&profile, "full_name", "");
        app.settings.profile_email = gs(&profile, "email", "");
        let display = settings.get("display").cloned().unwrap_or(Value::Null);
        let theme_value = display.get("user_theme").and_then(|x| x.as_str()).or_else(|| display.get("theme").and_then(|x| x.as_str())).unwrap_or("light").to_string();
        let scale_value = display.get("user_font_scale").and_then(|x| x.as_str()).or_else(|| display.get("font_scale").and_then(|x| x.as_str())).unwrap_or("normal").to_string();
        if ["light", "dark", "auto"].contains(&theme_value.as_str()) {
            app.theme_mode = theme_value;
        }
        if ["small", "normal", "large"].contains(&scale_value.as_str()) {
            app.font_scale = scale_value;
        }
        let model = settings.get("model").cloned().unwrap_or(Value::Null);
        app.settings.model_primary = gs(&model, "primary_model", "auto");
        app.settings.trees = gi(&model, "n_estimators", 400).to_string();
        app.settings.depth = gi(&model, "max_depth", 4).to_string();
        app.settings.leaf = gi(&model, "min_samples_leaf", 3).to_string();
        let test_ratio = model.get("test_ratio").and_then(|x| x.as_f64()).unwrap_or(0.2);
        app.settings.test_pct = (test_ratio * 100.0).round().to_string();
        app.settings.horizon = gi(&model, "horizon_weeks", 4).to_string();
        app.settings.random_state = gi(&model, "random_state", 42).to_string();
        app.settings.jobs = gi(&model, "n_jobs", -1).to_string();
        app.settings.weather_scenario = gs(&model, "weather_scenario", "normal_iklim");
        let proc = settings.get("procurement").cloned().unwrap_or(Value::Null);
        app.settings.proc_lead = gi(&proc, "lead_time_days", 7).to_string();
        app.settings.proc_safety = gi(&proc, "safety_stock_days", 14).to_string();
        app.settings.proc_review = gi(&proc, "review_period_days", 7).to_string();
        app.settings.proc_rounding = gi(&proc, "rounding_unit", 1).to_string();
        app.settings.proc_horizon = gi(&proc, "default_horizon_weeks", 4).to_string();
        if app.is_admin() {
            if let Some(u) = app.get_json("/api/users") {
                app.settings.users = u.as_array().cloned().unwrap_or_else(|| {
                    u.get("items").and_then(|x| x.as_array()).cloned().unwrap_or_default()
                });
            }
        }
        app.settings.loaded = true;
    }
    pub fn reload(app: &mut DesktopApp) {
        app.settings.loaded = false;
        SettingsState::load_settings(app);
    }
    fn pi(s: &str, def: i64) -> i64 {
        s.trim().parse().unwrap_or(def)
    }
    fn save_profile(app: &mut DesktopApp) {
        let name = app.settings.profile_name.trim().to_string();
        if name.chars().count() < 3 {
            app.show_toast("Nama lengkap minimal 3 karakter.", "error");
            return;
        }
        let email = app.settings.profile_email.trim().to_string();
        let body = json!({"full_name": name, "email": if email.is_empty() { Value::Null } else { json!(email) }});
        match app.put_json("/api/settings/profile", &body) {
            (200, _) => {
                if let Some(u) = app.user.as_mut() {
                    u["full_name"] = json!(body["full_name"]);
                }
                app.show_toast("Profil berhasil diperbarui.", "success");
                app.settings.notice = "Profil tersimpan.".to_string();
                app.settings.notice_tone = "success".to_string();
            }
            (status, resp) => {
                let detail = DesktopApp::detail_of(&resp);
                app.show_toast(&if detail.is_empty() { format!("Profil gagal disimpan (HTTP {status}).") } else { detail }, "error");
            }
        }
    }
    fn save_model(app: &mut DesktopApp) {
        let body = json!({
            "primary_model": app.settings.model_primary,
            "n_estimators": Self::pi(&app.settings.trees, 400),
            "max_depth": Self::pi(&app.settings.depth, 4),
            "min_samples_leaf": Self::pi(&app.settings.leaf, 3),
            "random_state": Self::pi(&app.settings.random_state, 42),
            "test_ratio": (Self::pi(&app.settings.test_pct, 20) as f64 / 100.0),
            "horizon_weeks": Self::pi(&app.settings.horizon, 4),
            "weather_scenario": app.settings.weather_scenario,
            "n_jobs": Self::pi(&app.settings.jobs, -1),
        });
        match app.put_json("/api/settings/model", &body) {
            (200, _) => {
                app.show_toast("Parameter model disimpan.", "success");
                app.settings.notice = "Parameter model tersimpan.".to_string();
                app.settings.notice_tone = "success".to_string();
                SettingsState::reload(app);
            }
            (status, resp) => {
                let detail = DesktopApp::detail_of(&resp);
                app.show_toast(&if detail.is_empty() { format!("Parameter gagal disimpan (HTTP {status}).") } else { detail }, "error");
            }
        }
    }
    fn save_procurement(app: &mut DesktopApp) {
        let body = json!({
            "lead_time_days": Self::pi(&app.settings.proc_lead, 7),
            "safety_stock_days": Self::pi(&app.settings.proc_safety, 14),
            "review_period_days": Self::pi(&app.settings.proc_review, 7),
            "rounding_unit": Self::pi(&app.settings.proc_rounding, 1),
            "default_horizon_weeks": Self::pi(&app.settings.proc_horizon, 4),
        });
        match app.put_json("/api/settings/procurement", &body) {
            (200, _) => {
                app.show_toast("Asumsi pengadaan disimpan.", "success");
                app.settings.notice = "Asumsi pengadaan tersimpan.".to_string();
                app.settings.notice_tone = "success".to_string();
                SettingsState::reload(app);
            }
            (status, resp) => {
                let detail = DesktopApp::detail_of(&resp);
                app.show_toast(&if detail.is_empty() { format!("Asumsi gagal disimpan (HTTP {status}).") } else { detail }, "error");
            }
        }
    }
    fn backup(app: &mut DesktopApp) {
        let client = long_client();
        let token = app.token.clone().unwrap_or_default();
        match client.post(format!("{}/api/settings/database/backup", app.base_url)).header("Authorization", format!("Bearer {token}")).send() {
            Ok(r) if r.status().is_success() => {
                let v = r.json::<Value>().unwrap_or(Value::Null);
                app.show_toast(&format!("Backup dibuat: {} ({}).", v.get("file").and_then(|x| x.as_str()).unwrap_or("-"), v.get("size_label").and_then(|x| x.as_str()).unwrap_or("-")), "success");
                SettingsState::reload(app);
            }
            Ok(r) => {
                app.show_toast(&format!("Backup gagal (HTTP {}).", r.status().as_u16()), "error");
            }
            Err(e) => app.show_toast(&format!("Backup gagal: {e}"), "error"),
        }
    }
    fn open_backup_folder(app: &mut DesktopApp) {
        let backups = app.settings.settings.get("backups").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let mut folder: Option<std::path::PathBuf> = None;
        if let Some(first) = backups.first() {
            if let Some(p) = first.get("path").and_then(|v| v.as_str()) {
                folder = std::path::Path::new(p).parent().map(|x| x.to_path_buf());
            }
        }
        if folder.is_none() {
            if let Some(p) = app.settings.settings.get("database").and_then(|d| d.get("path")).and_then(|v| v.as_str()) {
                folder = std::path::Path::new(p).parent().map(|x| x.join("backups"));
            }
        }
        match folder {
            Some(f) if f.exists() => {
                let _ = std::process::Command::new("explorer.exe").arg(&f).spawn();
            }
            _ => app.show_toast("Folder backup belum tersedia. Buat backup terlebih dahulu.", "warning"),
        }
    }
}

fn settings_text_field(ui: &mut Ui, t: &Tokens, label: &str, value: &mut String, width: f32) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label.to_string()).size(12.0).strong().color(t.text));
        ui.add_space(3.0);
        egui::Frame::new().fill(t.input_bg).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(9)).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
            ui.add(egui::TextEdit::singleline(value).frame(egui::Frame::NONE).text_color(t.text).desired_width(width));
        });
    });
}

pub fn render_settings(app: &mut DesktopApp, ui: &mut Ui) {
    let t = app.tokens(ui.ctx());
    if !app.settings.notice.is_empty() {
        let (msg, tone) = (app.settings.notice.clone(), app.settings.notice_tone.clone());
        app.banner(ui, &t, &msg, if tone.is_empty() { "info" } else { &tone });
        ui.add_space(6.0);
    }
    let is_admin = app.is_admin();
    // hero card
    widgets::card_frame(&t, 18).show(ui, |ui| {
        ui.horizontal(|ui| {
            let name = app.user_name();
            widgets::avatar(ui, &t, &widgets::initials_of(&name), 56.0);
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(name.clone()).size(18.0).strong().color(t.text));
                let username = app.user.as_ref().and_then(|u| u.get("username")).and_then(|v| v.as_str()).unwrap_or("-").to_string();
                let role = app.user.as_ref().and_then(|u| u.get("role")).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let role_title = {
                    let mut c = role.chars();
                    match c.next() {
                        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                        None => String::new(),
                    }
                };
                ui.label(RichText::new(format!("@{username} · peran {role_title}")).size(13.0).color(t.muted));
                ui.add_space(3.0);
                widgets::badge(ui, &t, "Sesi aktif", "success");
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(app.base_url.clone()).size(12.0).color(t.muted_light));
            });
        });
    });
    ui.add_space(8.0);
    // tabs
    let mut tab_opts: Vec<(&str, &str)> = vec![("profile", "Profil & Tampilan")];
    if is_admin {
        tab_opts.push(("model", "Model & Pengadaan"));
        tab_opts.push(("database", "Database"));
        tab_opts.push(("users", "Akun Pengguna"));
    }
    tab_opts.push(("about", "Tentang Aplikasi"));
    let mut tab = app.settings.tab.clone();
    if widgets::segmented_f32(ui, &t, &tab_opts, &mut tab) {
        app.settings.tab = tab.clone();
        if tab == "users" && is_admin {
            if let Some(u) = app.get_json("/api/users") {
                app.settings.users = u.as_array().cloned().unwrap_or_else(|| {
                    u.get("items").and_then(|x| x.as_array()).cloned().unwrap_or_default()
                });
            }
        }
    }
    ui.add_space(8.0);
    match app.settings.tab.as_str() {
        "model" if is_admin => render_settings_model(app, ui, &t),
        "database" if is_admin => render_settings_database(app, ui, &t),
        "users" if is_admin => render_settings_users(app, ui, &t),
        "about" => render_settings_about(app, ui, &t),
        _ => render_settings_profile(app, ui, &t),
    }
}

fn render_settings_profile(app: &mut DesktopApp, ui: &mut Ui, t: &Tokens) {
    widgets::card_frame(t, 16).show(ui, |ui| {
        widgets::expand_width(ui);
        widgets::section_header(ui, &mut app.icons, t, "Profil Pengguna", "Perbarui nama dan email akun yang sedang masuk.", Some("user-round"));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            crate::widgets::fixed_cell(ui, egui::vec2(360.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                settings_text_field(ui, t, "Nama lengkap", &mut app.settings.profile_name, 340.0);
            });
            crate::widgets::fixed_cell(ui, egui::vec2(360.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                settings_text_field(ui, t, "Email", &mut app.settings.profile_email, 340.0);
            });
        });
        let username = app.user.as_ref().and_then(|u| u.get("username")).and_then(|v| v.as_str()).unwrap_or("-").to_string();
        let role = app.user.as_ref().and_then(|u| u.get("role")).and_then(|v| v.as_str()).unwrap_or("").to_string();
        ui.label(RichText::new(format!("@{username} · peran {role}")).size(12.0).color(t.muted_light));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if widgets::themed_button(ui, t, "Simpan Profil", BtnVariant::Primary, 40.0) {
                SettingsState::save_profile(app);
            }
            if widgets::themed_button(ui, t, "Ubah Password", BtnVariant::Outline, 40.0) {
                app.dialog = Some(Dialog::ChangePassword(ChangePasswordForm::default()));
            }
            if widgets::themed_button(ui, t, "Keluar dari Aplikasi", BtnVariant::DangerSoft, 40.0) {
                app.confirm_logout = true;
            }
        });
    });
    ui.add_space(8.0);
    widgets::card_frame(t, 16).show(ui, |ui| {
        widgets::expand_width(ui);
        widgets::section_header(ui, &mut app.icons, t, "Tampilan", "Tema dan skala huruf antarmuka desktop.", Some("sun"));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let mut theme_sel = app.theme_mode.clone();
            if widgets::segmented_f32(ui, t, &[("light", "Terang"), ("dark", "Gelap"), ("auto", "Otomatis")], &mut theme_sel) {
                app.theme_mode = theme_sel.clone();
                let body = json!({"theme": theme_sel, "font_scale": app.font_scale});
                let _ = app.put_json("/api/settings/display", &body);
            }
            ui.add_space(14.0);
            let mut font_sel = app.font_scale.clone();
            if widgets::segmented_f32(ui, t, &[("small", "Kecil"), ("normal", "Normal"), ("large", "Besar")], &mut font_sel) {
                app.font_scale = font_sel.clone();
                let body = json!({"theme": app.theme_mode, "font_scale": font_sel});
                let _ = app.put_json("/api/settings/display", &body);
            }
        });
        ui.add_space(6.0);
        ui.label(RichText::new("Preferensi tampilan tersimpan pada akun Anda dan diterapkan ke seluruh modul.").size(12.0).color(t.muted_light));
    });
    ui.add_space(8.0);
    widgets::card_frame(t, 16).show(ui, |ui| {
        widgets::expand_width(ui);
        widgets::section_header(ui, &mut app.icons, t, "Koneksi Server", "Alamat API yang sedang dipakai aplikasi desktop.", Some("activity"));
        ui.add_space(8.0);
        ui.label(RichText::new(format!("Alamat API aktif: {}. Backend menyajikan data yang sama untuk desktop dan web.", app.base_url)).size(13.0).color(t.text_soft));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if widgets::themed_button(ui, t, "Pengaturan Server", BtnVariant::Outline, 38.0) {
                app.server_url_input = app.base_url.clone();
                app.show_server_dialog = true;
            }
            if widgets::themed_button(ui, t, "Periksa Koneksi", BtnVariant::Ghost, 38.0) {
                app.check_health();
                app.show_toast(&app.status_text.clone(), if app.status_tone == "success" { "success" } else { "error" });
            }
        });
    });
}

fn render_settings_model(app: &mut DesktopApp, ui: &mut Ui, t: &Tokens) {
    widgets::card_frame(t, 16).show(ui, |ui| {
        widgets::expand_width(ui);
        widgets::section_header(ui, &mut app.icons, t, "Parameter Model", "Digunakan saat pelatihan ulang model. Hasil prediksi lama tidak berubah otomatis.", Some("cpu"));
        ui.add_space(10.0);
        let w = (ui.available_width() - 24.0) / 3.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);
            crate::widgets::fixed_cell(ui, egui::vec2(w, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                let opts: Vec<(String, String)> = MODEL_LABELS.iter().map(|(k, l)| (k.to_string(), l.to_string())).collect();
                combo_field(ui, t, "Model utama", &opts, &mut app.settings.model_primary);
            });
            crate::widgets::fixed_cell(ui, egui::vec2(w, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                settings_text_field(ui, t, "Jumlah pohon", &mut app.settings.trees, w - 8.0);
            });
            crate::widgets::fixed_cell(ui, egui::vec2(w, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                settings_text_field(ui, t, "Kedalaman maksimum (0 = tak terbatas)", &mut app.settings.depth, w - 8.0);
            });
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);
            crate::widgets::fixed_cell(ui, egui::vec2(w, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                settings_text_field(ui, t, "Minimum sampel daun", &mut app.settings.leaf, w - 8.0);
            });
            crate::widgets::fixed_cell(ui, egui::vec2(w, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                settings_text_field(ui, t, "Proporsi data uji (%)", &mut app.settings.test_pct, w - 8.0);
            });
            crate::widgets::fixed_cell(ui, egui::vec2(w, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                let opts: Vec<(String, String)> = (1..=12).map(|i| (i.to_string(), format!("{i} pekan"))).collect();
                combo_field(ui, t, "Horizon bawaan", &opts, &mut app.settings.horizon);
            });
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);
            crate::widgets::fixed_cell(ui, egui::vec2(w, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                settings_text_field(ui, t, "Random state", &mut app.settings.random_state, w - 8.0);
            });
            crate::widgets::fixed_cell(ui, egui::vec2(w, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                let opts: Vec<(String, String)> = vec![
                    ("-1".to_string(), "Semua inti prosesor".to_string()),
                    ("1".to_string(), "1 inti".to_string()),
                    ("2".to_string(), "2 inti".to_string()),
                    ("4".to_string(), "4 inti".to_string()),
                ];
                combo_field(ui, t, "Paralelisme", &opts, &mut app.settings.jobs);
            });
            crate::widgets::fixed_cell(ui, egui::vec2(w, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                let opts: Vec<(String, String)> = vec![("normal_iklim".to_string(), "Normal iklim (skenario saat ini)".to_string())];
                combo_field(ui, t, "Skenario cuaca", &opts, &mut app.settings.weather_scenario);
            });
        });
        ui.add_space(6.0);
        app.banner(ui, t, "Mode otomatis memilih Random Forest, Decision Tree, atau Linear Regression dengan WAPE terkecil pada data uji untuk setiap obat. Pilihan manual memakai satu algoritma untuk semua obat.", "info");
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::themed_button(ui, t, "Simpan Parameter Model", BtnVariant::Primary, 40.0) {
                SettingsState::save_model(app);
            }
        });
    });
    ui.add_space(8.0);
    widgets::card_frame(t, 16).show(ui, |ui| {
        widgets::expand_width(ui);
        widgets::section_header(ui, &mut app.icons, t, "Asumsi Pengadaan", "Asumsi dipakai saat menghitung rekomendasi pembelian baru.", Some("clipboard-list"));
        ui.add_space(10.0);
        let w = (ui.available_width() - 24.0) / 3.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);
            crate::widgets::fixed_cell(ui, egui::vec2(w, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                settings_text_field(ui, t, "Waktu tunggu (lead time) hari", &mut app.settings.proc_lead, w - 8.0);
            });
            crate::widgets::fixed_cell(ui, egui::vec2(w, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                settings_text_field(ui, t, "Stok pengaman hari", &mut app.settings.proc_safety, w - 8.0);
            });
            crate::widgets::fixed_cell(ui, egui::vec2(w, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                settings_text_field(ui, t, "Periode telaah hari", &mut app.settings.proc_review, w - 8.0);
            });
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);
            crate::widgets::fixed_cell(ui, egui::vec2(w, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                settings_text_field(ui, t, "Pembulatan pembelian unit", &mut app.settings.proc_rounding, w - 8.0);
            });
            crate::widgets::fixed_cell(ui, egui::vec2(w, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                let opts: Vec<(String, String)> = (1..=12).map(|i| (i.to_string(), format!("{i} pekan"))).collect();
                combo_field(ui, t, "Horizon bawaan", &opts, &mut app.settings.proc_horizon);
            });
        });
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::themed_button(ui, t, "Simpan Asumsi Pengadaan", BtnVariant::Primary, 40.0) {
                SettingsState::save_procurement(app);
            }
        });
    });
    ui.add_space(8.0);
    app.banner(ui, t, "Perubahan parameter tidak melatih ulang model secara otomatis. Gunakan tombol \"Latih Semua\" pada halaman Prediksi Permintaan.", "info");
}

fn render_settings_database(app: &mut DesktopApp, ui: &mut Ui, t: &Tokens) {
    let database = app.settings.settings.get("database").cloned().unwrap_or(Value::Null);
    let counts = database.get("counts").cloned().unwrap_or(Value::Null);
    let avail = ui.available_width();
    let tw = (avail - 36.0) / 4.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);
        let tiles = [
            ("Database", "database", "primary", gs(&database, "size_label", "—"), gs(&database, "engine", "SQLite")),
            ("Baris permintaan", "receipt-text", "info", widgets::fmt_int_dots(gi(&counts, "sales", 0)), "baris permintaan".to_string()),
            ("Hari cuaca", "cloud-rain", "accent", widgets::fmt_int_dots(gi(&counts, "weather_days", 0)), "hari cuaca".to_string()),
            ("Run prediksi", "trending-up", "success", widgets::fmt_int_dots(gi(&counts, "prediction_runs", 0)), "run tersimpan".to_string()),
        ];
        for (label, icon, tone, value, sub) in tiles {
            crate::widgets::fixed_cell(ui, egui::vec2(tw, 96.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(tw);
                widgets::stat_tile(ui, &mut app.icons, t, label, icon, tone, &value, &sub);
            });
        }
    });
    ui.add_space(6.0);
    let path = gs(&database, "path", "");
    let modified = database.get("last_modified").and_then(|v| v.as_str()).unwrap_or("");
    let mut loc = format!("Lokasi: {path}");
    if !modified.is_empty() {
        loc.push_str(&format!(" · diperbarui {}", widgets::fmt_datetime_id(modified)));
    }
    ui.label(RichText::new(loc).size(12.0).color(t.muted_light));
    ui.add_space(8.0);
    widgets::card_frame(t, 16).show(ui, |ui| {
        widgets::expand_width(ui);
        ui.horizontal(|ui| {
            widgets::section_header(ui, &mut app.icons, t, "Backup & Restore", "Salinan database berkala dan pemulihan data.", Some("database-backup"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let backups = app.settings.settings.get("backups").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                ui.label(RichText::new(format!("{backups} berkas backup")).size(12.0).color(t.muted_light));
            });
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if widgets::themed_button(ui, t, "Buat Backup", BtnVariant::Primary, 40.0) {
                SettingsState::backup(app);
            }
            if widgets::themed_button(ui, t, "Buka Folder Backup", BtnVariant::Outline, 40.0) {
                SettingsState::open_backup_folder(app);
            }
            if widgets::themed_button(ui, t, "Restore Database", BtnVariant::DangerSoft, 40.0) {
                if let Some(p) = rfd::FileDialog::new().add_filter("Database SQLite", &["db"]).pick_file() {
                    app.dialog = Some(Dialog::Confirm(ConfirmForm {
                        title: "Restore database?".to_string(),
                        message: "Seluruh data aktif akan diganti dengan isi berkas yang dipilih. Sistem membuat backup otomatis sebelum restore, lalu sesi Anda berakhir dan aplikasi meminta masuk kembali.".to_string(),
                        confirm_text: "Ya, restore sekarang".to_string(),
                        danger: true,
                        action: ConfirmAction::RestoreDatabase(p.display().to_string()),
                    }));
                }
            }
        });
        ui.add_space(8.0);
        let backups: Vec<Value> = app.settings.settings.get("backups").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        if backups.is_empty() {
            ui.label(RichText::new("Belum ada backup. Klik \"Buat Backup\" untuk membuat salinan database.").color(t.muted));
        } else {
            let rows: Vec<Vec<String>> = backups.iter().map(|b| vec![
                b.get("name").and_then(|v| v.as_str()).unwrap_or("-").to_string(),
                b.get("size_label").and_then(|v| v.as_str()).unwrap_or("-").to_string(),
                widgets::fmt_datetime_id(b.get("created_at").and_then(|v| v.as_str()).unwrap_or("")),
            ]).collect();
            widgets::draw_table(ui, t, "backups", &["Nama berkas", "Ukuran", "Dibuat"], &[400.0, 160.0, 240.0], &rows);
        }
    });
}

fn render_settings_users(app: &mut DesktopApp, ui: &mut Ui, t: &Tokens) {
    widgets::card_frame(t, 16).show(ui, |ui| {
        widgets::expand_width(ui);
        ui.horizontal(|ui| {
            widgets::section_header(ui, &mut app.icons, t, "Akun Pengguna", "Kelola akun admin dan petugas.", Some("users"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{} akun terdaftar", widgets::fmt_int_dots(app.settings.users.len() as i64))).size(12.0).color(t.muted_light));
                ui.add_space(8.0);
                if widgets::themed_button(ui, t, "Tambah Akun", BtnVariant::Primary, 38.0) {
                    app.dialog = Some(Dialog::User(UserForm::new_create()));
                }
                if widgets::themed_button(ui, t, "Muat Ulang", BtnVariant::Ghost, 38.0) {
                    SettingsState::reload(app);
                }
            });
        });
        ui.add_space(6.0);
        let my_id = app.user.as_ref().and_then(|u| u.get("id")).and_then(|v| v.as_i64()).unwrap_or(-1);
        let mut edit_user: Option<Value> = None;
        let mut deactivate: Option<Value> = None;
        let widths: Vec<f32> = vec![260.0, 180.0, 260.0, 120.0, 120.0, 180.0];
        let total_w: f32 = widths.iter().sum();
        let avail_w = (ui.max_rect().width() - 16.0).max(200.0);
        let colw: Vec<f32> = widths.iter().map(|w| avail_w * w / total_w).collect();
        egui::Frame::new().fill(t.table_header).corner_radius(egui::CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(8, 8)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                for (i, h) in ["Nama", "Username", "Email", "Peran", "Status", "Aksi"].iter().enumerate() {
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[i], 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(RichText::new(*h).size(12.0).strong().color(t.muted));
                    });
                }
            });
        });
        for (ri, u) in app.settings.users.clone().iter().enumerate() {
            let fill = if ri % 2 == 1 { t.surface_alt } else { Color32::TRANSPARENT };
            egui::Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[0], 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(RichText::new(u.get("full_name").and_then(|v| v.as_str()).unwrap_or("-").to_string()).size(13.0).strong().color(t.text));
                    });
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[1], 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(RichText::new(format!("@{}", u.get("username").and_then(|v| v.as_str()).unwrap_or("-"))).size(13.0).color(t.text_soft));
                    });
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[2], 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(RichText::new(u.get("email").and_then(|v| v.as_str()).unwrap_or("—").to_string()).size(13.0).color(t.text_soft));
                    });
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[3], 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let role = u.get("role").and_then(|v| v.as_str()).unwrap_or("");
                        let mut chars = role.chars();
                        let title = match chars.next() {
                            Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
                            None => String::new(),
                        };
                        widgets::badge(ui, t, &title, if role.eq_ignore_ascii_case("admin") { "primary" } else { "info" });
                    });
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[4], 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let active = u.get("is_active").and_then(|v| v.as_bool()).unwrap_or(true);
                        widgets::badge(ui, t, if active { "Aktif" } else { "Nonaktif" }, if active { "success" } else { "info" });
                    });
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[5], 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new("Ubah").frame(false)).clicked() {
                            edit_user = Some(u.clone());
                        }
                        let uid = u.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                        if uid != my_id {
                            ui.add_space(6.0);
                            if ui.add(egui::Button::new(RichText::new("Nonaktifkan").color(t.danger)).frame(false)).clicked() {
                                deactivate = Some(u.clone());
                            }
                        }
                    });
                });
            });
            ui.separator();
        }
        if let Some(u) = edit_user {
            app.dialog = Some(Dialog::User(UserForm::from_user(&u)));
        }
        if let Some(u) = deactivate {
            let name = u.get("full_name").and_then(|v| v.as_str()).unwrap_or("-").to_string();
            let id = u.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            app.dialog = Some(Dialog::Confirm(ConfirmForm {
                title: "Nonaktifkan akun?".to_string(),
                message: format!("Akun {name} tidak akan dapat masuk lagi ke aplikasi."),
                confirm_text: "Nonaktifkan".to_string(),
                danger: true,
                action: ConfirmAction::DeactivateUser(id),
            }));
        }
    });
}

fn render_settings_about(app: &mut DesktopApp, ui: &mut Ui, t: &Tokens) {
    let info = app.settings.settings.get("app").cloned().unwrap_or(Value::Null);
    widgets::card_frame(t, 16).show(ui, |ui| {
        widgets::expand_width(ui);
        ui.horizontal(|ui| {
            if let Some(tex) = app.icons.logo(ui.ctx()) {
                ui.add(egui::Image::new((tex.id(), egui::vec2(56.0, 56.0))));
            }
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.label(RichText::new("Apotek Pahala").size(20.0).strong().color(t.text));
                ui.label(RichText::new(info.get("tagline").and_then(|v| v.as_str()).unwrap_or("Solusi analitik untuk persediaan obat yang lebih tepat.")).size(13.0).color(t.muted));
            });
        });
        ui.add_space(12.0);
        ui.label(RichText::new(format!("Developer: {} · © 2026 Apotek Pahala", info.get("developer").and_then(|v| v.as_str()).unwrap_or("Tim Capstone Design"))).size(13.0).color(t.text_soft));
        ui.add_space(6.0);
        let tech: Vec<String> = info.get("technology").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
        ui.label(RichText::new(format!("Teknologi: {}\nRuntime desktop: Rust native (egui)", tech.join(" · "))).size(13.0).color(t.text_soft));
        ui.add_space(6.0);
        let modules: Vec<String> = info.get("modules").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
        ui.label(RichText::new(format!("Modul: {}", modules.join(", "))).size(13.0).color(t.text_soft));
        ui.add_space(6.0);
        ui.label(RichText::new(format!("Alamat API aktif: {}", app.base_url)).size(12.0).color(t.muted_light));
    });
}


// ---------------- Dialogs ----------------

#[derive(Clone, Copy, PartialEq)]
pub enum DateTarget {
    Sales,
    Weather,
    Reports,
}

pub enum ConfirmAction {
    DeleteSale(i64),
    DeleteWeather(i64),
    DeactivateUser(i64),
    RestoreDatabase(String),
}

pub enum Dialog {
    Sale(SaleForm),
    Weather(WeatherForm),
    Medicine(MedicineForm),
    StockAdjust(StockAdjustForm),
    Import(ImportForm),
    DateRange(DateRangeForm),
    Confirm(ConfirmForm),
    MedicineHistory(MedicineHistoryForm),
    ProcurementItem(Value),
    ProcurementEdit(ProcurementEditForm),
    GenerateProcurement(GenerateProcForm),
    User(UserForm),
    ChangePassword(ChangePasswordForm),
    Activities(ActivitiesForm),
}

pub struct DateRangeForm {
    pub title: String,
    pub start: String,
    pub end: String,
    pub target: DateTarget,
}

pub struct ConfirmForm {
    pub title: String,
    pub message: String,
    pub confirm_text: String,
    pub danger: bool,
    pub action: ConfirmAction,
}

pub struct SaleForm {
    pub id: Option<i64>,
    pub date: String,
    pub medicine_id: String,
    pub code: String,
    pub quantity: String,
    pub price: String,
    pub medicines: Vec<Value>,
    pub error: String,
}

impl SaleForm {
    pub fn new_create(medicines: &[Value]) -> Self {
        let medicine_id = medicines.first().and_then(|m| m.get("id")).and_then(|v| v.as_i64()).map(|i| i.to_string()).unwrap_or_default();
        let price = medicines.first().and_then(|m| m.get("price")).and_then(|v| v.as_f64()).unwrap_or(0.0);
        SaleForm {
            id: None,
            date: chrono::Utc::now().naive_utc().format("%Y-%m-%d").to_string(),
            medicine_id,
            code: String::new(),
            quantity: "1".to_string(),
            price: widgets::fmt_number_id(price, 0),
            medicines: medicines.to_vec(),
            error: String::new(),
        }
    }
    pub fn from_sale(row: &Value, medicines: &[Value]) -> Self {
        SaleForm {
            id: row.get("id").and_then(|v| v.as_i64()),
            date: row.get("sale_date").and_then(|v| v.as_str()).unwrap_or("").chars().take(10).collect(),
            medicine_id: row.get("medicine_id").and_then(|v| v.as_i64()).unwrap_or(0).to_string(),
            code: row.get("transaction_code").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            quantity: widgets::fmt_int_dots(row.get("quantity").and_then(|v| v.as_i64()).unwrap_or(1)),
            price: widgets::fmt_number_id(row.get("unit_price").and_then(|v| v.as_f64()).unwrap_or(0.0), 0),
            medicines: medicines.to_vec(),
            error: String::new(),
        }
    }
}

pub struct WeatherForm {
    pub id: Option<i64>,
    pub date: String,
    pub temperature: String,
    pub rainfall: String,
    pub humidity: String,
    pub error: String,
}

impl WeatherForm {
    pub fn new_create() -> Self {
        WeatherForm {
            id: None,
            date: chrono::Utc::now().naive_utc().format("%Y-%m-%d").to_string(),
            temperature: "27".to_string(),
            rainfall: "0".to_string(),
            humidity: "80".to_string(),
            error: String::new(),
        }
    }
    pub fn from_weather(row: &Value) -> Self {
        WeatherForm {
            id: row.get("id").and_then(|v| v.as_i64()),
            date: row.get("weather_date").and_then(|v| v.as_str()).unwrap_or("").chars().take(10).collect(),
            temperature: widgets::fmt_number_id(row.get("temperature").and_then(|v| v.as_f64()).unwrap_or(27.0), 1),
            rainfall: widgets::fmt_number_id(row.get("rainfall").and_then(|v| v.as_f64()).unwrap_or(0.0), 1),
            humidity: widgets::fmt_number_id(row.get("humidity").and_then(|v| v.as_f64()).unwrap_or(80.0), 1),
            error: String::new(),
        }
    }
}

pub struct MedicineForm {
    pub id: Option<i64>,
    pub code: String,
    pub name: String,
    pub category: String,
    pub unit: String,
    pub purchase_unit: String,
    pub price: String,
    pub min_stock: String,
    pub safety_stock: String,
    pub lead_time: String,
    pub system_stock: String,
    pub physical_stock: String,
    pub priority: bool,
    pub error: String,
}

impl MedicineForm {
    pub fn new_create() -> Self {
        MedicineForm {
            id: None,
            code: String::new(),
            name: String::new(),
            category: "Umum".to_string(),
            unit: "Strip".to_string(),
            purchase_unit: "Strip".to_string(),
            price: "0".to_string(),
            min_stock: "0".to_string(),
            safety_stock: "0".to_string(),
            lead_time: "7".to_string(),
            system_stock: "0".to_string(),
            physical_stock: "0".to_string(),
            priority: false,
            error: String::new(),
        }
    }
    pub fn from_medicine(m: &Value) -> Self {
        let mut f = Self::new_create();
        f.id = m.get("id").and_then(|v| v.as_i64());
        f.code = m.get("code").and_then(|v| v.as_str()).unwrap_or("").to_string();
        f.name = m.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
        f.category = m.get("category").and_then(|v| v.as_str()).unwrap_or("Umum").to_string();
        f.unit = m.get("unit").and_then(|v| v.as_str()).unwrap_or("Strip").to_string();
        f.purchase_unit = m.get("purchase_unit").and_then(|v| v.as_str()).unwrap_or("Strip").to_string();
        f.price = widgets::fmt_number_id(m.get("price").and_then(|v| v.as_f64()).unwrap_or(0.0), 0);
        f.min_stock = widgets::fmt_int_dots(m.get("min_stock").and_then(|v| v.as_i64()).unwrap_or(0));
        f.safety_stock = widgets::fmt_int_dots(m.get("safety_stock").and_then(|v| v.as_i64()).unwrap_or(0));
        f.lead_time = widgets::fmt_int_dots(m.get("lead_time_days").and_then(|v| v.as_i64()).unwrap_or(7));
        f.system_stock = widgets::fmt_int_dots(m.get("system_stock").and_then(|v| v.as_i64()).unwrap_or(0));
        f.physical_stock = widgets::fmt_int_dots(m.get("physical_stock").and_then(|v| v.as_i64()).unwrap_or(0));
        f.priority = m.get("is_priority").and_then(|v| v.as_bool()).unwrap_or(false);
        f
    }
}

pub struct StockAdjustForm {
    pub medicine_id: i64,
    pub name: String,
    pub unit: String,
    pub system_stock: String,
    pub physical_stock: String,
    pub change_type: String,
    pub note: String,
    pub error: String,
}

impl StockAdjustForm {
    pub fn from_row(row: &Value) -> Self {
        StockAdjustForm {
            medicine_id: row.get("medicine_id").and_then(|v| v.as_i64()).unwrap_or(0),
            name: row.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            unit: row.get("unit").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            system_stock: widgets::fmt_int_dots(row.get("system_stock").and_then(|v| v.as_i64()).unwrap_or(0)),
            physical_stock: widgets::fmt_int_dots(row.get("physical_stock").and_then(|v| v.as_i64()).unwrap_or(0)),
            change_type: "opname".to_string(),
            note: String::new(),
            error: String::new(),
        }
    }
}

pub struct ImportForm {
    pub import_type: String,
    pub file_path: String,
    pub file_token: String,
    pub columns: Vec<String>,
    pub required: Vec<String>,
    pub mapping: Vec<(String, String)>,
    pub total_rows: i64,
    pub valid_preview: i64,
    pub errors_preview: Vec<String>,
    pub skip_duplicates: bool,
    pub error: String,
}

impl ImportForm {
    pub fn new(import_type: &str) -> Self {
        ImportForm {
            import_type: import_type.to_string(),
            file_path: String::new(),
            file_token: String::new(),
            columns: Vec::new(),
            required: Vec::new(),
            mapping: Vec::new(),
            total_rows: 0,
            valid_preview: 0,
            errors_preview: Vec::new(),
            skip_duplicates: true,
            error: String::new(),
        }
    }
}

pub struct MedicineHistoryForm {
    pub medicine_id: i64,
    pub name: String,
    pub rows: Option<Vec<Value>>,
    pub error: String,
}

impl MedicineHistoryForm {
    pub fn new(id: i64, name: String) -> Self {
        MedicineHistoryForm { medicine_id: id, name, rows: None, error: String::new() }
    }
}

pub struct ProcurementEditForm {
    pub rec_id: i64,
    pub item_id: i64,
    pub name: String,
    pub unit: String,
    pub recommended_qty: i64,
    pub quantity: String,
    pub reason: String,
    pub error: String,
}

impl ProcurementEditForm {
    pub fn from_item(rec_id: i64, item: &Value) -> Self {
        ProcurementEditForm {
            rec_id,
            item_id: item.get("id").and_then(|v| v.as_i64()).unwrap_or(0),
            name: item.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            unit: item.get("unit").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            recommended_qty: item.get("recommended_qty").and_then(|v| v.as_i64()).unwrap_or(0),
            quantity: widgets::fmt_int_dots(item.get("final_qty").and_then(|v| v.as_i64()).unwrap_or(0)),
            reason: item.get("adjustment_reason").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            error: String::new(),
        }
    }
}

#[derive(Default)]
pub struct GenerateProcForm {
    pub period_weeks: String,
    pub notes: String,
    pub error: String,
}

impl GenerateProcForm {
    pub fn new() -> Self {
        GenerateProcForm { period_weeks: "4".to_string(), ..Default::default() }
    }
}

pub struct ChangePasswordForm {
    pub old: String,
    pub new_: String,
    pub confirm: String,
    pub error: String,
}

impl Default for ChangePasswordForm {
    fn default() -> Self {
        ChangePasswordForm { old: String::new(), new_: String::new(), confirm: String::new(), error: String::new() }
    }
}

pub struct UserForm {
    pub id: Option<i64>,
    pub full_name: String,
    pub username: String,
    pub email: String,
    pub role: String,
    pub password: String,
    pub active: bool,
    pub error: String,
}

impl UserForm {
    pub fn new_create() -> Self {
        UserForm {
            id: None,
            full_name: String::new(),
            username: String::new(),
            email: String::new(),
            role: "petugas".to_string(),
            password: String::new(),
            active: true,
            error: String::new(),
        }
    }
    pub fn from_user(u: &Value) -> Self {
        UserForm {
            id: u.get("id").and_then(|v| v.as_i64()),
            full_name: u.get("full_name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            username: u.get("username").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            email: u.get("email").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            role: u.get("role").and_then(|v| v.as_str()).unwrap_or("petugas").to_string(),
            password: String::new(),
            active: u.get("is_active").and_then(|v| v.as_bool()).unwrap_or(true),
            error: String::new(),
        }
    }
}

pub struct ActivitiesForm {
    pub rows: Option<Vec<Value>>,
    pub error: String,
}

impl Default for ActivitiesForm {
    fn default() -> Self {
        ActivitiesForm { rows: None, error: String::new() }
    }
}

// ---------- dialog helpers ----------

fn dialog_window<'a>(ctx: &'a egui::Context, title: &'a str, width: f32) -> egui::Window<'a> {
    egui::Window::new(title.to_string())
        .collapsible(false)
        .resizable(false)
        .default_width(width)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .order(egui::Order::Foreground)
}

fn form_header(app: &mut DesktopApp, ui: &mut Ui, t: &Tokens, icon_name: &str, title: &str, subtitle: &str) {
    ui.horizontal(|ui| {
        widgets::icon_box(ui, &mut app.icons, t, icon_name, t.primary, t.primary_soft, 38.0, 18.0);
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.label(RichText::new(title.to_string()).size(17.0).strong().color(t.text));
            if !subtitle.is_empty() {
                ui.label(RichText::new(subtitle.to_string()).size(12.0).color(t.muted));
            }
        });
    });
    ui.add_space(12.0);
}

fn form_footer(ui: &mut Ui, t: &Tokens, save_text: &str) -> (bool, bool) {
    let mut cancel = false;
    let mut save = false;
    ui.add_space(14.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if widgets::themed_button(ui, t, save_text, BtnVariant::Primary, 38.0) {
            save = true;
        }
        ui.add_space(8.0);
        if widgets::themed_button(ui, t, "Batal", BtnVariant::Outline, 38.0) {
            cancel = true;
        }
    });
    (cancel, save)
}

fn dialog_error(app: &mut DesktopApp, ui: &mut Ui, t: &Tokens, error: &str) {
    if !error.is_empty() {
        let e = error.to_string();
        app.banner(ui, t, &e, "danger");
        ui.add_space(8.0);
    }
}

pub fn field_text(ui: &mut Ui, t: &Tokens, label: &str, value: &mut String, hint: &str, required: bool) {
    ui.vertical(|ui| {
        let lab = if required { format!("{label} *") } else { label.to_string() };
        ui.label(RichText::new(lab).size(14.0).strong().color(t.text));
        ui.add_space(3.0);
        egui::Frame::new().fill(t.input_bg).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(9)).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
            ui.add(egui::TextEdit::singleline(value).hint_text(hint.to_string()).frame(egui::Frame::NONE).text_color(t.text).desired_width(f32::INFINITY));
        });
    });
}

pub fn field_text_password(ui: &mut Ui, t: &Tokens, label: &str, value: &mut String, hint: &str) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label.to_string()).size(14.0).strong().color(t.text));
        ui.add_space(3.0);
        egui::Frame::new().fill(t.input_bg).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(9)).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
            ui.add(egui::TextEdit::singleline(value).hint_text(hint.to_string()).password(true).frame(egui::Frame::NONE).text_color(t.text).desired_width(f32::INFINITY));
        });
    });
}

fn parse_num(s: &str) -> Option<f64> {
    let clean: String = s.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',' || *c == '-').collect();
    let clean = clean.replace(',', ".");
    clean.parse::<f64>().ok()
}

fn parse_int(s: &str) -> Option<i64> {
    parse_num(s).map(|v| v.round() as i64)
}

fn today_str() -> String {
    chrono::Utc::now().naive_utc().format("%Y-%m-%d").to_string()
}

fn resp_err(status: u16, resp: &Option<Value>, fallback: &str) -> String {
    let detail = DesktopApp::detail_of(resp);
    if detail.is_empty() {
        format!("{fallback} (HTTP {status})")
    } else {
        detail
    }
}

pub fn post_multipart(app: &DesktopApp, path: &str, fields: &[(&str, String)], file: Option<(&str, String)>, timeout_secs: u64) -> (u16, Option<Value>) {
    let Some(token) = app.token.as_deref() else { return (0, None) };
    let client = reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(timeout_secs)).build().unwrap_or_else(|_| app.client.clone());
    let mut form = reqwest::blocking::multipart::Form::new();
    for (k, v) in fields {
        form = form.text(k.to_string(), v.clone());
    }
    if let Some((name, path_str)) = file {
        match std::fs::read(&path_str) {
            Ok(bytes) => {
                let fname = std::path::Path::new(&path_str).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "file".to_string());
                let part = reqwest::blocking::multipart::Part::bytes(bytes).file_name(fname).mime_str("application/octet-stream").unwrap_or_else(|_| reqwest::blocking::multipart::Part::bytes(Vec::new()));
                form = form.part(name.to_string(), part);
            }
            Err(e) => {
                return (0, Some(json!({"detail": format!("Berkas tidak dapat dibaca: {e}")})));
            }
        }
    }
    match client.post(format!("{}{path}", app.base_url)).header("Authorization", format!("Bearer {token}")).multipart(form).send() {
        Ok(r) => {
            let status = r.status().as_u16();
            (status, r.json::<Value>().ok())
        }
        Err(_) => (0, None),
    }
}

fn render_sale_dialog(app: &mut DesktopApp, ctx: &egui::Context, mut form: SaleForm) {
    let title = if form.id.is_some() { "Ubah Transaksi" } else { "Tambah Penjualan" };
    let t = app.tokens(ctx);
    let mut close = false;
    let width = 540.0;
    dialog_window(ctx, title, width)
        .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(width - 40.0);
            form_header(app, ui, &t, "shopping-bag", title, "Catat transaksi penjualan. Total dihitung otomatis dari jumlah dan harga satuan.");
            egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
                dialog_error(app, ui, &t, &form.error.clone());
                field_text(ui, &t, "Tanggal transaksi (YYYY-MM-DD)", &mut form.date, "2026-01-05", true);
                ui.add_space(10.0);
                let mut opts: Vec<(String, String)> = Vec::new();
                for m in &form.medicines {
                    if let (Some(id), Some(name)) = (m.get("id").and_then(|v| v.as_i64()), m.get("name").and_then(|v| v.as_str())) {
                        let unit = m.get("unit").and_then(|v| v.as_str()).unwrap_or("");
                        opts.push((id.to_string(), format!("{name} · {unit}")));
                    }
                }
                let before = form.medicine_id.clone();
                combo_field(ui, &t, "Obat", &opts, &mut form.medicine_id);
                if form.medicine_id != before && form.id.is_none() {
                    if let Some(med) = form.medicines.iter().find(|m| m.get("id").and_then(|v| v.as_i64()).map(|i| i.to_string()) == Some(form.medicine_id.clone())) {
                        if let Some(p) = med.get("price").and_then(|v| v.as_f64()) {
                            form.price = widgets::fmt_number_id(p, 0);
                        }
                    }
                }
                ui.add_space(10.0);
                field_text(ui, &t, "ID transaksi", &mut form.code, "Kosongkan untuk dibuat otomatis", false);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    crate::widgets::fixed_cell(ui, egui::vec2(240.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        field_text(ui, &t, "Jumlah", &mut form.quantity, "1", true);
                    });
                    crate::widgets::fixed_cell(ui, egui::vec2(240.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        field_text(ui, &t, "Harga satuan", &mut form.price, "Rp 0", true);
                    });
                });
                ui.add_space(6.0);
                let qty = parse_int(&form.quantity).unwrap_or(0);
                let price = parse_num(&form.price).unwrap_or(0.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Total").size(14.0).strong().color(t.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(widgets::rupiah_id(qty as f64 * price, 0)).size(18.0).strong().color(t.primary));
                    });
                });
                ui.add_space(8.0);
                app.banner(ui, &t, "Penjualan baru langsung memengaruhi data analitik dan prediksi berikutnya.", "info");
            });
            let (cancel, save) = form_footer(ui, &t, "Simpan");
            if cancel {
                close = true;
            }
            if save {
                if form.medicine_id.is_empty() {
                    form.error = "Pilih obat terlebih dahulu.".to_string();
                } else if parse_num(&form.price).unwrap_or(0.0) <= 0.0 {
                    form.error = "Harga satuan harus lebih dari nol.".to_string();
                } else {
                    let mut payload = json!({
                        "sale_date": form.date,
                        "medicine_id": form.medicine_id.parse::<i64>().unwrap_or(0),
                        "quantity": parse_int(&form.quantity).unwrap_or(1),
                        "unit_price": parse_num(&form.price).unwrap_or(0.0),
                    });
                    let (status, resp) = if let Some(id) = form.id {
                        app.put_json(&format!("/api/sales/{id}"), &payload)
                    } else {
                        payload["transaction_code"] = json!(form.code.trim());
                        app.post_json("/api/sales", &payload)
                    };
                    if status == 200 || status == 201 {
                        app.show_toast("Transaksi penjualan berhasil disimpan.", "success");
                        close = true;
                        SalesState::load_sales(app);
                        if app.dash_loaded { app.load_dashboard(); }
                    } else {
                        form.error = resp_err(status, &resp, "Penjualan gagal disimpan.");
                    }
                }
            }
        });
    if !close {
        app.dialog = Some(Dialog::Sale(form));
    }
}

fn render_weather_dialog(app: &mut DesktopApp, ctx: &egui::Context, mut form: WeatherForm) {
    let title = if form.id.is_some() { "Ubah Data Cuaca" } else { "Tambah Data Cuaca" };
    let t = app.tokens(ctx);
    let mut close = false;
    let width = 470.0;
    dialog_window(ctx, title, width)
        .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(width - 40.0);
            form_header(app, ui, &t, "cloud-rain", title, "Data cuaca harian digunakan sebagai fitur tambahan pada model permintaan.");
            egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                dialog_error(app, ui, &t, &form.error.clone());
                field_text(ui, &t, "Tanggal (YYYY-MM-DD)", &mut form.date, "2026-01-05", true);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    crate::widgets::fixed_cell(ui, egui::vec2(200.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        field_text(ui, &t, "Suhu rata-rata °C", &mut form.temperature, "27,0", true);
                    });
                    crate::widgets::fixed_cell(ui, egui::vec2(200.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        field_text(ui, &t, "Curah hujan mm", &mut form.rainfall, "0,0", true);
                    });
                });
                ui.add_space(10.0);
                field_text(ui, &t, "Kelembapan %", &mut form.humidity, "80,0", false);
                ui.add_space(8.0);
                app.banner(ui, &t, "Satu tanggal hanya boleh memiliki satu catatan cuaca.", "info");
            });
            let (cancel, save) = form_footer(ui, &t, "Simpan");
            if cancel {
                close = true;
            }
            if save {
                let mut payload = json!({
                    "temperature": parse_num(&form.temperature).unwrap_or(0.0),
                    "rainfall": parse_num(&form.rainfall).unwrap_or(0.0),
                    "humidity": parse_num(&form.humidity).unwrap_or(0.0),
                });
                let (status, resp) = if let Some(id) = form.id {
                    app.put_json(&format!("/api/weather/{id}"), &payload)
                } else {
                    payload["weather_date"] = json!(form.date);
                    app.post_json("/api/weather", &payload)
                };
                if status == 200 || status == 201 {
                    app.show_toast("Data cuaca berhasil disimpan.", "success");
                    close = true;
                    WeatherState::load_weather(app);
                } else {
                    form.error = resp_err(status, &resp, "Data cuaca gagal disimpan.");
                }
            }
        });
    if !close {
        app.dialog = Some(Dialog::Weather(form));
    }
}

fn render_medicine_dialog(app: &mut DesktopApp, ctx: &egui::Context, mut form: MedicineForm) {
    let title = if form.id.is_some() { "Ubah Obat" } else { "Tambah Obat" };
    let t = app.tokens(ctx);
    let mut close = false;
    let width = 560.0;
    dialog_window(ctx, title, width)
        .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(width - 40.0);
            form_header(app, ui, &t, "pill", title, "Lengkapi master data obat. Perubahan langsung tersedia di seluruh modul.");
            egui::ScrollArea::vertical().max_height(540.0).show(ui, |ui| {
                dialog_error(app, ui, &t, &form.error.clone());
                ui.horizontal(|ui| {
                    crate::widgets::fixed_cell(ui, egui::vec2(160.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        field_text(ui, &t, "Kode obat", &mut form.code, "Contoh: 40100", true);
                    });
                    crate::widgets::fixed_cell(ui, egui::vec2(340.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        field_text(ui, &t, "Nama obat", &mut form.name, "Nama obat", true);
                    });
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    crate::widgets::fixed_cell(ui, egui::vec2(250.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        let opts: Vec<(String, String)> = ["Kardiovaskular", "Analgesik", "Antibiotik", "Vitamin", "Antihistamin", "Saluran Cerna", "Kortikosteroid", "Umum"].iter().map(|s| (s.to_string(), s.to_string())).collect();
                        combo_field(ui, &t, "Kategori", &opts, &mut form.category);
                    });
                    crate::widgets::fixed_cell(ui, egui::vec2(250.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        let opts: Vec<(String, String)> = ["Strip", "Box", "Botol", "Tube", "Tablet", "Kapsul", "Sachet"].iter().map(|s| (s.to_string(), s.to_string())).collect();
                        combo_field(ui, &t, "Satuan", &opts, &mut form.unit);
                    });
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    crate::widgets::fixed_cell(ui, egui::vec2(250.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        field_text(ui, &t, "Harga jual", &mut form.price, "Rp 0", false);
                    });
                    crate::widgets::fixed_cell(ui, egui::vec2(250.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        let opts: Vec<(String, String)> = ["Strip", "Box", "Botol", "Tube"].iter().map(|s| (s.to_string(), s.to_string())).collect();
                        combo_field(ui, &t, "Satuan pembelian", &opts, &mut form.purchase_unit);
                    });
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    crate::widgets::fixed_cell(ui, egui::vec2(165.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        field_text(ui, &t, "Minimum stok", &mut form.min_stock, "0", false);
                    });
                    crate::widgets::fixed_cell(ui, egui::vec2(165.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        field_text(ui, &t, "Stok pengaman", &mut form.safety_stock, "0", false);
                    });
                    crate::widgets::fixed_cell(ui, egui::vec2(165.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        field_text(ui, &t, "Lead time hari", &mut form.lead_time, "7", false);
                    });
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    crate::widgets::fixed_cell(ui, egui::vec2(250.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        field_text(ui, &t, "Stok sistem", &mut form.system_stock, "0", false);
                    });
                    crate::widgets::fixed_cell(ui, egui::vec2(250.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        field_text(ui, &t, "Stok fisik", &mut form.physical_stock, "0", false);
                    });
                });
                ui.add_space(8.0);
                ui.checkbox(&mut form.priority, "Tandai sebagai obat prioritas untuk analisis");
                if form.id.is_none() {
                    ui.add_space(6.0);
                    app.banner(ui, &t, "Stok awal dicatat sebagai stok sistem dan fisik. Riwayat perubahan tersedia di Manajemen Stok.", "info");
                }
            });
            let (cancel, save) = form_footer(ui, &t, "Simpan");
            if cancel {
                close = true;
            }
            if save {
                if form.code.trim().is_empty() || form.name.trim().chars().count() < 2 {
                    form.error = "Kode dan nama obat wajib diisi.".to_string();
                } else {
                    let mut payload = json!({
                        "code": form.code.trim(),
                        "name": form.name.trim(),
                        "category": if form.category.trim().is_empty() { "Umum".to_string() } else { form.category.trim().to_string() },
                        "unit": if form.unit.trim().is_empty() { "Strip".to_string() } else { form.unit.trim().to_string() },
                        "price": parse_num(&form.price).unwrap_or(0.0),
                        "min_stock": parse_int(&form.min_stock).unwrap_or(0),
                        "safety_stock": parse_int(&form.safety_stock).unwrap_or(0),
                        "lead_time_days": parse_int(&form.lead_time).unwrap_or(7),
                        "purchase_unit": if form.purchase_unit.trim().is_empty() { "Strip".to_string() } else { form.purchase_unit.trim().to_string() },
                        "is_priority": form.priority,
                    });
                    let (status, resp) = if let Some(id) = form.id {
                        app.put_json(&format!("/api/medicines/{id}"), &payload)
                    } else {
                        payload["system_stock"] = json!(parse_int(&form.system_stock).unwrap_or(0));
                        payload["physical_stock"] = json!(parse_int(&form.physical_stock).unwrap_or(0));
                        app.post_json("/api/medicines", &payload)
                    };
                    if status == 200 || status == 201 {
                        app.show_toast("Obat berhasil disimpan.", "success");
                        close = true;
                        StockState::load_stock(app);
                        app.sales.loaded = false;
                        app.sales.medicines.clear();
                        app.prediction.medicines.clear();
                    } else {
                        form.error = resp_err(status, &resp, "Obat gagal disimpan.");
                    }
                }
            }
        });
    if !close {
        app.dialog = Some(Dialog::Medicine(form));
    }
}

fn render_stock_adjust_dialog(app: &mut DesktopApp, ctx: &egui::Context, mut form: StockAdjustForm) {
    let t = app.tokens(ctx);
    let mut close = false;
    let width = 450.0;
    dialog_window(ctx, "Penyesuaian Stok", width)
        .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(width - 40.0);
            let subtitle = format!("{} · stok fisik saat ini {} {}", form.name, form.physical_stock, form.unit);
            form_header(app, ui, &t, "boxes", "Penyesuaian Stok", &subtitle);
            egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                dialog_error(app, ui, &t, &form.error.clone());
                field_text(ui, &t, "Stok sistem", &mut form.system_stock, "0", false);
                ui.add_space(10.0);
                field_text(ui, &t, "Stok fisik", &mut form.physical_stock, "0", false);
                ui.add_space(10.0);
                let opts: Vec<(String, String)> = vec![
                    ("opname".to_string(), "Stock opname".to_string()),
                    ("penambahan".to_string(), "Penambahan".to_string()),
                    ("pengurangan".to_string(), "Pengurangan".to_string()),
                    ("koreksi".to_string(), "Koreksi".to_string()),
                ];
                combo_field(ui, &t, "Jenis perubahan", &opts, &mut form.change_type);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new("Catatan *").size(14.0).strong().color(t.text));
                    ui.add_space(3.0);
                    egui::Frame::new().fill(t.input_bg).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(9)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                        ui.add(egui::TextEdit::multiline(&mut form.note).hint_text("Alasan penyesuaian (wajib, minimal 3 karakter)").frame(egui::Frame::NONE).text_color(t.text).desired_width(f32::INFINITY).desired_rows(3));
                    });
                });
            });
            let (cancel, save) = form_footer(ui, &t, "Simpan Stok");
            if cancel {
                close = true;
            }
            if save {
                if form.note.trim().chars().count() < 3 {
                    form.error = "Catatan penyesuaian wajib diisi (minimal 3 karakter).".to_string();
                } else {
                    let payload = json!({
                        "system_stock": parse_int(&form.system_stock).unwrap_or(0),
                        "physical_stock": parse_int(&form.physical_stock).unwrap_or(0),
                        "change_type": form.change_type,
                        "note": form.note.trim(),
                        "last_opname_date": if form.change_type == "opname" { json!(today_str()) } else { Value::Null },
                    });
                    let (status, resp) = app.post_json(&format!("/api/inventory/{}/adjust", form.medicine_id), &payload);
                    if status == 200 || status == 201 {
                        app.show_toast("Stok berhasil disesuaikan.", "success");
                        close = true;
                        StockState::load_stock(app);
                    } else {
                        form.error = resp_err(status, &resp, "Penyesuaian stok gagal disimpan.");
                    }
                }
            }
        });
    if !close {
        app.dialog = Some(Dialog::StockAdjust(form));
    }
}


// ---------- import / date range / confirm ----------

fn render_import_dialog(app: &mut DesktopApp, ctx: &egui::Context, mut form: ImportForm) {
    let t = app.tokens(ctx);
    let mut close = false;
    let width = 620.0;
    let type_opts: Vec<(String, String)> = vec![
        ("sales".to_string(), "Data Penjualan".to_string()),
        ("weather".to_string(), "Data Cuaca".to_string()),
        ("inventory".to_string(), "Data Stok".to_string()),
        ("medicines".to_string(), "Master Obat".to_string()),
    ];
    dialog_window(ctx, "Impor Data", width)
        .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(width - 40.0);
            form_header(app, ui, &t, "upload", "Impor Data", "Unggah berkas CSV/XLSX, petakan kolom, lalu impor ke database.");
            egui::ScrollArea::vertical().max_height(540.0).show(ui, |ui| {
                dialog_error(app, ui, &t, &form.error.clone());
                ui.horizontal(|ui| {
                    crate::widgets::fixed_cell(ui, egui::vec2(260.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        let before = form.import_type.clone();
                        combo_field(ui, &t, "Jenis data", &type_opts, &mut form.import_type);
                        if form.import_type != before {
                            form.file_token.clear();
                            form.columns.clear();
                            form.mapping.clear();
                            form.required.clear();
                        }
                    });
                    crate::widgets::fixed_cell(ui, egui::vec2(280.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Berkas").size(14.0).strong().color(t.text));
                            ui.add_space(3.0);
                            ui.horizontal(|ui| {
                                if widgets::themed_button(ui, &t, "Pilih Berkas", BtnVariant::Outline, 36.0) {
                                    if let Some(p) = rfd::FileDialog::new().add_filter("CSV/Excel", &["csv", "xls", "xlsx"]).pick_file() {
                                        form.file_path = p.display().to_string();
                                        form.file_token.clear();
                                        form.columns.clear();
                                        form.mapping.clear();
                                    }
                                }
                                if widgets::themed_button(ui, &t, "Unduh Template", BtnVariant::Ghost, 36.0) {
                                    let path = format!("/api/imports/template/{}", form.import_type);
                                    download_export(app, &path, &format!("template_{}.csv", form.import_type));
                                }
                            });
                        });
                    });
                });
                if !form.file_path.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(form.file_path.clone()).size(12.0).color(t.muted));
                }
                ui.add_space(8.0);
                ui.checkbox(&mut form.skip_duplicates, "Lewati baris yang sudah ada (duplikat)");
                if !form.columns.is_empty() {
                    ui.add_space(10.0);
                    ui.label(RichText::new(format!("Pratinjau: {} baris · {} kolom · {} baris valid pada sampel", widgets::fmt_int_dots(form.total_rows), form.columns.len(), form.valid_preview)).size(13.0).strong().color(t.text));
                    if !form.errors_preview.is_empty() {
                        ui.add_space(4.0);
                        for e in form.errors_preview.clone().iter().take(5) {
                            ui.label(RichText::new(format!("• {e}")).size(12.0).color(t.danger_text));
                        }
                    }
                    ui.add_space(10.0);
                    ui.label(RichText::new("Pemetaan kolom").size(14.0).strong().color(t.text));
                    ui.add_space(4.0);
                    let mut col_opts: Vec<(String, String)> = vec![("".to_string(), "— tidak dipetakan —".to_string())];
                    for c in &form.columns {
                        col_opts.push((c.clone(), c.clone()));
                    }
                    for i in 0..form.mapping.len() {
                        let (field, col) = form.mapping[i].clone();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{field}:")).size(13.0).color(t.text_soft));
                            ui.add_space(6.0);
                            let mut sel = col.clone();
                            let mut tmp = sel.clone();
                            // render combo without label redraw: reuse combo_field with empty label is messy; use ComboBox directly
                            let _ = &mut tmp;
                            egui::ComboBox::from_id_salt(format!("imp-map-{field}"))
                                .selected_text(if sel.is_empty() { "— tidak dipetakan —".to_string() } else { sel.clone() })
                                .width(260.0)
                                .show_ui(ui, |ui| {
                                    for (v, l) in &col_opts {
                                        if ui.selectable_value(&mut sel, v.clone(), l.clone()).clicked() {
                                            form.mapping[i].1 = sel.clone();
                                        }
                                    }
                                });
                        });
                        ui.add_space(4.0);
                    }
                }
            });
            ui.add_space(12.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let can_commit = !form.file_token.is_empty();
                if can_commit && widgets::themed_button(ui, &t, "Impor Sekarang", BtnVariant::Primary, 38.0) {
                    let mut map_obj = serde_json::Map::new();
                    for (f, c) in &form.mapping {
                        map_obj.insert(f.clone(), json!(c));
                    }
                    let fields = vec![
                        ("import_type", form.import_type.clone()),
                        ("file_token", form.file_token.clone()),
                        ("mapping_json", Value::Object(map_obj).to_string()),
                        ("skip_duplicates", if form.skip_duplicates { "true".to_string() } else { "false".to_string() }),
                    ];
                    let (status, resp) = post_multipart(app, "/api/imports/commit", &fields, None, 300);
                    if status == 200 || status == 201 {
                        let msg = resp.as_ref().and_then(|v| v.get("message")).and_then(|x| x.as_str()).unwrap_or("Import selesai.").to_string();
                        app.show_toast(&msg, "success");
                        close = true;
                        match form.import_type.as_str() {
                            "sales" => SalesState::load_sales(app),
                            "weather" => WeatherState::load_weather(app),
                            "inventory" | "medicines" => {
                                StockState::load_stock(app);
                                if form.import_type == "medicines" {
                                    app.sales.loaded = false;
                                    app.sales.medicines.clear();
                                    app.prediction.medicines.clear();
                                }
                            }
                            _ => {}
                        }
                    } else {
                        form.error = resp_err(status, &resp, "Import gagal.");
                    }
                }
                if widgets::themed_button(ui, &t, "Pratinjau", BtnVariant::Outline, 38.0) {
                    if form.file_path.is_empty() {
                        form.error = "Pilih berkas terlebih dahulu.".to_string();
                    } else {
                        let fields = vec![("import_type", form.import_type.clone())];
                        let (status, resp) = post_multipart(app, "/api/imports/preview", &fields, Some(("file", form.file_path.clone())), 120);
                        if status == 200 || status == 201 {
                            if let Some(v) = resp {
                                form.file_token = v.get("file_token").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                form.columns = v.get("columns").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|c| c.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
                                form.required = v.get("required").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|c| c.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
                                form.total_rows = v.get("total_rows").and_then(|x| x.as_i64()).unwrap_or(0);
                                form.valid_preview = v.get("valid_preview").and_then(|x| x.as_i64()).unwrap_or(0);
                                form.errors_preview = v.get("error_preview").and_then(|x| x.as_array()).map(|a| a.iter().map(|e| {
                                    format!("Baris {}: {}", e.get("row").and_then(|r| r.as_i64()).unwrap_or(0), e.get("message").and_then(|m| m.as_str()).unwrap_or(""))
                                }).collect()).unwrap_or_default();
                                let mapping_obj = v.get("mapping").and_then(|x| x.as_object()).cloned().unwrap_or_default();
                                let mut fields_list: Vec<String> = form.required.clone();
                                for k in mapping_obj.keys() {
                                    if !fields_list.contains(k) {
                                        fields_list.push(k.clone());
                                    }
                                }
                                if fields_list.is_empty() {
                                    fields_list = form.columns.clone();
                                }
                                form.mapping = fields_list.iter().map(|f| {
                                    let col = mapping_obj.get(f).and_then(|x| x.as_str()).unwrap_or("").to_string();
                                    (f.clone(), col)
                                }).collect();
                                form.error.clear();
                            }
                        } else {
                            form.error = resp_err(status, &resp, "Pratinjau import gagal.");
                        }
                    }
                }
                ui.add_space(8.0);
                if widgets::themed_button(ui, &t, "Batal", BtnVariant::Ghost, 38.0) {
                    close = true;
                }
            });
        });
    if !close {
        app.dialog = Some(Dialog::Import(form));
    }
}

fn render_date_range_dialog(app: &mut DesktopApp, ctx: &egui::Context, mut form: DateRangeForm) {
    let t = app.tokens(ctx);
    let mut close = false;
    let width = 440.0;
    dialog_window(ctx, &form.title.clone(), width)
        .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(width - 40.0);
            form_header(app, ui, &t, "calendar-range", &form.title.clone(), "Kosongkan salah satu tanggal untuk filter terbuka. Format YYYY-MM-DD.");
            ui.horizontal(|ui| {
                crate::widgets::fixed_cell(ui, egui::vec2(190.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    field_text(ui, &t, "Tanggal mulai", &mut form.start, "2026-01-01", false);
                });
                crate::widgets::fixed_cell(ui, egui::vec2(190.0, 56.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    field_text(ui, &t, "Tanggal akhir", &mut form.end, "2026-12-31", false);
                });
            });
            let (cancel, save) = form_footer(ui, &t, "Terapkan");
            if cancel {
                close = true;
            }
            if save {
                close = true;
                match form.target {
                    DateTarget::Sales => {
                        app.sales.start = form.start.clone();
                        app.sales.end = form.end.clone();
                        app.sales.use_range = !form.start.is_empty() || !form.end.is_empty();
                        app.sales.page = 1;
                        SalesState::load_sales(app);
                    }
                    DateTarget::Weather => {
                        app.weather.start = form.start.clone();
                        app.weather.end = form.end.clone();
                        app.weather.use_range = !form.start.is_empty() || !form.end.is_empty();
                        app.weather.page = 1;
                        WeatherState::load_weather(app);
                    }
                    DateTarget::Reports => {
                        app.reports.start = form.start.clone();
                        app.reports.end = form.end.clone();
                        app.reports.use_range = !form.start.is_empty() || !form.end.is_empty();
                        ReportsState::load_reports(app);
                    }
                }
            }
        });
    if !close {
        app.dialog = Some(Dialog::DateRange(form));
    }
}

fn render_confirm_dialog(app: &mut DesktopApp, ctx: &egui::Context, form: ConfirmForm) {
    let t = app.tokens(ctx);
    let mut do_action = false;
    let mut cancel = false;
    dialog_window(ctx, "", 400.0)
        .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(360.0);
            ui.horizontal(|ui| {
                widgets::icon_box(ui, &mut app.icons, &t, "circle-alert", t.danger, t.danger_bg, 44.0, 22.0);
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(form.title.clone()).size(16.0).strong().color(t.text));
                    ui.label(RichText::new(form.message.clone()).size(13.0).color(t.muted));
                });
            });
            ui.add_space(14.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let variant = if form.danger { BtnVariant::Danger } else { BtnVariant::Primary };
                if widgets::themed_button(ui, &t, &form.confirm_text.clone(), variant, 38.0) {
                    do_action = true;
                }
                ui.add_space(8.0);
                if widgets::themed_button(ui, &t, "Batal", BtnVariant::Outline, 38.0) {
                    cancel = true;
                }
            });
        });
    if cancel {
        return;
    }
    if do_action {
        match &form.action {
            ConfirmAction::DeleteSale(id) => {
                let (status, resp) = app.delete_json(&format!("/api/sales/{id}"));
                if status == 200 || status == 204 {
                    app.show_toast("Transaksi penjualan dihapus.", "success");
                    SalesState::load_sales(app);
                } else {
                    app.show_toast(&resp_err(status, &resp, "Transaksi gagal dihapus."), "error");
                }
            }
            ConfirmAction::DeleteWeather(id) => {
                let (status, resp) = app.delete_json(&format!("/api/weather/{id}"));
                if status == 200 || status == 204 {
                    app.show_toast("Data cuaca dihapus.", "success");
                    WeatherState::load_weather(app);
                } else {
                    app.show_toast(&resp_err(status, &resp, "Data cuaca gagal dihapus."), "error");
                }
            }
            ConfirmAction::DeactivateUser(id) => {
                let (status, resp) = app.delete_json(&format!("/api/users/{id}"));
                if status == 200 || status == 204 {
                    app.show_toast("Akun berhasil dinonaktifkan.", "success");
                    SettingsState::reload(app);
                } else {
                    app.show_toast(&resp_err(status, &resp, "Akun gagal dinonaktifkan."), "error");
                }
            }
            ConfirmAction::RestoreDatabase(path) => {
                let fields: Vec<(&str, String)> = Vec::new();
                let (status, resp) = post_multipart(app, "/api/settings/database/restore?confirm=true", &fields, Some(("file", path.clone())), 300);
                if status == 200 || status == 201 {
                    let msg = resp.as_ref().and_then(|v| v.get("message")).and_then(|x| x.as_str()).unwrap_or("Database berhasil direstore. Silakan masuk kembali.").to_string();
                    app.show_toast(&msg, "success");
                    app.do_logout();
                } else {
                    app.show_toast(&resp_err(status, &resp, "Restore database gagal."), "error");
                }
            }
        }
    }
    if !cancel && !do_action {
        app.dialog = Some(Dialog::Confirm(form));
    }

}
// ---------- history / procurement dialogs ----------

fn render_medicine_history_dialog(app: &mut DesktopApp, ctx: &egui::Context, mut form: MedicineHistoryForm) {
    let t = app.tokens(ctx);
    if form.rows.is_none() {
        match app.get_json(&format!("/api/inventory/{}/history", form.medicine_id)) {
            Some(v) => {
                let rows = v.as_array().cloned().unwrap_or_else(|| {
                    v.get("items").and_then(|x| x.as_array()).cloned().unwrap_or_default()
                });
                form.rows = Some(rows);
            }
            None => {
                form.rows = Some(Vec::new());
                form.error = "Gagal memuat riwayat pergerakan stok.".to_string();
            }
        }
    }
    let mut close = false;
    dialog_window(ctx, "Riwayat Pergerakan Stok", 660.0)
        .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(620.0);
            form_header(app, ui, &t, "history", "Riwayat Pergerakan Stok", &form.name.clone());
            dialog_error(app, ui, &t, &form.error.clone());
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                let rows = form.rows.clone().unwrap_or_default();
                if rows.is_empty() {
                    ui.label(RichText::new("Belum ada pergerakan tercatat untuk obat ini.").color(t.muted));
                }
                for r in &rows {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(widgets::fmt_datetime_id(r.get("movement_date").or_else(|| r.get("date")).and_then(|v| v.as_str()).unwrap_or(""))).size(12.0).color(t.muted));
                        ui.add_space(8.0);
                        ui.label(RichText::new(format!("{} \u{2192} {}", widgets::fmt_int_dots(r.get("stock_before").and_then(|v| v.as_i64()).unwrap_or(0)), widgets::fmt_int_dots(r.get("stock_after").and_then(|v| v.as_i64()).unwrap_or(0)))).strong().color(t.text));
                        ui.add_space(8.0);
                        ui.label(RichText::new(r.get("change_type").and_then(|v| v.as_str()).unwrap_or("").to_string()).color(t.text_soft));
                        if let Some(note) = r.get("note").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                            ui.add_space(8.0);
                            ui.label(RichText::new(format!("· {note}")).size(12.0).color(t.muted_light));
                        }
                    });
                    ui.separator();
                }
            });
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::themed_button(ui, &t, "Tutup", BtnVariant::Outline, 38.0) {
                    close = true;
                }
            });
        });
    if !close {
        app.dialog = Some(Dialog::MedicineHistory(form));
    }
}

fn render_procurement_item_dialog(app: &mut DesktopApp, ctx: &egui::Context, item: Value) {
    let t = app.tokens(ctx);
    let mut close = false;
    dialog_window(ctx, "Detail Item Pengadaan", 520.0)
        .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(480.0);
            let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("-").to_string();
            let code = item.get("code").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let unit = item.get("unit").and_then(|v| v.as_str()).unwrap_or("").to_string();
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(name.clone()).size(17.0).strong().color(t.text));
                    ui.label(RichText::new(format!("{code} · {unit}")).size(12.0).color(t.muted));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (ulabel, utone) = urgency_badge(item.get("urgency").and_then(|v| v.as_str()).unwrap_or(""));
                    widgets::badge(ui, &t, ulabel, utone);
                });
            });
            ui.add_space(10.0);
            ui.separator();
            let rows: Vec<(String, String)> = vec![
                (format!("Stok fisik {unit}"), widgets::fmt_int_dots(item.get("current_stock").and_then(|v| v.as_i64()).unwrap_or(0))),
                ("Prakiraan permintaan".to_string(), format!("{} {unit}", widgets::fmt_number_id(item.get("predicted_demand").and_then(|v| v.as_f64()).unwrap_or(0.0), 0))),
                ("Stok pengaman".to_string(), widgets::fmt_int_dots(item.get("safety_stock").and_then(|v| v.as_i64()).unwrap_or(0))),
                ("Saran sistem".to_string(), widgets::fmt_int_dots(item.get("recommended_qty").and_then(|v| v.as_i64()).unwrap_or(0))),
                ("Jumlah final".to_string(), widgets::fmt_int_dots(item.get("final_qty").and_then(|v| v.as_i64()).unwrap_or(0))),
                ("Harga satuan".to_string(), widgets::rupiah_id(item.get("unit_price").and_then(|v| v.as_f64()).unwrap_or(0.0), 0)),
                ("Subtotal".to_string(), widgets::rupiah_id(item.get("subtotal").and_then(|v| v.as_f64()).unwrap_or(0.0), 0)),
            ];
            for (k, v) in &rows {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{k}:")).size(13.0).color(t.muted));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(v.clone()).size(13.0).strong().color(t.text));
                    });
                });
                ui.add_space(3.0);
            }
            if let Some(reason) = item.get("reason").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                ui.add_space(6.0);
                ui.label(RichText::new(format!("Alasan: {reason}")).size(12.0).color(t.muted));
            }
            if let Some(reason) = item.get("adjustment_reason").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                ui.add_space(4.0);
                ui.label(RichText::new(format!("Penyesuaian: {reason}")).size(12.0).color(t.muted));
            }
            ui.add_space(12.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::themed_button(ui, &t, "Tutup", BtnVariant::Outline, 38.0) {
                    close = true;
                }
            });
        });
    if !close {
        app.dialog = Some(Dialog::ProcurementItem(item));
    }
}
fn render_procurement_edit_dialog(app: &mut DesktopApp, ctx: &egui::Context, mut form: ProcurementEditForm) {
    let t = app.tokens(ctx);
    let mut close = false;
    dialog_window(ctx, "Ubah Jumlah Pembelian", 440.0)
        .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(400.0);
            let subtitle = format!("{} · saran sistem {} {}", form.name, widgets::fmt_int_dots(form.recommended_qty), form.unit);
            form_header(app, ui, &t, "pencil-line", "Ubah Jumlah Pembelian", &subtitle);
            dialog_error(app, ui, &t, &form.error.clone());
            field_text(ui, &t, "Jumlah pembelian final", &mut form.quantity, "0", true);
            ui.add_space(10.0);
            field_text(ui, &t, "Alasan penyesuaian", &mut form.reason, "Alasan perubahan jumlah", false);
            let (cancel, save) = form_footer(ui, &t, "Simpan");
            if cancel {
                close = true;
            }
            if save {
                let qty = parse_int(&form.quantity).unwrap_or(0);
                let reason = form.reason.trim().to_string();
                let payload = json!({"final_qty": qty, "reason": reason});
                let (status, resp) = app.patch_json(&format!("/api/procurement/{}/items/{}", form.rec_id, form.item_id), &payload);
                if status == 200 || status == 201 {
                    app.show_toast("Jumlah pembelian diperbarui.", "success");
                    close = true;
                    ProcurementState::select(app, form.rec_id);
                    ProcurementState::refresh_history(app);
                } else {
                    form.error = resp_err(status, &resp, "Jumlah pembelian gagal diperbarui.");
                }
            }
        });
    if !close {
        app.dialog = Some(Dialog::ProcurementEdit(form));
    }
}

fn render_generate_procurement_dialog(app: &mut DesktopApp, ctx: &egui::Context, mut form: GenerateProcForm) {
    if form.period_weeks.is_empty() {
        form.period_weeks = "4".to_string();
    }
    let t = app.tokens(ctx);
    let mut close = false;
    dialog_window(ctx, "Buat Rekomendasi Pengadaan", 480.0)
        .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(440.0);
            form_header(app, ui, &t, "clipboard-list", "Buat Rekomendasi Pengadaan", "Dihitung dari prakiraan permintaan terbaru dan stok fisik saat ini.");
            dialog_error(app, ui, &t, &form.error.clone());
            let opts: Vec<(String, String)> = vec![
                ("2".to_string(), "2 Pekan".to_string()),
                ("4".to_string(), "4 Pekan".to_string()),
                ("8".to_string(), "8 Pekan".to_string()),
                ("12".to_string(), "12 Pekan".to_string()),
            ];
            combo_field(ui, &t, "Periode prakiraan", &opts, &mut form.period_weeks);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.label(RichText::new("Catatan").size(14.0).strong().color(t.text));
                ui.add_space(3.0);
                egui::Frame::new().fill(t.input_bg).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(9)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut form.notes).hint_text("Catatan rekomendasi (opsional)").frame(egui::Frame::NONE).text_color(t.text).desired_width(f32::INFINITY).desired_rows(3));
                });
            });
            let (cancel, save) = form_footer(ui, &t, "Buat Rekomendasi");
            if cancel {
                close = true;
            }
            if save {
                let notes = form.notes.trim().to_string();
                let payload = json!({
                    "period_weeks": parse_int(&form.period_weeks).unwrap_or(4),
                    "notes": if notes.is_empty() { Value::Null } else { json!(notes) },
                });
                let client = long_client();
                let token = app.token.clone().unwrap_or_default();
                match client.post(format!("{}/api/procurement/generate", app.base_url)).header("Authorization", format!("Bearer {token}")).json(&payload).send() {
                    Ok(r) if r.status().is_success() => {
                        let v = r.json::<Value>().unwrap_or(Value::Null);
                        let code = v.get("code").and_then(|x| x.as_str()).unwrap_or("baru").to_string();
                        app.show_toast(&format!("Rekomendasi {code} berhasil dibuat."), "success");
                        close = true;
                        app.procurement.current = v.clone();
                        app.procurement.selected_id = v.get("id").and_then(|x| x.as_i64()).unwrap_or(0);
                        ProcurementState::refresh_history(app);
                    }
                    Ok(r) => {
                        let status = r.status().as_u16();
                        let resp = r.json::<Value>().ok();
                        form.error = resp_err(status, &resp, "Rekomendasi gagal dibuat.");
                    }
                    Err(e) => {
                        form.error = format!("Rekomendasi gagal dibuat: {e}");
                    }
                }
            }
        });
    if !close {
        app.dialog = Some(Dialog::GenerateProcurement(form));
    }
}

// ---------- user / password / activities ----------

fn render_user_dialog(app: &mut DesktopApp, ctx: &egui::Context, mut form: UserForm) {
    let title = if form.id.is_some() { "Ubah Akun" } else { "Tambah Akun" };
    let t = app.tokens(ctx);
    let mut close = false;
    dialog_window(ctx, title, 480.0)
        .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(440.0);
            form_header(app, ui, &t, "user-round", title, "Data akun pengguna aplikasi.");
            egui::ScrollArea::vertical().max_height(500.0).show(ui, |ui| {
                dialog_error(app, ui, &t, &form.error.clone());
                field_text(ui, &t, "Nama lengkap", &mut form.full_name, "Nama lengkap", true);
                ui.add_space(10.0);
                field_text(ui, &t, "Username", &mut form.username, "username", true);
                ui.add_space(10.0);
                field_text(ui, &t, "Email", &mut form.email, "email@contoh.id", false);
                ui.add_space(10.0);
                let opts: Vec<(String, String)> = vec![
                    ("admin".to_string(), "Admin".to_string()),
                    ("petugas".to_string(), "Petugas".to_string()),
                ];
                combo_field(ui, &t, "Peran", &opts, &mut form.role);
                ui.add_space(10.0);
                let pw_label = if form.id.is_some() { "Password baru (kosongkan jika tetap)" } else { "Password" };
                field_text_password(ui, &t, pw_label, &mut form.password, "••••••••");
                ui.add_space(8.0);
                ui.checkbox(&mut form.active, "Akun aktif");
            });
            let (cancel, save) = form_footer(ui, &t, "Simpan");
            if cancel {
                close = true;
            }
            if save {
                if form.full_name.trim().chars().count() < 3 {
                    form.error = "Nama lengkap minimal 3 karakter.".to_string();
                } else if form.username.trim().is_empty() {
                    form.error = "Username wajib diisi.".to_string();
                } else if form.id.is_none() && form.password.chars().count() < 6 {
                    form.error = "Password minimal 6 karakter.".to_string();
                } else {
                    let email = form.email.trim().to_string();
                    let mut payload = json!({
                        "full_name": form.full_name.trim(),
                        "username": form.username.trim(),
                        "email": if email.is_empty() { Value::Null } else { json!(email) },
                        "role": form.role,
                        "is_active": form.active,
                    });
                    if !form.password.is_empty() {
                        payload["password"] = json!(form.password);
                    }
                    let (status, resp) = if let Some(id) = form.id {
                        app.put_json(&format!("/api/users/{id}"), &payload)
                    } else {
                        app.post_json("/api/users", &payload)
                    };
                    if status == 200 || status == 201 {
                        app.show_toast("Akun berhasil disimpan.", "success");
                        close = true;
                        SettingsState::reload(app);
                    } else {
                        form.error = resp_err(status, &resp, "Akun gagal disimpan.");
                    }
                }
            }
        });
    if !close {
        app.dialog = Some(Dialog::User(form));
    }
}

fn render_change_password_dialog(app: &mut DesktopApp, ctx: &egui::Context, mut form: ChangePasswordForm) {
    let t = app.tokens(ctx);
    let mut close = false;
    dialog_window(ctx, "Ubah Password", 440.0)
        .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(400.0);
            form_header(app, ui, &t, "lock-keyhole", "Ubah Password", "Ganti kata sandi akun Anda.");
            dialog_error(app, ui, &t, &form.error.clone());
            field_text_password(ui, &t, "Password lama", &mut form.old, "••••••••");
            ui.add_space(10.0);
            field_text_password(ui, &t, "Password baru", &mut form.new_, "••••••••");
            ui.add_space(10.0);
            field_text_password(ui, &t, "Konfirmasi password baru", &mut form.confirm, "••••••••");
            let (cancel, save) = form_footer(ui, &t, "Simpan Password");
            if cancel {
                close = true;
            }
            if save {
                if form.new_ != form.confirm {
                    form.error = "Konfirmasi password tidak sama.".to_string();
                } else if form.new_.chars().count() < 6 {
                    form.error = "Password baru minimal 6 karakter.".to_string();
                } else {
                    let payload = json!({"old_password": form.old, "new_password": form.new_});
                    let (status, resp) = app.post_json("/api/auth/change-password", &payload);
                    if status == 200 || status == 201 {
                        app.show_toast("Password berhasil diperbarui.", "success");
                        close = true;
                    } else {
                        form.error = resp_err(status, &resp, "Password gagal diperbarui.");
                    }
                }
            }
        });
    if !close {
        app.dialog = Some(Dialog::ChangePassword(form));
    }
}

fn render_activities_dialog_inner(app: &mut DesktopApp, ctx: &egui::Context, mut form: ActivitiesForm) {
    let t = app.tokens(ctx);
    if form.rows.is_none() {
        match app.get_json("/api/activities?limit=100") {
            Some(v) => {
                let rows = v.as_array().cloned().unwrap_or_else(|| {
                    v.get("items").and_then(|x| x.as_array()).cloned().unwrap_or_default()
                });
                form.rows = Some(rows);
            }
            None => {
                form.rows = Some(Vec::new());
                form.error = "Gagal memuat aktivitas.".to_string();
            }
        }
    }
    let mut close = false;
    dialog_window(ctx, "Aktivitas Terbaru", 660.0)
        .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(620.0);
            form_header(app, ui, &t, "activity", "Aktivitas Terbaru", "Jejak audit perubahan data dan proses sistem.");
            dialog_error(app, ui, &t, &form.error.clone());
            egui::ScrollArea::vertical().max_height(440.0).show(ui, |ui| {
                let rows = form.rows.clone().unwrap_or_default();
                if rows.is_empty() {
                    ui.label(RichText::new("Belum ada aktivitas tercatat.").color(t.muted));
                }
                for item in &rows {
                    let (icon_name, fg_role, bg_role) = crate::activity_icon(item.get("type").and_then(|v| v.as_str()).unwrap_or(""));
                    let (fg, bg) = activity_tone_colors(&t, fg_role, bg_role);
                    ui.horizontal(|ui| {
                        widgets::icon_box(ui, &mut app.icons, &t, icon_name, fg, bg, 32.0, 15.0);
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(item.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string()).size(12.0).color(t.text));
                            ui.label(RichText::new(format!("{} · {}", item.get("user").and_then(|v| v.as_str()).unwrap_or("Sistem"), widgets::relative_time_id(item.get("created_at").and_then(|v| v.as_str()).unwrap_or("")))).size(12.0).color(t.muted_light));
                        });
                    });
                    ui.separator();
                }
            });
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::themed_button(ui, &t, "Tutup", BtnVariant::Outline, 38.0) {
                    close = true;
                }
            });
        });
    if !close {
        app.dialog = Some(Dialog::Activities(form));
    }
}

fn activity_tone_colors(t: &Tokens, fg_role: &str, bg_role: &str) -> (egui::Color32, egui::Color32) {
    let pick = |role: &str| -> egui::Color32 {
        match role {
            "primary" => t.primary,
            "primary_soft" => t.primary_soft,
            "info" => t.info,
            "info_text" => t.info_text,
            "info_bg" => t.info_bg,
            "warning_text" => t.warning_text,
            "warning_bg" => t.warning_bg,
            "success" => t.success,
            "success_bg" => t.success_bg,
            "purple" => t.purple,
            "purple_bg" => t.purple_bg,
            "surface_alt" => t.surface_alt,
            "muted" => t.muted,
            _ => t.text,
        }
    };
    (pick(fg_role), pick(bg_role))
}

pub fn render_dialog(app: &mut DesktopApp, ctx: &egui::Context) {
    let Some(dialog) = app.dialog.take() else { return };
    match dialog {
        Dialog::Sale(f) => render_sale_dialog(app, ctx, f),
        Dialog::Weather(f) => render_weather_dialog(app, ctx, f),
        Dialog::Medicine(f) => render_medicine_dialog(app, ctx, f),
        Dialog::StockAdjust(f) => render_stock_adjust_dialog(app, ctx, f),
        Dialog::Import(f) => render_import_dialog(app, ctx, f),
        Dialog::DateRange(f) => render_date_range_dialog(app, ctx, f),
        Dialog::Confirm(f) => render_confirm_dialog(app, ctx, f),
        Dialog::MedicineHistory(f) => render_medicine_history_dialog(app, ctx, f),
        Dialog::ProcurementItem(item) => render_procurement_item_dialog(app, ctx, item),
        Dialog::ProcurementEdit(f) => render_procurement_edit_dialog(app, ctx, f),
        Dialog::GenerateProcurement(f) => render_generate_procurement_dialog(app, ctx, f),
        Dialog::User(f) => render_user_dialog(app, ctx, f),
        Dialog::ChangePassword(f) => render_change_password_dialog(app, ctx, f),
        Dialog::Activities(f) => render_activities_dialog_inner(app, ctx, f),
    }
}

pub fn render_activities_dialog(_app: &mut DesktopApp, _ctx: &egui::Context) {
    // Activities are rendered through render_dialog (Dialog::Activities).
}

// ---------- server connection dialog ----------

pub fn render_server_dialog(app: &mut DesktopApp, ctx: &egui::Context) {
    if !app.show_server_dialog {
        return;
    }
    let t = app.tokens(ctx);
    let mut close = false;
    let mut save = false;
    dialog_window(ctx, "Pengaturan Server", 480.0)
        .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(20)))
        .show(ctx, |ui| {
            ui.set_width(440.0);
            form_header(app, ui, &t, "server", "Pengaturan Server", "Alamat API backend yang dipakai aplikasi desktop.");
            field_text(ui, &t, "Alamat server", &mut app.server_url_input, "http://127.0.0.1:8000", true);
            ui.add_space(8.0);
            app.banner(ui, &t, "Perubahan alamat berlaku segera; sesi saat ini tetap memakai token yang ada.", "info");
            let (cancel, do_save) = form_footer(ui, &t, "Simpan");
            if cancel {
                close = true;
            }
            if do_save {
                save = true;
            }
        });
    if save {
        let url = app.server_url_input.trim().trim_end_matches('/').to_string();
        if !url.is_empty() {
            app.base_url = url.clone();
            if let Some(port) = url.rsplit(':').next().and_then(|p| p.parse::<u16>().ok()) {
                app.port = port.to_string();
            }
            app.show_toast(&format!("Terhubung ke {url}. Sesi saat ini tetap memakai token yang ada."), "success");
            app.check_health();
        }
        app.show_server_dialog = false;
    }
    if close {
        app.show_server_dialog = false;
    }
}


