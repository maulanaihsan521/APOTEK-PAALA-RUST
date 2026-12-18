use axum::Json;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::batch_a::{auth_user, require_admin};
use crate::batch_b::{
    REC_COLS, default_procurement_config, get_json_setting, rec_row, serialize_rec,
};
use crate::batch_d::{log_activity, notify, now_stamp};
use crate::export;
use crate::native::{db, err};

fn round2(x: f64) -> f64 {
    format!("{x:.2}").parse::<f64>().unwrap_or(x)
}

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

pub fn fmt_float0(v: f64) -> String {
    fmt_int_dots(v.round_ties_even() as i64)
}

pub fn title_case(s: &str) -> String {
    let mut out = String::new();
    let mut cap_next = true;
    for ch in s.chars() {
        if ch.is_alphabetic() {
            if cap_next {
                out.extend(ch.to_uppercase());
            } else {
                out.extend(ch.to_lowercase());
            }
            cap_next = false;
        } else {
            out.push(ch);
            cap_next = true;
        }
    }
    out
}

fn urgency(current: i64, min_stock: i64, net: f64, avg_week: f64) -> &'static str {
    if (current as f64) <= min_stock as f64 * 0.5
        || ((current as f64) < min_stock as f64 && net > 0.0)
    {
        "kritis"
    } else if (current as f64) < min_stock as f64 || net >= avg_week * 2.0 {
        "tinggi"
    } else if net > 0.0 {
        "sedang"
    } else {
        "rendah"
    }
}

struct FRun {
    id: i64,
    start_date: String,
}

fn forecast_stored(conn: &Connection, medicine_id: i64, weeks: i64) -> (f64, Option<FRun>) {
    let q = |min_h: bool| -> Option<FRun> {
        let sql = if min_h {
            "SELECT id, start_date FROM prediction_runs WHERE medicine_id = ?1 AND status = 'completed' AND horizon_weeks >= ?2 ORDER BY created_at DESC, id DESC LIMIT 1"
        } else {
            "SELECT id, start_date FROM prediction_runs WHERE medicine_id = ?1 AND status = 'completed' ORDER BY created_at DESC, id DESC LIMIT 1"
        };
        if min_h {
            conn.query_row(sql, rusqlite::params![medicine_id, weeks], |r| {
                Ok(FRun {
                    id: r.get(0)?,
                    start_date: r.get(1)?,
                })
            })
            .ok()
        } else {
            conn.query_row(sql, [medicine_id], |r| {
                Ok(FRun {
                    id: r.get(0)?,
                    start_date: r.get(1)?,
                })
            })
            .ok()
        }
    };
    let run = q(true).or_else(|| q(false));
    match run {
        Some(r) => {
            let sum: f64 = conn.query_row(
                "SELECT COALESCE(SUM(predicted_value),0) FROM prediction_results WHERE run_id = ?1 AND kind = 'forecast' AND week_number <= ?2",
                rusqlite::params![r.id, weeks],
                |row| row.get(0),
            ).unwrap_or(0.0);
            (sum, Some(r))
        }
        None => (0.0, None),
    }
}

pub async fn procurement_generate(headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let user = match auth_user(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let period = body
        .get("period_weeks")
        .and_then(|v| v.as_i64())
        .unwrap_or(4);
    if !(1..=12).contains(&period) {
        return err(StatusCode::UNPROCESSABLE_ENTITY, "Periode tidak valid.");
    }
    let notes: Option<String> = body
        .get("notes")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let config = get_json_setting(&conn, "procurement_settings", &default_procurement_config());
    let cfg_i64 = |k: &str, d: i64| config.get(k).and_then(|v| v.as_i64()).unwrap_or(d);
    let safety_days = cfg_i64("safety_stock_days", 14);
    let lead_days = cfg_i64("lead_time_days", 7);
    let rounding = cfg_i64("rounding_unit", 1).max(1);
    struct Item {
        medicine_id: i64,
        current: i64,
        predicted: f64,
        safety: i64,
        recommended: i64,
        urgency: &'static str,
        reason: String,
        unit_price: f64,
        min_stock: i64,
        forecast_start: String,
    }
    let mut meds: Vec<(i64, String, String, i64, f64, f64)> = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT id, name, unit, min_stock, cost_price, price FROM medicines WHERE is_active = 1 ORDER BY name") {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, Option<f64>>(4)?, r.get::<_, f64>(5)?))) {
            for r in rows.flatten() {
                meds.push((r.0, r.1, r.2, r.3, r.4.unwrap_or(0.0), r.5));
            }
        }
    }
    let mut items: Vec<Item> = Vec::new();
    for (med_id, med_name, med_unit, min_stock, cost_price, price) in &meds {
        let current: i64 = conn
            .query_row(
                "SELECT physical_stock FROM inventory WHERE medicine_id = ?1",
                [med_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let (predicted, run) = forecast_stored(&conn, *med_id, period);
        let Some(run) = run else { continue };
        let avg_week = predicted / (period.max(1) as f64);
        let safety = (avg_week * safety_days as f64 / 7.0).ceil() as i64;
        let lead = (avg_week * lead_days as f64 / 7.0).ceil() as i64;
        let min_gap = (min_stock - current).max(0);
        let net = (predicted + safety as f64 + lead as f64 - current as f64).max(0.0);
        let recommended = ((net.max(min_gap as f64) / rounding as f64).ceil() as i64) * rounding;
        let urg = urgency(current, *min_stock, net, avg_week);
        let reason = format!(
            "Prakiraan {period} pekan {} {}; stok fisik {}; stok pengaman {}; kebutuhan waktu tunggu {}; minimum stok {}.",
            fmt_float0(predicted),
            med_unit,
            fmt_int_dots(current),
            fmt_int_dots(safety),
            fmt_int_dots(lead),
            fmt_int_dots(*min_stock)
        );
        let _ = med_name;
        items.push(Item {
            medicine_id: *med_id,
            current,
            predicted: round2(predicted),
            safety,
            recommended,
            urgency: urg,
            reason,
            unit_price: if *cost_price != 0.0 {
                *cost_price
            } else {
                *price
            },
            min_stock: *min_stock,
            forecast_start: run.start_date.clone(),
        });
    }
    let rank = |u: &str| match u {
        "kritis" => 0,
        "tinggi" => 1,
        "sedang" => 2,
        _ => 3,
    };
    items.sort_by(|a, b| {
        rank(a.urgency).cmp(&rank(b.urgency)).then(
            b.predicted
                .partial_cmp(&a.predicted)
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });
    if items.is_empty() {
        return err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Belum ada hasil prediksi. Jalankan prediksi terlebih dahulu melalui menu Prediksi Permintaan.",
        );
    }
    let today = chrono::Utc::now().format("%Y%m%d").to_string();
    let prefix = format!("PRC-{today}");
    let count_today: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM procurement_recommendations WHERE code LIKE ?1",
            [format!("{prefix}-%")],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let code = format!("{prefix}-{:03}", count_today + 1);
    let mut assumptions = Value::Object(config.clone());
    let starts: Vec<String> = items.iter().map(|i| i.forecast_start.clone()).collect();
    if let Some(min_s) = starts.iter().min() {
        assumptions
            .as_object_mut()
            .map(|m| m.insert("forecast_start".into(), json!(min_s)));
    }
    let stamp = now_stamp();
    if let Err(e) = conn.execute(
        "INSERT INTO procurement_recommendations (code, period_weeks, status, total_estimated_cost, assumptions_json, notes, created_by, created_at, updated_at) VALUES (?1, ?2, 'draft', 0, ?3, ?4, ?5, ?6, ?6)",
        rusqlite::params![code, period, assumptions.to_string(), notes, user.id, stamp],
    ) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string());
    }
    let rec_id = conn.last_insert_rowid();
    let mut total = 0.0f64;
    for it in &items {
        total += it.recommended as f64 * it.unit_price;
        let _ = conn.execute(
            "INSERT INTO procurement_items (recommendation_id, medicine_id, current_stock, predicted_demand, safety_stock, min_stock, recommended_qty, final_qty, unit_price, urgency, reason, adjustment_reason) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8, ?9, ?10, NULL)",
            rusqlite::params![rec_id, it.medicine_id, it.current, it.predicted, it.safety, it.min_stock, it.recommended, it.unit_price, it.urgency, it.reason],
        );
    }
    let total = round2(total);
    let _ = conn.execute(
        "UPDATE procurement_recommendations SET total_estimated_cost = ?1 WHERE id = ?2",
        rusqlite::params![total, rec_id],
    );
    log_activity(
        &conn,
        Some(user.id),
        "procurement",
        &format!("Rekomendasi pengadaan {code} dibuat."),
        Some("procurement"),
        Some(rec_id),
    );
    notify(
        &conn,
        "procurement",
        "Rekomendasi baru",
        &format!("{code} berisi {} usulan pembelian.", items.len()),
        "info",
    );
    let sql = format!("SELECT {REC_COLS} FROM procurement_recommendations WHERE id = ?1");
    match conn.query_row(&sql, [rec_id], rec_row) {
        Ok(rec) => (StatusCode::CREATED, Json(serialize_rec(&conn, &rec, true))).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

fn load_rec(conn: &Connection, id: i64) -> Option<crate::batch_b::Rec> {
    let sql = format!("SELECT {REC_COLS} FROM procurement_recommendations WHERE id = ?1");
    conn.query_row(&sql, [id], rec_row).ok()
}

pub async fn procurement_get(headers: HeaderMap, Path(id): Path<i64>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    match load_rec(&conn, id) {
        Some(rec) => Json(serialize_rec(&conn, &rec, true)).into_response(),
        None => err(StatusCode::NOT_FOUND, "Rekomendasi tidak ditemukan."),
    }
}

pub async fn procurement_approve(headers: HeaderMap, Path(id): Path<i64>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let admin = match require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let Some(rec) = load_rec(&conn, id) else {
        return err(StatusCode::NOT_FOUND, "Rekomendasi tidak ditemukan.");
    };
    if rec.status != "draft" {
        return err(
            StatusCode::BAD_REQUEST,
            "Hanya rekomendasi berstatus draf yang dapat disetujui.",
        );
    }
    let _ = conn.execute(
        "UPDATE procurement_recommendations SET status = 'approved', updated_at = ?1 WHERE id = ?2",
        rusqlite::params![now_stamp(), id],
    );
    log_activity(
        &conn,
        Some(admin.id),
        "procurement",
        &format!("Rekomendasi {} disetujui.", rec.code),
        Some("procurement"),
        Some(id),
    );
    notify(
        &conn,
        "procurement",
        "Rekomendasi disetujui",
        &format!("{} siap dijadikan daftar pembelian.", rec.code),
        "success",
    );
    match load_rec(&conn, id) {
        Some(r) => Json(serialize_rec(&conn, &r, true)).into_response(),
        None => err(StatusCode::NOT_FOUND, "Rekomendasi tidak ditemukan."),
    }
}

pub async fn procurement_cancel(headers: HeaderMap, Path(id): Path<i64>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let admin = match require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let Some(rec) = load_rec(&conn, id) else {
        return err(StatusCode::NOT_FOUND, "Rekomendasi tidak ditemukan.");
    };
    if rec.status == "approved" {
        return err(
            StatusCode::BAD_REQUEST,
            "Rekomendasi yang sudah disetujui tidak dapat dibatalkan.",
        );
    }
    let _ = conn.execute("UPDATE procurement_recommendations SET status = 'cancelled', updated_at = ?1 WHERE id = ?2", rusqlite::params![now_stamp(), id]);
    log_activity(
        &conn,
        Some(admin.id),
        "procurement",
        &format!("Rekomendasi {} dibatalkan.", rec.code),
        Some("procurement"),
        Some(id),
    );
    match load_rec(&conn, id) {
        Some(r) => Json(serialize_rec(&conn, &r, true)).into_response(),
        None => err(StatusCode::NOT_FOUND, "Rekomendasi tidak ditemukan."),
    }
}

pub async fn procurement_edit_item(
    headers: HeaderMap,
    Path((rec_id, item_id)): Path<(i64, i64)>,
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
    let Some(rec) = load_rec(&conn, rec_id) else {
        return err(StatusCode::NOT_FOUND, "Rekomendasi tidak ditemukan.");
    };
    if rec.status != "draft" {
        return err(
            StatusCode::BAD_REQUEST,
            "Perubahan hanya dapat dilakukan pada draf.",
        );
    }
    let item: Option<(i64, String)> = conn.query_row(
        "SELECT pi.id, COALESCE(m.name, '') FROM procurement_items pi LEFT JOIN medicines m ON m.id = pi.medicine_id WHERE pi.id = ?1 AND pi.recommendation_id = ?2",
        rusqlite::params![item_id, rec_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    ).ok();
    let Some((_, med_name)) = item else {
        return err(StatusCode::NOT_FOUND, "Item rekomendasi tidak ditemukan.");
    };
    let final_qty = body.get("final_qty").and_then(|v| v.as_i64()).unwrap_or(0);
    let reason = body
        .get("reason")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if !(0..=1_000_000).contains(&final_qty)
        || reason.chars().count() < 3
        || reason.chars().count() > 400
    {
        return err(StatusCode::UNPROCESSABLE_ENTITY, "Data item tidak valid.");
    }
    let _ = conn.execute(
        "UPDATE procurement_items SET final_qty = ?1, adjustment_reason = ?2 WHERE id = ?3",
        rusqlite::params![final_qty, reason, item_id],
    );
    let total: f64 = conn.query_row(
        "SELECT COALESCE(SUM(final_qty * unit_price),0) FROM procurement_items WHERE recommendation_id = ?1", [rec_id], |r| r.get(0),
    ).unwrap_or(0.0);
    let _ = conn.execute("UPDATE procurement_recommendations SET total_estimated_cost = ?1, updated_at = ?2 WHERE id = ?3", rusqlite::params![round2(total), now_stamp(), rec_id]);
    let name_for_log = if med_name.is_empty() {
        "obat".to_string()
    } else {
        med_name
    };
    log_activity(
        &conn,
        Some(admin.id),
        "procurement",
        &format!("Jumlah {name_for_log} diubah menjadi {final_qty}."),
        Some("procurement_item"),
        Some(item_id),
    );
    match load_rec(&conn, rec_id) {
        Some(r) => Json(serialize_rec(&conn, &r, true)).into_response(),
        None => err(StatusCode::NOT_FOUND, "Rekomendasi tidak ditemukan."),
    }
}

// ---------- reports full + exports ----------

#[derive(Deserialize)]
pub struct ExportParams {
    #[serde(default)]
    pub fmt: Option<String>,
}

pub fn build_report_all(
    conn: &Connection,
    report_type: &str,
    start_in: Option<&str>,
    end_in: Option<&str>,
    user_name: &str,
) -> Result<Value, Response> {
    use crate::batch_a::{REPORT_TYPES, default_range, report_title};
    let Some(_title_static) = report_title(report_type) else {
        return Err(err(StatusCode::BAD_REQUEST, "Jenis laporan tidak dikenal."));
    };
    let title = REPORT_TYPES
        .iter()
        .find(|(k, _)| *k == report_type)
        .map(|(_, v)| *v)
        .unwrap_or(report_type);
    let (def_start, def_end) = default_range(conn);
    let start = start_in.map(|s| s.to_string()).unwrap_or(def_start);
    let end = end_in.map(|s| s.to_string()).unwrap_or(def_end);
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
    let data_note = "Permintaan historis berasal dari transaksi penjualan harian kasir Apotek Pahala (kasir), diagregasi per pekan Senin untuk pemodelan. Stok awal berasal dari opname terakhir.";
    let (columns, rows, summary, chart, notes): (Vec<String>, Vec<Value>, Value, Value, String) =
        match report_type {
            "sales" => {
                let p = crate::batch_a::ReportParams {
                    r#type: "sales".to_string(),
                    start: Some(start.clone()),
                    end: Some(end.clone()),
                };
                let rep = crate::batch_a::build_report(conn, &p, user_name)?;
                let cols: Vec<String> = rep
                    .get("columns")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let rows_v = rep.get("rows").cloned().unwrap_or(json!([]));
                let arr = match rows_v {
                    Value::Array(a) => a,
                    _ => Vec::new(),
                };
                let summ = rep.get("summary").cloned().unwrap_or(json!([]));
                let chart_v = rep.get("chart").cloned().unwrap_or(json!([]));
                return Ok(json!({
                    "type": report_type, "title": title, "meta": meta, "summary": summ,
                    "columns": cols, "rows": arr, "chart": chart_v, "notes": rep.get("notes").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    "start": start, "end": end,
                    "generated_at": chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.6f+00:00").to_string(),
                }));
            }
            "demand" => {
                let mut stmt = conn.prepare(
                "SELECT m.name, COALESCE(SUM(s.quantity),0), COUNT(DISTINCT strftime('%Y-%W', s.sale_date)) FROM medicines m JOIN sales s ON s.medicine_id = m.id WHERE s.sale_date BETWEEN ?1 AND ?2 GROUP BY m.id ORDER BY SUM(s.quantity) DESC",
            ).map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;
                let rows_res = stmt.query_map(rusqlite::params![start, end], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                    ))
                });
                let mut data: Vec<(String, i64, i64)> = Vec::new();
                if let Ok(rows_res) = rows_res {
                    for r in rows_res.flatten() {
                        data.push(r);
                    }
                }
                let total: i64 = data.iter().map(|d| d.1).sum();
                let days = (NaiveDate::parse_from_str(&end, "%Y-%m-%d").unwrap_or_default()
                    - NaiveDate::parse_from_str(&start, "%Y-%m-%d").unwrap_or_default())
                .num_days()
                    + 1;
                let weeks = (days as f64 / 7.0).max(1.0);
                let summary = json!([
                    ["Total permintaan", format!("{} unit", fmt_int_dots(total))],
                    [
                        "Rata-rata per pekan",
                        format!("{} unit", fmt_float0(total as f64 / weeks))
                    ],
                    ["Jumlah obat", format!("{} jenis", data.len())],
                    [
                        "Rentang",
                        format!("{} - {}", fmt_date(&start), fmt_date(&end))
                    ],
                ]);
                let columns: Vec<String> = [
                    "Nama Obat",
                    "Total Permintaan",
                    "Rata-rata per Pekan",
                    "Pekan Aktif",
                ]
                .iter()
                .map(|s| s.to_string())
                .collect();
                let rows: Vec<Value> = data
                    .iter()
                    .map(|d| {
                        let per = crate::batch_a::round1(d.1 as f64 / weeks);
                        json!([d.0, d.1, per, d.2])
                    })
                    .collect();
                let chart: Vec<Value> = data.iter().take(7).map(|d| json!([d.0, d.1])).collect();
                (
                    columns,
                    rows,
                    summary,
                    Value::Array(chart),
                    format!(
                        "{data_note} Nilai rupiah dihitung dari harga jual terakhir pada master obat."
                    ),
                )
            }
            "prediction" => {
                let mut latest: std::collections::HashMap<i64, (i64, String)> =
                    std::collections::HashMap::new();
                if let Ok(mut stmt) = conn.prepare("SELECT id, medicine_id, model_name FROM prediction_runs WHERE status = 'completed' ORDER BY created_at DESC, id DESC") {
                if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?))) {
                    for r in rows.flatten() {
                        latest.entry(r.1).or_insert((r.0, r.2));
                    }
                }
            }
                let mut evals: std::collections::HashMap<
                    (i64, String),
                    (Option<f64>, Option<f64>, Option<f64>, Option<f64>),
                > = std::collections::HashMap::new();
                if let Ok(mut stmt) = conn.prepare(
                    "SELECT medicine_id, model_name, mae, rmse, wape, mape FROM model_evaluations",
                ) {
                    if let Ok(rows) = stmt.query_map([], |r| {
                        Ok((
                            r.get::<_, i64>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, Option<f64>>(2)?,
                            r.get::<_, Option<f64>>(3)?,
                            r.get::<_, Option<f64>>(4)?,
                            r.get::<_, Option<f64>>(5)?,
                        ))
                    }) {
                        for r in rows.flatten() {
                            evals.insert((r.0, r.1), (r.2, r.3, r.4, r.5));
                        }
                    }
                }
                let mut meds: Vec<(i64, String)> = Vec::new();
                if let Ok(mut stmt) =
                    conn.prepare("SELECT id, name FROM medicines WHERE is_active = 1 ORDER BY name")
                {
                    if let Ok(rows) =
                        stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
                    {
                        meds = rows.flatten().collect();
                    }
                }
                let mut data: Vec<Value> = Vec::new();
                let mut total_forecast = 0.0f64;
                for (med_id, med_name) in &meds {
                    let Some((run_id, model)) = latest.get(med_id) else {
                        continue;
                    };
                    let forecast: f64 = conn.query_row(
                    "SELECT COALESCE(SUM(predicted_value),0) FROM prediction_results WHERE run_id = ?1 AND kind = 'forecast' AND week_number <= 4",
                    [run_id], |r| r.get(0),
                ).unwrap_or(0.0);
                    total_forecast += forecast;
                    let ev = evals.get(&(*med_id, model.clone()));
                    let num = |i: usize| -> Value {
                        match ev {
                            Some((a, b, c, d)) => {
                                let v = [a, b, c, d][i];
                                v.map(|x| json!(x)).unwrap_or(json!("-"))
                            }
                            None => json!("-"),
                        }
                    };
                    data.push(json!([
                        med_name,
                        crate::batch_a::model_label(model),
                        forecast.round_ties_even() as i64,
                        num(0),
                        num(1),
                        num(2),
                        num(3)
                    ]));
                }
                let wapes: Vec<f64> = data
                    .iter()
                    .filter_map(|r| r.as_array().and_then(|a| a.get(5)).and_then(|v| v.as_f64()))
                    .collect();
                let mut counts: Vec<(String, i64)> = Vec::new();
                if let Ok(mut stmt) = conn.prepare("SELECT id FROM medicines WHERE is_active = 1") {
                    if let Ok(rows) = stmt.query_map([], |r| r.get::<_, i64>(0)) {
                        for r in rows.flatten() {
                            if let Some((_, model)) = latest.get(&r) {
                                if let Some(entry) = counts.iter_mut().find(|e| &e.0 == model) {
                                    entry.1 += 1;
                                } else {
                                    counts.push((model.clone(), 1));
                                }
                            }
                        }
                    }
                }
                counts.sort_by(|a, b| b.1.cmp(&a.1));
                let selected = if counts.is_empty() {
                    "-".to_string()
                } else {
                    counts
                        .iter()
                        .map(|(n, c)| format!("{} ({})", crate::batch_a::model_label(n), c))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                let avg_wape = if wapes.is_empty() {
                    "-".to_string()
                } else {
                    format!("{:.2}%", wapes.iter().sum::<f64>() / wapes.len() as f64)
                };
                let summary = json!([
                    [
                        "Total prakiraan 4 pekan",
                        format!("{} unit", fmt_float0(total_forecast))
                    ],
                    ["Obat diprediksi", format!("{} jenis", data.len())],
                    ["Rata-rata WAPE", avg_wape],
                    [
                        "Model terpilih",
                        format!("Otomatis per obat \u{b7} {selected}")
                    ],
                ]);
                let columns: Vec<String> = [
                    "Nama Obat",
                    "Model",
                    "Prakiraan 4 Pekan",
                    "MAE",
                    "RMSE",
                    "WAPE (%)",
                    "MAPE (%)",
                ]
                .iter()
                .map(|s| s.to_string())
                .collect();
                let chart: Vec<Value> = data
                    .iter()
                    .take(7)
                    .map(|r| {
                        let a = r.as_array().cloned().unwrap_or_default();
                        json!([
                            a.first().cloned().unwrap_or(Value::Null),
                            a.get(2).cloned().unwrap_or(Value::Null)
                        ])
                    })
                    .collect();
                let notes = "Prakiraan merupakan estimasi model, bukan kepastian. WAPE dipakai sebagai ukuran kesalahan utama karena lebih stabil saat permintaan mingguan rendah. MAPE dihitung pada data uji kronologis; nilai aktual nol tidak diikutkan dalam perhitungan persentase.".to_string();
                (columns, data, summary, Value::Array(chart), notes)
            }
            "model_evaluation" => {
                let mut stmt = conn.prepare(
                "SELECT m.name, ev.model_name, ev.mae, ev.rmse, ev.wape, ev.mape, ev.test_size FROM model_evaluations ev JOIN medicines m ON m.id = ev.medicine_id ORDER BY m.name, ev.model_name",
            ).map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;
                let rows_res = stmt.query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<f64>>(2)?,
                        r.get::<_, Option<f64>>(3)?,
                        r.get::<_, Option<f64>>(4)?,
                        r.get::<_, Option<f64>>(5)?,
                        r.get::<_, i64>(6)?,
                    ))
                });
                let mut rows: Vec<Value> = Vec::new();
                if let Ok(rows_res) = rows_res {
                    for r in rows_res.flatten() {
                        rows.push(json!([
                            r.0,
                            crate::batch_a::model_label(&r.1),
                            r.2,
                            r.3,
                            r.4,
                            r.5,
                            r.6
                        ]));
                    }
                }
                let mut summary: Vec<Value> = Vec::new();
                let mut chart: Vec<Value> = Vec::new();
                if let Ok(mut stmt2) = conn.prepare("SELECT model_name, AVG(mae), AVG(rmse), AVG(wape), AVG(mape) FROM model_evaluations GROUP BY model_name") {
                if let Ok(rows2) = stmt2.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<f64>>(1)?, r.get::<_, Option<f64>>(2)?, r.get::<_, Option<f64>>(3)?, r.get::<_, Option<f64>>(4)?))) {
                    for r in rows2.flatten() {
                        let f2 = |v: Option<f64>| format!("{:.2}", v.unwrap_or(0.0));
                        summary.push(json!([crate::batch_a::model_label(&r.0), format!("MAE {} | RMSE {} | WAPE {}% | MAPE {}%", f2(r.1), f2(r.2), f2(r.3), f2(r.4))]));
                        let label16: String = crate::batch_a::model_label(&r.0).chars().take(16).collect();
                        chart.push(json!([label16, r.3.unwrap_or(0.0)]));
                    }
                }
            }
                summary.push(json!([
                    "Catatan",
                    "Data uji dipisahkan kronologis; tidak ada pengacakan."
                ]));
                let columns: Vec<String> = [
                    "Nama Obat",
                    "Model",
                    "MAE",
                    "RMSE",
                    "WAPE (%)",
                    "MAPE (%)",
                    "Data Uji",
                ]
                .iter()
                .map(|s| s.to_string())
                .collect();
                let notes = "WAPE lebih rendah menunjukkan total kesalahan lebih kecil dibanding total permintaan. MAPE dilaporkan sebagai pembanding; pekan dengan nilai aktual nol tidak diikutkan.".to_string();
                (columns, rows, json!(summary), json!(chart), notes)
            }
            "stock" => {
                let rowsd = crate::batch_a::inventory_rows(conn)?;
                let cnt = |s: &str| {
                    rowsd
                        .iter()
                        .filter(|r| r.get("status").and_then(|v| v.as_str()) == Some(s))
                        .count()
                };
                let summary = json!([
                    ["Jumlah obat", format!("{} jenis", rowsd.len())],
                    [
                        "Total stok fisik",
                        format!(
                            "{} unit",
                            fmt_int_dots(
                                rowsd
                                    .iter()
                                    .map(|r| r
                                        .get("physical_stock")
                                        .and_then(|v| v.as_i64())
                                        .unwrap_or(0))
                                    .sum()
                            )
                        )
                    ],
                    ["Stok aman", format!("{} obat", cnt("aman"))],
                    [
                        "Perlu perhatian",
                        format!("{} obat", cnt("perlu_perhatian"))
                    ],
                    ["Kritis", format!("{} obat", cnt("kritis"))],
                ]);
                let columns: Vec<String> = [
                    "Kode",
                    "Nama Obat",
                    "Stok Sistem",
                    "Stok Fisik",
                    "Selisih",
                    "Minimum",
                    "Status",
                    "Tanggal Opname",
                ]
                .iter()
                .map(|s| s.to_string())
                .collect();
                let rows: Vec<Value> = rowsd
                    .iter()
                    .map(|r| {
                        let status_title = title_case(
                            r.get("status")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .replace('_', " ")
                                .as_str(),
                        );
                        json!([
                            r.get("code").cloned().unwrap_or(Value::Null),
                            r.get("name").cloned().unwrap_or(Value::Null),
                            r.get("system_stock").cloned().unwrap_or(Value::Null),
                            r.get("physical_stock").cloned().unwrap_or(Value::Null),
                            r.get("difference").cloned().unwrap_or(Value::Null),
                            r.get("min_stock").cloned().unwrap_or(Value::Null),
                            status_title,
                            r.get("last_opname_date")
                                .cloned()
                                .filter(|v| !v.is_null())
                                .unwrap_or(json!("-")),
                        ])
                    })
                    .collect();
                let chart: Vec<Value> = rowsd
                    .iter()
                    .take(7)
                    .map(|r| {
                        json!([
                            r.get("name").cloned().unwrap_or(Value::Null),
                            r.get("physical_stock")
                                .and_then(|v| v.as_f64())
                                .unwrap_or(0.0)
                        ])
                    })
                    .collect();
                let notes = "Stok bersumber dari stock opname terakhir. Tanggal opname ditampilkan agar posisi stok tidak dibaca sebagai kondisi harian terkini.".to_string();
                (columns, rows, summary, Value::Array(chart), notes)
            }
            "procurement" => {
                let latest_rec = {
                    let sql = format!(
                        "SELECT {} FROM procurement_recommendations ORDER BY created_at DESC LIMIT 1",
                        crate::batch_b::REC_COLS
                    );
                    conn.query_row(&sql, [], crate::batch_b::rec_row).ok()
                };
                match latest_rec {
                    None => {
                        let columns: Vec<String> =
                            ["Nama Obat", "Stok", "Prediksi", "Saran", "Final", "Urgensi"]
                                .iter()
                                .map(|s| s.to_string())
                                .collect();
                        (
                            columns,
                            Vec::new(),
                            json!([["Status", "Belum ada rekomendasi pengadaan"]]),
                            json!([]),
                            "Buat rekomendasi terlebih dahulu melalui menu Rekomendasi Pengadaan."
                                .to_string(),
                        )
                    }
                    Some(rec) => {
                        let ser = crate::batch_b::serialize_rec(conn, &rec, true);
                        let items = ser
                            .get("items")
                            .and_then(|v| v.as_array())
                            .cloned()
                            .unwrap_or_default();
                        let summary = json!([
                            ["Kode rekomendasi", rec.code.clone()],
                            ["Status", title_case(&rec.status)],
                            ["Periode", format!("{} pekan", rec.period_weeks)],
                            ["Jumlah item", format!("{} obat", items.len())],
                            [
                                "Total perkiraan",
                                crate::batch_a::format_rupiah(
                                    rec.total_estimated_cost.unwrap_or(0.0)
                                )
                            ],
                        ]);
                        let columns: Vec<String> = [
                            "Nama Obat",
                            "Stok Saat Ini",
                            "Prediksi Kebutuhan",
                            "Stok Pengaman",
                            "Rekomendasi",
                            "Jumlah Final",
                            "Urgensi",
                        ]
                        .iter()
                        .map(|s| s.to_string())
                        .collect();
                        let rows: Vec<Value> = items
                            .iter()
                            .map(|it| {
                                json!([
                                    it.get("name")
                                        .cloned()
                                        .filter(|v| v.as_str() != Some(""))
                                        .unwrap_or(json!("-")),
                                    it.get("current_stock").cloned().unwrap_or(Value::Null),
                                    it.get("predicted_demand")
                                        .and_then(|v| v.as_f64())
                                        .map(|x| x.round_ties_even() as i64)
                                        .map(|x| json!(x))
                                        .unwrap_or(Value::Null),
                                    it.get("safety_stock").cloned().unwrap_or(Value::Null),
                                    it.get("recommended_qty").cloned().unwrap_or(Value::Null),
                                    it.get("final_qty").cloned().unwrap_or(Value::Null),
                                    title_case(
                                        it.get("urgency").and_then(|v| v.as_str()).unwrap_or("")
                                    ),
                                ])
                            })
                            .collect();
                        let chart: Vec<Value> = items
                            .iter()
                            .take(7)
                            .map(|it| {
                                json!([
                                    it.get("name")
                                        .cloned()
                                        .filter(|v| v.as_str() != Some(""))
                                        .unwrap_or(json!("-")),
                                    it.get("final_qty").and_then(|v| v.as_f64()).unwrap_or(0.0),
                                ])
                            })
                            .collect();
                        let notes = "Rekomendasi dihitung dari prakiraan permintaan, stok fisik, stok pengaman, dan lead time. Angka adalah usulan yang perlu ditinjau manajemen.".to_string();
                        (columns, rows, summary, Value::Array(chart), notes)
                    }
                }
            }
            _ => unreachable!(),
        };
    Ok(json!({
        "type": report_type,
        "title": title,
        "meta": meta,
        "summary": summary,
        "columns": columns,
        "rows": rows,
        "chart": chart,
        "notes": notes,
        "start": start,
        "end": end,
        "generated_at": chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.6f+00:00").to_string(),
    }))
}

pub async fn reports_summary_full(
    headers: HeaderMap,
    Query(p): Query<crate::batch_a::ReportParams>,
) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let user = match auth_user(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    match build_report_all(
        &conn,
        &p.r#type,
        p.start.as_deref(),
        p.end.as_deref(),
        &user.full_name,
    ) {
        Ok(v) => Json(v).into_response(),
        Err(resp) => resp,
    }
}

fn meta_vec(v: &Value) -> Vec<(String, String)> {
    match v.get("meta") {
        Some(Value::Object(m)) => m
            .iter()
            .map(|(k, val)| (k.clone(), val.as_str().unwrap_or("").to_string()))
            .collect(),
        _ => Vec::new(),
    }
}

fn summary_pairs(v: &Value) -> Vec<(String, String)> {
    match v.get("summary") {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|row| {
                let arr = row.as_array()?;
                Some((
                    arr.first()
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    arr.get(1)
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                ))
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn chart_pairs(v: &Value) -> Vec<(String, f64)> {
    match v.get("chart") {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|row| {
                let arr = row.as_array()?;
                Some((
                    arr.first()
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    arr.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0),
                ))
            })
            .collect(),
        _ => Vec::new(),
    }
}

#[derive(Deserialize)]
pub struct ReportExportParams {
    #[serde(default = "def_sales")]
    pub r#type: String,
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub end: Option<String>,
    #[serde(default)]
    pub fmt: Option<String>,
}

fn def_sales() -> String {
    "sales".to_string()
}

pub async fn reports_export(headers: HeaderMap, Query(p): Query<ReportExportParams>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let user = match auth_user(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let report = match build_report_all(
        &conn,
        &p.r#type,
        p.start.as_deref(),
        p.end.as_deref(),
        &user.full_name,
    ) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let fmt = p.fmt.clone().unwrap_or_else(|| "pdf".to_string());
    let title = report
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let columns: Vec<String> = report
        .get("columns")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let rows: Vec<Vec<Value>> = report
        .get("rows")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .map(|r| r.as_array().cloned().unwrap_or_default())
                .collect()
        })
        .unwrap_or_default();
    let meta = meta_vec(&report);
    let base_name = format!(
        "{}_{}_{}",
        title.replace(' ', "_"),
        p.start.clone().unwrap_or_default(),
        p.end.clone().unwrap_or_default()
    )
    .trim_matches('_')
    .to_string();
    if fmt == "xlsx" {
        return export::excel_response(&columns, &rows, &base_name, &title, &meta);
    }
    if fmt == "csv" {
        return export::csv_response(&columns, &rows, &base_name);
    }
    if fmt != "pdf" {
        return err(
            StatusCode::BAD_REQUEST,
            "Format ekspor harus pdf, xlsx, atau csv.",
        );
    }
    let max_rows = 80usize;
    let total_rows = rows.len();
    let shown: Vec<Vec<Value>> = rows.into_iter().take(max_rows).collect();
    let mut notes = report
        .get("notes")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if total_rows > max_rows {
        notes.push_str(&format!(" Tabel menampilkan {max_rows} dari {total_rows} baris; ekspor Excel memuat seluruh data."));
    }
    export::pdf_response(
        &title,
        &meta,
        &summary_pairs(&report),
        &columns,
        &shown,
        &base_name,
        &chart_pairs(&report),
        if notes.is_empty() { None } else { Some(&notes) },
        columns.len() > 5,
    )
}

pub async fn sales_export(
    headers: HeaderMap,
    Query(p): Query<crate::batch_a::SalesParams>,
    Query(ep): Query<ExportParams>,
) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let mut conds: Vec<String> = Vec::new();
    let mut vals: Vec<rusqlite::types::Value> = Vec::new();
    let term = p.q.trim().to_string();
    if !term.is_empty() {
        conds.push("(s.transaction_code LIKE ? OR m.name LIKE ? OR m.code LIKE ?)".to_string());
        for _ in 0..3 {
            vals.push(rusqlite::types::Value::Text(format!("%{term}%")));
        }
    }
    if let Some(mid) = p.medicine_id {
        if mid != 0 {
            conds.push("s.medicine_id = ?".to_string());
            vals.push(rusqlite::types::Value::Integer(mid));
        }
    }
    if let Some(start) = &p.start {
        conds.push("s.sale_date >= ?".to_string());
        vals.push(rusqlite::types::Value::Text(start.clone()));
    }
    if let Some(end) = &p.end {
        conds.push("s.sale_date <= ?".to_string());
        vals.push(rusqlite::types::Value::Text(end.clone()));
    }
    let where_sql = if conds.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conds.join(" AND "))
    };
    let sql = format!(
        "SELECT s.transaction_code, s.sale_date, m.code, m.name, s.quantity, m.unit, s.unit_price, s.total_price, s.source FROM sales s JOIN medicines m ON m.id = s.medicine_id{where_sql} ORDER BY s.sale_date DESC"
    );
    let mut stmt = match conn.prepare(&sql) {
        Ok(s) => s,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let rows_res = stmt.query_map(rusqlite::params_from_iter(vals.iter()), |r| {
        Ok(json!([
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, f64>(6)?,
            r.get::<_, f64>(7)?,
            r.get::<_, Option<String>>(8)?
        ]))
    });
    let mut rows: Vec<Vec<Value>> = Vec::new();
    match rows_res {
        Ok(mut rr) => {
            for r in rr.by_ref() {
                match r {
                    Ok(v) => rows.push(v.as_array().cloned().unwrap_or_default()),
                    Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
                }
            }
        }
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
    let headers: Vec<String> = [
        "ID Transaksi",
        "Tanggal",
        "Kode Obat",
        "Nama Obat",
        "Jumlah",
        "Satuan",
        "Harga Satuan",
        "Total Harga",
        "Sumber",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let meta = vec![
        (
            "Periode".to_string(),
            format!(
                "{} s.d. {}",
                p.start.clone().unwrap_or_else(|| "awal".to_string()),
                p.end.clone().unwrap_or_else(|| "akhir".to_string())
            ),
        ),
        ("Jumlah baris".to_string(), rows.len().to_string()),
    ];
    if ep.fmt.as_deref() == Some("xlsx") {
        export::excel_response(&headers, &rows, "Data_Penjualan", "Data Penjualan", &meta)
    } else {
        export::csv_response(&headers, &rows, "Data_Penjualan")
    }
}

pub async fn weather_export(
    headers: HeaderMap,
    Query(p): Query<crate::batch_a::WeatherParams>,
    Query(ep): Query<ExportParams>,
) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let mut conds: Vec<String> = Vec::new();
    let mut vals: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(start) = &p.start {
        conds.push("weather_date >= ?".to_string());
        vals.push(rusqlite::types::Value::Text(start.clone()));
    }
    if let Some(end) = &p.end {
        conds.push("weather_date <= ?".to_string());
        vals.push(rusqlite::types::Value::Text(end.clone()));
    }
    let where_sql = if conds.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conds.join(" AND "))
    };
    let sql = format!(
        "SELECT weather_date, temperature, rainfall, humidity, source FROM weather_data{where_sql} ORDER BY weather_date"
    );
    let mut stmt = match conn.prepare(&sql) {
        Ok(s) => s,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let rows_res = stmt.query_map(rusqlite::params_from_iter(vals.iter()), |r| {
        Ok(json!([
            r.get::<_, String>(0)?,
            r.get::<_, f64>(1)?,
            r.get::<_, f64>(2)?,
            r.get::<_, f64>(3)?,
            r.get::<_, Option<String>>(4)?
        ]))
    });
    let mut rows: Vec<Vec<Value>> = Vec::new();
    match rows_res {
        Ok(mut rr) => {
            for r in rr.by_ref() {
                match r {
                    Ok(v) => rows.push(v.as_array().cloned().unwrap_or_default()),
                    Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
                }
            }
        }
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
    let headers: Vec<String> = [
        "Tanggal",
        "Suhu (\u{b0}C)",
        "Curah Hujan (mm)",
        "Kelembapan (%)",
        "Sumber",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let meta = vec![
        (
            "Periode".to_string(),
            format!(
                "{} s.d. {}",
                p.start.clone().unwrap_or_else(|| "awal".to_string()),
                p.end.clone().unwrap_or_else(|| "akhir".to_string())
            ),
        ),
        ("Jumlah baris".to_string(), rows.len().to_string()),
    ];
    if ep.fmt.as_deref() == Some("xlsx") {
        export::excel_response(&headers, &rows, "Data_Cuaca", "Data Cuaca Harian", &meta)
    } else {
        export::csv_response(&headers, &rows, "Data_Cuaca")
    }
}

pub async fn inventory_export(headers: HeaderMap, Query(ep): Query<ExportParams>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let inv = match crate::batch_a::inventory_rows(&conn) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let rows_v: Vec<Value> = inv
        .iter()
        .map(|r| {
            json!([
                r.get("code").cloned().unwrap_or(Value::Null),
                r.get("name").cloned().unwrap_or(Value::Null),
                r.get("category").cloned().unwrap_or(Value::Null),
                r.get("unit").cloned().unwrap_or(Value::Null),
                r.get("system_stock").cloned().unwrap_or(Value::Null),
                r.get("physical_stock").cloned().unwrap_or(Value::Null),
                r.get("difference").cloned().unwrap_or(Value::Null),
                r.get("min_stock").cloned().unwrap_or(Value::Null),
                title_case(
                    &r.get("status")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .replace('_', " ")
                ),
                r.get("last_opname_date")
                    .cloned()
                    .filter(|v| !v.is_null())
                    .unwrap_or(json!("-")),
            ])
        })
        .collect();
    let rows: Vec<Vec<Value>> = rows_v
        .iter()
        .map(|v| v.as_array().cloned().unwrap_or_default())
        .collect();
    let headers: Vec<String> = [
        "Kode Obat",
        "Nama Obat",
        "Kategori",
        "Satuan",
        "Stok Sistem",
        "Stok Fisik",
        "Selisih",
        "Minimum Stok",
        "Status",
        "Tanggal Opname",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let meta = vec![
        ("Jumlah obat".to_string(), rows.len().to_string()),
        (
            "Sumber".to_string(),
            "Stock opname terakhir (data aktual)".to_string(),
        ),
    ];
    if ep.fmt.as_deref() == Some("xlsx") {
        export::excel_response(
            &headers,
            &rows,
            "Data_Stok",
            "Laporan Persediaan Obat",
            &meta,
        )
    } else {
        export::csv_response(&headers, &rows, "Data_Stok")
    }
}

pub async fn prediction_export(
    headers: HeaderMap,
    Path(run_id): Path<i64>,
    Query(ep): Query<ExportParams>,
) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let run = match crate::batch_b::latest_run_any(&conn, run_id) {
        Some(v) => v,
        None => return err(StatusCode::NOT_FOUND, "Riwayat prediksi tidak ditemukan."),
    };
    let med: Option<(String, String)> = conn
        .query_row(
            "SELECT name, unit FROM medicines WHERE id = ?1",
            [run.medicine_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok();
    let Some((med_name, med_unit)) = med else {
        return err(StatusCode::NOT_FOUND, "Riwayat prediksi tidak ditemukan.");
    };
    let payload = crate::batch_b::serialize_run(&conn, &run);
    let model_label_v = payload
        .get("model_label")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let mut stmt = match conn.prepare("SELECT week_number, target_date, predicted_value, lower_bound, upper_bound FROM prediction_results WHERE run_id = ?1 AND kind = 'forecast' ORDER BY week_number") {
        Ok(s) => s,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let rows_res = stmt.query_map([run_id], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, f64>(2)?,
            r.get::<_, Option<f64>>(3)?,
            r.get::<_, Option<f64>>(4)?,
        ))
    });
    let mut forecasts: Vec<(i64, String, f64, Option<f64>, Option<f64>)> = Vec::new();
    if let Ok(mut rr) = rows_res {
        for r in rr.by_ref().flatten() {
            forecasts.push(r);
        }
    }
    let headers: Vec<String> = [
        "Pekan",
        "Tanggal",
        "Prediksi (unit)",
        "Batas Bawah",
        "Batas Atas",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let last_date = forecasts
        .last()
        .map(|f| f.1.clone())
        .unwrap_or_else(|| run.start_date.clone().unwrap_or_default());
    let start_s = run.start_date.clone().unwrap_or_default();
    let meta = vec![
        ("Periode".to_string(), format!("{start_s} s.d. {last_date}")),
        ("Obat".to_string(), med_name.clone()),
        ("Model".to_string(), model_label_v.clone()),
    ];
    let fmt = ep.fmt.clone().unwrap_or_else(|| "csv".to_string());
    let med_code: String = conn
        .query_row(
            "SELECT code FROM medicines WHERE id = ?1",
            [run.medicine_id],
            |r| r.get(0),
        )
        .unwrap_or_default();
    let fname = format!("Prediksi_{med_code}");
    if fmt == "xlsx" {
        let rows_v: Vec<Value> = forecasts
            .iter()
            .map(|f| json!([f.0, f.1, f.2, f.3, f.4]))
            .collect();
        let rows: Vec<Vec<Value>> = rows_v
            .iter()
            .map(|v| v.as_array().cloned().unwrap_or_default())
            .collect();
        return export::excel_response(
            &headers,
            &rows,
            &fname,
            &format!("Prediksi Permintaan - {med_name}"),
            &meta,
        );
    }
    if fmt == "pdf" {
        let metrics = payload
            .get("metrics")
            .and_then(|m| m.get(&run.model_name))
            .cloned()
            .unwrap_or(json!({}));
        let mf = |k: &str| -> String {
            match metrics.get(k) {
                Some(Value::Number(n)) => n.to_string(),
                Some(v) => v.to_string(),
                None => "-".to_string(),
            }
        };
        let total_forecast: f64 = forecasts.iter().map(|f| f.2).sum();
        let summary = vec![
            ("Obat".to_string(), med_name.clone()),
            ("Model".to_string(), model_label_v.clone()),
            (
                "Horizon".to_string(),
                format!("{} pekan", run.horizon_weeks),
            ),
            ("MAE".to_string(), format!("{} unit", mf("mae"))),
            ("RMSE".to_string(), format!("{} unit", mf("rmse"))),
            ("WAPE".to_string(), format!("{}%", mf("wape"))),
            ("MAPE".to_string(), format!("{}%", mf("mape"))),
            (
                "Total prakiraan".to_string(),
                format!("{} {}", fmt_float0(total_forecast), med_unit),
            ),
        ];
        let pdf_headers: Vec<String> =
            ["Pekan", "Tanggal", "Prediksi", "Batas Bawah", "Batas Atas"]
                .iter()
                .map(|s| s.to_string())
                .collect();
        let pdf_rows_v: Vec<Value> = forecasts
            .iter()
            .map(|f| {
                json!([
                    f.0,
                    f.1,
                    fmt_float0(f.2),
                    fmt_float0(f.3.unwrap_or(0.0)),
                    fmt_float0(f.4.unwrap_or(0.0))
                ])
            })
            .collect();
        let pdf_rows: Vec<Vec<Value>> = pdf_rows_v
            .iter()
            .map(|v| v.as_array().cloned().unwrap_or_default())
            .collect();
        let chart: Vec<(String, f64)> = forecasts
            .iter()
            .map(|f| {
                let label = chrono::NaiveDate::parse_from_str(&f.1, "%Y-%m-%d")
                    .map(|d| d.format("%d %b").to_string())
                    .unwrap_or_else(|_| f.1.clone());
                (label, f.2)
            })
            .collect();
        return export::pdf_response(
            &format!("Prediksi Permintaan - {med_name}"),
            &meta,
            &summary,
            &pdf_headers,
            &pdf_rows,
            &fname,
            &chart,
            Some(
                "Prakiraan merupakan estimasi model dan bukan kepastian. Cuaca horizon menggunakan skenario normal iklim.",
            ),
            false,
        );
    }
    let rows_v: Vec<Value> = forecasts
        .iter()
        .map(|f| json!([f.0, f.1, f.2, f.3, f.4]))
        .collect();
    let rows: Vec<Vec<Value>> = rows_v
        .iter()
        .map(|v| v.as_array().cloned().unwrap_or_default())
        .collect();
    export::csv_response(&headers, &rows, &fname)
}

pub async fn procurement_export(
    headers: HeaderMap,
    Path(id): Path<i64>,
    Query(ep): Query<ExportParams>,
) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let Some(rec) = load_rec(&conn, id) else {
        return err(StatusCode::NOT_FOUND, "Rekomendasi tidak ditemukan.");
    };
    let data = serialize_rec(&conn, &rec, true);
    let items = data
        .get("items")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let table_rows_v: Vec<Value> = items
        .iter()
        .map(|it| {
            json!([
                it.get("name").cloned().unwrap_or(Value::Null),
                fmt_int_dots(
                    it.get("current_stock")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0)
                ),
                fmt_float0(
                    it.get("predicted_demand")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0)
                ),
                fmt_int_dots(it.get("safety_stock").and_then(|v| v.as_i64()).unwrap_or(0)),
                fmt_int_dots(
                    it.get("recommended_qty")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0)
                ),
                fmt_int_dots(it.get("final_qty").and_then(|v| v.as_i64()).unwrap_or(0)),
                format!(
                    "Rp {}",
                    fmt_float0(it.get("subtotal").and_then(|v| v.as_f64()).unwrap_or(0.0))
                ),
                title_case(it.get("urgency").and_then(|v| v.as_str()).unwrap_or("")),
            ])
        })
        .collect();
    let table_rows: Vec<Vec<Value>> = table_rows_v
        .iter()
        .map(|v| v.as_array().cloned().unwrap_or_default())
        .collect();
    let meta = vec![
        ("Periode".to_string(), format!("{} pekan", rec.period_weeks)),
        ("Status".to_string(), title_case(&rec.status)),
        ("Kode".to_string(), rec.code.clone()),
    ];
    let fmt = ep.fmt.clone().unwrap_or_else(|| "pdf".to_string());
    let xlsx_headers: Vec<String> = [
        "Nama Obat",
        "Stok Saat Ini",
        "Prediksi Kebutuhan",
        "Stok Pengaman",
        "Rekomendasi",
        "Jumlah Final",
        "Subtotal",
        "Urgensi",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if fmt == "xlsx" {
        return export::excel_response(
            &xlsx_headers,
            &table_rows,
            &format!("Pengadaan_{}", rec.code),
            "Rekomendasi Pengadaan",
            &meta,
        );
    }
    if fmt == "csv" {
        return export::csv_response(
            &xlsx_headers,
            &table_rows,
            &format!("Pengadaan_{}", rec.code),
        );
    }
    let summary = vec![
        ("Kode rekomendasi".to_string(), rec.code.clone()),
        ("Status".to_string(), title_case(&rec.status)),
        (
            "Periode pengadaan".to_string(),
            format!("{} pekan", rec.period_weeks),
        ),
        ("Jumlah item".to_string(), items.len().to_string()),
        (
            "Total perkiraan biaya".to_string(),
            format!("Rp {}", fmt_float0(rec.total_estimated_cost.unwrap_or(0.0))),
        ),
    ];
    let pdf_headers: Vec<String> = [
        "Nama Obat",
        "Stok",
        "Prediksi",
        "Safety",
        "Saran",
        "Final",
        "Subtotal",
        "Urgensi",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let chart: Vec<(String, f64)> = items
        .iter()
        .take(8)
        .map(|it| {
            let name: String = it
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .chars()
                .take(14)
                .collect();
            (
                name,
                it.get("final_qty").and_then(|v| v.as_i64()).unwrap_or(0) as f64,
            )
        })
        .collect();
    export::pdf_response(
        "Rekomendasi Pengadaan Obat",
        &meta,
        &summary,
        &pdf_headers,
        &table_rows,
        &format!("Pengadaan_{}", rec.code),
        &chart,
        Some(
            "Rekomendasi dihitung dari prakiraan permintaan dikurangi stok fisik, ditambah stok pengaman dan kebutuhan lead time. Angka merupakan usulan, bukan keputusan otomatis.",
        ),
        true,
    )
}
