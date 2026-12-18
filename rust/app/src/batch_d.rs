use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use rusqlite::Connection;
use serde_json::{Map, Value, json};

use crate::auth;
use crate::batch_a::{auth_user, require_admin};
use crate::batch_b::list_backups;
use crate::native::{MED_SELECT, db, err, med_row};

pub fn now_stamp() -> String {
    chrono::Utc::now()
        .naive_utc()
        .format("%Y-%m-%d %H:%M:%S%.6f")
        .to_string()
}

pub fn log_activity(
    conn: &Connection,
    user_id: Option<i64>,
    activity_type: &str,
    description: &str,
    object_type: Option<&str>,
    object_id: Option<i64>,
) {
    let _ = conn.execute(
        "INSERT INTO activity_logs (user_id, activity_type, object_type, object_id, description, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![user_id, activity_type, object_type, object_id, description, now_stamp()],
    );
}

pub fn notify(conn: &Connection, category: &str, title: &str, message: &str, level: &str) {
    let _ = conn.execute(
        "INSERT INTO notifications (user_id, category, title, message, level, is_read, created_at) VALUES (NULL, ?1, ?2, ?3, ?4, 0, ?5)",
        rusqlite::params![category, title, message, level, now_stamp()],
    );
}

pub fn hash_password(password: &str) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use sha2::{Digest, Sha256};
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut h = Sha256::new();
    h.update(nanos.to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    h.update(n.to_le_bytes());
    let digest = h.finalize();
    let salt = &digest[..16];
    let dk = auth::pbkdf2_sha256(password.as_bytes(), salt, 210000);
    format!(
        "pbkdf2_sha256$210000${}${}",
        STANDARD.encode(salt),
        STANDARD.encode(dk)
    )
}

fn body_obj(v: &Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m.clone(),
        _ => Map::new(),
    }
}

fn get_str<'a>(m: &'a Map<String, Value>, k: &str) -> Option<&'a str> {
    m.get(k).and_then(|v| v.as_str())
}

fn get_i64(m: &Map<String, Value>, k: &str) -> Option<i64> {
    m.get(k).and_then(|v| v.as_i64())
}

fn get_f64(m: &Map<String, Value>, k: &str) -> Option<f64> {
    m.get(k).and_then(|v| v.as_f64())
}

fn get_bool(m: &Map<String, Value>, k: &str) -> Option<bool> {
    m.get(k).and_then(|v| v.as_bool())
}

fn unprocessable(detail: &str) -> Response {
    err(StatusCode::UNPROCESSABLE_ENTITY, detail)
}

fn round2(x: f64) -> f64 {
    format!("{x:.2}").parse::<f64>().unwrap_or(x)
}

// ---------- auth account ----------

pub async fn change_password(headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let user = match auth_user(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let m = body_obj(&body);
    let old = get_str(&m, "old_password").unwrap_or("");
    let new = get_str(&m, "new_password").unwrap_or("");
    if new.chars().count() < 6 || new.chars().count() > 128 {
        return unprocessable("Password baru minimal 6 karakter.");
    }
    if !auth::verify_password(old, &user.password_hash) {
        return err(StatusCode::BAD_REQUEST, "Password lama tidak sesuai.");
    }
    if old == new {
        return err(
            StatusCode::BAD_REQUEST,
            "Password baru harus berbeda dari password lama.",
        );
    }
    let _ = conn.execute(
        "UPDATE users SET password_hash = ?1, updated_at = ?2 WHERE id = ?3",
        rusqlite::params![hash_password(new), now_stamp(), user.id],
    );
    log_activity(
        &conn,
        Some(user.id),
        "account",
        "Password akun diperbarui.",
        Some("user"),
        Some(user.id),
    );
    Json(json!({"message": "Password berhasil diperbarui."})).into_response()
}

pub async fn logout(headers: HeaderMap) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let user = match auth_user(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    log_activity(
        &conn,
        Some(user.id),
        "logout",
        &format!("{} keluar dari aplikasi.", user.full_name),
        Some("user"),
        Some(user.id),
    );
    Json(json!({"message": "Berhasil keluar."})).into_response()
}

// ---------- users ----------

pub async fn create_user(headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let admin = match require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let m = body_obj(&body);
    let username = get_str(&m, "username").unwrap_or("").trim().to_string();
    let full_name = get_str(&m, "full_name").unwrap_or("").trim().to_string();
    let password = get_str(&m, "password").unwrap_or("");
    let role_name = get_str(&m, "role").unwrap_or("petugas").to_string();
    if username.chars().count() < 3 || full_name.is_empty() || password.chars().count() < 6 {
        return unprocessable("Data pengguna tidak valid.");
    }
    let exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM users WHERE username = ?1",
            [&username],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if exists > 0 {
        return err(StatusCode::CONFLICT, "Nama pengguna sudah digunakan.");
    }
    let role_id: Option<i64> = conn
        .query_row("SELECT id FROM roles WHERE name = ?1", [&role_name], |r| {
            r.get(0)
        })
        .ok();
    let Some(role_id) = role_id else {
        return err(StatusCode::BAD_REQUEST, "Role tidak valid.");
    };
    let email: Option<String> = m
        .get("email")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let stamp = now_stamp();
    if let Err(e) = conn.execute(
        "INSERT INTO users (username, full_name, email, password_hash, role_id, is_active, theme, font_scale, last_login, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 1, 'light', 'normal', NULL, ?6, ?6)",
        rusqlite::params![username, full_name, email, hash_password(password), role_id, stamp],
    ) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string());
    }
    log_activity(
        &conn,
        Some(admin.id),
        "user",
        &format!("Akun {username} dibuat."),
        Some("user"),
        None,
    );
    match auth::load_user(&conn, &username) {
        Some(u) => (StatusCode::CREATED, Json(auth::user_payload(&u))).into_response(),
        None => err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Pengguna tidak ditemukan.",
        ),
    }
}

pub async fn update_user(
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let admin = match require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let m = body_obj(&body);
    let Some(mut user) = auth::load_user_by_id(&conn, id) else {
        return err(StatusCode::NOT_FOUND, "Akun tidak ditemukan.");
    };
    if user.id == admin.id && get_bool(&m, "is_active") == Some(false) {
        return err(
            StatusCode::BAD_REQUEST,
            "Anda tidak dapat menonaktifkan akun sendiri.",
        );
    }
    if let Some(v) = m.get("full_name").and_then(|x| x.as_str()) {
        user.full_name = v.to_string();
    }
    let mut email = user.email.clone();
    if let Some(v) = m.get("email").and_then(|x| x.as_str()) {
        email = Some(v.to_string());
    }
    let mut role_id: Option<i64> = None;
    if let Some(rn) = get_str(&m, "role") {
        match conn.query_row("SELECT id FROM roles WHERE name = ?1", [rn], |r| {
            r.get::<_, i64>(0)
        }) {
            Ok(rid) => role_id = Some(rid),
            Err(_) => return err(StatusCode::BAD_REQUEST, "Role tidak valid."),
        }
    }
    let mut is_active = user.is_active;
    if let Some(b) = get_bool(&m, "is_active") {
        is_active = b;
    }
    let mut pw_hash = user.password_hash.clone();
    if let Some(pw) = get_str(&m, "password") {
        if !pw.is_empty() {
            if pw.chars().count() < 6 {
                return unprocessable("Password minimal 6 karakter.");
            }
            pw_hash = hash_password(pw);
        }
    }
    let sql_role = if role_id.is_some() {
        ", role_id = ?"
    } else {
        ""
    };
    let _ = sql_role;
    if let Some(rid) = role_id {
        let _ = conn.execute(
            "UPDATE users SET full_name = ?1, email = ?2, role_id = ?3, is_active = ?4, password_hash = ?5, updated_at = ?6 WHERE id = ?7",
            rusqlite::params![user.full_name, email, rid, if is_active { 1 } else { 0 }, pw_hash, now_stamp(), id],
        );
    } else {
        let _ = conn.execute(
            "UPDATE users SET full_name = ?1, email = ?2, is_active = ?3, password_hash = ?4, updated_at = ?5 WHERE id = ?6",
            rusqlite::params![user.full_name, email, if is_active { 1 } else { 0 }, pw_hash, now_stamp(), id],
        );
    }
    log_activity(
        &conn,
        Some(admin.id),
        "user",
        &format!("Akun {} diperbarui.", user.username),
        Some("user"),
        Some(user.id),
    );
    match auth::load_user_by_id(&conn, id) {
        Some(u) => Json(auth::user_payload(&u)).into_response(),
        None => err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Pengguna tidak ditemukan.",
        ),
    }
}

pub async fn delete_user(headers: HeaderMap, Path(id): Path<i64>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let admin = match require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let Some(user) = auth::load_user_by_id(&conn, id) else {
        return err(StatusCode::NOT_FOUND, "Akun tidak ditemukan.");
    };
    if user.id == admin.id {
        return err(
            StatusCode::BAD_REQUEST,
            "Anda tidak dapat menonaktifkan akun sendiri.",
        );
    }
    let _ = conn.execute(
        "UPDATE users SET is_active = 0, updated_at = ?1 WHERE id = ?2",
        rusqlite::params![now_stamp(), id],
    );
    log_activity(
        &conn,
        Some(admin.id),
        "user",
        &format!("Akun {} dinonaktifkan.", user.username),
        Some("user"),
        Some(user.id),
    );
    Json(json!({"message": "Akun berhasil dinonaktifkan."})).into_response()
}

// ---------- medicines ----------

fn med_payload_by_id(conn: &Connection, id: i64) -> Option<Value> {
    let sql = format!("{MED_SELECT} WHERE m.id = ?1");
    conn.query_row(&sql, [id], med_row).ok()
}

pub async fn create_medicine(headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let admin = match require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let m = body_obj(&body);
    let code_raw = get_str(&m, "code").unwrap_or("").trim().to_string();
    let name_raw = get_str(&m, "name").unwrap_or("").trim().to_string();
    let price = get_f64(&m, "price").unwrap_or(0.0);
    if code_raw.is_empty() || name_raw.chars().count() < 2 || price < 0.0 {
        return unprocessable("Data obat tidak valid.");
    }
    let dup_code: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM medicines WHERE code = ?1",
            [&code_raw],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if dup_code > 0 {
        return err(StatusCode::CONFLICT, "Kode obat sudah digunakan.");
    }
    let dup_name: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM medicines WHERE lower(name) = lower(?1)",
            [&name_raw],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if dup_name > 0 {
        return err(StatusCode::CONFLICT, "Nama obat sudah terdaftar.");
    }
    let category = get_str(&m, "category").unwrap_or("Umum").to_string();
    let unit = get_str(&m, "unit").unwrap_or("Strip").to_string();
    let min_stock = get_i64(&m, "min_stock").unwrap_or(0);
    let safety = get_i64(&m, "safety_stock").unwrap_or(0);
    let lead = get_i64(&m, "lead_time_days").unwrap_or(7);
    let purchase = get_str(&m, "purchase_unit").unwrap_or("Strip").to_string();
    let priority = get_bool(&m, "is_priority").unwrap_or(false);
    let stamp = now_stamp();
    if let Err(e) = conn.execute(
        "INSERT INTO medicines (code, name, category, unit, price, cost_price, min_stock, safety_stock, lead_time_days, purchase_unit, is_priority, is_demo, is_active, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7, ?8, ?9, ?10, 0, 1, ?11, ?11)",
        rusqlite::params![code_raw, name_raw, category, unit, price, min_stock, safety, lead, purchase, if priority { 1 } else { 0 }, stamp],
    ) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string());
    }
    let id = conn.last_insert_rowid();
    let sys_stock = get_i64(&m, "system_stock").unwrap_or(0);
    let phys_stock = get_i64(&m, "physical_stock").unwrap_or(0);
    let _ = conn.execute(
        "INSERT INTO inventory (medicine_id, system_stock, physical_stock, last_opname_date, updated_at) VALUES (?1, ?2, ?3, NULL, ?4)",
        rusqlite::params![id, sys_stock, phys_stock, stamp],
    );
    log_activity(
        &conn,
        Some(admin.id),
        "medicine",
        &format!("Obat {name_raw} ditambahkan."),
        Some("medicine"),
        Some(id),
    );
    match med_payload_by_id(&conn, id) {
        Some(v) => (StatusCode::CREATED, Json(v)).into_response(),
        None => err(StatusCode::INTERNAL_SERVER_ERROR, "Obat tidak ditemukan."),
    }
}

pub async fn update_medicine(
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let admin = match require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let m = body_obj(&body);
    let current: Option<Value> = med_payload_by_id(&conn, id);
    let Some(cur) = current else {
        return err(StatusCode::NOT_FOUND, "Obat tidak ditemukan.");
    };
    if let Some(code) = get_str(&m, "code") {
        if Some(code) != cur.get("code").and_then(|v| v.as_str()) {
            let dup: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM medicines WHERE code = ?1 AND id != ?2",
                    rusqlite::params![code, id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if dup > 0 {
                return err(StatusCode::CONFLICT, "Kode obat sudah digunakan.");
            }
            let _ = conn.execute(
                "UPDATE medicines SET code = ?1 WHERE id = ?2",
                rusqlite::params![code, id],
            );
        }
    }
    for (field, col) in [
        ("name", "name"),
        ("category", "category"),
        ("unit", "unit"),
        ("purchase_unit", "purchase_unit"),
    ] {
        if let Some(v) = get_str(&m, field) {
            let _ = conn.execute(
                &format!("UPDATE medicines SET {col} = ?1 WHERE id = ?2"),
                rusqlite::params![v, id],
            );
        }
    }
    if let Some(v) = get_f64(&m, "price") {
        let _ = conn.execute(
            "UPDATE medicines SET price = ?1 WHERE id = ?2",
            rusqlite::params![v, id],
        );
    }
    for (field, col) in [
        ("min_stock", "min_stock"),
        ("safety_stock", "safety_stock"),
        ("lead_time_days", "lead_time_days"),
    ] {
        if let Some(v) = get_i64(&m, field) {
            let _ = conn.execute(
                &format!("UPDATE medicines SET {col} = ?1 WHERE id = ?2"),
                rusqlite::params![v, id],
            );
        }
    }
    if let Some(v) = get_bool(&m, "is_priority") {
        let _ = conn.execute(
            "UPDATE medicines SET is_priority = ?1 WHERE id = ?2",
            rusqlite::params![if v { 1 } else { 0 }, id],
        );
    }
    if let Some(v) = get_bool(&m, "is_active") {
        let _ = conn.execute(
            "UPDATE medicines SET is_active = ?1 WHERE id = ?2",
            rusqlite::params![if v { 1 } else { 0 }, id],
        );
    }
    let _ = conn.execute(
        "UPDATE medicines SET updated_at = ?1 WHERE id = ?2",
        rusqlite::params![now_stamp(), id],
    );
    let after = med_payload_by_id(&conn, id);
    let name_now = after
        .as_ref()
        .and_then(|v| v.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    log_activity(
        &conn,
        Some(admin.id),
        "medicine",
        &format!("Obat {name_now} diperbarui."),
        Some("medicine"),
        Some(id),
    );
    if let Some(v) = &after {
        let physical = v
            .get("physical_stock")
            .and_then(|x| x.as_i64())
            .unwrap_or(0);
        let min_s = v.get("min_stock").and_then(|x| x.as_i64()).unwrap_or(0);
        if physical <= min_s {
            notify(
                &conn,
                "stock",
                "Stok kritis",
                &format!("{name_now} berada pada level kritis."),
                "danger",
            );
        }
    }
    match after {
        Some(v) => Json(v).into_response(),
        None => err(StatusCode::INTERNAL_SERVER_ERROR, "Obat tidak ditemukan."),
    }
}

pub async fn delete_medicine(headers: HeaderMap, Path(id): Path<i64>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let admin = match require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let Some(cur) = med_payload_by_id(&conn, id) else {
        return err(StatusCode::NOT_FOUND, "Obat tidak ditemukan.");
    };
    let name = cur
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let _ = conn.execute(
        "UPDATE medicines SET is_active = 0, updated_at = ?1 WHERE id = ?2",
        rusqlite::params![now_stamp(), id],
    );
    log_activity(
        &conn,
        Some(admin.id),
        "medicine",
        &format!("Obat {name} dinonaktifkan."),
        Some("medicine"),
        Some(id),
    );
    Json(
        json!({"message": "Obat berhasil dinonaktifkan. Riwayat data permintaan tetap tersimpan."}),
    )
    .into_response()
}

// ---------- sales ----------

fn sale_payload_by_id(conn: &Connection, id: i64) -> Option<Value> {
    conn.query_row(
        "SELECT s.id, s.transaction_code, s.sale_date, s.medicine_id, m.name, m.code, m.unit, s.quantity, s.unit_price, s.total_price, s.is_demo, s.source FROM sales s JOIN medicines m ON m.id = s.medicine_id WHERE s.id = ?1",
        [id],
        |row| {
            Ok(json!({
                "id": row.get::<_, i64>(0)?,
                "transaction_code": row.get::<_, String>(1)?,
                "sale_date": row.get::<_, String>(2)?,
                "medicine_id": row.get::<_, i64>(3)?,
                "medicine_name": row.get::<_, String>(4)?,
                "medicine_code": row.get::<_, String>(5)?,
                "unit": row.get::<_, String>(6)?,
                "quantity": row.get::<_, i64>(7)?,
                "unit_price": row.get::<_, f64>(8)?,
                "total_price": row.get::<_, f64>(9)?,
                "is_demo": row.get::<_, i64>(10)? != 0,
                "source": row.get::<_, Option<String>>(11)?,
            }))
        },
    ).ok()
}

pub async fn get_sale(headers: HeaderMap, Path(id): Path<i64>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    match sale_payload_by_id(&conn, id) {
        Some(v) => Json(v).into_response(),
        None => err(StatusCode::NOT_FOUND, "Transaksi tidak ditemukan."),
    }
}

pub async fn create_sale(headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let user = match auth_user(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let m = body_obj(&body);
    let medicine_id = get_i64(&m, "medicine_id").unwrap_or(0);
    let med: Option<(String, String, String, f64, i64)> = conn
        .query_row(
            "SELECT name, code, unit, price, is_active FROM medicines WHERE id = ?1",
            [medicine_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get::<_, i64>(4)?,
                ))
            },
        )
        .ok();
    let Some((med_name, med_code, med_unit, med_price, med_active)) = med else {
        return err(
            StatusCode::BAD_REQUEST,
            "Obat tidak ditemukan atau sudah tidak aktif.",
        );
    };
    if med_active == 0 {
        return err(
            StatusCode::BAD_REQUEST,
            "Obat tidak ditemukan atau sudah tidak aktif.",
        );
    }
    let sale_date = get_str(&m, "sale_date").unwrap_or("").to_string();
    let quantity = get_i64(&m, "quantity").unwrap_or(0);
    if quantity <= 0 || sale_date.is_empty() {
        return unprocessable("Data penjualan tidak valid.");
    }
    let payload_code = get_str(&m, "transaction_code")
        .unwrap_or("")
        .trim()
        .to_string();
    let code = if !payload_code.is_empty() {
        payload_code
    } else {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let rand4 = (nanos % 9000 + 1000) as u64;
        format!("TRX-{}-{}-{}", sale_date.replace('-', ""), med_code, rand4)
    };
    let dup: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sales WHERE transaction_code = ?1 AND medicine_id = ?2",
            rusqlite::params![code, medicine_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if dup > 0 {
        return err(
            StatusCode::CONFLICT,
            "Transaksi dengan ID tersebut sudah ada.",
        );
    }
    let unit_price_in = get_f64(&m, "unit_price").unwrap_or(0.0);
    let unit_price = if unit_price_in > 0.0 {
        unit_price_in
    } else {
        med_price
    };
    let total = round2(quantity as f64 * unit_price);
    let stamp = now_stamp();
    if let Err(e) = conn.execute(
        "INSERT INTO sales (transaction_code, sale_date, medicine_id, quantity, unit_price, total_price, is_demo, source, created_by, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, 'manual', ?7, ?8)",
        rusqlite::params![code, sale_date, medicine_id, quantity, unit_price, total, user.id, stamp],
    ) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string());
    }
    let id = conn.last_insert_rowid();
    log_activity(
        &conn,
        Some(user.id),
        "sale",
        &format!("Penjualan {med_name} sebanyak {quantity} {med_unit} ditambahkan."),
        Some("sale"),
        None,
    );
    match sale_payload_by_id(&conn, id) {
        Some(v) => (StatusCode::CREATED, Json(v)).into_response(),
        None => err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Transaksi tidak ditemukan.",
        ),
    }
}

pub async fn update_sale(
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let user = match auth_user(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let m = body_obj(&body);
    let Some(cur) = sale_payload_by_id(&conn, id) else {
        return err(StatusCode::NOT_FOUND, "Transaksi tidak ditemukan.");
    };
    let mut sale_date = cur
        .get("sale_date")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let mut medicine_id = cur.get("medicine_id").and_then(|v| v.as_i64()).unwrap_or(0);
    let mut quantity = cur.get("quantity").and_then(|v| v.as_i64()).unwrap_or(0);
    let mut unit_price = cur
        .get("unit_price")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let code_cur = cur
        .get("transaction_code")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if let Some(v) = get_str(&m, "sale_date") {
        sale_date = v.to_string();
    }
    if let Some(mid) = get_i64(&m, "medicine_id") {
        let exists: i64 = conn
            .query_row("SELECT COUNT(*) FROM medicines WHERE id = ?1", [mid], |r| {
                r.get(0)
            })
            .unwrap_or(0);
        if exists == 0 {
            return err(StatusCode::BAD_REQUEST, "Obat tidak ditemukan.");
        }
        medicine_id = mid;
    }
    if let Some(q) = get_i64(&m, "quantity") {
        quantity = q;
    }
    if let Some(p) = get_f64(&m, "unit_price") {
        unit_price = p;
    }
    let total = round2(quantity as f64 * unit_price);
    let _ = conn.execute(
        "UPDATE sales SET sale_date = ?1, medicine_id = ?2, quantity = ?3, unit_price = ?4, total_price = ?5 WHERE id = ?6",
        rusqlite::params![sale_date, medicine_id, quantity, unit_price, total, id],
    );
    log_activity(
        &conn,
        Some(user.id),
        "sale",
        &format!("Transaksi {code_cur} diperbarui."),
        Some("sale"),
        Some(id),
    );
    match sale_payload_by_id(&conn, id) {
        Some(v) => Json(v).into_response(),
        None => err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Transaksi tidak ditemukan.",
        ),
    }
}

pub async fn delete_sale(headers: HeaderMap, Path(id): Path<i64>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let user = match auth_user(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let Some(cur) = sale_payload_by_id(&conn, id) else {
        return err(StatusCode::NOT_FOUND, "Transaksi tidak ditemukan.");
    };
    let code_cur = cur
        .get("transaction_code")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    log_activity(
        &conn,
        Some(user.id),
        "sale",
        &format!("Transaksi {code_cur} dihapus."),
        Some("sale"),
        Some(id),
    );
    let _ = conn.execute("DELETE FROM sales WHERE id = ?1", [id]);
    Json(json!({"message": "Transaksi berhasil dihapus."})).into_response()
}

// ---------- weather writes ----------

fn weather_payload(conn: &Connection, id: i64) -> Option<Value> {
    conn.query_row(
        "SELECT id, weather_date, temperature, rainfall, humidity, source, is_demo FROM weather_data WHERE id = ?1",
        [id],
        |r| Ok(json!({
            "id": r.get::<_, i64>(0)?,
            "weather_date": r.get::<_, String>(1)?,
            "temperature": r.get::<_, f64>(2)?,
            "rainfall": r.get::<_, f64>(3)?,
            "humidity": r.get::<_, f64>(4)?,
            "source": r.get::<_, Option<String>>(5)?,
            "is_demo": r.get::<_, i64>(6)? != 0,
        })),
    ).ok()
}

pub async fn create_weather(headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let admin = match require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let m = body_obj(&body);
    let wdate = get_str(&m, "weather_date").unwrap_or("").to_string();
    let (temp, rain, hum) = (
        get_f64(&m, "temperature"),
        get_f64(&m, "rainfall"),
        get_f64(&m, "humidity"),
    );
    if wdate.is_empty() || temp.is_none() || rain.is_none() || hum.is_none() {
        return unprocessable("Data cuaca tidak valid.");
    }
    let dup: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM weather_data WHERE weather_date = ?1",
            [&wdate],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if dup > 0 {
        return err(
            StatusCode::CONFLICT,
            "Data cuaca untuk tanggal tersebut sudah ada.",
        );
    }
    if let Err(e) = conn.execute(
        "INSERT INTO weather_data (weather_date, temperature, rainfall, humidity, source, is_demo, updated_at) VALUES (?1, ?2, ?3, ?4, 'Input manual', 0, ?5)",
        rusqlite::params![wdate, temp.unwrap_or(0.0), rain.unwrap_or(0.0), hum.unwrap_or(0.0), now_stamp()],
    ) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string());
    }
    let id = conn.last_insert_rowid();
    log_activity(
        &conn,
        Some(admin.id),
        "weather",
        &format!("Data cuaca {wdate} ditambahkan."),
        Some("weather"),
        None,
    );
    match weather_payload(&conn, id) {
        Some(v) => (StatusCode::CREATED, Json(v)).into_response(),
        None => err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Data cuaca tidak ditemukan.",
        ),
    }
}

pub async fn update_weather(
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let admin = match require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let m = body_obj(&body);
    let Some(cur) = weather_payload(&conn, id) else {
        return err(StatusCode::NOT_FOUND, "Data cuaca tidak ditemukan.");
    };
    let wdate = cur
        .get("weather_date")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    for field in ["temperature", "rainfall", "humidity"] {
        if let Some(v) = get_f64(&m, field) {
            let _ = conn.execute(
                &format!("UPDATE weather_data SET {field} = ?1, updated_at = ?2 WHERE id = ?3"),
                rusqlite::params![v, now_stamp(), id],
            );
        }
    }
    log_activity(
        &conn,
        Some(admin.id),
        "weather",
        &format!("Data cuaca {wdate} diperbarui."),
        Some("weather"),
        Some(id),
    );
    Json(json!({"message": "Data cuaca diperbarui."})).into_response()
}

pub async fn delete_weather(headers: HeaderMap, Path(id): Path<i64>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let admin = match require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let Some(cur) = weather_payload(&conn, id) else {
        return err(StatusCode::NOT_FOUND, "Data cuaca tidak ditemukan.");
    };
    let wdate = cur
        .get("weather_date")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    log_activity(
        &conn,
        Some(admin.id),
        "weather",
        &format!("Data cuaca {wdate} dihapus."),
        Some("weather"),
        Some(id),
    );
    let _ = conn.execute("DELETE FROM weather_data WHERE id = ?1", [id]);
    Json(json!({"message": "Data cuaca dihapus."})).into_response()
}

// ---------- inventory writes ----------

pub async fn adjust_stock(
    headers: HeaderMap,
    Path(medicine_id): Path<i64>,
    Json(body): Json<Value>,
) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let user = match auth_user(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let m = body_obj(&body);
    let med: Option<(String, String, i64)> = conn
        .query_row(
            "SELECT name, unit, min_stock FROM medicines WHERE id = ?1",
            [medicine_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .ok();
    let Some((med_name, med_unit, min_stock)) = med else {
        return err(StatusCode::NOT_FOUND, "Obat tidak ditemukan.");
    };
    let inv: Option<(i64, i64, i64)> = conn
        .query_row(
            "SELECT id, system_stock, physical_stock FROM inventory WHERE medicine_id = ?1",
            [medicine_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .ok();
    let (inv_id, mut system_stock, mut physical) = match inv {
        Some(v) => v,
        None => {
            let _ = conn.execute(
                "INSERT INTO inventory (medicine_id, system_stock, physical_stock, last_opname_date, updated_at) VALUES (?1, 0, 0, NULL, ?2)",
                rusqlite::params![medicine_id, now_stamp()],
            );
            (conn.last_insert_rowid(), 0, 0)
        }
    };
    let before = physical;
    if let Some(v) = get_i64(&m, "system_stock") {
        system_stock = v;
    }
    if let Some(v) = get_i64(&m, "physical_stock") {
        physical = v;
    }
    let change_type = get_str(&m, "change_type").unwrap_or("koreksi").to_string();
    let note = get_str(&m, "note").unwrap_or("").to_string();
    if note.chars().count() < 3 {
        return unprocessable("Catatan minimal 3 karakter.");
    }
    let opname_payload = get_str(&m, "last_opname_date").map(|s| s.to_string());
    let opname_value: Option<String> = if let Some(d) = opname_payload.clone() {
        if !d.is_empty() {
            Some(d)
        } else if change_type == "opname" {
            Some(chrono::Utc::now().format("%Y-%m-%d").to_string())
        } else {
            None
        }
    } else if change_type == "opname" {
        Some(chrono::Utc::now().format("%Y-%m-%d").to_string())
    } else {
        None
    };
    let _ = conn.execute(
        "UPDATE inventory SET system_stock = ?1, physical_stock = ?2, last_opname_date = COALESCE(?3, last_opname_date), updated_at = ?4 WHERE id = ?5",
        rusqlite::params![system_stock, physical, opname_value, now_stamp(), inv_id],
    );
    let _ = conn.execute(
        "INSERT INTO inventory_movements (medicine_id, movement_date, stock_before, stock_after, change_type, quantity_change, user_id, note) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        rusqlite::params![medicine_id, now_stamp(), before, physical, change_type, physical - before, user.id, note],
    );
    log_activity(
        &conn,
        Some(user.id),
        "stock",
        &format!("Stok {med_name} disesuaikan dari {before} menjadi {physical} ({change_type})."),
        Some("inventory"),
        Some(inv_id),
    );
    let status = if (physical as f64) <= min_stock as f64 {
        notify(
            &conn,
            "stock",
            "Stok kritis",
            &format!("{med_name} tersisa {physical} {med_unit}."),
            "danger",
        );
        "kritis"
    } else if (physical as f64) < min_stock as f64 * 1.5 {
        notify(
            &conn,
            "stock",
            "Stok perlu perhatian",
            &format!("{med_name} tersisa {physical} {med_unit}."),
            "warning",
        );
        "perlu_perhatian"
    } else {
        "aman"
    };
    Json(json!({
        "message": "Stok berhasil diperbarui.",
        "medicine_id": medicine_id,
        "system_stock": system_stock,
        "physical_stock": physical,
        "status": status,
    }))
    .into_response()
}

pub async fn medicine_history(headers: HeaderMap, Path(medicine_id): Path<i64>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM medicines WHERE id = ?1",
            [medicine_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if exists == 0 {
        return err(StatusCode::NOT_FOUND, "Obat tidak ditemukan.");
    }
    let mut stmt = match conn.prepare(
        "SELECT id, movement_date, stock_before, stock_after, change_type, quantity_change, note FROM inventory_movements WHERE medicine_id = ?1 ORDER BY movement_date DESC LIMIT 50",
    ) { Ok(s) => s, Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()) };
    let rows = stmt.query_map([medicine_id], |row| {
        Ok(json!({
            "id": row.get::<_, i64>(0)?,
            "date": crate::batch_a::iso_dt(&row.get::<_, String>(1)?),
            "stock_before": row.get::<_, i64>(2)?,
            "stock_after": row.get::<_, i64>(3)?,
            "change_type": row.get::<_, String>(4)?,
            "quantity_change": row.get::<_, i64>(5)?,
            "note": row.get::<_, Option<String>>(6)?,
        }))
    });
    let mut items = Vec::new();
    match rows {
        Ok(mut rows) => {
            for r in rows.by_ref() {
                match r {
                    Ok(v) => items.push(v),
                    Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
                }
            }
        }
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
    Json(Value::Array(items)).into_response()
}

// ---------- notifications writes ----------

pub async fn mark_read(headers: HeaderMap, Path(id): Path<i64>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM notifications WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if exists == 0 {
        return err(StatusCode::NOT_FOUND, "Notifikasi tidak ditemukan.");
    }
    let _ = conn.execute("UPDATE notifications SET is_read = 1 WHERE id = ?1", [id]);
    Json(json!({"message": "Notifikasi ditandai dibaca."})).into_response()
}

pub async fn mark_all_read(headers: HeaderMap) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let _ = conn.execute("UPDATE notifications SET is_read = 1 WHERE is_read = 0", []);
    Json(json!({"message": "Semua notifikasi ditandai dibaca."})).into_response()
}

// ---------- settings writes ----------

fn set_json(conn: &Connection, key: &str, value: &Value) {
    let text = serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string());
    let exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM application_settings WHERE key = ?1",
            [key],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if exists > 0 {
        let _ = conn.execute(
            "UPDATE application_settings SET value = ?1, updated_at = ?2 WHERE key = ?3",
            rusqlite::params![text, now_stamp(), key],
        );
    } else {
        let _ = conn.execute(
            "INSERT INTO application_settings (key, value, updated_at) VALUES (?1, ?2, ?3)",
            rusqlite::params![key, text, now_stamp()],
        );
    }
}

pub async fn update_model_settings(headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let admin = match require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let m = body_obj(&body);
    let mut out = Map::new();
    let primary = get_str(&m, "primary_model").unwrap_or("auto");
    if ![
        "auto",
        "random_forest",
        "decision_tree",
        "linear_regression",
    ]
    .contains(&primary)
    {
        return unprocessable("Model tidak valid.");
    }
    out.insert("primary_model".into(), json!(primary));
    out.insert(
        "n_estimators".into(),
        json!(get_i64(&m, "n_estimators").unwrap_or(400)),
    );
    out.insert(
        "max_depth".into(),
        json!(get_i64(&m, "max_depth").unwrap_or(4)),
    );
    out.insert(
        "min_samples_leaf".into(),
        json!(get_i64(&m, "min_samples_leaf").unwrap_or(3)),
    );
    out.insert(
        "random_state".into(),
        json!(get_i64(&m, "random_state").unwrap_or(42)),
    );
    out.insert(
        "test_ratio".into(),
        json!(get_f64(&m, "test_ratio").unwrap_or(0.2)),
    );
    out.insert(
        "horizon_weeks".into(),
        json!(get_i64(&m, "horizon_weeks").unwrap_or(4)),
    );
    out.insert(
        "weather_scenario".into(),
        json!(get_str(&m, "weather_scenario").unwrap_or("normal_iklim")),
    );
    out.insert("n_jobs".into(), json!(get_i64(&m, "n_jobs").unwrap_or(-1)));
    let value = Value::Object(out);
    set_json(&conn, "model_settings", &value);
    log_activity(
        &conn,
        Some(admin.id),
        "settings",
        "Parameter model diperbarui.",
        Some("settings"),
        None,
    );
    Json(json!({"message": "Parameter model disimpan.", "model": value})).into_response()
}

pub async fn update_procurement_settings(headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let admin = match require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let m = body_obj(&body);
    let mut out = Map::new();
    out.insert(
        "lead_time_days".into(),
        json!(get_i64(&m, "lead_time_days").unwrap_or(7)),
    );
    out.insert(
        "safety_stock_days".into(),
        json!(get_i64(&m, "safety_stock_days").unwrap_or(14)),
    );
    out.insert(
        "review_period_days".into(),
        json!(get_i64(&m, "review_period_days").unwrap_or(7)),
    );
    out.insert(
        "rounding_unit".into(),
        json!(get_i64(&m, "rounding_unit").unwrap_or(1)),
    );
    out.insert(
        "default_horizon_weeks".into(),
        json!(get_i64(&m, "default_horizon_weeks").unwrap_or(4)),
    );
    let value = Value::Object(out);
    set_json(&conn, "procurement_settings", &value);
    log_activity(
        &conn,
        Some(admin.id),
        "settings",
        "Asumsi pengadaan diperbarui.",
        Some("settings"),
        None,
    );
    Json(json!({"message": "Asumsi pengadaan disimpan.", "procurement": value})).into_response()
}

pub async fn update_display(headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let user = match auth_user(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let m = body_obj(&body);
    let mut theme = user.theme.clone();
    let mut font = user.font_scale.clone();
    if let Some(t) = get_str(&m, "theme") {
        if !["light", "dark", "auto"].contains(&t) {
            return unprocessable("Tema tidak valid.");
        }
        theme = Some(t.to_string());
        let _ = conn.execute(
            "UPDATE users SET theme = ?1 WHERE id = ?2",
            rusqlite::params![t, user.id],
        );
        let mut display =
            crate::batch_b::get_json_setting(&conn, "display_settings", &display_defaults());
        display.insert("theme".into(), json!(t));
        set_json(&conn, "display_settings", &Value::Object(display));
    }
    if let Some(f) = get_str(&m, "font_scale") {
        if !["small", "normal", "large"].contains(&f) {
            return unprocessable("Skala font tidak valid.");
        }
        font = Some(f.to_string());
        let _ = conn.execute(
            "UPDATE users SET font_scale = ?1 WHERE id = ?2",
            rusqlite::params![f, user.id],
        );
        let mut display =
            crate::batch_b::get_json_setting(&conn, "display_settings", &display_defaults());
        display.insert("font_scale".into(), json!(f));
        set_json(&conn, "display_settings", &Value::Object(display));
    }
    Json(json!({"message": "Preferensi tampilan disimpan.", "theme": theme, "font_scale": font}))
        .into_response()
}

fn display_defaults() -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("theme".into(), json!("light"));
    m.insert("font_scale".into(), json!("normal"));
    m.insert("chart_preference".into(), json!("line"));
    m
}

pub async fn update_profile(headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let user = match auth_user(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let m = body_obj(&body);
    if let Some(v) = get_str(&m, "full_name") {
        if !v.is_empty() {
            let _ = conn.execute(
                "UPDATE users SET full_name = ?1 WHERE id = ?2",
                rusqlite::params![v.trim(), user.id],
            );
        }
    }
    if let Some(v) = m.get("email") {
        if let Some(s) = v.as_str() {
            let _ = conn.execute(
                "UPDATE users SET email = ?1 WHERE id = ?2",
                rusqlite::params![s, user.id],
            );
        }
    }
    if let Some(t) = get_str(&m, "theme") {
        if !t.is_empty() {
            if !["light", "dark", "auto"].contains(&t) {
                return unprocessable("Tema tidak valid.");
            }
            let _ = conn.execute(
                "UPDATE users SET theme = ?1 WHERE id = ?2",
                rusqlite::params![t, user.id],
            );
        }
    }
    if let Some(f) = get_str(&m, "font_scale") {
        if !f.is_empty() {
            if !["small", "normal", "large"].contains(&f) {
                return unprocessable("Skala font tidak valid.");
            }
            let _ = conn.execute(
                "UPDATE users SET font_scale = ?1 WHERE id = ?2",
                rusqlite::params![f, user.id],
            );
        }
    }
    let _ = conn.execute(
        "UPDATE users SET updated_at = ?1 WHERE id = ?2",
        rusqlite::params![now_stamp(), user.id],
    );
    log_activity(
        &conn,
        Some(user.id),
        "account",
        "Profil pengguna diperbarui.",
        Some("user"),
        Some(user.id),
    );
    Json(json!({"message": "Profil berhasil diperbarui."})).into_response()
}

pub async fn list_backups_endpoint(headers: HeaderMap) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = require_admin(&headers, &conn) {
        return r;
    }
    Json(Value::Array(list_backups())).into_response()
}

pub async fn create_backup(headers: HeaderMap) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let admin = match require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let dir = {
        let v = crate::config::env_or("APOTEK_BACKUP_DIR", "");
        if v.is_empty() {
            crate::config::root().join("backups")
        } else {
            std::path::PathBuf::from(v)
        }
    };
    let _ = std::fs::create_dir_all(&dir);
    let fname = format!(
        "apotek_pahala_{}.db",
        chrono::Utc::now().naive_utc().format("%Y%m%d_%H%M%S_%6f")
    );
    let target = dir.join(&fname);
    let escaped = target.display().to_string().replace('\'', "''");
    match conn.execute(&format!("VACUUM INTO '{escaped}'"), []) {
        Ok(_) => {}
        Err(e) => {
            if let Err(e2) = std::fs::copy(crate::config::db_path(), &target) {
                return err(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Backup gagal: {e2}"),
                );
            }
            let _ = e;
        }
    }
    log_activity(
        &conn,
        Some(admin.id),
        "backup",
        &format!("Backup database dibuat: {fname}."),
        Some("database"),
        None,
    );
    let size = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
    Json(json!({
        "message": "Backup berhasil dibuat.",
        "file": fname,
        "size_label": format!("{:.2} MB", size as f64 / (1024.0 * 1024.0)),
    }))
    .into_response()
}
