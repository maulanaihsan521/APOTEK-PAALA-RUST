use eframe::egui;
use egui::{Color32, RichText, Stroke, Ui};
use serde_json::{Map, Value, json};

use crate::charts;
use crate::theme::Tokens;
use crate::widgets::{self, BtnVariant};
use crate::DesktopApp;

pub fn urlenc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

pub fn combo_field(ui: &mut Ui, t: &Tokens, label: &str, options: &[(String, String)], selected: &mut String) -> bool {
    let mut changed = false;
    ui.vertical(|ui| {
        ui.label(RichText::new(label.to_string()).size(14.0).strong().color(t.text));
        ui.add_space(3.0);
        let current_label = options.iter().find(|(v, _)| v == selected).map(|(_, l)| l.clone()).unwrap_or_default();
        egui::ComboBox::from_id_salt(format!("combo-{label}"))
            .selected_text(if current_label.is_empty() { selected.clone() } else { current_label })
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for (v, l) in options {
                    if ui.selectable_value(selected, v.clone(), l.clone()).clicked() {
                        changed = true;
                    }
                }
            });
    });
    changed
}

pub fn pager(ui: &mut Ui, app_t: &Tokens, page: i64, pages: i64, page_size: i64, sizes: &[i64], total: i64, count_text: &str) -> PagerAction {
    let mut action = PagerAction::None;
    ui.horizontal(|ui| {
        if widgets::themed_button(ui, app_t, "Sebelumnya", BtnVariant::Outline, 34.0) && page > 1 {
            action = PagerAction::Goto(page - 1);
        }
        ui.label(RichText::new(format!("Halaman {page} dari {pages}")).color(app_t.muted));
        if widgets::themed_button(ui, app_t, "Berikutnya", BtnVariant::Outline, 34.0) && page < pages {
            action = PagerAction::Goto(page + 1);
        }
        ui.add_space(6.0);
        ui.label(RichText::new("Baris").color(app_t.text));
        let mut size_str = page_size.to_string();
        let opts: Vec<(String, String)> = sizes.iter().map(|s| (s.to_string(), s.to_string())).collect();
        let mut changed = false;
        egui::ComboBox::from_id_salt("page_size_combo").selected_text(size_str.clone()).show_ui(ui, |ui| {
            for (v, l) in &opts {
                if ui.selectable_value(&mut size_str, v.clone(), l.clone()).clicked() {
                    changed = true;
                }
            }
        });
        if changed {
            if let Ok(n) = size_str.parse::<i64>() {
                action = PagerAction::Size(n);
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(count_text.to_string()).size(12.0).color(app_t.muted_light));
        });
    });
    action
}

pub enum PagerAction {
    None,
    Goto(i64),
    Size(i64),
}

pub fn download_export(app: &mut DesktopApp, path: &str, fallback_name: &str) {
    let Some(token) = app.token.clone() else { return };
    let resp = app.client.get(format!("{}{path}", app.base_url)).header("Authorization", format!("Bearer {token}")).send();
    match resp {
        Ok(r) if r.status().is_success() => {
            let disp = r.headers().get("content-disposition").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
            let fname = disp.split("filename=\"").nth(1).and_then(|s| s.split('"').next()).filter(|s| !s.is_empty()).map(|s| s.to_string()).unwrap_or_else(|| fallback_name.to_string());
            match r.bytes() {
                Ok(bytes) => {
                    if let Some(p) = rfd::FileDialog::new().set_file_name(&fname).save_file() {
                        match std::fs::write(&p, &bytes) {
                            Ok(_) => app.show_toast(&format!("Berkas tersimpan: {}", p.display()), "success"),
                            Err(e) => app.show_toast(&format!("Gagal menyimpan berkas: {e}"), "error"),
                        }
                    }
                }
                Err(e) => app.show_toast(&format!("Gagal membaca respons berkas: {e}"), "error"),
            }
        }
        Ok(r) => {
            let status = r.status().as_u16();
            let detail = r.text().unwrap_or_default();
            app.show_toast(&format!("Ekspor gagal (HTTP {}): {}", status, detail.chars().take(120).collect::<String>()), "error");
        }
        Err(e) => app.show_toast(&format!("Ekspor gagal: {e}"), "error"),
    }
}

pub fn export_path(base: &str, fmt: &str, extra_query: &str) -> String {
    if extra_query.is_empty() {
        format!("{base}?fmt={fmt}")
    } else {
        format!("{base}?fmt={fmt}&{extra_query}")
    }
}

// ---------------- Sales ----------------

#[derive(Default)]
pub struct SalesState {
    pub loaded: bool,
    pub search: String,
    pub med_filter: String,
    pub medicines: Vec<Value>,
    pub use_range: bool,
    pub start: String,
    pub end: String,
    pub page: i64,
    pub page_size: i64,
    pub pages: i64,
    pub total: i64,
    pub rows: Vec<Value>,
    pub stat_transactions: String,
    pub stat_quantity: String,
    pub stat_revenue: String,
    pub stat_average: String,
    pub notice: String,
}

impl SalesState {
    pub fn new() -> Self {
        SalesState { page: 1, page_size: 15, pages: 1, ..Default::default() }
    }
    fn query(&self, with_page: bool) -> String {
        let mut parts: Vec<String> = Vec::new();
        if !self.search.trim().is_empty() {
            parts.push(format!("q={}", urlenc(self.search.trim())));
        }
        if !self.med_filter.is_empty() && self.med_filter != "0" {
            parts.push(format!("medicine_id={}", self.med_filter));
        }
        if self.use_range && !self.start.is_empty() {
            parts.push(format!("start={}", self.start));
        }
        if self.use_range && !self.end.is_empty() {
            parts.push(format!("end={}", self.end));
        }
        if with_page {
            parts.push(format!("page={}", self.page));
            parts.push(format!("page_size={}", self.page_size));
        }
        if parts.is_empty() {
            String::new()
        } else {
            format!("?{}", parts.join("&"))
        }
    }
    pub fn load_sales(app: &mut DesktopApp) {
        if !app.sales.loaded {
            if let Some(Value::Array(a)) = app.get_json("/api/medicines") {
                app.sales.medicines = a;
            }
            app.sales.loaded = true;
        }
        let q = app.sales.query(true);
        let (status, resp) = app.get_json_status(&format!("/api/sales{q}"));
        if status != 200 {
            app.sales.notice = DesktopApp::detail_of(&resp);
            if app.sales.notice.is_empty() {
                app.sales.notice = "Gagal memuat data penjualan.".to_string();
            }
            return;
        }
        app.sales.notice.clear();
        if let Some(v) = resp {
            app.sales.rows = v.get("items").and_then(|x| x.as_array()).cloned().unwrap_or_default();
            app.sales.total = v.get("total").and_then(|x| x.as_i64()).unwrap_or(0);
            app.sales.pages = v.get("pages").and_then(|x| x.as_i64()).unwrap_or(1).max(1);
            app.sales.page = v.get("page").and_then(|x| x.as_i64()).unwrap_or(app.sales.page);
            app.sales.page_size = v.get("page_size").and_then(|x| x.as_i64()).unwrap_or(app.sales.page_size);
        }
        let qs = app.sales.query(false);
        if let Some(s) = app.get_json(&format!("/api/sales/summary{qs}")) {
            let transactions = s.get("transactions").and_then(|v| v.as_i64()).unwrap_or(0);
            let quantity = s.get("quantity").and_then(|v| v.as_i64()).unwrap_or(0);
            let revenue = s.get("revenue").and_then(|v| v.as_f64()).unwrap_or(0.0);
            app.sales.stat_transactions = widgets::fmt_int_dots(transactions);
            app.sales.stat_quantity = widgets::fmt_int_dots(quantity);
            app.sales.stat_revenue = widgets::rupiah_id(revenue, 0);
            app.sales.stat_average = if transactions > 0 { widgets::rupiah_id(revenue / transactions as f64, 0) } else { "-".to_string() };
        }
    }
}

pub fn date_button(ui: &mut Ui, store: &mut crate::icons::IconStore, t: &Tokens, text: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(210.0, 40.0), egui::Sense::click());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, egui::CornerRadius::same(9), t.surface);
    painter.rect_stroke(rect, egui::CornerRadius::same(9), egui::Stroke::new(1.0, if resp.hovered() { t.primary } else { t.border }), egui::StrokeKind::Inside);
    if let Some(tex) = store.texture(ui.ctx(), "calendar-range", t.muted, 15) {
        let ir = egui::Rect::from_min_size(rect.min + egui::vec2(10.0, 12.0), egui::vec2(15.0, 15.0));
        ui.put(ir, egui::Image::new((tex.id(), egui::vec2(15.0, 15.0))));
    }
    painter.text(egui::Pos2::new(rect.left() + 32.0, rect.center().y), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(13.0), t.text);
    resp.clicked()
}

pub fn field_label(ui: &mut Ui, t: &Tokens, label: &str) {
    ui.label(egui::RichText::new(label.to_string()).size(14.0).strong().color(t.text));
    ui.add_space(3.0);
}

pub fn render_sales(app: &mut DesktopApp, ui: &mut Ui) {
    let t = app.tokens(ui.ctx());
    if !app.sales.notice.is_empty() {
        let msg = app.sales.notice.clone();
        app.banner(ui, &t, &msg, "danger");
        ui.add_space(6.0);
    }
    // filter card
    widgets::card_frame(&t, 14).show(ui, |ui| {
        widgets::expand_width(ui);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(9.0, 0.0);
            let avail = ui.available_width();
            crate::widgets::fixed_cell(ui, egui::vec2(avail * 0.36, 58.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.add_space(16.0);
                widgets::search_input(ui, &mut app.icons, &t, "Cari ID catatan, nama, atau kode obat...", &mut app.sales.search);
            });
            crate::widgets::fixed_cell(ui, egui::vec2(220.0, 58.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                let mut opts: Vec<(String, String)> = vec![("".to_string(), "Semua obat".to_string())];
                for m in &app.sales.medicines {
                    if let (Some(id), Some(name)) = (m.get("id").and_then(|v| v.as_i64()), m.get("name").and_then(|v| v.as_str())) {
                        opts.push((id.to_string(), name.to_string()));
                    }
                }
                let before = app.sales.med_filter.clone();
                combo_field(ui, &t, "Obat", &opts, &mut app.sales.med_filter);
                if app.sales.med_filter != before {
                    app.sales.page = 1;
                    SalesState::load_sales(app);
                }
            });
            ui.vertical(|ui| {
                field_label(ui, &t, "Periode");
                let label = if app.sales.use_range {
                    format!("  {} \u{2013} {}", widgets::fmt_date_id(&app.sales.start.clone()), widgets::fmt_date_id(&app.sales.end.clone()))
                } else {
                    "  Semua periode".to_string()
                };
                if date_button(ui, &mut app.icons, &t, &label) {
                    app.dialog = Some(Dialog::DateRange(DateRangeForm {
                        title: "Filter Periode Penjualan".to_string(),
                        start: app.sales.start.clone(),
                        end: app.sales.end.clone(),
                        target: DateTarget::Sales,
                    }));
                }
            });
            if app.sales.use_range {
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.add_space(20.0);
                    if widgets::themed_button(ui, &t, "Reset", BtnVariant::Ghost, 34.0) {
                        app.sales.use_range = false;
                        app.sales.start.clear();
                        app.sales.end.clear();
                        app.sales.page = 1;
                        SalesState::load_sales(app);
                    }
                });
            }
        });
    });
    ui.add_space(6.0);
    // stats row
    let avail = ui.available_width();
    let tw = (avail - 36.0) / 4.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);
        let tiles = [
            ("Baris data", "receipt-text", "primary", app.sales.stat_transactions.clone(), ""),
            ("Estimasi kuantitas", "boxes", "info", app.sales.stat_quantity.clone(), ""),
            ("Estimasi nilai", "wallet", "accent", app.sales.stat_revenue.clone(), ""),
            ("Rata-rata per baris", "chart-column", "purple", app.sales.stat_average.clone(), ""),
        ];
        for (label, icon, tone, value, _sub) in tiles {
            crate::widgets::fixed_cell(ui, egui::vec2(tw, 96.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(tw);
                widgets::stat_tile(ui, &mut app.icons, &t, label, icon, tone, &value, "");
            });
        }
    });
    ui.add_space(6.0);
    ui.label(egui::RichText::new("Riwayat penjualan harian aktual Apotek Pahala (kasir), ditampilkan per transaksi agregat harian. Baris yang Anda tambahkan secara manual dicatat sebagai penjualan manual.").size(12.0).color(t.muted_light));
    ui.add_space(6.0);
    let mut edit_id: Option<i64> = None;
    let mut delete_id: Option<i64> = None;
    widgets::card_frame(&t, 16).show(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::section_header(ui, &mut app.icons, &t, "Riwayat Permintaan & Penjualan", "Data tersimpan dan siap dianalisis.", Some("shopping-bag"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::themed_button(ui, &t, "Tambah", BtnVariant::Primary, 38.0) {
                    app.dialog = Some(Dialog::Sale(SaleForm::new_create(&app.sales.medicines)));
                }
                if widgets::themed_button(ui, &t, "Excel", BtnVariant::Outline, 38.0) {
                    let q = app.sales.query(false);
                    let extra = q.trim_start_matches('?').to_string();
                    let path = export_path("/api/sales/export", "xlsx", &extra);
                    download_export(app, &path, "Data_Penjualan.xlsx");
                }
                if widgets::themed_button(ui, &t, "CSV", BtnVariant::Ghost, 38.0) {
                    let q = app.sales.query(false);
                    let extra = q.trim_start_matches('?').to_string();
                    let path = export_path("/api/sales/export", "csv", &extra);
                    download_export(app, &path, "Data_Penjualan.csv");
                }
                if app.is_admin() {
                    if widgets::themed_button(ui, &t, "Impor", BtnVariant::Outline, 38.0) {
                        app.dialog = Some(Dialog::Import(ImportForm::new("sales")));
                    }
                }
            });
        });
        ui.add_space(6.0);
        // header row
        let widths: Vec<f32> = vec![190.0, 300.0, 110.0, 130.0, 140.0, 110.0, 92.0];
        let total_w: f32 = widths.iter().sum();
        let avail_w = (ui.max_rect().width() - 16.0).max(200.0);
        let colw: Vec<f32> = widths.iter().map(|w| avail_w * w / total_w).collect();
        egui::Frame::new().fill(t.table_header).corner_radius(egui::CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(8, 8)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                for (i, h) in ["Tanggal / ID", "Nama Obat", "Jumlah", "Harga", "Total", "Sumber", "Aksi"].iter().enumerate() {
                    let w = colw[i];
                    crate::widgets::fixed_cell(ui, egui::vec2(w, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(*h).size(12.0).strong().color(t.muted));
                    });
                }
            });
        });
        if app.sales.rows.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(24.0);
                ui.label(egui::RichText::new("Belum ada data pada periode ini.").color(t.muted));
                ui.add_space(24.0);
            });
        }
        for (ri, row) in app.sales.rows.clone().iter().enumerate() {
            let fill = if ri % 2 == 1 { t.surface_alt } else { egui::Color32::TRANSPARENT };
            egui::Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    let date_s = row.get("sale_date").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let code_s = row.get("transaction_code").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[0], 36.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.label(egui::RichText::new(widgets::fmt_date_id(&date_s)).size(13.0).strong().color(t.text));
                        ui.label(egui::RichText::new(code_s).size(11.0).color(t.muted_light));
                    });
                    let name = row.get("medicine_name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[1], 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(name).size(13.0).strong().color(t.text));
                    });
                    let qty = row.get("quantity").and_then(|v| v.as_i64()).unwrap_or(0);
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[2], 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(widgets::fmt_int_dots(qty)).size(13.0).color(t.text_soft));
                    });
                    let up = row.get("unit_price").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[3], 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(widgets::rupiah_id(up, 0)).size(13.0).color(t.text_soft));
                    });
                    let tot = row.get("total_price").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[4], 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(widgets::rupiah_id(tot, 0)).size(13.0).strong().color(t.text));
                    });
                    let src = row.get("source").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[5], 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(src).size(13.0).color(t.text_soft));
                    });
                    let rid = row.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[6], 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new("Ubah").frame(false)).clicked() {
                            edit_id = Some(rid);
                        }
                        ui.add_space(6.0);
                        if ui.add(egui::Button::new(egui::RichText::new("Hapus").color(t.danger)).frame(false)).clicked() {
                            delete_id = Some(rid);
                        }
                    });
                });
            });
            ui.separator();
        }
        ui.add_space(6.0);
        let action = pager(ui, &t, app.sales.page, app.sales.pages, app.sales.page_size, &[15, 25, 50, 100], app.sales.total, &format!("{} baris", widgets::fmt_int_dots(app.sales.total)));
        match action {
            PagerAction::Goto(p) => {
                app.sales.page = p;
                SalesState::load_sales(app);
            }
            PagerAction::Size(n) => {
                app.sales.page_size = n;
                app.sales.page = 1;
                SalesState::load_sales(app);
            }
            PagerAction::None => {}
        }
        if ui.button("Muat ulang").clicked() {
            SalesState::load_sales(app);
        }
    });
    if let Some(id) = edit_id {
        if let Some(row) = app.sales.rows.iter().find(|r| r.get("id").and_then(|v| v.as_i64()) == Some(id)).cloned() {
            app.dialog = Some(Dialog::Sale(SaleForm::from_sale(&row, &app.sales.medicines)));
        }
    }
    if let Some(id) = delete_id {
        app.dialog = Some(Dialog::Confirm(ConfirmForm {
            title: "Hapus transaksi?".to_string(),
            message: "Transaksi penjualan ini akan dihapus permanen dari data permintaan.".to_string(),
            confirm_text: "Hapus".to_string(),
            danger: true,
            action: ConfirmAction::DeleteSale(id),
        }));
    }
}

// ---------------- Weather ----------------

#[derive(Default)]
pub struct WeatherState {
    pub loaded: bool,
    pub search: String,
    pub use_range: bool,
    pub start: String,
    pub end: String,
    pub weeks: i64,
    pub page: i64,
    pub page_size: i64,
    pub pages: i64,
    pub total: i64,
    pub rows: Vec<Value>,
    pub summary: Value,
    pub notice: String,
}

impl WeatherState {
    pub fn new() -> Self {
        WeatherState { page: 1, page_size: 15, pages: 1, weeks: 12, ..Default::default() }
    }
    fn query(&self, with_page: bool) -> String {
        let mut parts: Vec<String> = Vec::new();
        if !self.search.trim().is_empty() {
            parts.push(format!("q={}", urlenc(self.search.trim())));
        }
        if self.use_range && !self.start.is_empty() {
            parts.push(format!("start={}", self.start));
        }
        if self.use_range && !self.end.is_empty() {
            parts.push(format!("end={}", self.end));
        }
        if with_page {
            parts.push(format!("page={}", self.page));
            parts.push(format!("page_size={}", self.page_size));
        }
        if parts.is_empty() { String::new() } else { format!("?{}", parts.join("&")) }
    }
    pub fn load_weather(app: &mut DesktopApp) {
        let qs = app.weather.query(true);
        let (status, resp) = app.get_json_status(&format!("/api/weather{qs}"));
        if status != 200 {
            app.weather.notice = DesktopApp::detail_of(&resp);
            if app.weather.notice.is_empty() {
                app.weather.notice = "Gagal memuat data cuaca.".to_string();
            }
            return;
        }
        app.weather.notice.clear();
        if let Some(v) = resp {
            app.weather.rows = v.get("items").and_then(|x| x.as_array()).cloned().unwrap_or_default();
            app.weather.total = v.get("total").and_then(|x| x.as_i64()).unwrap_or(0);
            app.weather.pages = v.get("pages").and_then(|x| x.as_i64()).unwrap_or(1).max(1);
            app.weather.page = v.get("page").and_then(|x| x.as_i64()).unwrap_or(app.weather.page);
            app.weather.page_size = v.get("page_size").and_then(|x| x.as_i64()).unwrap_or(app.weather.page_size);
        }
        if let Some(s) = app.get_json(&format!("/api/weather/summary?weeks={}", app.weather.weeks)) {
            app.weather.summary = s;
        }
        app.weather.loaded = true;
    }
    fn export_query(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.use_range && !self.start.is_empty() {
            parts.push(format!("start={}", self.start));
        }
        if self.use_range && !self.end.is_empty() {
            parts.push(format!("end={}", self.end));
        }
        parts.join("&")
    }
}

pub fn render_weather(app: &mut DesktopApp, ui: &mut Ui) {
    let t = app.tokens(ui.ctx());
    if !app.weather.notice.is_empty() {
        let msg = app.weather.notice.clone();
        app.banner(ui, &t, &msg, "danger");
        ui.add_space(6.0);
    }
    let is_admin = app.is_admin();
    widgets::card_frame(&t, 14).show(ui, |ui| {
        widgets::expand_width(ui);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(9.0, 0.0);
            let avail = ui.available_width();
            crate::widgets::fixed_cell(ui, egui::vec2(avail * 0.28, 58.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.add_space(16.0);
                widgets::search_input(ui, &mut app.icons, &t, "Cari tanggal cuaca...", &mut app.weather.search);
            });
            ui.vertical(|ui| {
                field_label(ui, &t, "Periode");
                let label = if app.weather.use_range {
                    format!("  {} \u{2013} {}", widgets::fmt_date_id(&app.weather.start.clone()), widgets::fmt_date_id(&app.weather.end.clone()))
                } else {
                    "  Semua periode".to_string()
                };
                if date_button(ui, &mut app.icons, &t, &label) {
                    app.dialog = Some(Dialog::DateRange(DateRangeForm {
                        title: "Filter Periode Cuaca".to_string(),
                        start: app.weather.start.clone(),
                        end: app.weather.end.clone(),
                        target: DateTarget::Weather,
                    }));
                }
            });
            if app.weather.use_range {
                ui.vertical(|ui| {
                    ui.add_space(20.0);
                    if widgets::themed_button(ui, &t, "Reset", BtnVariant::Ghost, 34.0) {
                        app.weather.use_range = false;
                        app.weather.start.clear();
                        app.weather.end.clear();
                        app.weather.page = 1;
                        WeatherState::load_weather(app);
                    }
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if is_admin {
                    if widgets::themed_button(ui, &t, "Tambah Data", BtnVariant::Primary, 38.0) {
                        app.dialog = Some(Dialog::Weather(WeatherForm::new_create()));
                    }
                }
                if widgets::themed_button(ui, &t, "Excel", BtnVariant::Outline, 38.0) {
                    let path = export_path("/api/weather/export", "xlsx", &app.weather.export_query());
                    download_export(app, &path, "Data_Cuaca.xlsx");
                }
                if widgets::themed_button(ui, &t, "CSV", BtnVariant::Ghost, 38.0) {
                    let path = export_path("/api/weather/export", "csv", &app.weather.export_query());
                    download_export(app, &path, "Data_Cuaca.csv");
                }
                if is_admin {
                    if widgets::themed_button(ui, &t, "Import", BtnVariant::Outline, 38.0) {
                        app.dialog = Some(Dialog::Import(ImportForm::new("weather")));
                    }
                    if widgets::themed_button(ui, &t, "BMKG Banjar", BtnVariant::Outline, 38.0) {
                        app.weather.notice.clear();
                        let (status, resp) = app.post_json("/api/weather/bmkg/banjar", &json!({}));
                        if status == 200 {
                            let msg = resp.as_ref().and_then(|v| v.get("message")).and_then(|v| v.as_str()).unwrap_or("Data cuaca diperbarui dari BMKG.").to_string();
                            app.show_toast(&msg, "success");
                            WeatherState::load_weather(app);
                        } else {
                            app.weather.notice = DesktopApp::detail_of(&resp);
                            if app.weather.notice.is_empty() {
                                app.weather.notice = format!("Pembaruan BMKG gagal (HTTP {status}).");
                            }
                        }
                    }
                }
            });
        });
    });
    ui.add_space(6.0);
    let summary = app.weather.summary.clone();
    let sf = |k: &str| summary.get(k).cloned().unwrap_or(Value::Null);
    let avail = ui.available_width();
    let tw = (avail - 36.0) / 4.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);
        let tiles = [
            ("Suhu rata-rata", "thermometer", "warning", format!("{} \u{b0}C", widgets::fmt_number_id(sf("temperature").as_f64().unwrap_or(0.0), 1))),
            ("Curah hujan", "cloud-rain", "info", format!("{} mm", widgets::fmt_number_id(sf("rainfall").as_f64().unwrap_or(0.0), 1))),
            ("Kelembapan", "droplets", "accent", format!("{}%", widgets::fmt_number_id(sf("humidity").as_f64().unwrap_or(0.0), 1))),
            ("Hari tercatat", "calendar-days", "primary", widgets::fmt_int_dots(sf("daily_count").as_i64().unwrap_or(0))),
        ];
        for (label, icon, tone, value) in tiles {
            crate::widgets::fixed_cell(ui, egui::vec2(tw, 96.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(tw);
                widgets::stat_tile(ui, &mut app.icons, &t, label, icon, tone, &value, "");
            });
        }
    });
    ui.add_space(6.0);
    widgets::card_frame(&t, 17).show(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::section_header(ui, &mut app.icons, &t, "Tren Cuaca Mingguan", "Rata-rata suhu dan kelembapan, total curah hujan per pekan.", Some("cloud-rain"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut sel = app.weather.weeks;
                if widgets::segmented_i64(ui, &t, &[(52, "1 Tahun"), (26, "26 Pekan"), (12, "12 Pekan")], &mut sel) {
                    app.weather.weeks = sel;
                    WeatherState::load_weather(app);
                }
                ui.add_space(6.0);
                widgets::badge(ui, &t, &summary.get("source").and_then(|v| v.as_str()).unwrap_or("NASA POWER").to_string(), "info");
            });
        });
        ui.add_space(6.0);
        let labels: Vec<String> = summary.get("labels").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| crate::short_trend_label(s))).collect()).unwrap_or_default();
        let temps: Vec<f64> = summary.get("temperature_series").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default();
        let rains: Vec<f64> = summary.get("rainfall_series").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default();
        charts::weather_chart(ui, &t, &labels, &temps, &rains, 300.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(format!("Sumber: {}", summary.get("source").and_then(|v| v.as_str()).unwrap_or("-"))).size(12.0).color(t.muted_light));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let upd = summary.get("updated_at").and_then(|v| v.as_str()).unwrap_or("");
                if !upd.is_empty() {
                    ui.label(egui::RichText::new(format!("Diperbarui {}", widgets::fmt_date_id(upd))).size(12.0).color(t.muted_light));
                }
            });
        });
    });
    ui.add_space(6.0);
    let mut edit_id: Option<i64> = None;
    let mut delete_id: Option<i64> = None;
    widgets::card_frame(&t, 16).show(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::section_header(ui, &mut app.icons, &t, "Data Cuaca Harian", "Satu catatan per tanggal; data dipakai sebagai fitur model.", Some("calendar-days"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(format!("{} catatan", widgets::fmt_int_dots(app.weather.total))).size(12.0).color(t.muted_light));
            });
        });
        ui.add_space(6.0);
        let widths: Vec<f32> = vec![300.0, 120.0, 150.0, 150.0, 260.0, 120.0];
        let total_w: f32 = widths.iter().sum();
        let avail_w = (ui.max_rect().width() - 16.0).max(200.0);
        let colw: Vec<f32> = widths.iter().map(|w| avail_w * w / total_w).collect();
        egui::Frame::new().fill(t.table_header).corner_radius(egui::CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(8, 8)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                for (i, h) in ["Tanggal", "Suhu", "Curah Hujan", "Kelembapan", "Sumber", "Aksi"].iter().enumerate() {
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[i], 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(*h).size(12.0).strong().color(t.muted));
                    });
                }
            });
        });
        if app.weather.rows.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(20.0);
                ui.label(egui::RichText::new("Belum ada data cuaca pada periode ini.").color(t.muted));
                ui.add_space(20.0);
            });
        }
        for (ri, row) in app.weather.rows.clone().iter().enumerate() {
            let fill = if ri % 2 == 1 { t.surface_alt } else { egui::Color32::TRANSPARENT };
            egui::Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    let vals: Vec<String> = vec![
                        widgets::fmt_date_id(row.get("weather_date").and_then(|v| v.as_str()).unwrap_or("")),
                        format!("{} \u{b0}C", widgets::fmt_number_id(row.get("temperature").and_then(|v| v.as_f64()).unwrap_or(0.0), 1)),
                        format!("{} mm", widgets::fmt_number_id(row.get("rainfall").and_then(|v| v.as_f64()).unwrap_or(0.0), 1)),
                        format!("{}%", widgets::fmt_number_id(row.get("humidity").and_then(|v| v.as_f64()).unwrap_or(0.0), 1)),
                        row.get("source").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    ];
                    for (i, cell) in vals.iter().enumerate() {
                        let strong = i == 0;
                        crate::widgets::fixed_cell(ui, egui::vec2(colw[i], 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let mut rt = egui::RichText::new(cell.clone()).size(13.0).color(if strong { t.text } else { t.text_soft });
                            if strong { rt = rt.strong(); }
                            ui.label(rt);
                        });
                    }
                    if is_admin {
                        let rid = row.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                        crate::widgets::fixed_cell(ui, egui::vec2(colw[5], 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::new("Ubah").frame(false)).clicked() {
                                edit_id = Some(rid);
                            }
                            ui.add_space(6.0);
                            if ui.add(egui::Button::new(egui::RichText::new("Hapus").color(t.danger)).frame(false)).clicked() {
                                delete_id = Some(rid);
                            }
                        });
                    }
                });
            });
            ui.separator();
        }
        ui.add_space(6.0);
        let action = pager(ui, &t, app.weather.page, app.weather.pages, app.weather.page_size, &[15, 25, 50], app.weather.total, "");
        match action {
            PagerAction::Goto(p) => {
                app.weather.page = p;
                WeatherState::load_weather(app);
            }
            PagerAction::Size(n) => {
                app.weather.page_size = n;
                app.weather.page = 1;
                WeatherState::load_weather(app);
            }
            PagerAction::None => {}
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::themed_button(ui, &t, "Muat Ulang", BtnVariant::Ghost, 34.0) {
                WeatherState::load_weather(app);
            }
        });
    });
    if let Some(id) = edit_id {
        if let Some(row) = app.weather.rows.iter().find(|r| r.get("id").and_then(|v| v.as_i64()) == Some(id)).cloned() {
            app.dialog = Some(Dialog::Weather(WeatherForm::from_weather(&row)));
        }
    }
    if let Some(id) = delete_id {
        app.dialog = Some(Dialog::Confirm(ConfirmForm {
            title: "Hapus data cuaca?".to_string(),
            message: "Catatan cuaca pada tanggal ini akan dihapus permanen.".to_string(),
            confirm_text: "Hapus".to_string(),
            danger: true,
            action: ConfirmAction::DeleteWeather(id),
        }));
    }
}


// ---------------- Stock ----------------

#[derive(Default)]
pub struct StockState {
    pub loaded: bool,
    pub search: String,
    pub category: String,
    pub categories: Vec<String>,
    pub status_filter: String,
    pub summary: Value,
    pub rows: Vec<Value>,
    pub tab: String,
    pub move_page: i64,
    pub move_page_size: i64,
    pub move_pages: i64,
    pub move_total: i64,
    pub movements: Vec<Value>,
    pub selected_med_id: i64,
    pub notice: String,
}

impl StockState {
    pub fn new() -> Self {
        StockState { tab: "stock".to_string(), move_page: 1, move_page_size: 12, move_pages: 1, ..Default::default() }
    }
    pub fn load_stock(app: &mut DesktopApp) {
        if !app.stock.loaded {
            if let Some(Value::Array(a)) = app.get_json("/api/medicines/categories") {
                app.stock.categories = a.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect();
            }
            app.stock.loaded = true;
        }
        let mut qparts: Vec<String> = Vec::new();
        if !app.stock.search.trim().is_empty() {
            qparts.push(format!("q={}", urlenc(app.stock.search.trim())));
        }
        if !app.stock.category.is_empty() {
            qparts.push(format!("category={}", urlenc(&app.stock.category)));
        }
        if !app.stock.status_filter.is_empty() {
            qparts.push(format!("status={}", app.stock.status_filter));
        }
        let q = if qparts.is_empty() { String::new() } else { format!("?{}", qparts.join("&")) };
        let (status, resp) = app.get_json_status(&format!("/api/inventory{q}"));
        if status != 200 {
            app.stock.notice = DesktopApp::detail_of(&resp);
            if app.stock.notice.is_empty() {
                app.stock.notice = "Gagal memuat data stok.".to_string();
            }
            return;
        }
        app.stock.notice.clear();
        if let Some(Value::Array(a)) = resp {
            app.stock.rows = a;
        }
        if let Some(s) = app.get_json(&format!("/api/inventory/summary{q}")) {
            app.stock.summary = s;
        }
        if app.stock.tab == "movements" {
            StockState::load_movements(app);
        }
    }
    pub fn load_movements(app: &mut DesktopApp) {
        let q = format!("/api/inventory/movements?page={}&page_size={}", app.stock.move_page, app.stock.move_page_size);
        if let Some(v) = app.get_json(&q) {
            app.stock.movements = v.get("items").and_then(|x| x.as_array()).cloned().unwrap_or_default();
            app.stock.move_total = v.get("total").and_then(|x| x.as_i64()).unwrap_or(0);
            app.stock.move_pages = v.get("pages").and_then(|x| x.as_i64()).unwrap_or(1).max(1);
            app.stock.move_page = v.get("page").and_then(|x| x.as_i64()).unwrap_or(app.stock.move_page);
            app.stock.move_page_size = v.get("page_size").and_then(|x| x.as_i64()).unwrap_or(app.stock.move_page_size);
        }
    }
}

pub fn render_stock(app: &mut DesktopApp, ui: &mut Ui) {
    let t = app.tokens(ui.ctx());
    if !app.stock.notice.is_empty() {
        let msg = app.stock.notice.clone();
        app.banner(ui, &t, &msg, "danger");
        ui.add_space(6.0);
    }
    let is_admin = app.is_admin();
    widgets::card_frame(&t, 14).show(ui, |ui| {
        widgets::expand_width(ui);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(9.0, 0.0);
            let avail = ui.available_width();
            crate::widgets::fixed_cell(ui, egui::vec2(avail * 0.34, 58.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.add_space(16.0);
                widgets::search_input(ui, &mut app.icons, &t, "Cari nama atau kode obat...", &mut app.stock.search);
            });
            crate::widgets::fixed_cell(ui, egui::vec2(220.0, 58.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                let mut opts: Vec<(String, String)> = vec![("".to_string(), "Semua kategori".to_string())];
                for c in &app.stock.categories {
                    opts.push((c.clone(), c.clone()));
                }
                let before = app.stock.category.clone();
                combo_field(ui, &t, "Kategori", &opts, &mut app.stock.category);
                if app.stock.category != before {
                    StockState::load_stock(app);
                }
            });
            crate::widgets::fixed_cell(ui, egui::vec2(200.0, 58.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                let opts: Vec<(String, String)> = vec![
                    ("".to_string(), "Semua status".to_string()),
                    ("aman".to_string(), "Aman".to_string()),
                    ("perlu_perhatian".to_string(), "Perlu perhatian".to_string()),
                    ("kritis".to_string(), "Kritis".to_string()),
                ];
                let before = app.stock.status_filter.clone();
                combo_field(ui, &t, "Status", &opts, &mut app.stock.status_filter);
                if app.stock.status_filter != before {
                    StockState::load_stock(app);
                }
            });
        });
    });
    ui.add_space(6.0);
    let summary = app.stock.summary.clone();
    let avail = ui.available_width();
    let tw = (avail - 36.0) / 4.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);
        let tiles = [
            ("Total unit fisik", "boxes", "primary", widgets::fmt_int_dots(summary.get("total_units").and_then(|v| v.as_i64()).unwrap_or(0))),
            ("Stok aman", "circle-check", "success", format!("{} obat", widgets::fmt_int_dots(summary.get("aman").and_then(|v| v.as_i64()).unwrap_or(0)))),
            ("Perlu perhatian", "triangle-alert", "warning", format!("{} obat", widgets::fmt_int_dots(summary.get("perlu_perhatian").and_then(|v| v.as_i64()).unwrap_or(0)))),
            ("Stok kritis", "circle-alert", "danger", format!("{} obat", widgets::fmt_int_dots(summary.get("kritis").and_then(|v| v.as_i64()).unwrap_or(0)))),
        ];
        for (label, icon, tone, value) in tiles {
            crate::widgets::fixed_cell(ui, egui::vec2(tw, 96.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(tw);
                widgets::stat_tile(ui, &mut app.icons, &t, label, icon, tone, &value, "");
            });
        }
    });
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let mut tab = app.stock.tab.clone();
        if widgets::segmented_f32(ui, &t, &[("stock", "Daftar Stok"), ("movements", "Riwayat Pergerakan")], &mut tab) {
            app.stock.tab = tab.clone();
            if tab == "movements" {
                StockState::load_movements(app);
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = if app.stock.tab == "stock" {
                format!("{} obat aktif dipantau", summary.get("total").and_then(|v| v.as_i64()).unwrap_or(app.stock.rows.len() as i64))
            } else {
                format!("{} gerakan tercatat", widgets::fmt_int_dots(app.stock.move_total))
            };
            ui.label(RichText::new(label).size(12.0).color(t.muted_light));
        });
    });
    ui.add_space(8.0);
    if app.stock.tab == "stock" {
        render_stock_list(app, ui, &t, is_admin);
    } else {
        render_stock_movements(app, ui, &t);
    }
}

fn stock_status_badge(ui: &mut Ui, t: &Tokens, status: &str) {
    let (label, tone) = match status {
        "aman" => ("Aman", "success"),
        "perlu_perhatian" => ("Perlu perhatian", "warning"),
        _ => ("Kritis", "danger"),
    };
    widgets::badge(ui, t, label, tone);
}

fn render_stock_list(app: &mut DesktopApp, ui: &mut Ui, t: &Tokens, is_admin: bool) {
    widgets::card_frame(t, 16).show(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::section_header(ui, &mut app.icons, t, "Daftar Stok Obat", "Stok fisik berasal dari stock opname terakhir.", Some("boxes"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::themed_button(ui, t, "Excel", BtnVariant::Outline, 38.0) {
                    download_export(app, "/api/inventory/export?fmt=xlsx", "Data_Stok.xlsx");
                }
                if widgets::themed_button(ui, t, "CSV", BtnVariant::Ghost, 38.0) {
                    download_export(app, "/api/inventory/export?fmt=csv", "Data_Stok.csv");
                }
                if is_admin {
                    if widgets::themed_button(ui, t, "Impor", BtnVariant::Outline, 38.0) {
                        app.dialog = Some(Dialog::Import(ImportForm::new("inventory")));
                    }
                    if widgets::themed_button(ui, t, "Tambah", BtnVariant::Primary, 38.0) {
                        app.dialog = Some(Dialog::Medicine(MedicineForm::new_create()));
                    }
                }
            });
        });
        ui.add_space(4.0);
        ui.label(RichText::new(format!("{} obat ditampilkan", widgets::fmt_int_dots(app.stock.rows.len() as i64))).size(12.0).color(t.muted_light));
        ui.add_space(6.0);
        let widths: Vec<f32> = vec![340.0, 120.0, 120.0, 110.0, 110.0, 140.0, 150.0];
        let total_w: f32 = widths.iter().sum();
        let avail_w = (ui.max_rect().width() - 16.0).max(200.0);
        let colw: Vec<f32> = widths.iter().map(|w| avail_w * w / total_w).collect();
        egui::Frame::new().fill(t.table_header).corner_radius(egui::CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(8, 8)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                for (i, h) in ["Nama Obat", "Stok Sistem", "Stok Fisik", "Selisih", "Minimum", "Status", "Aksi"].iter().enumerate() {
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[i], 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(RichText::new(*h).size(12.0).strong().color(t.muted));
                    });
                }
            });
        });
        let mut adjust_id: Option<i64> = None;
        let mut history_id: Option<(i64, String)> = None;
        if app.stock.rows.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(20.0);
                ui.label(RichText::new("Belum ada data stok.").color(t.muted));
                ui.add_space(20.0);
            });
        }
        for (ri, row) in app.stock.rows.clone().iter().enumerate() {
            let med_id = row.get("medicine_id").and_then(|v| v.as_i64()).unwrap_or(0);
            let selected = app.stock.selected_med_id == med_id && med_id != 0;
            let fill = if selected { t.selected } else if ri % 2 == 1 { t.surface_alt } else { Color32::TRANSPARENT };
            let resp = egui::Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    let name = row.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let code = row.get("code").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[0], 36.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.label(RichText::new(name.clone()).size(13.0).strong().color(t.text));
                        ui.label(RichText::new(code).size(11.0).color(t.muted_light));
                    });
                    let vals: Vec<String> = vec![
                        widgets::fmt_int_dots(row.get("system_stock").and_then(|v| v.as_i64()).unwrap_or(0)),
                        widgets::fmt_int_dots(row.get("physical_stock").and_then(|v| v.as_i64()).unwrap_or(0)),
                        widgets::fmt_int_dots(row.get("difference").and_then(|v| v.as_i64()).unwrap_or(0)),
                        widgets::fmt_int_dots(row.get("min_stock").and_then(|v| v.as_i64()).unwrap_or(0)),
                    ];
                    for (i, v) in vals.iter().enumerate() {
                        crate::widgets::fixed_cell(ui, egui::vec2(colw[i + 1], 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(RichText::new(v.clone()).size(13.0).color(t.text_soft));
                        });
                    }
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[5], 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        stock_status_badge(ui, t, row.get("status").and_then(|v| v.as_str()).unwrap_or(""));
                    });
                    crate::widgets::fixed_cell(ui, egui::vec2(colw[6], 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new("Sesuaikan").frame(false)).clicked() {
                            adjust_id = Some(med_id);
                        }
                        ui.add_space(6.0);
                        if ui.add(egui::Button::new(RichText::new("Riwayat").color(t.primary)).frame(false)).clicked() {
                            history_id = Some((med_id, name.clone()));
                        }
                    });
                });
            });
            if resp.response.clicked() {
                app.stock.selected_med_id = med_id;
            }
            ui.separator();
        }
        ui.add_space(6.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::themed_button(ui, t, "Muat Ulang", BtnVariant::Ghost, 34.0) {
                StockState::load_stock(app);
            }
        });
        if let Some(id) = adjust_id {
            if let Some(row) = app.stock.rows.iter().find(|r| r.get("medicine_id").and_then(|v| v.as_i64()) == Some(id)).cloned() {
                app.dialog = Some(Dialog::StockAdjust(StockAdjustForm::from_row(&row)));
            }
        }
        if let Some((id, name)) = history_id {
            app.dialog = Some(Dialog::MedicineHistory(MedicineHistoryForm::new(id, name)));
        }
    });
}

fn render_stock_movements(app: &mut DesktopApp, ui: &mut Ui, t: &Tokens) {
    widgets::card_frame(t, 16).show(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::section_header(ui, &mut app.icons, t, "Riwayat Pergerakan Stok", "Jejak audit setiap penyesuaian stok.", Some("history"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{} gerakan tercatat", widgets::fmt_int_dots(app.stock.move_total))).size(12.0).color(t.muted_light));
            });
        });
        ui.add_space(6.0);
        let rows: Vec<Vec<String>> = app.stock.movements.iter().map(|r| vec![
            widgets::fmt_datetime_id(r.get("movement_date").or_else(|| r.get("date")).and_then(|v| v.as_str()).unwrap_or("")),
            r.get("medicine_name").or_else(|| r.get("name")).and_then(|v| v.as_str()).unwrap_or("").to_string(),
            widgets::fmt_int_dots(r.get("stock_before").and_then(|v| v.as_i64()).unwrap_or(0)),
            widgets::fmt_int_dots(r.get("stock_after").and_then(|v| v.as_i64()).unwrap_or(0)),
            widgets::fmt_int_dots(r.get("quantity_change").and_then(|v| v.as_i64()).unwrap_or(0)),
            r.get("change_type").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            r.get("user").or_else(|| r.get("full_name")).and_then(|v| v.as_str()).unwrap_or("").to_string(),
            r.get("note").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        ]).collect();
        widgets::draw_table(ui, t, "movements", &["Tanggal", "Obat", "Awal", "Akhir", "Perubahan", "Jenis", "Petugas", "Catatan"], &[150.0, 240.0, 80.0, 80.0, 100.0, 130.0, 140.0, 240.0], &rows);
        ui.add_space(6.0);
        let action = pager(ui, t, app.stock.move_page, app.stock.move_pages, app.stock.move_page_size, &[12, 25, 50], app.stock.move_total, "");
        match action {
            PagerAction::Goto(p) => {
                app.stock.move_page = p;
                StockState::load_movements(app);
            }
            PagerAction::Size(n) => {
                app.stock.move_page_size = n;
                app.stock.move_page = 1;
                StockState::load_movements(app);
            }
            PagerAction::None => {}
        }
    });
}

pub use crate::pages2::*;

