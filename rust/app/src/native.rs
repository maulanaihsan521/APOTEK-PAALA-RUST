use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Form, Json};
use rusqlite::{Connection, types::Value as SqlValue};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::auth::{self};
use crate::config;

pub(crate) fn db() -> Result<Connection, Response> {
    let conn = Connection::open(config::db_path())
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;
    let _ = conn.pragma_update(None, "foreign_keys", "ON");
    let _ = conn.pragma_update(None, "journal_mode", "WAL");
    let _ = conn.pragma_update(None, "synchronous", "NORMAL");
    let _ = conn.busy_timeout(std::time::Duration::from_secs(30));
    Ok(conn)
}

pub fn err(status: StatusCode, detail: &str) -> Response {
    (status, Json(json!({"detail": detail}))).into_response()
}

fn now_stamp() -> String {
    chrono::Utc::now()
        .naive_utc()
        .format("%Y-%m-%d %H:%M:%S%.6f")
        .to_string()
}

pub async fn health() -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(_) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"status": "error", "detail": "database tidak dapat dibuka"})),
            )
                .into_response();
        }
    };
    let check = conn.query_row("SELECT 1", [], |r| r.get::<_, i64>(0));
    let count = conn.query_row("SELECT COUNT(*) FROM medicines", [], |r| r.get::<_, i64>(0));
    match (check, count) {
        (Ok(_), Ok(medicines)) => Json(json!({
            "status": "ok",
            "app": "Apotek Pahala",
            "version": "1.0.0",
            "database": "connected",
            "medicines": medicines,
        }))
        .into_response(),
        (_, Err(e)) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"status": "error", "detail": e.to_string()})),
        )
            .into_response(),
        (Err(e), _) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"status": "error", "detail": e.to_string()})),
        )
            .into_response(),
    }
}

pub fn app_info_json() -> Value {
    json!({
        "name": "Apotek Pahala",
        "subtitle": "Pharmacy Intelligence",
        "tagline": "Solusi Analitik untuk Persediaan Obat yang Lebih Tepat",
        "version": "1.0.0",
        "year": "2026",
        "developer": "Tim Capstone Design - Sistem Informasi, Universitas Telkom",
        "technology": [
            "Python", "FastAPI", "SQLAlchemy", "SQLite",
            "Qt (PySide) desktop", "React + TypeScript + Tailwind (mobile web)",
            "scikit-learn (Random Forest, Decision Tree, Linear Regression)", "Recharts", "ReportLab", "OpenPyXL",
        ],
        "roles": ["Admin", "Petugas"],
        "modules": [
            "Ringkasan Dashboard", "Prediksi Permintaan", "Data Penjualan", "Data Cuaca",
            "Manajemen Stok", "Rekomendasi Pengadaan", "Laporan", "Pengaturan",
        ]
    })
}

pub async fn app_info() -> Json<Value> {
    Json(app_info_json())
}

#[derive(Deserialize)]
pub struct LoginForm {
    pub username: String,
    pub password: String,
}

pub async fn login(Form(form): Form<LoginForm>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let username = form.username.trim().to_string();
    let login_err = || {
        let mut resp = err(
            StatusCode::UNAUTHORIZED,
            "Nama pengguna atau password salah.",
        );
        resp.headers_mut().insert(
            axum::http::header::WWW_AUTHENTICATE,
            axum::http::HeaderValue::from_static("Bearer"),
        );
        resp
    };
    let Some(user) = auth::load_user(&conn, &username) else {
        return login_err();
    };
    if !auth::verify_password(&form.password, &user.password_hash) {
        return login_err();
    }
    if !user.is_active {
        return err(
            StatusCode::FORBIDDEN,
            "Akun Anda dinonaktifkan. Hubungi Admin.",
        );
    }
    let stamp = now_stamp();
    let _ = conn.execute(
        "UPDATE users SET last_login = ?1 WHERE id = ?2",
        rusqlite::params![stamp, user.id],
    );
    let _ = conn.execute(
        "INSERT INTO activity_logs (user_id, activity_type, object_type, object_id, description, created_at) VALUES (?1, 'login', 'user', ?2, ?3, ?4)",
        rusqlite::params![user.id, user.id, format!("{} masuk ke aplikasi.", user.full_name), stamp],
    );
    let role = if user.role.is_empty() {
        "petugas".to_string()
    } else {
        user.role.clone()
    };
    let token = auth::create_token(&user.username, &role);
    Json(json!({
        "access_token": token,
        "token_type": "bearer",
        "user": auth::user_payload(&user),
    }))
    .into_response()
}

pub async fn me(headers: HeaderMap) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    match auth::authenticate(&headers, &conn) {
        Ok(user) => Json(auth::user_payload(&user)).into_response(),
        Err(resp) => resp,
    }
}

fn stock_status(physical: f64, min_stock: f64) -> &'static str {
    if physical <= min_stock {
        "kritis"
    } else if physical < min_stock * 1.5 {
        "perlu_perhatian"
    } else {
        "aman"
    }
}

pub(crate) const MED_SELECT: &str = "SELECT m.id, m.code, m.name, m.category, m.unit, m.price, \
    m.min_stock, m.safety_stock, m.lead_time_days, m.purchase_unit, \
    m.is_priority, m.is_demo, m.is_active, i.system_stock, i.physical_stock, i.last_opname_date \
    FROM medicines m LEFT JOIN inventory i ON i.medicine_id = m.id";

pub(crate) fn med_row(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let physical: i64 = row.get::<_, Option<i64>>(14)?.unwrap_or(0);
    let system: i64 = row.get::<_, Option<i64>>(13)?.unwrap_or(0);
    let min_stock: i64 = row.get(6)?;
    Ok(json!({
        "id": row.get::<_, i64>(0)?,
        "code": row.get::<_, String>(1)?,
        "name": row.get::<_, String>(2)?,
        "category": row.get::<_, String>(3)?,
        "unit": row.get::<_, String>(4)?,
        "price": row.get::<_, f64>(5)?,
        "min_stock": min_stock,
        "safety_stock": row.get::<_, i64>(7)?,
        "lead_time_days": row.get::<_, i64>(8)?,
        "purchase_unit": row.get::<_, String>(9)?,
        "is_priority": row.get::<_, i64>(10)? != 0,
        "is_demo": row.get::<_, i64>(11)? != 0,
        "is_active": row.get::<_, i64>(12)? != 0,
        "system_stock": system,
        "physical_stock": physical,
        "difference": physical - system,
        "stock_status": stock_status(physical as f64, min_stock as f64),
        "last_opname_date": row.get::<_, Option<String>>(15)?,
    }))
}

#[derive(Deserialize)]
pub struct MedicineListParams {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub category: String,
    #[serde(default, rename = "status")]
    pub status_filter: String,
    #[serde(default)]
    pub include_inactive: bool,
}

pub async fn list_medicines(headers: HeaderMap, Query(p): Query<MedicineListParams>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(resp) = auth::authenticate(&headers, &conn) {
        return resp;
    }
    let mut conds: Vec<String> = Vec::new();
    let mut vals: Vec<SqlValue> = Vec::new();
    if !p.include_inactive {
        conds.push("m.is_active = 1".to_string());
    }
    let term = p.q.trim().to_string();
    if !term.is_empty() {
        conds.push("(m.name LIKE ? OR m.code LIKE ?)".to_string());
        vals.push(SqlValue::Text(format!("%{term}%")));
        vals.push(SqlValue::Text(format!("%{term}%")));
    }
    if !p.category.is_empty() {
        conds.push("m.category = ?".to_string());
        vals.push(SqlValue::Text(p.category.clone()));
    }
    let mut sql = MED_SELECT.to_string();
    if !conds.is_empty() {
        sql.push_str(" WHERE ");
        sql.push_str(&conds.join(" AND "));
    }
    sql.push_str(" ORDER BY m.name");
    let mut stmt = match conn.prepare(&sql) {
        Ok(s) => s,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let rows = stmt.query_map(rusqlite::params_from_iter(vals.iter()), med_row);
    let mut out: Vec<Value> = Vec::new();
    match rows {
        Ok(mut rows) => {
            for r in rows.by_ref() {
                match r {
                    Ok(v) => out.push(v),
                    Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
                }
            }
        }
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
    if !p.status_filter.is_empty() {
        out.retain(|v| {
            v.get("stock_status").and_then(|s| s.as_str()) == Some(p.status_filter.as_str())
        });
    }
    Json(Value::Array(out)).into_response()
}

pub async fn categories(headers: HeaderMap) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(resp) = auth::authenticate(&headers, &conn) {
        return resp;
    }
    let mut stmt = match conn.prepare("SELECT DISTINCT category FROM medicines ORDER BY category") {
        Ok(s) => s,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let rows = stmt.query_map([], |r| r.get::<_, Option<String>>(0));
    let mut out: Vec<Value> = Vec::new();
    if let Ok(mut rows) = rows {
        for v in rows.by_ref().flatten().flatten() {
            if !v.is_empty() {
                out.push(Value::String(v));
            }
        }
    }
    Json(Value::Array(out)).into_response()
}

pub async fn get_medicine(headers: HeaderMap, Path(id): Path<i64>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(resp) = auth::authenticate(&headers, &conn) {
        return resp;
    }
    let sql = format!("{MED_SELECT} WHERE m.id = ?1");
    let mut stmt = match conn.prepare(&sql) {
        Ok(s) => s,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    match stmt.query_row([id], med_row) {
        Ok(v) => Json(v).into_response(),
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            err(StatusCode::NOT_FOUND, "Obat tidak ditemukan.")
        }
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

// ---------- fallback: static files, docs, api 404 ----------

fn static_content_type(path: &str) -> &'static str {
    let lower = path.to_lowercase();
    if lower.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if lower.ends_with(".js") || lower.ends_with(".mjs") {
        "application/javascript"
    } else if lower.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if lower.ends_with(".json") {
        "application/json"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".webmanifest") {
        "application/manifest+json"
    } else if lower.ends_with(".wasm") {
        "application/wasm"
    } else if lower.ends_with(".ico") {
        "image/x-icon"
    } else if lower.ends_with(".woff2") {
        "font/woff2"
    } else if lower.ends_with(".woff") {
        "font/woff"
    } else if lower.ends_with(".txt") {
        "text/plain; charset=utf-8"
    } else {
        "application/octet-stream"
    }
}

fn serve_file(path: &std::path::Path) -> Option<Response> {
    let bytes = std::fs::read(path).ok()?;
    let (etag, lastmod) = match std::fs::metadata(path) {
        Ok(m) => {
            let secs = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let lm = chrono::DateTime::from_timestamp(secs, 0)
                .map(|d| d.format("%a, %d %b %Y %H:%M:%S GMT").to_string())
                .unwrap_or_default();
            (format!("\"{}-{}\"", m.len(), secs), lm)
        }
        Err(_) => ("\"0-0\"".to_string(), String::new()),
    };
    let ctype = static_content_type(&path.display().to_string());
    let mut resp = axum::body::Body::from(bytes).into_response();
    resp.headers_mut().insert(
        axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static(ctype),
    );
    resp.headers_mut().insert(
        axum::http::HeaderName::from_static("accept-ranges"),
        axum::http::HeaderValue::from_static("bytes"),
    );
    if let Ok(v) = axum::http::HeaderValue::from_str(&etag) {
        resp.headers_mut().insert(axum::http::header::ETAG, v);
    }
    if !lastmod.is_empty() {
        if let Ok(v) = axum::http::HeaderValue::from_str(&lastmod) {
            resp.headers_mut()
                .insert(axum::http::header::LAST_MODIFIED, v);
        }
    }
    Some(resp)
}

pub async fn fallback_handler(req: axum::extract::Request) -> Response {
    let path = req.uri().path().to_string();
    if path.starts_with("/api/") {
        return err(StatusCode::NOT_FOUND, "Not Found");
    }
    if path == "/ui" || path.starts_with("/ui/") {
        let dist_ui = config::root().join("rust").join("ui").join("dist");
        let rel = path
            .strip_prefix("/ui")
            .unwrap_or(&path)
            .trim_start_matches('/');
        let candidate = if rel.is_empty() {
            dist_ui.join("index.html")
        } else {
            dist_ui.join(rel)
        };
        if candidate.exists() {
            if let Ok(canon) = candidate.canonicalize() {
                if let Ok(dist_canon) = dist_ui.canonicalize() {
                    if !canon.starts_with(&dist_canon) {
                        return err(StatusCode::NOT_FOUND, "Not Found");
                    }
                }
            }
            if candidate.is_dir() {
                let index = candidate.join("index.html");
                if let Some(resp) = serve_file(&index) {
                    return resp;
                }
                return err(StatusCode::NOT_FOUND, "Not Found");
            }
            if let Some(resp) = serve_file(&candidate) {
                return resp;
            }
        }
        let last_segment = rel.rsplit('/').next().unwrap_or("");
        if !last_segment.contains('.') {
            if let Some(resp) = serve_file(&dist_ui.join("index.html")) {
                return resp;
            }
        }
        return err(StatusCode::NOT_FOUND, "Not Found");
    }
    let dist = config::root().join("mobile-web").join("dist");
    let rel = path.trim_start_matches('/');
    let mut candidate = dist.join(rel);
    if rel.is_empty() {
        candidate = dist.join("index.html");
    }
    // path traversal guard: canonicalize when exists and require under dist
    if candidate.exists() {
        if let Ok(canon) = candidate.canonicalize() {
            if let Ok(dist_canon) = dist.canonicalize() {
                if !canon.starts_with(&dist_canon) {
                    return err(StatusCode::NOT_FOUND, "Not Found");
                }
            }
        }
        if candidate.is_dir() {
            let index = candidate.join("index.html");
            if index.exists() {
                if let Some(resp) = serve_file(&index) {
                    return resp;
                }
            }
            return err(StatusCode::NOT_FOUND, "Not Found");
        }
        if let Some(resp) = serve_file(&candidate) {
            return resp;
        }
    }
    // SPA fallback for extensionless paths (client routes)
    let last_segment = rel.rsplit('/').next().unwrap_or("");
    if !last_segment.contains('.') {
        let index = dist.join("index.html");
        if let Some(resp) = serve_file(&index) {
            return resp;
        }
    }
    err(StatusCode::NOT_FOUND, "Not Found")
}

const ROUTE_PATHS: &[&str] = &[
    "/api/health",
    "/api/app-info",
    "/api/auth/login",
    "/api/auth/me",
    "/api/auth/change-password",
    "/api/auth/logout",
    "/api/medicines",
    "/api/medicines/categories",
    "/api/medicines/{medicine_id}",
    "/api/sales",
    "/api/sales/summary",
    "/api/sales/export",
    "/api/sales/{sale_id}",
    "/api/weather",
    "/api/weather/summary",
    "/api/weather/export",
    "/api/weather/bmkg/banjar",
    "/api/weather/{weather_id}",
    "/api/inventory",
    "/api/inventory/summary",
    "/api/inventory/movements",
    "/api/inventory/export",
    "/api/inventory/{medicine_id}/adjust",
    "/api/inventory/{medicine_id}/history",
    "/api/dashboard/overview",
    "/api/predictions/options",
    "/api/predictions/run",
    "/api/predictions/latest",
    "/api/predictions/history",
    "/api/predictions/comparison",
    "/api/predictions/evaluations/summary",
    "/api/predictions/feature-importance",
    "/api/predictions/series",
    "/api/predictions/model/status",
    "/api/predictions/train-all",
    "/api/predictions/{run_id}/export",
    "/api/procurement",
    "/api/procurement/latest",
    "/api/procurement/generate",
    "/api/procurement/{recommendation_id}",
    "/api/procurement/{recommendation_id}/approve",
    "/api/procurement/{recommendation_id}/cancel",
    "/api/procurement/{recommendation_id}/items/{item_id}",
    "/api/procurement/{recommendation_id}/export",
    "/api/reports/types",
    "/api/reports/range",
    "/api/reports/summary",
    "/api/reports/export",
    "/api/settings",
    "/api/settings/model",
    "/api/settings/procurement",
    "/api/settings/display",
    "/api/settings/profile",
    "/api/settings/app-info",
    "/api/settings/database/backups",
    "/api/settings/database/backup",
    "/api/settings/database/restore",
    "/api/users",
    "/api/users/{user_id}",
    "/api/imports/template/{import_type}",
    "/api/imports/preview",
    "/api/imports/commit",
    "/api/imports/history",
    "/api/activities",
    "/api/notifications",
    "/api/notifications/read-all",
    "/api/notifications/{notification_id}/read",
];

pub async fn openapi_handler() -> Json<Value> {
    let mut paths = Map::new();
    for p in ROUTE_PATHS {
        let mut ops = Map::new();
        for method in ["get", "post", "put", "patch", "delete"] {
            ops.insert(
                method.to_string(),
                json!({"responses": {"200": {"description": "OK"}}}),
            );
        }
        paths.insert(p.to_string(), Value::Object(ops));
    }
    Json(json!({
        "openapi": "3.1.0",
        "info": {"title": "Apotek Pahala - Pharmacy Intelligence API", "version": "1.0.0"},
        "paths": Value::Object(paths),
    }))
}

pub async fn docs_handler() -> axum::response::Html<String> {
    let items: Vec<String> = ROUTE_PATHS
        .iter()
        .map(|p| format!("<li><code>{p}</code></li>"))
        .collect();
    let body = format!(
        "<!doctype html><html lang=\"id\"><head><meta charset=\"utf-8\"><title>Apotek Pahala API</title></head><body><h1>Apotek Pahala - Pharmacy Intelligence API</h1><p>Versi 1.0.0. Spesifikasi: <a href=\"/api/openapi.json\">/api/openapi.json</a></p><ul>{}</ul></body></html>",
        items.join("")
    );
    axum::response::Html(body)
}
