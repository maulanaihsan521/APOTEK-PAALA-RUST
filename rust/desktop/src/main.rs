#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(clippy::too_many_arguments)]

mod charts;
mod icons;
mod pages;
mod pages2;
mod theme;
mod widgets;

use eframe::egui;
use serde_json::Value;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

pub struct DesktopApp {
    pub client: reqwest::blocking::Client,
    pub base_url: String,
    pub port: String,
    pub server_child: Option<Child>,
    pub icons: icons::IconStore,
    pub theme_mode: String,
    pub font_scale: String,
    pub applied_theme_key: String,
    pub username: String,
    pub password: String,
    pub remember: bool,
    pub show_password: bool,
    pub token: Option<String>,
    pub user: Option<Value>,
    pub error: String,
    pub status_text: String,
    pub status_tone: String,
    pub retry_text: String,
    pub server_url_input: String,
    pub show_server_dialog: bool,
    pub nav: usize,
    pub user_menu_open: bool,
    pub confirm_logout: bool,
    pub show_notifications: bool,
    pub notifications: Vec<Value>,
    pub notif_unread: i64,
    pub toast: Option<(String, String, Instant)>,
    pub weeks: i64,
    pub period_text: String,
    pub show_period_dialog: bool,
    pub period_start_input: String,
    pub period_end_input: String,
    pub custom_start: String,
    pub custom_end: String,
    pub overview: Value,
    pub trend_rows: Vec<Value>,
    pub top_rows: Vec<Value>,
    pub activities: Vec<Value>,
    pub dash_loaded: bool,
    pub dash_notice: String,
    pub dash_notice_tone: String,
    pub sales: pages::SalesState,
    pub weather: pages::WeatherState,
    pub stock: pages::StockState,
    pub prediction: pages::PredictionState,
    pub procurement: pages::ProcurementState,
    pub reports: pages::ReportsState,
    pub settings: pages::SettingsState,
    pub dialog: Option<pages::Dialog>,
    pub window_title_shown: String,
    pub user_btn_rect: Option<egui::Rect>,
    pub menu_rect: Option<egui::Rect>,
}

pub const NAV: [(&str, &str, &str); 8] = [
    ("dashboard", "Ringkasan", "house"),
    ("prediction", "Prediksi Permintaan", "trending-up"),
    ("sales", "Data Penjualan", "shopping-bag"),
    ("weather", "Data Cuaca", "cloud-rain"),
    ("stock", "Manajemen Stok", "boxes"),
    ("procurement", "Rekomendasi Pengadaan", "clipboard-list"),
    ("reports", "Laporan", "file-text"),
    ("settings", "Pengaturan", "settings"),
];

pub const PAGE_META: [(&str, &str); 8] = [
    ("Ringkasan Apotek", "Pantau permintaan, persediaan, dan prediksi kebutuhan apotek."),
    ("Prediksi Permintaan", "Prakiraan kebutuhan obat dari permintaan historis dan cuaca."),
    ("Data Penjualan", "Kelola data permintaan, transaksi manual, impor, dan ekspor laporan."),
    ("Data Cuaca", "Riwayat cuaca harian sebagai faktor pendukung model prediksi."),
    ("Manajemen Stok", "Pantau persediaan, batas minimum, dan pergerakan stok obat."),
    ("Rekomendasi Pengadaan", "Usulan pembelian dari prakiraan permintaan dan kondisi stok terkini."),
    ("Laporan", "Susun, tinjau, dan ekspor laporan operasional apotek."),
    ("Pengaturan", "Profil, tampilan, model, database, dan akun pengguna."),
];

fn server_candidates() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("APOTEK_SERVER_EXE") {
        if !p.is_empty() {
            out.push(PathBuf::from(p));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("apotek-server.exe"));
            out.push(dir.join("app.exe"));
            out.push(dir.join("../../../app/target/release/app.exe"));
            out.push(dir.join("../../../app/target/debug/app.exe"));
        }
    }
    out.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../app/target/release/app.exe"));
    out.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../app/target/debug/app.exe"));
    out
}

fn repo_root_for_server(server_exe: &PathBuf) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.parent().map(|p| p.to_path_buf());
        for _ in 0..6 {
            let Some(dir) = cur else { break };
            candidates.push(dir.clone());
            cur = dir.parent().map(|p| p.to_path_buf());
        }
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."));
    if let Some(parent) = server_exe.parent() {
        candidates.push(parent.to_path_buf());
        candidates.push(parent.join("../.."));
    }
    for c in candidates {
        if c.join("datasets").join("real").join("metadata.json").exists() {
            return Some(c);
        }
    }
    None
}

impl DesktopApp {
    pub fn blank() -> Self {
        let port = std::env::var("PORT")
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(|| std::env::var("APOTEK_PORT").ok().filter(|s| !s.is_empty()))
            .unwrap_or_else(|| "8000".to_string());
        let base_url = std::env::var("APOTEK_API_BASE")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("http://127.0.0.1:{port}"));
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(45))
            .build()
            .unwrap_or_default();
        DesktopApp {
            client,
            base_url: base_url.clone(),
            port,
            server_child: None,
            icons: icons::IconStore::new(),
            theme_mode: "light".to_string(),
            font_scale: "normal".to_string(),
            applied_theme_key: String::new(),
            username: String::new(),
            password: String::new(),
            remember: true,
            show_password: false,
            token: None,
            user: None,
            error: String::new(),
            status_text: "Memeriksa koneksi server...".to_string(),
            status_tone: "warning".to_string(),
            retry_text: "Periksa ulang".to_string(),
            server_url_input: base_url,
            show_server_dialog: false,
            nav: 0,
            user_menu_open: false,
            confirm_logout: false,
            show_notifications: false,
            notifications: Vec::new(),
            notif_unread: 0,
            toast: None,
            weeks: 4,
            period_text: "4 minggu terakhir".to_string(),
            show_period_dialog: false,
            period_start_input: String::new(),
            period_end_input: String::new(),
            custom_start: String::new(),
            custom_end: String::new(),
            overview: Value::Null,
            trend_rows: Vec::new(),
            top_rows: Vec::new(),
            activities: Vec::new(),
            dash_loaded: false,
            dash_notice: String::new(),
            dash_notice_tone: "info".to_string(),
            sales: pages::SalesState::new(),
            weather: pages::WeatherState::new(),
            stock: pages::StockState::new(),
            prediction: pages::PredictionState::new(),
            procurement: pages::ProcurementState::new(),
            reports: pages::ReportsState::new(),
            settings: pages::SettingsState::new(),
            dialog: None,
            window_title_shown: String::new(),
            user_btn_rect: None,
            menu_rect: None,
        }
    }

    pub fn is_admin(&self) -> bool {
        self.user.as_ref().and_then(|u| u.get("role")).and_then(|r| r.as_str()).map(|r| r.eq_ignore_ascii_case("admin")).unwrap_or(false)
    }

    pub fn user_name(&self) -> String {
        self.user.as_ref().and_then(|u| u.get("full_name")).and_then(|v| v.as_str()).map(|s| s.to_string())
            .unwrap_or_else(|| self.user.as_ref().and_then(|u| u.get("username")).and_then(|v| v.as_str()).unwrap_or("Pengguna").to_string())
    }

    pub fn health_ok_quick(&self) -> bool {
        let quick = reqwest::blocking::Client::builder().timeout(Duration::from_secs(2)).build();
        let client = quick.as_ref().unwrap_or(&self.client);
        matches!(client.get(format!("{}/api/health", self.base_url)).send(), Ok(r) if r.status().is_success())
    }

    pub fn ensure_server(&mut self) {
        if self.health_ok_quick() {
            return;
        }
        for cand in server_candidates() {
            if !cand.exists() {
                continue;
            }
            let mut cmd = Command::new(&cand);
            cmd.env("PORT", &self.port);
            if let Some(root) = repo_root_for_server(&cand) {
                cmd.env("RUST_ANYTHING_REPO", root.display().to_string());
                cmd.current_dir(&root);
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            if let Ok(child) = cmd.spawn() {
                self.server_child = Some(child);
                break;
            }
        }
        if self.server_child.is_some() {
            let deadline = Instant::now() + Duration::from_secs(300);
            while Instant::now() < deadline {
                if self.health_ok_quick() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }

    pub fn check_health(&mut self) {
        self.status_tone = "warning".to_string();
        self.status_text = "Memeriksa koneksi server...".to_string();
        match self.client.get(format!("{}/api/health", self.base_url)).send() {
            Ok(r) if r.status().is_success() => {
                if let Ok(v) = r.json::<Value>() {
                    self.status_tone = "success".to_string();
                    let db_label = if v.get("database").and_then(|d| d.as_str()) == Some("connected") { "terhubung".to_string() } else { v.get("database").and_then(|d| d.as_str()).unwrap_or("-").to_string() };
                    self.status_text = format!("Server terhubung \u{b7} {} obat \u{b7} database {}", v.get("medicines").and_then(|m| m.as_i64()).unwrap_or(0), db_label);
                }
            }
            _ => {
                self.status_tone = "danger".to_string();
                self.status_text = "Server tidak terhubung. Jalankan backend lalu periksa ulang.".to_string();
                self.retry_text = "Coba lagi".to_string();
            }
        }
    }

    pub fn get_json(&self, path: &str) -> Option<Value> {
        let token = self.token.as_deref()?;
        let resp = self.client.get(format!("{}{path}", self.base_url)).header("Authorization", format!("Bearer {token}")).send().ok()?;
        if !resp.status().is_success() {
            return None;
        }
        resp.json::<Value>().ok()
    }

    pub fn get_json_status(&self, path: &str) -> (u16, Option<Value>) {
        let Some(token) = self.token.as_deref() else { return (0, None) };
        match self.client.get(format!("{}{path}", self.base_url)).header("Authorization", format!("Bearer {token}")).send() {
            Ok(r) => {
                let status = r.status().as_u16();
                let v = r.json::<Value>().ok();
                (status, v)
            }
            Err(_) => (0, None),
        }
    }

    pub fn post_json(&self, path: &str, body: &Value) -> (u16, Option<Value>) {
        let Some(token) = self.token.as_deref() else { return (0, None) };
        match self.client.post(format!("{}{path}", self.base_url)).header("Authorization", format!("Bearer {token}")).json(body).send() {
            Ok(r) => {
                let status = r.status().as_u16();
                (status, r.json::<Value>().ok())
            }
            Err(_) => (0, None),
        }
    }

    pub fn put_json(&self, path: &str, body: &Value) -> (u16, Option<Value>) {
        let Some(token) = self.token.as_deref() else { return (0, None) };
        match self.client.put(format!("{}{path}", self.base_url)).header("Authorization", format!("Bearer {token}")).json(body).send() {
            Ok(r) => {
                let status = r.status().as_u16();
                (status, r.json::<Value>().ok())
            }
            Err(_) => (0, None),
        }
    }

    pub fn patch_json(&self, path: &str, body: &Value) -> (u16, Option<Value>) {
        let Some(token) = self.token.as_deref() else { return (0, None) };
        match self.client.patch(format!("{}{path}", self.base_url)).header("Authorization", format!("Bearer {token}")).json(body).send() {
            Ok(r) => {
                let status = r.status().as_u16();
                (status, r.json::<Value>().ok())
            }
            Err(_) => (0, None),
        }
    }

    pub fn delete_json(&self, path: &str) -> (u16, Option<Value>) {
        let Some(token) = self.token.as_deref() else { return (0, None) };
        match self.client.delete(format!("{}{path}", self.base_url)).header("Authorization", format!("Bearer {token}")).send() {
            Ok(r) => {
                let status = r.status().as_u16();
                (status, r.json::<Value>().ok())
            }
            Err(_) => (0, None),
        }
    }

    pub fn show_toast(&mut self, msg: &str, tone: &str) {
        self.toast = Some((msg.to_string(), tone.to_string(), Instant::now()));
    }

    pub fn detail_of(resp: &Option<Value>) -> String {
        resp.as_ref().and_then(|v| v.get("detail")).and_then(|d| d.as_str()).unwrap_or("").to_string()
    }

    pub fn do_login(&mut self) {
        let username = self.username.trim().to_string();
        if username.is_empty() || self.password.is_empty() {
            self.error = "Nama pengguna dan password wajib diisi.".to_string();
            return;
        }
        self.error.clear();
        match self.client.post(format!("{}/api/auth/login", self.base_url))
            .form(&[("username", username.as_str()), ("password", self.password.as_str())])
            .send()
        {
            Ok(r) if r.status().is_success() => {
                if let Ok(v) = r.json::<Value>() {
                    if let (Some(t), Some(u)) = (v.get("access_token").and_then(|x| x.as_str()).map(|s| s.to_string()), v.get("user").cloned()) {
                        self.token = Some(t);
                        self.user = Some(u.clone());
                        if let Some(theme) = u.get("theme").and_then(|x| x.as_str()) {
                            if ["light", "dark", "auto"].contains(&theme) {
                                self.theme_mode = theme.to_string();
                            }
                        }
                        if let Some(fs) = u.get("font_scale").and_then(|x| x.as_str()) {
                            if ["small", "normal", "large"].contains(&fs) {
                                self.font_scale = fs.to_string();
                            }
                        }
                        self.password.clear();
                        self.nav = 0;
                        self.load_dashboard();
                        self.refresh_notifications();
                        self.show_toast(&format!("Berhasil masuk sebagai {}.", role_label(&u)), "success");
                        return;
                    }
                }
                self.error = "Respons login tidak valid.".to_string();
            }
            Ok(_) => {
                self.error = "Nama pengguna atau password salah.".to_string();
            }
            Err(e) => {
                self.error = format!("Tidak dapat terhubung ke server: {e}");
                self.status_tone = "danger".to_string();
                self.status_text = "Server tidak terhubung".to_string();
            }
        }
    }

    pub fn do_logout(&mut self) {
        if self.token.is_some() {
            let _ = self.client.post(format!("{}/api/auth/logout", self.base_url)).send();
        }
        self.token = None;
        self.user = None;
        self.password.clear();
        self.show_notifications = false;
        self.user_menu_open = false;
        self.confirm_logout = false;
        self.check_health();
    }

    pub fn refresh_notifications(&mut self) {
        if let Some(v) = self.get_json("/api/notifications?unread_only=true&limit=1") {
            self.notif_unread = v.get("unread").and_then(|x| x.as_i64()).unwrap_or(0);
        }
    }

    pub fn load_notifications(&mut self) {
        if let Some(v) = self.get_json("/api/notifications?limit=30") {
            self.notifications = v.get("items").and_then(|x| x.as_array()).cloned().unwrap_or_default();
            self.notif_unread = v.get("unread").and_then(|x| x.as_i64()).unwrap_or(0);
        }
    }

    pub fn load_dashboard(&mut self) {
        self.dash_notice = "Memuat ringkasan apotek...".to_string();
        self.dash_notice_tone = "info".to_string();
        let path = if !self.custom_start.is_empty() && !self.custom_end.is_empty() {
            format!("/api/dashboard/overview?weeks={}&start={}&end={}", self.weeks, self.custom_start, self.custom_end)
        } else {
            format!("/api/dashboard/overview?weeks={}", self.weeks)
        };
        let (status, resp) = self.get_json_status(&path);
        if status != 200 {
            self.dash_notice = Self::detail_of(&resp);
            if self.dash_notice.is_empty() {
                self.dash_notice = "Gagal memuat ringkasan.".to_string();
            }
            self.dash_notice_tone = "danger".to_string();
            return;
        }
        let Some(data) = resp else { return };
        self.dash_notice.clear();
        if let Some(period) = data.get("period") {
            let s = period.get("start").and_then(|v| v.as_str()).unwrap_or("");
            let e = period.get("end").and_then(|v| v.as_str()).unwrap_or("");
            if !s.is_empty() && !e.is_empty() {
                self.period_text = format!("{} \u{2013} {}", widgets::fmt_date_id(s), widgets::fmt_date_id(e));
            }
        }
        let trend = data.get("trend").cloned().unwrap_or(Value::Null);
        let labels = trend.get("labels").and_then(|x| x.as_array()).cloned().unwrap_or_default();
        let actual = trend.get("actual").and_then(|x| x.as_array()).cloned().unwrap_or_default();
        let predicted = trend.get("predicted").and_then(|x| x.as_array()).cloned().unwrap_or_default();
        let mut rows: Vec<Value> = Vec::new();
        for i in 0..labels.len() {
            rows.push(serde_json::json!({
                "week": labels.get(i).cloned().unwrap_or(Value::Null),
                "actual": actual.get(i).cloned().unwrap_or(Value::Null),
                "predicted": predicted.get(i).cloned().unwrap_or(Value::Null),
            }));
        }
        self.trend_rows = rows;
        self.top_rows = data.get("top_medicines").and_then(|x| x.as_array()).cloned().unwrap_or_default();
        self.activities = data.get("activities").and_then(|x| x.as_array()).cloned().unwrap_or_default();
        self.overview = data;
        self.dash_loaded = true;
    }

    pub fn navigate(&mut self, idx: usize) {
        self.nav = idx;
        self.user_menu_open = false;
        match idx {
            0 => self.load_dashboard(),
            1 => pages::PredictionState::load_prediction(self),
            2 => pages::SalesState::load_sales(self),
            3 => pages::WeatherState::load_weather(self),
            4 => pages::StockState::load_stock(self),
            5 => pages::ProcurementState::load_procurement(self),
            6 => pages::ReportsState::load_reports(self),
            7 => pages::SettingsState::load_settings(self),
            _ => {}
        }
        self.refresh_notifications();
    }
}

impl Drop for DesktopApp {
    fn drop(&mut self) {
        if let Some(mut child) = self.server_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

pub fn role_label(user: &Value) -> String {
    match user.get("role").and_then(|r| r.as_str()).unwrap_or("").to_lowercase().as_str() {
        "admin" => "Admin".to_string(),
        "petugas" => "Petugas".to_string(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        }
    }
}

// ---------- shell ----------

impl DesktopApp {
    fn effective_dark(&self, ctx: &egui::Context) -> bool {
        if self.theme_mode == "dark" {
            true
        } else if self.theme_mode == "auto" {
            ctx.system_theme() == Some(egui::Theme::Dark)
        } else {
            false
        }
    }

    fn fs(&self, v: f32) -> f32 {
        v * theme::font_scale_factor(&self.font_scale)
    }

    fn apply_theme(&mut self, ctx: &egui::Context) {
        let dark = self.effective_dark(ctx);
        let key = format!("{dark}|{}", self.font_scale);
        if key != self.applied_theme_key {
            theme::apply(ctx, dark, theme::font_scale_factor(&self.font_scale));
            self.applied_theme_key = key;
        }
    }

    fn tokens(&self, ctx: &egui::Context) -> theme::Tokens {
        theme::tokens(self.effective_dark(ctx))
    }

    fn titlebar_button(&self, ui: &mut egui::Ui, t: &theme::Tokens, glyph: &str, kind: &str) -> bool {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(43.0, 30.0), egui::Sense::click());
        let painter = ui.painter().clone();
        if resp.hovered() {
            let bg = if kind == "x" { egui::Color32::from_rgb(0xE5, 0x53, 0x53) } else { t.hover };
            painter.rect_filled(rect, egui::CornerRadius::same(4), bg);
        }
        let fg = if kind == "x" && resp.hovered() { egui::Color32::WHITE } else { t.text_soft };
        painter.text(rect.center(), egui::Align2::CENTER_CENTER, glyph, egui::FontId::proportional(if kind == "x" { 11.0 } else { 12.0 }), fg);
        resp.clicked()
    }

    fn draw_titlebar(&mut self, ui: &mut egui::Ui) {
        let t = self.tokens(ui.ctx());
        let ctx = ui.ctx().clone();
        let panel_rect = ui.max_rect();
        // drag / double-click handling on the titlebar area (excluding buttons on the right)
        let (toggle_max, start_drag) = ctx.input(|i| {
            let inside = i.pointer.press_origin().map(|p| panel_rect.contains(p) && p.x < panel_rect.right() - 150.0).unwrap_or(false);
            let dbl = i.pointer.button_double_clicked(egui::PointerButton::Primary) && i.pointer.interact_pos().map(|p| panel_rect.contains(p)).unwrap_or(false);
            (dbl, i.pointer.button_pressed(egui::PointerButton::Primary) && inside)
        });
        if toggle_max {
            let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        } else if start_drag {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(tex) = self.icons.logo(ui.ctx()) {
                ui.add(egui::Image::new((tex.id(), egui::vec2(20.0, 20.0))));
            }
            ui.add_space(4.0);
            let title = if self.token.is_some() {
                format!("Apotek Pahala \u{2014} {}", self.user_name())
            } else {
                "Apotek Pahala \u{2014} Pharmacy Intelligence".to_string()
            };
            ui.label(egui::RichText::new(title).size(self.fs(13.0)).strong().color(t.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.titlebar_button(ui, &t, "\u{2715}", "x") {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if self.titlebar_button(ui, &t, "\u{25A2}", "square") {
                    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                }
                if self.titlebar_button(ui, &t, "\u{2014}", "minus") {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
            });
        });
    }

    fn nav_button(&mut self, ui: &mut egui::Ui, t: &theme::Tokens, icon_name: &str, label: &str, active: bool) -> bool {
        let avail_w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(avail_w, 36.0), egui::Sense::click());
        let painter = ui.painter().clone();
        if active {
            painter.rect_filled(rect, egui::CornerRadius::same(10), t.sidebar_active);
        } else if resp.hovered() {
            painter.rect_filled(rect, egui::CornerRadius::same(10), t.sidebar_hover);
        }
        let icon_tex = self.icons.texture(ui.ctx(), icon_name, if active { egui::Color32::WHITE } else { t.sidebar_text }, 18);
        if let Some(tex) = icon_tex {
            let icon_rect = egui::Rect::from_min_size(rect.min + egui::vec2(10.0, 10.0), egui::vec2(16.0, 16.0));
            ui.put(icon_rect, egui::Image::new((tex.id(), egui::vec2(16.0, 16.0))));
        }
        painter.text(
            egui::Pos2::new(rect.left() + 34.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(self.fs(12.0)),
            if active { egui::Color32::WHITE } else { t.sidebar_text },
        );
        resp.clicked()
    }

    fn draw_sidebar(&mut self, ui: &mut egui::Ui) {
        let t = self.tokens(ui.ctx());
        let rect = ui.max_rect();
        let painter = ui.painter().clone();
        let bands = 48;
        for i in 0..bands {
            let f0 = i as f32 / bands as f32;
            let f1 = (i + 1) as f32 / bands as f32;
            let col = if f0 < 0.52 {
                theme::lerp_color(t.sidebar_top, t.sidebar_top, f0)
            } else {
                theme::lerp_color(t.sidebar_top, t.sidebar_bottom, (f0 - 0.52) / 0.48)
            };
            let col = if f0 < 0.52 {
                theme::lerp_color(egui::Color32::from_rgb(0x0E, 0x75, 0x63), t.sidebar_top, f0 / 0.52)
            } else {
                col
            };
            let y0 = rect.top() + rect.height() * f0;
            let y1 = rect.top() + rect.height() * f1;
            painter.rect_filled(egui::Rect::from_min_max(egui::Pos2::new(rect.left(), y0), egui::Pos2::new(rect.right(), y1)), egui::CornerRadius::ZERO, col);
        }
        let cp = painter.clone().with_clip_rect(rect);
        cp.circle_filled(egui::Pos2::new(rect.right() - 30.0, rect.bottom() - 130.0), 170.0, egui::Color32::from_white_alpha(9));
        cp.circle_filled(egui::Pos2::new(rect.left() + 30.0, rect.bottom() - 30.0), 130.0, egui::Color32::from_rgba_unmultiplied(32, 181, 138, 28));
        ui.vertical(|ui| {
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.vertical(|ui| {
                    ui.set_width(258.0);
                    ui.vertical_centered(|ui| {
                        let (logo_rect, _) = ui.allocate_exact_size(egui::vec2(74.0, 74.0), egui::Sense::hover());
                        ui.painter().rect_filled(logo_rect, egui::CornerRadius::same(20), egui::Color32::from_white_alpha(245));
                        if let Some(tex) = self.icons.logo(ui.ctx()) {
                            let ir = egui::Rect::from_center_size(logo_rect.center(), egui::vec2(54.0, 54.0));
                            ui.put(ir, egui::Image::new((tex.id(), egui::vec2(54.0, 54.0))));
                        }
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Apotek\nPahala").size(self.fs(22.0)).strong().color(egui::Color32::WHITE));
                        ui.label(egui::RichText::new("Pharmacy Intelligence").size(self.fs(10.0)).color(t.sidebar_muted));
                    });
                    ui.add_space(10.0);
                    for (idx, (_key, label, icon_name)) in NAV.iter().enumerate() {
                        let active = self.nav == idx;
                        if self.nav_button(ui, &t, icon_name, label, active) {
                            self.navigate(idx);
                        }
                        ui.add_space(3.0);
                    }
                    ui.add_space(6.0);
                    // theme segmented card
                    egui::Frame::new().fill(egui::Color32::from_white_alpha(18)).corner_radius(egui::CornerRadius::same(12)).inner_margin(egui::Margin::same(5)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let dark_now = self.effective_dark(ui.ctx());
                            for (mode, label, icon_name) in [("light", "Terang", "sun"), ("dark", "Gelap", "moon")] {
                                let is_sel = (mode == "dark") == dark_now;
                                let fill = if is_sel { egui::Color32::from_white_alpha(46) } else { egui::Color32::TRANSPARENT };
                                let fg = if is_sel { egui::Color32::WHITE } else { t.sidebar_muted };
                                let btn = egui::Button::new(egui::RichText::new(label).color(fg).size(self.fs(12.0))).fill(fill).stroke(egui::Stroke::NONE).corner_radius(egui::CornerRadius::same(9)).min_size(egui::vec2(0.0, 32.0));
                                let resp = ui.add_sized([ui.available_width() / 2.0 - 3.0, 32.0], btn);
                                if resp.clicked() {
                                    self.theme_mode = mode.to_string();
                                    self.put_display_prefs();
                                }
                                let _ = icon_name;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    egui::Frame::new().fill(egui::Color32::from_white_alpha(18)).corner_radius(egui::CornerRadius::same(12)).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Versi 1.0.0").size(self.fs(12.0)).strong().color(egui::Color32::WHITE));
                            ui.label(egui::RichText::new("\u{a9} 2026 Apotek Pahala").size(self.fs(10.0)).color(t.sidebar_muted));
                        });
                    });
                });
            });
        });
    }

    fn put_display_prefs(&mut self) {
        if self.token.is_some() {
            let body = serde_json::json!({"theme": self.theme_mode, "font_scale": self.font_scale});
            let _ = self.put_json("/api/settings/display", &body);
        }
    }

    fn draw_topbar(&mut self, ui: &mut egui::Ui) {
        let t = self.tokens(ui.ctx());
        let (title, subtitle) = PAGE_META[self.nav.min(7)];
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(4.0, 46.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, egui::CornerRadius::same(2), t.primary);
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.add_space(14.0);
                ui.label(egui::RichText::new(title).size(self.fs(28.0)).strong().color(t.text));
                ui.label(egui::RichText::new(subtitle).size(self.fs(13.0)).color(t.muted));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // user button (rightmost)
                let user_rect_resp = self.user_button(ui, &t);
                if user_rect_resp.clicked() {
                    self.user_menu_open = !self.user_menu_open;
                }
                if self.notif_unread > 0 {
                    ui.label(egui::RichText::new(format!("{}", if self.notif_unread > 9 { "9+".to_string() } else { self.notif_unread.to_string() })).size(10.0).strong().color(egui::Color32::WHITE));
                }
                if widgets::icon_button(ui, &mut self.icons, &t, "bell", "Notifikasi", 42.0) {
                    self.load_notifications();
                    self.show_notifications = true;
                }
                if self.nav == 0 {
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(260.0, 40.0), egui::Sense::click());
                    let painter = ui.painter().clone();
                    painter.rect_filled(rect, egui::CornerRadius::same(10), t.surface);
                    painter.rect_stroke(rect, egui::CornerRadius::same(10), egui::Stroke::new(1.0, if resp.hovered() { t.primary } else { t.border }), egui::StrokeKind::Inside);
                    if let Some(tex) = self.icons.texture(ui.ctx(), "calendar-range", t.muted, 15) {
                        ui.put(egui::Rect::from_min_size(rect.min + egui::vec2(12.0, 12.0), egui::vec2(15.0, 15.0)), egui::Image::new((tex.id(), egui::vec2(15.0, 15.0))));
                    }
                    painter.text(egui::Pos2::new(rect.left() + 34.0, rect.center().y), egui::Align2::LEFT_CENTER, self.period_text.clone(), egui::FontId::proportional(self.fs(13.0)), t.text_soft);
                    if resp.clicked() {
                        self.show_period_dialog = true;
                    }
                }
            });
        });
    }

    fn user_button(&mut self, ui: &mut egui::Ui, t: &theme::Tokens) -> egui::Response {
        let name = self.user_name();
        let initials = widgets::initials_of(&name);
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(190.0, 46.0), egui::Sense::click());
        let painter = ui.painter().clone();
        painter.rect_filled(rect, egui::CornerRadius::same(11), t.surface);
        painter.rect_stroke(rect, egui::CornerRadius::same(11), egui::Stroke::new(1.0, if resp.hovered() { t.primary } else { t.border }), egui::StrokeKind::Inside);
        let center = egui::Pos2::new(rect.left() + 20.0, rect.center().y);
        painter.circle_filled(center, 15.0, t.secondary);
        painter.text(center, egui::Align2::CENTER_CENTER, initials, egui::FontId::proportional(11.0), egui::Color32::WHITE);
        painter.text(egui::Pos2::new(rect.left() + 42.0, rect.center().y), egui::Align2::LEFT_CENTER, format!("{name}  \u{25be}"), egui::FontId::proportional(self.fs(13.0)), t.text);
        self.user_btn_rect = Some(rect);
        resp
    }
}

// ---------- login & dashboard ----------

impl DesktopApp {
    fn hero_gradient(&self, painter: &egui::Painter, rect: egui::Rect, t: &theme::Tokens) {
        let bands = 40;
        for i in 0..bands {
            let f0 = i as f32 / bands as f32;
            let f1 = (i + 1) as f32 / bands as f32;
            let col = if f0 < 0.52 {
                theme::lerp_color(egui::Color32::from_rgb(0x0E, 0x75, 0x63), t.primary_dark, f0 / 0.52)
            } else {
                theme::lerp_color(t.primary_dark, egui::Color32::from_rgb(0x06, 0x36, 0x2F), (f0 - 0.52) / 0.48)
            };
            let y0 = rect.top() + rect.height() * f0;
            let y1 = rect.top() + rect.height() * f1;
            painter.rect_filled(egui::Rect::from_min_max(egui::Pos2::new(rect.left(), y0), egui::Pos2::new(rect.right(), y1)), egui::CornerRadius::ZERO, col);
        }
        let cp = painter.clone().with_clip_rect(rect);
        cp.circle_filled(egui::Pos2::new(rect.left() + rect.width() * 0.96, rect.top() - rect.width() * 0.10), rect.width() * 0.36, egui::Color32::from_white_alpha(11));
        cp.circle_filled(egui::Pos2::new(rect.left() - rect.width() * 0.06, rect.top() + rect.height() * 0.98), rect.width() * 0.32, egui::Color32::from_white_alpha(8));
        cp.circle_filled(egui::Pos2::new(rect.left() + rect.width() * 0.88, rect.top() + rect.height() * 0.62), 110.0, egui::Color32::from_rgba_unmultiplied(32, 181, 138, 40));
    }

    fn login_circle_icon(&mut self, ui: &mut egui::Ui, name: &str) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
        let painter = ui.painter().clone();
        painter.circle_filled(rect.center(), 13.0, egui::Color32::from_white_alpha(30));
        if let Some(tex) = self.icons.texture(ui.ctx(), name, egui::Color32::from_rgb(0xB8, 0xF2, 0xDE), 18) {
            let icon_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(18.0, 18.0));
            ui.put(icon_rect, egui::Image::new((tex.id(), egui::vec2(18.0, 18.0))));
        }
    }

    fn draw_login(&mut self, ui: &mut egui::Ui) {
        let t = self.tokens(ui.ctx());
        let avail_w = ui.available_width();
        let avail_h = ui.available_height();
        let hero_w = avail_w * 0.58;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            // hero (58%)
            let (hero_rect, _) = ui.allocate_exact_size(egui::vec2(hero_w, avail_h), egui::Sense::hover());
            let painter = ui.painter().clone();
            self.hero_gradient(&painter, hero_rect, &t);
            let mut hero_ui = ui.new_child(egui::UiBuilder::new().max_rect(hero_rect).layout(egui::Layout::top_down(egui::Align::Min)));
            {
                let ui = &mut hero_ui;
                ui.add_space(48.0);
                ui.horizontal(|ui| {
                    ui.add_space(56.0);
                    egui::Frame::new().fill(egui::Color32::from_white_alpha(245)).corner_radius(egui::CornerRadius::same(22)).inner_margin(egui::Margin::same(11)).show(ui, |ui| {
                        if let Some(tex) = self.icons.logo(ui.ctx()) {
                            ui.add(egui::Image::new((tex.id(), egui::vec2(64.0, 64.0))));
                        }
                    });
                });
                ui.add_space(24.0);
                ui.horizontal(|ui| {
                    ui.add_space(56.0);
                    ui.label(egui::RichText::new("Apotek Pahala").size(38.0).strong().color(egui::Color32::WHITE));
                });
                ui.horizontal(|ui| {
                    ui.add_space(56.0);
                    ui.label(egui::RichText::new("Pharmacy Intelligence").size(15.0).color(egui::Color32::from_white_alpha(168)));
                });
                ui.add_space(22.0);
                ui.horizontal(|ui| {
                    ui.add_space(56.0);
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(hero_w - 108.0, 1.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, egui::CornerRadius::ZERO, egui::Color32::from_white_alpha(41));
                });
                ui.add_space(20.0);
                ui.horizontal(|ui| {
                    ui.add_space(56.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Keputusan persediaan yang lebih tepat,").size(18.0).strong().color(egui::Color32::from_white_alpha(230)));
                        ui.label(egui::RichText::new("berbasis permintaan historis dan cuaca.").size(18.0).strong().color(egui::Color32::from_white_alpha(230)));
                    });
                });
                ui.add_space(22.0);
                for (icon_name, text) in [
                    ("brain", "Prediksi permintaan otomatis (Random Forest, Decision Tree, Linear Regression)"),
                    ("cloud-rain", "Integrasi permintaan historis dan faktor cuaca"),
                    ("clipboard-check", "Rekomendasi pengadaan yang transparan dan dapat diaudit"),
                ] {
                    ui.horizontal(|ui| {
                        ui.add_space(56.0);
                        self.login_circle_icon(ui, icon_name);
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(text).size(13.0).color(egui::Color32::from_white_alpha(199)));
                    });
                    ui.add_space(9.0);
                }
                let remaining = ui.available_height();
                if remaining > 120.0 {
                    ui.add_space(remaining - 110.0);
                }
                ui.horizontal(|ui| {
                    ui.add_space(56.0);
                    egui::Frame::new().fill(egui::Color32::from_white_alpha(23)).stroke(egui::Stroke::new(1.0, egui::Color32::from_white_alpha(33))).corner_radius(egui::CornerRadius::same(13)).inner_margin(egui::Margin::same(13)).show(ui, |ui| {
                        ui.set_width(hero_w - 108.0);
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("DATA AKTUAL APOTEK PAHALA").size(11.0).strong().color(egui::Color32::from_rgb(0x8F, 0xE3, 0xC8)));
                            ui.add_space(3.0);
                            ui.label(egui::RichText::new("Data stok opname dan pembelian Apotek Pahala 2022\u{2013}2026. Permintaan merupakan estimasi, bukan transaksi kasir; hasil prediksi tetap perlu ditinjau apoteker.").size(12.0).color(egui::Color32::from_white_alpha(173)));
                        });
                    });
                });
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    ui.add_space(56.0);
                    ui.label(egui::RichText::new("\u{a9} 2026 Apotek Pahala \u{b7} Capstone Project").size(10.0).color(egui::Color32::from_white_alpha(102)));
                });
            }
            // right panel
            let right_w = avail_w - hero_w;
            crate::widgets::fixed_cell(ui, egui::vec2(right_w, avail_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.add_space(34.0);
                let card_w = 430.0f32.min((right_w - 112.0).max(280.0));
                let left_pad = ((right_w - card_w) / 2.0).max(0.0);
                ui.horizontal(|ui| {
                    ui.add_space(left_pad);
                    egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(18)).shadow(egui::Shadow { offset: [0, 6], blur: 24, spread: 0, color: t.shadow.gamma_multiply(0.12) }).show(ui, |ui| {
                        ui.set_width(card_w);
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Selamat datang kembali").size(26.0).strong().color(t.text));
                            ui.label(egui::RichText::new("Masuk untuk memantau permintaan, stok, dan prakiraan kebutuhan apotek.").size(14.0).color(t.muted));
                            ui.add_space(22.0);
                            ui.label(egui::RichText::new("Nama pengguna").size(14.0).strong().color(t.text));
                            ui.add_space(5.0);
                            Self::login_input(&mut self.icons, ui, &t, "user-round", "Masukkan nama pengguna", &mut self.username);
                            ui.add_space(13.0);
                            ui.label(egui::RichText::new("Password").size(14.0).strong().color(t.text));
                            ui.add_space(5.0);
                            self.login_password_input(ui, &t);
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut self.remember, "Ingat sesi saya");
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.add(egui::Button::new(egui::RichText::new("Pengaturan server").size(11.0).color(t.primary)).frame(false)).clicked() {
                                        self.server_url_input = self.base_url.clone();
                                        self.show_server_dialog = true;
                                    }
                                });
                            });
                            if !self.error.is_empty() {
                                ui.add_space(6.0);
                                self.banner(ui, &t, &self.error.clone(), "danger");
                            }
                            ui.add_space(10.0);
                            let loading = false;
                            let btn = egui::Button::new(egui::RichText::new(if loading { "Memproses..." } else { "\u{2192} Masuk ke Aplikasi" }).color(egui::Color32::WHITE).strong())
                                .fill(t.primary)
                                .stroke(egui::Stroke::new(1.0, t.primary))
                                .corner_radius(egui::CornerRadius::same(9))
                                .min_size(egui::vec2(card_w, 44.0));
                            if ui.add(btn).clicked() {
                                self.do_login();
                            }
                            ui.add_space(19.0);
                            ui.horizontal(|ui| {
                                let lw = (card_w - 130.0) / 2.0;
                                let (r1, _) = ui.allocate_exact_size(egui::vec2(lw.max(10.0), 1.0), egui::Sense::hover());
                                ui.painter().rect_filled(r1, egui::CornerRadius::ZERO, t.border);
                                ui.label(egui::RichText::new("AKUN BAWAAN").size(11.0).strong().color(t.muted_light));
                                let (r2, _) = ui.allocate_exact_size(egui::vec2(lw.max(10.0), 1.0), egui::Sense::hover());
                                ui.painter().rect_filled(r2, egui::CornerRadius::ZERO, t.border);
                            });
                            ui.add_space(11.0);
                            ui.horizontal(|ui| {
                                let bw = (card_w - 8.0) / 2.0;
                                if ui.add_sized([bw, 38.0], egui::Button::new(egui::RichText::new("Isi Admin").color(t.text)).fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(9))).clicked() {
                                    self.username = "admin".to_string();
                                    self.password = "admin123".to_string();
                                }
                                if ui.add_sized([bw, 38.0], egui::Button::new(egui::RichText::new("Isi Petugas").color(t.text)).fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(9))).clicked() {
                                    self.username = "petugas".to_string();
                                    self.password = "petugas123".to_string();
                                }
                            });
                            ui.add_space(6.0);
                            ui.vertical_centered(|ui| {
                                ui.label(egui::RichText::new("Ganti kata sandi bawaan setelah login pertama").size(11.0).color(t.muted_light));
                            });
                        });
                    });
                });
                let rem = ui.available_height();
                if rem > 30.0 {
                    ui.add_space(rem - 24.0);
                }
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    let tone_color = match self.status_tone.as_str() {
                        "success" => t.success,
                        "danger" => t.danger,
                        _ => t.warning,
                    };
                    ui.label(egui::RichText::new("\u{25CF}").size(8.0).color(tone_color));
                    ui.label(egui::RichText::new(self.status_text.clone()).size(11.0).color(t.muted_light));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new("v1.0.0").size(11.0).color(t.muted_light));
                        ui.add_space(8.0);
                        if ui.add(egui::Button::new(egui::RichText::new(self.retry_text.clone()).size(11.0).color(t.primary)).frame(false)).clicked() {
                            self.check_health();
                        }
                    });
                });
            });
        });
    }

    fn login_input(store: &mut icons::IconStore, ui: &mut egui::Ui, t: &theme::Tokens, icon_name: &str, placeholder: &str, value: &mut String) {
        egui::Frame::new().fill(t.input_bg).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(9)).inner_margin(egui::Margin::symmetric(10, 10)).show(ui, |ui| {
            ui.horizontal(|ui| {
                store.show(ui, icon_name, t.muted, 16.0);
                ui.add(egui::TextEdit::singleline(value).hint_text(placeholder).frame(egui::Frame::NONE).text_color(t.text).desired_width(f32::INFINITY));
            });
        });
    }

    fn login_password_input(&mut self, ui: &mut egui::Ui, t: &theme::Tokens) {
        let mut pw = self.password.clone();
        egui::Frame::new().fill(t.input_bg).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(9)).inner_margin(egui::Margin::symmetric(10, 10)).show(ui, |ui| {
            ui.horizontal(|ui| {
                self.icons.show(ui, "lock-keyhole", t.muted, 16.0);
                let resp = ui.add(egui::TextEdit::singleline(&mut pw).hint_text("Masukkan password").password(!self.show_password).frame(egui::Frame::NONE).text_color(t.text).desired_width(f32::INFINITY - 34.0));
                if resp.changed() {
                    self.password = pw.clone();
                }
                if ui.add(egui::Button::new("").frame(false)).clicked() {
                    self.show_password = !self.show_password;
                }
                let eye = if self.show_password { "eye-off" } else { "eye" };
                self.icons.show(ui, eye, t.muted, 16.0);
            });
        });
        if pw != self.password {
            self.password = pw;
        }
    }

    fn banner(&mut self, ui: &mut egui::Ui, t: &theme::Tokens, text: &str, tone: &str) {
        let (bg, fg, icon_name) = match tone {
            "danger" => (t.danger_bg, t.danger_text, "circle-alert"),
            "success" => (t.success_bg, t.success, "circle-check"),
            "warning" => (t.warning_bg, t.warning_text, "triangle-alert"),
            _ => (t.info_bg, t.info_text, "info"),
        };
        egui::Frame::new().fill(bg).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::same(11)).show(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::icon_box(ui, &mut self.icons, t, icon_name, fg, bg, 31.0, 15.0);
                ui.add_space(4.0);
                ui.add(egui::Label::new(egui::RichText::new(text.to_string()).size(13.0).color(fg)).wrap_mode(egui::TextWrapMode::Wrap));
            });
        });
    }
}

// ---------- dashboard ----------

impl DesktopApp {
    fn dashboard_page(&mut self, ui: &mut egui::Ui) {
        let t = self.tokens(ui.ctx());
        if !self.dash_notice.is_empty() {
            let tone = self.dash_notice_tone.clone();
            self.banner(ui, &t, &self.dash_notice.clone(), &tone);
            ui.add_space(4.0);
        }
        let kpis = self.overview.get("kpis").cloned().unwrap_or(Value::Null);
        let avail_w = ui.available_width();
        let gap = 14.0;
        let card_w = (avail_w - gap * 3.0) / 4.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
            let rev = kpis.get("revenue").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let dem = kpis.get("demand").and_then(|v| v.as_i64()).unwrap_or(0);
            let pri = kpis.get("priority_count").and_then(|v| v.as_i64()).unwrap_or(0);
            let acc = kpis.get("accuracy").cloned().unwrap_or(Value::Null);
            let wape = kpis.get("wape").cloned().unwrap_or(Value::Null);
            let rev_delta = kpis.get("revenue_delta").and_then(|v| v.as_f64());
            let dem_delta = kpis.get("demand_delta").and_then(|v| v.as_f64());
            let mut render_kpi = |ui: &mut egui::Ui, label: &str, icon: &str, tone: &str, value: String, hint: String, delta: Option<f64>| {
                crate::widgets::fixed_cell(ui, egui::vec2(card_w, 132.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    widgets::kpi_card(ui, &mut self.icons, &t, label, icon, tone, &value, &hint, delta);
                });
            };
            render_kpi(ui, "Estimasi Nilai Permintaan", "wallet", "accent", widgets::compact_rupiah_id(rev), "vs periode sebelumnya".to_string(), rev_delta);
            render_kpi(ui, "Total Permintaan", "pill", "info", format!("{} unit", widgets::fmt_int_dots(dem)), "vs periode sebelumnya".to_string(), dem_delta);
            render_kpi(ui, "Obat Prioritas", "triangle-alert", "warning", format!("{} obat", widgets::fmt_int_dots(pri)), "Perlu perhatian khusus".to_string(), None);
            let wape_count = kpis.get("wape_medicine_count").and_then(|v| v.as_i64()).unwrap_or(0);
            render_kpi(ui, "Akurasi Prediksi", "target", "purple", widgets::percent_id(&acc, 2), format!("WAPE {}", widgets::percent_id(&wape, 2)), None);
            let _ = wape_count;
        });
        ui.add_space(4.0);
        // middle row: chart (3fr) + prediction summary (2fr)
        let avail_w = ui.available_width();
        let chart_w = (avail_w - 14.0) * 0.6;
        let pred_w = (avail_w - 14.0) * 0.4;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(14.0, 0.0);
            crate::widgets::fixed_cell(ui, egui::vec2(chart_w, 360.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                widgets::card_frame(&t, 17).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            widgets::section_header(ui, &mut self.icons, &t, "Tren & Prediksi", "Data aktual vs hasil backtest model.", Some("chart-column"));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mut sel = self.weeks;
                            if widgets::segmented_i64(ui, &t, &[(52, "1 Thn"), (12, "12 Mgg"), (4, "4 Mgg")], &mut sel) {
                                self.weeks = sel;
                                self.custom_start.clear();
                                self.custom_end.clear();
                                self.load_dashboard();
                            }
                        });
                    });
                    ui.add_space(6.0);
                    let labels: Vec<String> = self.trend_rows.iter().map(|r| short_trend_label(r.get("week").and_then(|v| v.as_str()).unwrap_or(""))).collect();
                    let actual: Vec<f64> = self.trend_rows.iter().map(|r| r.get("actual").and_then(|v| v.as_f64()).unwrap_or(0.0)).collect();
                    let predicted: Vec<f64> = self.trend_rows.iter().map(|r| r.get("predicted").and_then(|v| v.as_f64()).unwrap_or(f64::NAN)).collect();
                    charts::trend_chart(ui, &t, &labels, &actual, &predicted, 285.0);
                });
            });
            crate::widgets::fixed_cell(ui, egui::vec2(pred_w, 360.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                widgets::card_frame(&t, 17).show(ui, |ui| {
                    widgets::section_header(ui, &mut self.icons, &t, "Ringkasan Prediksi", "Prakiraan empat pekan ke depan.", Some("calendar-days"));
                    ui.add_space(4.0);
                    let summary = self.overview.get("prediction_summary").cloned().unwrap_or(Value::Null);
                    let weeks = summary.get("weeks").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                    let unit_label = self.top_rows.first().and_then(|r| r.get("unit")).and_then(|v| v.as_str()).unwrap_or("unit").to_string();
                    for (i, wk) in weeks.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(wk.get("label").and_then(|v| v.as_str()).unwrap_or("").to_string()).color(t.muted));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let val = wk.get("value").and_then(|v| v.as_i64()).unwrap_or(0);
                                ui.label(egui::RichText::new(format!("{} {unit_label}", widgets::fmt_int_dots(val))).size(17.0).strong().color(t.text));
                            });
                        });
                        if i + 1 < weeks.len() {
                            ui.separator();
                        }
                    }
                    ui.add_space(8.0);
                    let insight = summary.get("insight").and_then(|v| v.as_str()).unwrap_or("Menunggu data prediksi...");
                    let level = summary.get("insight_level").and_then(|v| v.as_str()).unwrap_or("info");
                    let (bg, fg, icon_name) = match level {
                        "success" => (t.success_bg, t.success, "sparkles"),
                        "warning" => (t.warning_bg, t.warning_text, "triangle-alert"),
                        "danger" => (t.danger_bg, t.danger_text, "circle-alert"),
                        _ => (t.info_bg, t.info_text, "info"),
                    };
                    egui::Frame::new().fill(bg).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::same(11)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            widgets::icon_box(ui, &mut self.icons, &t, icon_name, fg, bg, 31.0, 15.0);
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(insight.to_string()).size(12.0).color(fg));
                        });
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let total = summary.get("total").and_then(|v| v.as_i64()).unwrap_or(0);
                        let horizon = summary.get("horizon").and_then(|v| v.as_i64()).unwrap_or(4);
                        ui.label(egui::RichText::new(format!("Total {horizon} pekan \u{b7} {} {unit_label}", widgets::fmt_int_dots(total))).size(12.0).color(t.muted_light));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::new(egui::RichText::new("Lihat detail  \u{2192}").size(12.0).color(t.primary)).frame(false)).clicked() {
                                self.navigate(1);
                            }
                        });
                    });
                });
            });
        });
        ui.add_space(4.0);
        // bottom row: top medicines (3fr) + stock (2fr)
        let avail_w = ui.available_width();
        let top_w = (avail_w - 14.0) * 0.6;
        let stock_w = (avail_w - 14.0) * 0.4;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(14.0, 0.0);
            crate::widgets::fixed_cell(ui, egui::vec2(top_w, 300.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                widgets::card_frame(&t, 17).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        widgets::section_header(ui, &mut self.icons, &t, "Obat dengan Permintaan Tertinggi", "Berdasarkan penjualan aktual pada periode aktif.", Some("chart-column"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::new(egui::RichText::new("Lihat semua  \u{2192}").size(12.0).color(t.primary)).frame(false)).clicked() {
                                self.navigate(2);
                            }
                        });
                    });
                    ui.add_space(4.0);
                    // header
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                        let cols: Vec<(&str, f32)> = vec![("Nama Obat", top_w - 96.0 - 76.0 - 88.0 - 32.0), ("Permintaan", 96.0), ("Prediksi", 76.0), ("Tren", 88.0)];
                        for (h, w) in &cols {
                            crate::widgets::fixed_cell(ui, egui::vec2(*w, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(*h).size(12.0).strong().color(t.muted));
                            });
                        }
                    });
                    ui.separator();
                    if self.top_rows.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.add_space(20.0);
                            ui.label(egui::RichText::new("Belum ada data permintaan pada periode ini.").color(t.muted));
                        });
                    }
                    for item in self.top_rows.clone() {
                        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("-").to_string();
                        let unit = item.get("unit").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let sold = item.get("sold").and_then(|v| v.as_i64()).unwrap_or(0);
                        let predicted = item.get("predicted").and_then(|v| v.as_i64()).unwrap_or(0);
                        let spark: Vec<f64> = item.get("sparkline").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default();
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                            let name_w = top_w - 96.0 - 76.0 - 88.0 - 32.0;
                            crate::widgets::fixed_cell(ui, egui::vec2(name_w, 44.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.label(egui::RichText::new(name.clone()).size(13.0).strong().color(t.text));
                                ui.label(egui::RichText::new(unit.clone()).size(12.0).color(t.muted_light));
                            });
                            crate::widgets::fixed_cell(ui, egui::vec2(96.0, 44.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(widgets::fmt_int_dots(sold)).size(13.0).color(t.text_soft));
                            });
                            crate::widgets::fixed_cell(ui, egui::vec2(76.0, 44.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(widgets::fmt_int_dots(predicted)).size(13.0).strong().color(t.primary));
                            });
                            crate::widgets::fixed_cell(ui, egui::vec2(88.0, 44.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                charts::sparkline(ui, &t, &spark, 24.0, t.primary);
                            });
                        });
                        ui.separator();
                    }
                });
            });
            crate::widgets::fixed_cell(ui, egui::vec2(stock_w, 300.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                widgets::card_frame(&t, 17).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        widgets::section_header(ui, &mut self.icons, &t, "Status Persediaan", "Ringkasan status stok seluruh obat aktif.", Some("boxes"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::new(egui::RichText::new("Lihat Detail  \u{2192}").size(12.0).color(t.primary)).frame(false)).clicked() {
                                self.navigate(4);
                            }
                        });
                    });
                    ui.add_space(8.0);
                    let stock = self.overview.get("stock").cloned().unwrap_or(Value::Null);
                    let rows = vec![
                        ("Aman".to_string(), stock.get("aman").and_then(|v| v.as_i64()).unwrap_or(0), t.success, stock.get("percent_aman").and_then(|v| v.as_f64()).unwrap_or(0.0) / 100.0, format!("{}%", widgets::fmt_number_id(stock.get("percent_aman").and_then(|v| v.as_f64()).unwrap_or(0.0), 1))),
                        ("Perlu perhatian".to_string(), stock.get("perlu_perhatian").and_then(|v| v.as_i64()).unwrap_or(0), t.warning, stock.get("percent_perhatian").and_then(|v| v.as_f64()).unwrap_or(0.0) / 100.0, format!("{}%", widgets::fmt_number_id(stock.get("percent_perhatian").and_then(|v| v.as_f64()).unwrap_or(0.0), 1))),
                        ("Kritis".to_string(), stock.get("kritis").and_then(|v| v.as_i64()).unwrap_or(0), t.danger, stock.get("percent_kritis").and_then(|v| v.as_f64()).unwrap_or(0.0) / 100.0, format!("{}%", widgets::fmt_number_id(stock.get("percent_kritis").and_then(|v| v.as_f64()).unwrap_or(0.0), 1))),
                    ];
                    for (label, count, color, frac, pct) in &rows {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(label.clone()).size(13.0).color(t.text_soft));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new(pct.clone()).size(12.0).color(t.muted));
                                ui.label(egui::RichText::new(count.to_string()).size(13.0).strong().color(t.text));
                            });
                        });
                        let avail = ui.available_width();
                        let (track, _) = ui.allocate_exact_size(egui::vec2(avail, 9.0), egui::Sense::hover());
                        ui.painter().rect_filled(track, egui::CornerRadius::same(4), t.track);
                        let fw = avail * (*frac as f32).clamp(0.0, 1.0);
                        if fw > 0.0 {
                            let fr = egui::Rect::from_min_size(track.min, egui::vec2(fw, track.height()));
                            ui.painter().rect_filled(fr, egui::CornerRadius::same(4), *color);
                        }
                        ui.add_space(8.0);
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let total = stock.get("total").and_then(|v| v.as_i64()).unwrap_or(0);
                        ui.label(egui::RichText::new(format!("{total} obat aktif dipantau")).size(12.0).color(t.muted_light));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new(self.period_text.clone()).size(12.0).color(t.muted_light));
                        });
                    });
                });
            });
        });
        ui.add_space(4.0);
        // activities card
        widgets::card_frame(&t, 17).show(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::section_header(ui, &mut self.icons, &t, "Aktivitas Terbaru", "Jejak audit perubahan data dan proses sistem.", Some("activity"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(egui::RichText::new("Lihat semua  \u{2192}").size(12.0).color(t.primary)).frame(false)).clicked() {
                        self.dialog = Some(pages::Dialog::Activities(pages::ActivitiesForm::default()));
                    }
                });
            });
            ui.add_space(6.0);
            if self.activities.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(16.0);
                    ui.label(egui::RichText::new("Belum ada aktivitas tercatat.").color(t.muted));
                    ui.add_space(16.0);
                });
            } else {
                let acts: Vec<Value> = self.activities.iter().take(6).cloned().collect();
                ui.columns(2, |cols| {
                    for (idx, item) in acts.iter().enumerate() {
                        let col = if idx < 3 { 0 } else { 1 };
                        let local_i = idx % 3;
                        let _ = local_i;
                        let ui = &mut cols[col];
                        let (icon_name, fg_role, bg_role) = activity_icon(item.get("type").and_then(|v| v.as_str()).unwrap_or(""));
                        let (fg, bg) = activity_colors(&t, fg_role, bg_role);
                        ui.horizontal(|ui| {
                            widgets::icon_box(ui, &mut self.icons, &t, icon_name, fg, bg, 32.0, 15.0);
                            ui.add_space(4.0);
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new(item.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string()).size(12.0).color(t.text));
                                ui.label(egui::RichText::new(format!("{} \u{b7} {}", item.get("user").and_then(|v| v.as_str()).unwrap_or("Sistem"), widgets::relative_time_id(item.get("created_at").and_then(|v| v.as_str()).unwrap_or("")))).size(12.0).color(t.muted_light));
                            });
                        });
                        ui.add_space(8.0);
                    }
                });
            }
        });
    }
}

pub fn short_trend_label(s: &str) -> String {
    // API labels arrive as "04 Dec" (%d %b); convert month abbrev to Indonesian.
    // Full ISO dates fall back to the short ID formatter.
    if s.len() == 10 && s.as_bytes().get(4) == Some(&b'-') {
        return crate::pages::fmt_date_short(s);
    }
    let mon = match s.rsplit(' ').next().unwrap_or("") {
        "Jan" => "Jan", "Feb" => "Feb", "Mar" => "Mar", "Apr" => "Apr",
        "May" => "Mei", "Jun" => "Jun", "Jul" => "Jul", "Aug" => "Agu",
        "Sep" => "Sep", "Oct" => "Okt", "Nov" => "Nov", "Dec" => "Des",
        other => return s.to_string(),
    };
    let day = s.split(' ').next().unwrap_or(s);
    format!("{day} {mon}")
}

pub fn activity_icon(activity_type: &str) -> (&'static str, &'static str, &'static str) {
    match activity_type {
        "sale" => ("shopping-bag", "primary", "primary_soft"),
        "stock" => ("boxes", "warning_text", "warning_bg"),
        "prediction" => ("trending-up", "info_text", "info_bg"),
        "training" => ("cpu", "purple", "purple_bg"),
        "procurement" => ("clipboard-list", "success", "success_bg"),
        "login" => ("user-round", "info_text", "info_bg"),
        "logout" => ("log-out", "muted", "surface_alt"),
        "import" => ("upload", "info_text", "info_bg"),
        "backup" => ("database-backup", "success", "success_bg"),
        "medicine" => ("pill", "primary", "primary_soft"),
        "settings" => ("settings", "muted", "surface_alt"),
        "weather" => ("cloud-rain", "info_text", "info_bg"),
        "account" | "user" => ("user-round", "primary", "primary_soft"),
        _ => ("activity", "muted", "surface_alt"),
    }
}

fn activity_colors(t: &theme::Tokens, fg_role: &str, bg_role: &str) -> (egui::Color32, egui::Color32) {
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

// ---------- overlays & App ----------

impl DesktopApp {
    fn render_toast(&mut self, ctx: &egui::Context) {
        let Some((msg, tone, at)) = self.toast.clone() else { return };
        if at.elapsed() > Duration::from_secs(4) {
            self.toast = None;
            return;
        }
        let t = self.tokens(ctx);
        let (bg, fg, icon_name) = match tone.as_str() {
            "danger" => (t.danger_bg, t.danger_text, "circle-alert"),
            "warning" => (t.warning_bg, t.warning_text, "triangle-alert"),
            "info" => (t.info_bg, t.info_text, "info"),
            _ => (t.success_bg, t.success, "circle-check"),
        };
        egui::Area::new(egui::Id::new("toast"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-18.0, -18.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new().fill(bg).stroke(egui::Stroke::new(1.0, fg)).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::same(11)).shadow(egui::Shadow { offset: [0, 4], blur: 16, spread: 0, color: t.shadow.gamma_multiply(0.15) }).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        self.icons.show(ui, icon_name, fg, 16.0);
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(msg).size(13.0).color(fg));
                    });
                });
            });
        ctx.request_repaint_after(Duration::from_millis(200));
    }

    fn render_notifications(&mut self, ctx: &egui::Context) {
        if !self.show_notifications {
            return;
        }
        let t = self.tokens(ctx);
        let mut close = false;
        let mut mark_all = false;
        let mut mark_read_id: Option<i64> = None;
        egui::Window::new("Notifikasi")
            .collapsible(false)
            .resizable(true)
            .default_width(520.0)
            .min_width(420.0)
            .max_height(560.0)
            .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).shadow(egui::Shadow { offset: [0, 8], blur: 28, spread: 0, color: t.shadow.gamma_multiply(0.18) }).inner_margin(egui::Margin::same(16)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Notifikasi").size(17.0).strong().color(t.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::themed_button(ui, &t, "Tandai semua dibaca", widgets::BtnVariant::Ghost, 32.0) {
                            mark_all = true;
                        }
                    });
                });
                ui.add_space(8.0);
                egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    if self.notifications.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.add_space(24.0);
                            ui.label(egui::RichText::new("Tidak ada notifikasi.").color(t.muted));
                        });
                    }
                    for n in self.notifications.clone() {
                        let level = n.get("level").and_then(|v| v.as_str()).unwrap_or("info");
                        let (fg, bg, icon_name) = match level {
                            "danger" => (t.danger_text, t.danger_bg, "circle-alert"),
                            "warning" => (t.warning_text, t.warning_bg, "triangle-alert"),
                            "success" => (t.success, t.success_bg, "circle-check"),
                            _ => (t.info_text, t.info_bg, "info"),
                        };
                        let is_read = n.get("is_read").and_then(|v| v.as_bool()).unwrap_or(false);
                        egui::Frame::new().fill(t.surface_alt).corner_radius(egui::CornerRadius::same(12)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                widgets::icon_box(ui, &mut self.icons, &t, icon_name, fg, bg, 32.0, 15.0);
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new(n.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string()).size(13.0).strong().color(t.text));
                                        if !is_read {
                                            ui.label(egui::RichText::new("\u{25CF}").size(9.0).color(t.primary));
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            ui.label(egui::RichText::new(widgets::relative_time_id(n.get("created_at").and_then(|v| v.as_str()).unwrap_or(""))).size(11.0).color(t.muted_light));
                                        });
                                    });
                                    ui.label(egui::RichText::new(n.get("message").and_then(|v| v.as_str()).unwrap_or("").to_string()).size(12.0).color(t.text_soft));
                                    if !is_read {
                                        if ui.add(egui::Button::new(egui::RichText::new("Tandai dibaca").size(12.0).color(t.primary)).frame(false)).clicked() {
                                            mark_read_id = n.get("id").and_then(|v| v.as_i64());
                                        }
                                    }
                                });
                            });
                        });
                        ui.add_space(8.0);
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::themed_button(ui, &t, "Tutup", widgets::BtnVariant::Outline, 36.0) {
                            close = true;
                        }
                    });
                });
            });
        if mark_all {
            let _ = self.post_json("/api/notifications/read-all", &serde_json::json!({}));
            self.load_notifications();
            self.refresh_notifications();
            self.show_toast("Semua notifikasi ditandai dibaca.", "success");
        }
        if let Some(id) = mark_read_id {
            let _ = self.post_json(&format!("/api/notifications/{id}/read"), &serde_json::json!({}));
            self.load_notifications();
            self.refresh_notifications();
        }
        if close {
            self.show_notifications = false;
        }
    }

    fn render_user_menu(&mut self, ctx: &egui::Context) {
        if !self.user_menu_open {
            return;
        }
        let t = self.tokens(ctx);
        let screen = ctx.content_rect();
        let pos = egui::Pos2::new(screen.right() - 232.0, 146.0);
        let pressed_elsewhere = ctx.input(|i| {
            i.pointer.button_pressed(egui::PointerButton::Primary)
                && i.pointer.press_origin().map(|p| {
                    let in_menu = self.menu_rect.map(|r| r.contains(p)).unwrap_or(false);
                    let in_btn = self.user_btn_rect.map(|r| r.contains(p)).unwrap_or(false);
                    !in_menu && !in_btn
                }).unwrap_or(false)
        });
        if pressed_elsewhere {
            self.user_menu_open = false;
            return;
        }
        let mut navigate_to: Option<usize> = None;
        let mut reload_page = false;
        let mut check_health = false;
        let mut want_logout = false;
        let resp = egui::Area::new(egui::Id::new("user_menu"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(9)).shadow(egui::Shadow { offset: [0, 6], blur: 20, spread: 0, color: t.shadow.gamma_multiply(0.15) }).inner_margin(egui::Margin::same(5)).show(ui, |ui| {
                    ui.set_width(210.0);
                    ui.vertical(|ui| {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(self.user_name()).size(13.0).strong().color(t.text));
                        });
                        ui.horizontal(|ui| {
                            ui.add_space(6.0);
                            let uname = self.user.as_ref().and_then(|u| u.get("username")).and_then(|v| v.as_str()).unwrap_or("-").to_string();
                            ui.label(egui::RichText::new(format!("@{uname} \u{b7} {}", role_label(self.user.as_ref().unwrap_or(&Value::Null)))).size(11.0).color(t.muted));
                        });
                        ui.separator();
                        let mut row = |ui: &mut egui::Ui, icon_name: &str, label: &str, fg: egui::Color32| -> bool {
                            let (rect, resp) = ui.allocate_exact_size(egui::vec2(200.0, 32.0), egui::Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(rect, egui::CornerRadius::same(6), t.primary_soft);
                            }
                            if let Some(tex) = self.icons.texture(ui.ctx(), icon_name, fg, 16) {
                                let ir = egui::Rect::from_min_size(rect.min + egui::vec2(8.0, 8.0), egui::vec2(16.0, 16.0));
                                ui.put(ir, egui::Image::new((tex.id(), egui::vec2(16.0, 16.0))));
                            }
                            ui.painter().text(egui::Pos2::new(rect.left() + 32.0, rect.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(14.0), fg);
                            resp.clicked()
                        };
                        if row(ui, "user-round", "Profil & Pengaturan", t.text_soft) {
                            navigate_to = Some(7);
                        }
                        if row(ui, "refresh-cw", "Muat Ulang Halaman", t.text_soft) {
                            reload_page = true;
                        }
                        if row(ui, "activity", "Periksa Koneksi Server", t.text_soft) {
                            check_health = true;
                        }
                        ui.separator();
                        if row(ui, "log-out", "Keluar dari Aplikasi", t.danger) {
                            want_logout = true;
                        }
                        ui.add_space(4.0);
                    });
                });
            });
        self.menu_rect = Some(resp.response.rect);
        if let Some(idx) = navigate_to {
            self.user_menu_open = false;
            self.navigate(idx);
        } else if reload_page {
            self.user_menu_open = false;
            let cur = self.nav;
            self.navigate(cur);
            self.show_toast("Halaman dimuat ulang.", "info");
        } else if check_health {
            self.user_menu_open = false;
            match self.client.get(format!("{}/api/health", self.base_url)).send() {
                Ok(r) if r.status().is_success() => {
                    let v = r.json::<Value>().unwrap_or(Value::Null);
                    self.show_toast(&format!("Server terhubung \u{b7} {} obat aktif \u{b7} database {}.", v.get("medicines").and_then(|m| m.as_i64()).unwrap_or(0), v.get("database").and_then(|d| d.as_str()).unwrap_or("-")), "success");
                }
                Ok(r) => self.show_toast(&format!("Server tidak terhubung (HTTP {}).", r.status().as_u16()), "error"),
                Err(e) => self.show_toast(&format!("Server tidak terhubung: {e}"), "error"),
            }
        } else if want_logout {
            self.user_menu_open = false;
            self.confirm_logout = true;
        }
    }

    fn render_period_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_period_dialog {
            return;
        }
        let t = self.tokens(ctx);
        let mut close = false;
        let mut apply_weeks: Option<i64> = None;
        egui::Window::new("Periode Analisis")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(20)))
            .show(ctx, |ui| {
                ui.set_width(400.0);
                ui.label(egui::RichText::new("Periode Analisis").size(16.0).strong().color(t.text));
                ui.add_space(6.0);
                ui.label(egui::RichText::new("Pilih panjang periode ringkasan. Grafik menggunakan pekan permintaan terakhir yang tersedia.").size(13.0).color(t.muted));
                ui.add_space(12.0);
                let mut sel = self.period_dialog_weeks();
                if widgets::segmented_i64(ui, &t, &[(4, "4 Minggu"), (12, "12 Minggu"), (52, "52 Minggu")], &mut sel) {
                    self.period_start_input = sel.to_string();
                }
                let chosen: i64 = self.period_start_input.parse().unwrap_or(self.weeks);
                let _ = sel;
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::themed_button(ui, &t, "Terapkan", widgets::BtnVariant::Primary, 36.0) {
                            apply_weeks = Some(chosen);
                        }
                        if widgets::themed_button(ui, &t, "Batal", widgets::BtnVariant::Outline, 36.0) {
                            close = true;
                        }
                    });
                });
            });
        if let Some(w) = apply_weeks {
            self.weeks = w;
            self.custom_start.clear();
            self.custom_end.clear();
            self.period_text = format!("{w} minggu terakhir");
            self.show_period_dialog = false;
            self.load_dashboard();
            self.refresh_notifications();
        }
        if close {
            self.show_period_dialog = false;
        }
    }

    fn period_dialog_weeks(&self) -> i64 {
        self.period_start_input.parse().unwrap_or(self.weeks)
    }

    fn render_confirm_logout(&mut self, ctx: &egui::Context) {
        if !self.confirm_logout {
            return;
        }
        let t = self.tokens(ctx);
        let mut cancel = false;
        let mut confirm = false;
        egui::Window::new("")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(14)).inner_margin(egui::Margin::same(20)))
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.horizontal(|ui| {
                    widgets::icon_box(ui, &mut self.icons, &t, "circle-alert", t.danger, t.danger_bg, 44.0, 22.0);
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Keluar dari aplikasi?").size(16.0).strong().color(t.text));
                        ui.label(egui::RichText::new("Sesi akan diakhiri dan Anda perlu masuk kembali untuk menggunakan aplikasi.").size(13.0).color(t.muted));
                    });
                });
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::themed_button(ui, &t, "Ya, keluar", widgets::BtnVariant::Primary, 36.0) {
                            confirm = true;
                        }
                        if widgets::themed_button(ui, &t, "Batal", widgets::BtnVariant::Outline, 36.0) {
                            cancel = true;
                        }
                    });
                });
            });
        if cancel {
            self.confirm_logout = false;
        }
        if confirm {
            self.confirm_logout = false;
            self.do_logout();
            self.show_toast("Anda telah keluar dari aplikasi.", "warning");
        }
    }
}

impl eframe::App for DesktopApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.apply_theme(&ctx);
        let want_title = if self.token.is_some() {
            format!("Apotek Pahala \u{2014} {}", self.user_name())
        } else {
            "Apotek Pahala \u{2014} Pharmacy Intelligence".to_string()
        };
        if want_title != self.window_title_shown {
            self.window_title_shown = want_title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(want_title));
        }
        let t = self.tokens(&ctx);
        egui::Panel::top("titlebar")
            .exact_size(40.0)
            .frame(egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.border)).inner_margin(egui::Margin::symmetric(14, 5)))
            .show(ui, |ui| {
                self.draw_titlebar(ui);
            });
        if self.token.is_none() {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(t.bg)).show(ui, |ui| {
                self.draw_login(ui);
            });
            pages::render_server_dialog(self, &ctx);
            self.render_toast(&ctx);
            return;
        }
        egui::Panel::left("sidebar")
            .exact_size(286.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(t.sidebar_top).inner_margin(egui::Margin::ZERO))
            .show(ui, |ui| {
                self.draw_sidebar(ui);
            });
        egui::Panel::top("topbar")
            .exact_size(96.0)
            .frame(egui::Frame::new().fill(t.bg).inner_margin(egui::Margin::ZERO))
            .show(ui, |ui| {
                self.draw_topbar(ui);
            });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(t.bg)).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(28.0);
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 28.0).max(200.0));
                        match self.nav {
                            0 => self.dashboard_page(ui),
                            1 => pages::render_prediction(self, ui),
                            2 => pages::render_sales(self, ui),
                            3 => pages::render_weather(self, ui),
                            4 => pages::render_stock(self, ui),
                            5 => pages::render_procurement(self, ui),
                            6 => pages::render_reports(self, ui),
                            _ => pages::render_settings(self, ui),
                        }
                        ui.add_space(18.0);
                    });
                });
            });
        });
        if self.nav == 0 && self.show_period_dialog {
            self.render_period_dialog(&ctx);
        }
        self.render_notifications(&ctx);
        self.render_user_menu(&ctx);
        self.render_confirm_logout(&ctx);
        pages::render_server_dialog(self, &ctx);
        pages::render_dialog(self, &ctx);
        pages::render_activities_dialog(self, &ctx);
        self.render_toast(&ctx);
    }
}

fn main() -> eframe::Result {
    let mut app = DesktopApp::blank();
    app.ensure_server();
    app.check_health();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1600.0, 970.0])
            .with_min_inner_size([1220.0, 680.0])
            .with_title("Apotek Pahala \u{2014} Pharmacy Intelligence")
            .with_decorations(false),
        ..Default::default()
    };
    eframe::run_native(
        "Apotek Pahala",
        options,
        Box::new(move |_cc| Ok(Box::new(app))),
    )
}
