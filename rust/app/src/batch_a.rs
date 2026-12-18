use axum::Json;
use axum::extract::Query;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use rusqlite::{Connection, types::Value as SqlValue};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

use crate::auth;
use crate::native::{db, err};

pub fn iso_dt(s: &str) -> String {
    if let Some(t) = s.strip_suffix(".000000") {
        s[..t.len()].replace(' ', "T")
    } else {
        s.replace(' ', "T")
    }
}

pub fn iso_opt(v: Option<String>) -> Value {
    match v {
        Some(s) => Value::String(iso_dt(&s)),
        None => Value::Null,
    }
}

pub fn round1(x: f64) -> f64 {
    format!("{x:.1}").parse::<f64>().unwrap_or(x)
}

pub fn require_admin(
    headers: &HeaderMap,
    conn: &Connection,
) -> Result<auth::CurrentUser, Response> {
    let user = auth::authenticate(headers, conn)?;
    if user.role != "admin" {
        return Err(err(
            StatusCode::FORBIDDEN,
            "Akses ditolak. Fitur ini hanya tersedia untuk Admin.",
        ));
    }
    Ok(user)
}

pub fn auth_user(headers: &HeaderMap, conn: &Connection) -> Result<auth::CurrentUser, Response> {
    auth::authenticate(headers, conn)
}

fn with_dots(n: i64) -> String {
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

pub fn format_rupiah(v: f64) -> String {
    let r = v.round_ties_even() as i64;
    format!("Rp {}", with_dots(r))
}

fn pages(total: i64, page_size: i64) -> i64 {
    ((total + page_size - 1) / page_size).max(1)
}

#[derive(Deserialize)]
pub struct SalesParams {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub medicine_id: Option<i64>,
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub end: Option<String>,
    #[serde(default)]
    pub page: Option<i64>,
    #[serde(default)]
    pub page_size: Option<i64>,
    #[serde(default)]
    pub sort_by: Option<String>,
    #[serde(default)]
    pub sort_dir: Option<String>,
}

fn sales_where(p: &SalesParams) -> (String, Vec<SqlValue>) {
    let mut conds: Vec<String> = Vec::new();
    let mut vals: Vec<SqlValue> = Vec::new();
    let term = p.q.trim().to_string();
    if !term.is_empty() {
        conds.push("(s.transaction_code LIKE ? OR m.name LIKE ? OR m.code LIKE ?)".to_string());
        for _ in 0..3 {
            vals.push(SqlValue::Text(format!("%{term}%")));
        }
    }
    if let Some(mid) = p.medicine_id {
        if mid != 0 {
            conds.push("s.medicine_id = ?".to_string());
            vals.push(SqlValue::Integer(mid));
        }
    }
    if let Some(start) = &p.start {
        conds.push("s.sale_date >= ?".to_string());
        vals.push(SqlValue::Text(start.clone()));
    }
    if let Some(end) = &p.end {
        conds.push("s.sale_date <= ?".to_string());
        vals.push(SqlValue::Text(end.clone()));
    }
    let where_sql = if conds.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conds.join(" AND "))
    };
    (where_sql, vals)
}

pub async fn list_sales(headers: HeaderMap, Query(p): Query<SalesParams>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let page = p.page.unwrap_or(1).max(1);
    let page_size = p.page_size.unwrap_or(15).clamp(1, 200);
    let (where_sql, vals) = sales_where(&p);
    let count_sql =
        format!("SELECT COUNT(*) FROM sales s JOIN medicines m ON m.id = s.medicine_id{where_sql}");
    let total: i64 =
        match conn.query_row(&count_sql, rusqlite::params_from_iter(vals.iter()), |r| {
            r.get(0)
        }) {
            Ok(v) => v,
            Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
        };
    let col = match p.sort_by.as_deref().unwrap_or("sale_date") {
        "quantity" => "s.quantity",
        "total_price" => "s.total_price",
        "medicine_name" => "m.name",
        "transaction_code" => "s.transaction_code",
        _ => "s.sale_date",
    };
    let dir = if p.sort_dir.as_deref().unwrap_or("desc") == "desc" {
        "DESC"
    } else {
        "ASC"
    };
    let offset = (page - 1) * page_size;
    let sql = format!(
        "SELECT s.id, s.transaction_code, s.sale_date, s.medicine_id, m.name, m.code, m.unit, s.quantity, s.unit_price, s.total_price, s.is_demo, s.source FROM sales s JOIN medicines m ON m.id = s.medicine_id{where_sql} ORDER BY {col} {dir}, s.id DESC LIMIT ? OFFSET ?"
    );
    let mut all_vals = vals.clone();
    all_vals.push(SqlValue::Integer(page_size));
    all_vals.push(SqlValue::Integer(offset));
    let mut stmt = match conn.prepare(&sql) {
        Ok(s) => s,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let rows = stmt.query_map(rusqlite::params_from_iter(all_vals.iter()), |row| {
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
    Json(json!({"items": items, "total": total, "page": page, "page_size": page_size, "pages": pages(total, page_size)})).into_response()
}

pub async fn sales_summary(headers: HeaderMap, Query(p): Query<SalesParams>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let (where_sql, vals) = sales_where(&p);
    let sql = format!(
        "SELECT COALESCE(SUM(s.quantity),0), COALESCE(SUM(s.total_price),0), COUNT(s.id) FROM sales s JOIN medicines m ON m.id = s.medicine_id{where_sql}"
    );
    match conn.query_row(&sql, rusqlite::params_from_iter(vals.iter()), |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, f64>(1)?,
            r.get::<_, i64>(2)?,
        ))
    }) {
        Ok((qty, revenue, count)) => {
            Json(json!({"quantity": qty, "revenue": revenue, "transactions": count}))
                .into_response()
        }
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

#[derive(Deserialize)]
pub struct WeatherParams {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub end: Option<String>,
    #[serde(default)]
    pub page: Option<i64>,
    #[serde(default)]
    pub page_size: Option<i64>,
    #[serde(default)]
    pub weeks: Option<i64>,
}

pub async fn list_weather(headers: HeaderMap, Query(p): Query<WeatherParams>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let page = p.page.unwrap_or(1).max(1);
    let page_size = p.page_size.unwrap_or(15).clamp(1, 200);
    let mut conds: Vec<String> = Vec::new();
    let mut vals: Vec<SqlValue> = Vec::new();
    if let Some(start) = &p.start {
        conds.push("weather_date >= ?".to_string());
        vals.push(SqlValue::Text(start.clone()));
    }
    if let Some(end) = &p.end {
        conds.push("weather_date <= ?".to_string());
        vals.push(SqlValue::Text(end.clone()));
    }
    if !p.q.is_empty() {
        conds.push("CAST(weather_date AS TEXT) LIKE ?".to_string());
        vals.push(SqlValue::Text(format!("%{}%", p.q)));
    }
    let where_sql = if conds.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conds.join(" AND "))
    };
    let total: i64 = match conn.query_row(
        &format!("SELECT COUNT(*) FROM weather_data{where_sql}"),
        rusqlite::params_from_iter(vals.iter()),
        |r| r.get(0),
    ) {
        Ok(v) => v,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let offset = (page - 1) * page_size;
    let sql = format!(
        "SELECT id, weather_date, temperature, rainfall, humidity, source, is_demo FROM weather_data{where_sql} ORDER BY weather_date DESC LIMIT ? OFFSET ?"
    );
    let mut all_vals = vals.clone();
    all_vals.push(SqlValue::Integer(page_size));
    all_vals.push(SqlValue::Integer(offset));
    let mut stmt = match conn.prepare(&sql) {
        Ok(s) => s,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let rows = stmt.query_map(rusqlite::params_from_iter(all_vals.iter()), |row| {
        Ok(json!({
            "id": row.get::<_, i64>(0)?,
            "weather_date": row.get::<_, String>(1)?,
            "temperature": row.get::<_, f64>(2)?,
            "rainfall": row.get::<_, f64>(3)?,
            "humidity": row.get::<_, f64>(4)?,
            "source": row.get::<_, Option<String>>(5)?,
            "is_demo": row.get::<_, i64>(6)? != 0,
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
    Json(json!({"items": items, "total": total, "page": page, "page_size": page_size, "pages": pages(total, page_size)})).into_response()
}

pub async fn weather_summary(headers: HeaderMap, Query(p): Query<WeatherParams>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let weeks = p.weeks.unwrap_or(12).clamp(1, 104);
    let mut stmt = match conn.prepare("SELECT weather_date, temperature, rainfall, humidity FROM weather_data ORDER BY weather_date") {
        Ok(s) => s,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, f64>(1)?,
            row.get::<_, f64>(2)?,
            row.get::<_, f64>(3)?,
        ))
    });
    let mut all: Vec<(String, f64, f64, f64)> = Vec::new();
    match rows {
        Ok(mut rows) => {
            for r in rows.by_ref() {
                match r {
                    Ok(v) => all.push(v),
                    Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
                }
            }
        }
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
    if all.is_empty() {
        return Json(json!({
            "temperature": null, "rainfall": null, "humidity": null,
            "labels": [], "temperature_series": [], "rainfall_series": [],
            "humidity_series": [], "source": "-", "updated_at": null, "daily_count": 0,
        }))
        .into_response();
    }
    use chrono::{Datelike, NaiveDate};
    let parse = |s: &str| {
        NaiveDate::parse_from_str(s, "%Y-%m-%d")
            .unwrap_or_else(|_| NaiveDate::from_ymd_opt(1970, 1, 1).unwrap_or_default())
    };
    let latest = all.iter().map(|r| parse(&r.0)).max().unwrap_or_default();
    let cutoff = latest - chrono::Duration::days(weeks * 7 - 1);
    let mut recent: Vec<(NaiveDate, f64, f64, f64)> = all
        .iter()
        .map(|r| (parse(&r.0), r.1, r.2, r.3))
        .filter(|r| r.0 >= cutoff)
        .collect();
    let monday =
        |d: NaiveDate| d - chrono::Duration::days(d.weekday().num_days_from_monday() as i64);
    let mut groups: BTreeMap<NaiveDate, (f64, usize, f64, f64)> = BTreeMap::new();
    for r in &recent {
        let e = groups.entry(monday(r.0)).or_insert((0.0, 0, 0.0, 0.0));
        e.0 += r.1;
        e.1 += 1;
        e.2 += r.2;
        e.3 += r.3;
    }
    if (groups.len() as i64) > weeks {
        let keep_from = groups
            .keys()
            .nth(groups.len() - weeks as usize)
            .copied()
            .unwrap_or_default();
        groups.retain(|k, _| *k >= keep_from);
        recent.retain(|r| monday(r.0) >= keep_from);
    }
    let n = recent.len() as f64;
    let mean_t = recent.iter().map(|r| r.1).sum::<f64>() / n;
    let sum_r = recent.iter().map(|r| r.2).sum::<f64>();
    let mean_h = recent.iter().map(|r| r.3).sum::<f64>() / n;
    let source: Option<String> = conn
        .query_row(
            "SELECT source FROM weather_data ORDER BY updated_at DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .ok()
        .flatten();
    let demo: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM weather_data WHERE is_demo = 1",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let labels: Vec<Value> = groups
        .keys()
        .map(|d| Value::String(d.format("%d %b").to_string()))
        .collect();
    let ts: Vec<Value> = groups
        .values()
        .map(|g| json!(round1(g.0 / g.1 as f64)))
        .collect();
    let rs: Vec<Value> = groups.values().map(|g| json!(round1(g.2))).collect();
    let hs: Vec<Value> = groups
        .values()
        .map(|g| json!(round1(g.3 / g.1 as f64)))
        .collect();
    Json(json!({
        "temperature": round1(mean_t),
        "rainfall": round1(sum_r),
        "humidity": round1(mean_h),
        "labels": labels,
        "temperature_series": ts,
        "rainfall_series": rs,
        "humidity_series": hs,
        "source": source.unwrap_or_else(|| "-".to_string()),
        "updated_at": latest.format("%Y-%m-%d").to_string(),
        "daily_count": all.len(),
        "is_demo": demo > 0,
    }))
    .into_response()
}

pub fn inventory_rows(conn: &Connection) -> Result<Vec<Value>, Response> {
    let mut stmt = conn.prepare(
        "SELECT i.id, m.id, m.code, m.name, m.category, m.unit, m.price, i.system_stock, i.physical_stock, m.min_stock, m.safety_stock, m.is_priority, i.last_opname_date, i.updated_at FROM medicines m LEFT JOIN inventory i ON i.medicine_id = m.id WHERE m.is_active = 1 ORDER BY m.name",
    ).map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;
    let rows = stmt.query_map([], |row| {
        let system: i64 = row.get::<_, Option<i64>>(7)?.unwrap_or(0);
        let physical: i64 = row.get::<_, Option<i64>>(8)?.unwrap_or(0);
        let min_stock: i64 = row.get(9)?;
        Ok(json!({
            "inventory_id": row.get::<_, Option<i64>>(0)?,
            "medicine_id": row.get::<_, i64>(1)?,
            "code": row.get::<_, String>(2)?,
            "name": row.get::<_, String>(3)?,
            "category": row.get::<_, String>(4)?,
            "unit": row.get::<_, String>(5)?,
            "price": row.get::<_, f64>(6)?,
            "system_stock": system,
            "physical_stock": physical,
            "difference": physical - system,
            "min_stock": min_stock,
            "safety_stock": row.get::<_, i64>(10)?,
            "status": if (physical as f64) <= min_stock as f64 { "kritis" } else if (physical as f64) < min_stock as f64 * 1.5 { "perlu_perhatian" } else { "aman" },
            "last_opname_date": row.get::<_, Option<String>>(12)?,
            "updated_at": iso_opt(row.get::<_, Option<String>>(13)?),
            "is_priority": row.get::<_, i64>(11)? != 0,
        }))
    }).map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;
    let mut out = Vec::new();
    for r in rows {
        match r {
            Ok(v) => out.push(v),
            Err(e) => return Err(err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string())),
        }
    }
    Ok(out)
}

#[derive(Deserialize)]
pub struct InvParams {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub category: String,
    #[serde(default, rename = "status")]
    pub status_filter: String,
}

fn filter_inv(rows: Vec<Value>, p: &InvParams) -> Vec<Value> {
    let term = p.q.to_lowercase();
    rows.into_iter()
        .filter(|r| {
            if !term.is_empty() {
                let name = r
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_lowercase();
                let code = r
                    .get("code")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_lowercase();
                if !name.contains(&term) && !code.contains(&term) {
                    return false;
                }
            }
            if !p.category.is_empty()
                && r.get("category").and_then(|v| v.as_str()) != Some(p.category.as_str())
            {
                return false;
            }
            if !p.status_filter.is_empty()
                && r.get("status").and_then(|v| v.as_str()) != Some(p.status_filter.as_str())
            {
                return false;
            }
            true
        })
        .collect()
}

pub async fn list_inventory(headers: HeaderMap, Query(p): Query<InvParams>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    match inventory_rows(&conn) {
        Ok(rows) => Json(Value::Array(filter_inv(rows, &p))).into_response(),
        Err(e) => e,
    }
}

pub async fn inventory_summary(headers: HeaderMap, Query(p): Query<InvParams>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let rows = match inventory_rows(&conn) {
        Ok(r) => filter_inv(r, &p),
        Err(e) => return e,
    };
    let count = |s: &str| {
        rows.iter()
            .filter(|r| r.get("status").and_then(|v| v.as_str()) == Some(s))
            .count() as i64
    };
    let (aman, perh, krit) = (count("aman"), count("perlu_perhatian"), count("kritis"));
    let total_units: i64 = rows
        .iter()
        .map(|r| {
            r.get("physical_stock")
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
        })
        .sum();
    let total_system: i64 = rows
        .iter()
        .map(|r| r.get("system_stock").and_then(|v| v.as_i64()).unwrap_or(0))
        .sum();
    let total = (rows.len() as i64).max(1);
    let last_opname = rows
        .iter()
        .filter_map(|r| r.get("last_opname_date").and_then(|v| v.as_str()))
        .max()
        .map(|s| Value::String(s.to_string()));
    Json(json!({
        "aman": aman, "perlu_perhatian": perh, "kritis": krit,
        "total": rows.len(),
        "total_units": total_units,
        "total_system": total_system,
        "difference": total_units - total_system,
        "percent_aman": round1(aman as f64 / total as f64 * 100.0),
        "percent_perhatian": round1(perh as f64 / total as f64 * 100.0),
        "percent_kritis": round1(krit as f64 / total as f64 * 100.0),
        "last_opname_date": last_opname.unwrap_or(Value::Null),
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct PagingParams {
    #[serde(default)]
    pub medicine_id: Option<i64>,
    #[serde(default)]
    pub activity_type: Option<String>,
    #[serde(default)]
    pub unread_only: Option<bool>,
    #[serde(default)]
    pub limit: Option<i64>,
    #[serde(default)]
    pub page: Option<i64>,
    #[serde(default)]
    pub page_size: Option<i64>,
}

pub async fn list_movements(headers: HeaderMap, Query(p): Query<PagingParams>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let page = p.page.unwrap_or(1).max(1);
    let page_size = p.page_size.unwrap_or(20).clamp(1, 200);
    let mut conds: Vec<String> = Vec::new();
    let mut vals: Vec<SqlValue> = Vec::new();
    if let Some(mid) = p.medicine_id {
        if mid != 0 {
            conds.push("im.medicine_id = ?".to_string());
            vals.push(SqlValue::Integer(mid));
        }
    }
    let where_sql = if conds.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conds.join(" AND "))
    };
    let total: i64 = match conn.query_row(
        &format!("SELECT COUNT(*) FROM inventory_movements im{where_sql}"),
        rusqlite::params_from_iter(vals.iter()),
        |r| r.get(0),
    ) {
        Ok(v) => v,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let offset = (page - 1) * page_size;
    let sql = format!(
        "SELECT im.id, im.medicine_id, m.name, im.movement_date, im.stock_before, im.stock_after, im.change_type, im.quantity_change, u.full_name, im.note FROM inventory_movements im JOIN medicines m ON m.id = im.medicine_id LEFT JOIN users u ON u.id = im.user_id{where_sql} ORDER BY im.movement_date DESC LIMIT ? OFFSET ?"
    );
    let mut all_vals = vals.clone();
    all_vals.push(SqlValue::Integer(page_size));
    all_vals.push(SqlValue::Integer(offset));
    let mut stmt = match conn.prepare(&sql) {
        Ok(s) => s,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let rows = stmt.query_map(rusqlite::params_from_iter(all_vals.iter()), |row| {
        Ok(json!({
            "id": row.get::<_, i64>(0)?,
            "medicine_id": row.get::<_, i64>(1)?,
            "medicine_name": row.get::<_, String>(2)?,
            "date": iso_dt(&row.get::<_, String>(3)?),
            "stock_before": row.get::<_, i64>(4)?,
            "stock_after": row.get::<_, i64>(5)?,
            "change_type": row.get::<_, String>(6)?,
            "quantity_change": row.get::<_, i64>(7)?,
            "user": row.get::<_, Option<String>>(8)?.unwrap_or_else(|| "Sistem".to_string()),
            "note": row.get::<_, Option<String>>(9)?,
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
    Json(json!({"items": items, "total": total, "page": page, "page_size": page_size, "pages": pages(total, page_size)})).into_response()
}

pub async fn list_users(headers: HeaderMap) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = require_admin(&headers, &conn) {
        return r;
    }
    let mut stmt = match conn.prepare(
        "SELECT u.id, u.username, u.full_name, u.email, u.password_hash, u.is_active, u.theme, u.font_scale, r.name FROM users u LEFT JOIN roles r ON r.id = u.role_id ORDER BY u.full_name",
    ) { Ok(s) => s, Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()) };
    let rows = stmt.query_map([], |row| {
        Ok(auth::CurrentUser {
            id: row.get(0)?,
            username: row.get(1)?,
            full_name: row.get(2)?,
            email: row.get(3)?,
            password_hash: row.get(4)?,
            is_active: row.get::<_, i64>(5)? != 0,
            theme: row.get(6)?,
            font_scale: row.get(7)?,
            role: row.get::<_, Option<String>>(8)?.unwrap_or_default(),
        })
    });
    let mut items = Vec::new();
    match rows {
        Ok(mut rows) => {
            for r in rows.by_ref() {
                match r {
                    Ok(u) => items.push(auth::user_payload(&u)),
                    Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
                }
            }
        }
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
    Json(Value::Array(items)).into_response()
}

pub async fn list_notifications(headers: HeaderMap, Query(p): Query<PagingParams>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let limit = p.limit.unwrap_or(30).clamp(1, 100);
    let where_sql = if p.unread_only.unwrap_or(false) {
        " WHERE is_read = 0"
    } else {
        ""
    };
    let unread: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM notifications WHERE is_read = 0",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let sql = format!(
        "SELECT id, category, title, message, level, is_read, created_at FROM notifications{where_sql} ORDER BY created_at DESC LIMIT ?"
    );
    let mut stmt = match conn.prepare(&sql) {
        Ok(s) => s,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let rows = stmt.query_map([limit], |row| {
        Ok(json!({
            "id": row.get::<_, i64>(0)?,
            "category": row.get::<_, String>(1)?,
            "title": row.get::<_, String>(2)?,
            "message": row.get::<_, String>(3)?,
            "level": row.get::<_, String>(4)?,
            "is_read": row.get::<_, i64>(5)? != 0,
            "created_at": iso_dt(&row.get::<_, String>(6)?),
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
    Json(json!({"unread": unread, "items": items})).into_response()
}

pub async fn list_activities(headers: HeaderMap, Query(p): Query<PagingParams>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let page = p.page.unwrap_or(1).max(1);
    let page_size = p.page_size.unwrap_or(20).clamp(1, 100);
    let mut conds: Vec<String> = Vec::new();
    let mut vals: Vec<SqlValue> = Vec::new();
    if let Some(t) = &p.activity_type {
        if !t.is_empty() {
            conds.push("a.activity_type = ?".to_string());
            vals.push(SqlValue::Text(t.clone()));
        }
    }
    let where_sql = if conds.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conds.join(" AND "))
    };
    let total: i64 = match conn.query_row(
        &format!("SELECT COUNT(*) FROM activity_logs a{where_sql}"),
        rusqlite::params_from_iter(vals.iter()),
        |r| r.get(0),
    ) {
        Ok(v) => v,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let offset = (page - 1) * page_size;
    let sql = format!(
        "SELECT a.id, a.activity_type, a.description, a.object_type, a.object_id, u.full_name, a.created_at FROM activity_logs a LEFT JOIN users u ON u.id = a.user_id{where_sql} ORDER BY a.created_at DESC LIMIT ? OFFSET ?"
    );
    let mut all_vals = vals.clone();
    all_vals.push(SqlValue::Integer(page_size));
    all_vals.push(SqlValue::Integer(offset));
    let mut stmt = match conn.prepare(&sql) {
        Ok(s) => s,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let rows = stmt.query_map(rusqlite::params_from_iter(all_vals.iter()), |row| {
        Ok(json!({
            "id": row.get::<_, i64>(0)?,
            "type": row.get::<_, String>(1)?,
            "description": row.get::<_, String>(2)?,
            "object_type": row.get::<_, Option<String>>(3)?,
            "object_id": row.get::<_, Option<i64>>(4)?,
            "user": row.get::<_, Option<String>>(5)?.unwrap_or_else(|| "Sistem".to_string()),
            "created_at": iso_dt(&row.get::<_, String>(6)?),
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
    Json(json!({"items": items, "total": total, "page": page, "page_size": page_size, "pages": pages(total, page_size)})).into_response()
}

pub async fn import_history(headers: HeaderMap) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = require_admin(&headers, &conn) {
        return r;
    }
    let mut stmt = match conn.prepare(
        "SELECT id, batch_code, import_type, file_name, total_rows, inserted_rows, skipped_rows, created_at FROM import_batches ORDER BY created_at DESC LIMIT 30",
    ) { Ok(s) => s, Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()) };
    let rows = stmt.query_map([], |row| {
        Ok(json!({
            "id": row.get::<_, i64>(0)?,
            "batch_code": row.get::<_, String>(1)?,
            "import_type": row.get::<_, String>(2)?,
            "file_name": row.get::<_, String>(3)?,
            "total_rows": row.get::<_, i64>(4)?,
            "inserted_rows": row.get::<_, i64>(5)?,
            "skipped_rows": row.get::<_, i64>(6)?,
            "created_at": iso_dt(&row.get::<_, String>(7)?),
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

pub const REPORT_TYPES: [(&str, &str); 6] = [
    ("sales", "Laporan Penjualan"),
    ("demand", "Laporan Permintaan Obat"),
    ("prediction", "Laporan Prediksi"),
    ("model_evaluation", "Laporan Evaluasi Model"),
    ("stock", "Laporan Stok"),
    ("procurement", "Laporan Rekomendasi Pengadaan"),
];

pub fn report_title(t: &str) -> Option<&'static str> {
    REPORT_TYPES.iter().find(|(k, _)| *k == t).map(|(_, v)| *v)
}

pub fn model_label(name: &str) -> String {
    match name {
        "random_forest" => "Random Forest Regression".to_string(),
        "decision_tree" => "Decision Tree Regression".to_string(),
        "linear_regression" => "Linear Regression".to_string(),
        other => other.to_string(),
    }
}

pub fn default_range(conn: &Connection) -> (String, String) {
    let bounds: Option<(Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT MIN(sale_date), MAX(sale_date) FROM sales",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok();
    match bounds {
        Some((Some(a), Some(b))) => (a, b),
        _ => {
            let today = chrono::Utc::now().date_naive();
            (
                (today - chrono::Duration::days(30))
                    .format("%Y-%m-%d")
                    .to_string(),
                today.format("%Y-%m-%d").to_string(),
            )
        }
    }
}

pub async fn reports_types(headers: HeaderMap) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    Json(json!(
        REPORT_TYPES
            .iter()
            .map(|(k, v)| json!({"value": k, "label": v}))
            .collect::<Vec<_>>()
    ))
    .into_response()
}

pub async fn reports_range(headers: HeaderMap) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let (start, end) = default_range(&conn);
    Json(json!({"start": start, "end": end})).into_response()
}

#[derive(Deserialize)]
pub struct ReportParams {
    #[serde(default = "def_sales")]
    pub r#type: String,
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub end: Option<String>,
}

fn def_sales() -> String {
    "sales".to_string()
}

pub fn build_report(
    conn: &Connection,
    p: &ReportParams,
    user_name: &str,
) -> Result<Value, Response> {
    let Some(title) = report_title(&p.r#type) else {
        return Err(err(StatusCode::BAD_REQUEST, "Jenis laporan tidak dikenal."));
    };
    if p.r#type != "sales" {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "Jenis laporan belum tersedia di gelombang ini.",
        ));
    }
    let (def_start, def_end) = default_range(conn);
    let start = p.start.clone().unwrap_or(def_start);
    let end = p.end.clone().unwrap_or(def_end);
    if start > end {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "Tanggal awal tidak boleh melebihi tanggal akhir.",
        ));
    }
    use chrono::NaiveDate;
    let fmt_date = |s: &str| {
        NaiveDate::parse_from_str(s, "%Y-%m-%d")
            .map(|d| d.format("%d %b %Y").to_string())
            .unwrap_or_else(|_| s.to_string())
    };
    let meta = json!({
        "Periode": format!("{} - {}", fmt_date(&start), fmt_date(&end)),
        "Label data": "AKTUAL",
        "Dibuat oleh": user_name,
    });
    let mut stmt = conn.prepare(
        "SELECT m.name, m.unit, COALESCE(SUM(s.quantity),0), COALESCE(SUM(s.total_price),0), COUNT(s.id) FROM medicines m JOIN sales s ON s.medicine_id = m.id WHERE s.sale_date BETWEEN ?1 AND ?2 GROUP BY m.id ORDER BY SUM(s.total_price) DESC",
    ).map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;
    let rows_res = stmt
        .query_map(rusqlite::params![start, end], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, f64>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;
    let mut data: Vec<(String, String, i64, f64, i64)> = Vec::new();
    for r in rows_res {
        match r {
            Ok(v) => data.push(v),
            Err(e) => return Err(err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string())),
        }
    }
    let total_qty: i64 = data.iter().map(|d| d.2).sum();
    let total_revenue: f64 = data.iter().map(|d| d.3).sum();
    let transactions: i64 = data.iter().map(|d| d.4).sum();
    let summary = json!([
        ["Estimasi nilai permintaan", format_rupiah(total_revenue)],
        ["Total kuantitas", format!("{} unit", with_dots(total_qty))],
        ["Baris data mingguan", with_dots(transactions)],
        ["Jumlah obat", format!("{} jenis", data.len())],
        [
            "Rata-rata per baris",
            if transactions > 0 {
                format_rupiah(total_revenue / transactions as f64)
            } else {
                "-".to_string()
            }
        ],
    ]);
    let rows: Vec<Value> = data
        .iter()
        .map(|d| json!([d.0, d.1, d.2, format_rupiah(d.3), d.4]))
        .collect();
    let chart: Vec<Value> = data.iter().take(7).map(|d| json!([d.0, d.3])).collect();
    let notes = "Laporan disusun dari data permintaan yang tercatat pada database. Permintaan historis berasal dari transaksi penjualan harian aktual Apotek Pahala (kasir), diagregasi per pekan Senin untuk pemodelan. Stok awal berasal dari opname terakhir.";
    Ok(json!({
        "type": p.r#type,
        "title": title,
        "meta": meta,
        "summary": summary,
        "columns": ["Nama Obat", "Satuan", "Kuantitas", "Estimasi Nilai", "Baris Data"],
        "rows": rows,
        "chart": chart,
        "notes": notes,
        "start": start,
        "end": end,
        "generated_at": chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.6f+00:00").to_string(),
    }))
}
