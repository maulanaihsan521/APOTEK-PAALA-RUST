use axum::Json;
use axum::extract::Query;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use chrono::{Datelike, NaiveDate};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

use crate::batch_a::{auth_user, inventory_rows, iso_dt, round1};
use crate::native::db;

fn round2(x: f64) -> f64 {
    format!("{x:.2}").parse::<f64>().unwrap_or(x)
}

fn monday(d: NaiveDate) -> NaiveDate {
    d - chrono::Duration::days(d.weekday().num_days_from_monday() as i64)
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

fn weekly_sales(
    conn: &Connection,
    medicine_id: Option<i64>,
    limit_weeks: i64,
) -> BTreeMap<NaiveDate, i64> {
    let sql = if let Some(mid) = medicine_id {
        format!("SELECT sale_date, quantity FROM sales WHERE medicine_id = {mid}")
    } else {
        "SELECT sale_date, quantity FROM sales".to_string()
    };
    let mut stmt = match conn.prepare(&sql) {
        Ok(s) => s,
        Err(_) => return BTreeMap::new(),
    };
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)));
    let mut values: BTreeMap<NaiveDate, i64> = BTreeMap::new();
    if let Ok(mut rows) = rows {
        for r in rows.by_ref().flatten() {
            if let Some(d) = parse_date(&r.0) {
                *values.entry(monday(d)).or_insert(0) += r.1;
            }
        }
    }
    if values.is_empty() {
        return values;
    }
    let first_week = *values.keys().next().unwrap();
    let last_week = *values.keys().last().unwrap();
    let mut full: BTreeMap<NaiveDate, i64> = BTreeMap::new();
    let mut cur = first_week;
    while cur <= last_week {
        full.insert(cur, values.get(&cur).copied().unwrap_or(0));
        cur += chrono::Duration::days(7);
    }
    let keys: Vec<NaiveDate> = full
        .keys()
        .rev()
        .take(limit_weeks.max(0) as usize)
        .rev()
        .cloned()
        .collect();
    full.retain(|k, _| keys.contains(k));
    full
}

#[derive(Deserialize)]
pub struct DashboardParams {
    #[serde(default)]
    pub weeks: Option<i64>,
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub end: Option<String>,
}

pub async fn dashboard_overview(headers: HeaderMap, Query(p): Query<DashboardParams>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let weeks_in = p.weeks.unwrap_or(4);
    let weeks: i64 = if [4, 12, 26, 52].contains(&weeks_in) {
        weeks_in
    } else {
        4
    };
    let max_date: Option<NaiveDate> = conn
        .query_row("SELECT MAX(sale_date) FROM sales", [], |r| {
            r.get::<_, Option<String>>(0)
        })
        .ok()
        .flatten()
        .and_then(|s| parse_date(&s));
    let (start, end): (NaiveDate, NaiveDate) = match max_date {
        None => {
            let today = chrono::Utc::now().date_naive();
            (today - chrono::Duration::days(weeks * 7), today)
        }
        Some(maxd) => {
            let end = p.end.as_deref().and_then(parse_date).unwrap_or(maxd);
            let start = p
                .start
                .as_deref()
                .and_then(parse_date)
                .unwrap_or_else(|| end - chrono::Duration::days(weeks * 7 - 1));
            (start, end)
        }
    };
    let period_days = (end - start).num_days() + 1;
    let prev_end = start - chrono::Duration::days(1);
    let prev_start = prev_end - chrono::Duration::days(period_days - 1);
    let totals = |a: NaiveDate, b: NaiveDate| -> (f64, i64) {
        conn.query_row(
            "SELECT COALESCE(SUM(total_price),0), COALESCE(SUM(quantity),0) FROM sales WHERE sale_date BETWEEN ?1 AND ?2",
            rusqlite::params![a.format("%Y-%m-%d").to_string(), b.format("%Y-%m-%d").to_string()],
            |r| Ok((r.get::<_, f64>(0)?, r.get::<_, i64>(1)?)),
        ).unwrap_or((0.0, 0))
    };
    let (cur_rev, cur_dem) = totals(start, end);
    let (prev_rev, prev_dem) = totals(prev_start, prev_end);
    let priority_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM medicines WHERE is_priority = 1 AND is_active = 1",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    // latest runs per medicine (completed, created_at desc, id desc)
    let mut latest: HashMap<i64, (i64, String)> = HashMap::new();
    let mut latest_order: Vec<(i64, i64, String)> = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT id, medicine_id, model_name FROM prediction_runs WHERE status = 'completed' ORDER BY created_at DESC, id DESC") {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?))) {
            for r in rows.flatten() {
                match latest.entry(r.1) {
                    std::collections::hash_map::Entry::Vacant(e) => {
                        e.insert((r.0, r.2.clone()));
                        latest_order.push((r.1, r.0, r.2));
                    }
                    std::collections::hash_map::Entry::Occupied(_) => {}
                }
            }
        }
    }
    let mut priority_wapes: Vec<f64> = Vec::new();
    let mut all_wapes: Vec<f64> = Vec::new();
    let mut priority_mapes: Vec<f64> = Vec::new();
    let mut all_mapes: Vec<f64> = Vec::new();
    for (med_id, _run_id, model) in &latest_order {
        let ev: Option<(Option<f64>, Option<f64>, i64)> = conn.query_row(
            "SELECT ev.mape, ev.wape, m.is_priority FROM model_evaluations ev JOIN medicines m ON m.id = ev.medicine_id WHERE ev.medicine_id = ?1 AND ev.model_name = ?2 AND ev.wape IS NOT NULL LIMIT 1",
            rusqlite::params![med_id, model],
            |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)?)),
        ).ok();
        if let Some((mape, wape, is_pri)) = ev {
            if let Some(w) = wape {
                all_wapes.push(w);
                if is_pri != 0 {
                    priority_wapes.push(w);
                }
            }
            if let Some(m) = mape {
                all_mapes.push(m);
                if is_pri != 0 {
                    priority_mapes.push(m);
                }
            }
        }
    }
    let wape_values: Vec<f64> = if !priority_wapes.is_empty() {
        priority_wapes
    } else {
        all_wapes
    };
    let mape_values: Vec<f64> = if !priority_mapes.is_empty() {
        priority_mapes
    } else {
        all_mapes
    };
    let wape_opt: Option<f64> = if wape_values.is_empty() {
        None
    } else {
        Some(round2(
            wape_values.iter().sum::<f64>() / wape_values.len() as f64,
        ))
    };
    let mape_opt: Option<f64> = if mape_values.is_empty() {
        None
    } else {
        Some(round2(
            mape_values.iter().sum::<f64>() / mape_values.len() as f64,
        ))
    };
    let weekly = weekly_sales(&conn, None, weeks);
    let weeks_sorted: Vec<NaiveDate> = weekly
        .keys()
        .rev()
        .take(weeks as usize)
        .rev()
        .cloned()
        .collect();
    let mut backtest_map: HashMap<String, f64> = HashMap::new();
    let mut forecast_by_week: HashMap<i64, f64> = HashMap::new();
    for (_med, run_id, _model) in &latest_order {
        if let Ok(mut stmt) = conn.prepare("SELECT kind, week_number, target_date, predicted_value FROM prediction_results WHERE run_id = ?1") {
            if let Ok(rows) = stmt.query_map([run_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, f64>(3)?))) {
                for r in rows.flatten() {
                    if r.0 == "backtest" {
                        *backtest_map.entry(r.2).or_insert(0.0) += r.3;
                    } else if r.0 == "forecast" && r.1 <= 4 {
                        *forecast_by_week.entry(r.1).or_insert(0.0) += r.3;
                    }
                }
            }
        }
    }
    let trend_actual: Vec<Value> = weeks_sorted
        .iter()
        .map(|w| json!(weekly.get(w).copied().unwrap_or(0)))
        .collect();
    let trend_predicted: Vec<Value> = weeks_sorted
        .iter()
        .map(|w| {
            let key = w.format("%Y-%m-%d").to_string();
            match backtest_map.get(&key) {
                Some(v) => json!(v.round_ties_even()),
                None => Value::Null,
            }
        })
        .collect();
    let forecast_values: Vec<i64> = (1..=4)
        .map(|i| {
            forecast_by_week
                .get(&i)
                .copied()
                .unwrap_or(0.0)
                .round_ties_even() as i64
        })
        .collect();
    let total_forecast: i64 = forecast_values.iter().sum();
    let delta = |cur: f64, prev: f64| -> Value {
        if prev <= 0.0 {
            Value::Null
        } else {
            json!(round1((cur - prev) / prev * 100.0))
        }
    };
    let mut top_medicines: Vec<Value> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT m.id, m.name, m.unit, COALESCE(SUM(s.quantity),0) FROM medicines m JOIN sales s ON s.medicine_id = m.id WHERE s.sale_date BETWEEN ?1 AND ?2 GROUP BY m.id ORDER BY SUM(s.quantity) DESC LIMIT 5",
    ) {
        let rows = stmt.query_map(
            rusqlite::params![start.format("%Y-%m-%d").to_string(), end.format("%Y-%m-%d").to_string()],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?)),
        );
        if let Ok(rows) = rows {
            for r in rows.flatten() {
                let spark_map = weekly_sales(&conn, Some(r.0), 8);
                let spark: Vec<Value> = spark_map.values().map(|v| json!(v)).collect();
                let predicted: i64 = match latest.get(&r.0) {
                    Some((run_id, _)) => {
                        let s: f64 = conn.query_row(
                            "SELECT COALESCE(SUM(predicted_value),0) FROM prediction_results WHERE run_id = ?1 AND kind = 'forecast' AND week_number <= 4",
                            [run_id],
                            |row| row.get(0),
                        ).unwrap_or(0.0);
                        s.round_ties_even() as i64
                    }
                    None => 0,
                };
                top_medicines.push(json!({
                    "medicine_id": r.0,
                    "name": r.1,
                    "unit": r.2,
                    "sold": r.3,
                    "predicted": predicted,
                    "sparkline": spark,
                }));
            }
        }
    }
    let inv_rows = inventory_rows(&conn).unwrap_or_default();
    let mut stock_counts = json!({"aman": 0, "perlu_perhatian": 0, "kritis": 0});
    for row in &inv_rows {
        if let Some(status) = row.get("status").and_then(|v| v.as_str()) {
            if let Some(slot) = stock_counts.get_mut(status) {
                *slot = json!(slot.as_i64().unwrap_or(0) + 1);
            }
        }
    }
    let total_stock = (stock_counts
        .get("aman")
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
        + stock_counts
            .get("perlu_perhatian")
            .and_then(|v| v.as_i64())
            .unwrap_or(0)
        + stock_counts
            .get("kritis")
            .and_then(|v| v.as_i64())
            .unwrap_or(0))
    .max(1);
    let stock = json!({
        "aman": stock_counts.get("aman").cloned().unwrap_or(json!(0)),
        "perlu_perhatian": stock_counts.get("perlu_perhatian").cloned().unwrap_or(json!(0)),
        "kritis": stock_counts.get("kritis").cloned().unwrap_or(json!(0)),
        "total": inv_rows.len(),
        "percent_aman": round1(stock_counts.get("aman").and_then(|v| v.as_i64()).unwrap_or(0) as f64 / total_stock as f64 * 100.0),
        "percent_perhatian": round1(stock_counts.get("perlu_perhatian").and_then(|v| v.as_i64()).unwrap_or(0) as f64 / total_stock as f64 * 100.0),
        "percent_kritis": round1(stock_counts.get("kritis").and_then(|v| v.as_f64()).unwrap_or(0.0) / total_stock as f64 * 100.0),
    });
    let mut activity_rows: Vec<Value> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT a.id, a.activity_type, a.description, u.full_name, a.created_at FROM activity_logs a LEFT JOIN users u ON u.id = a.user_id ORDER BY a.created_at DESC LIMIT 6",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "type": r.get::<_, String>(1)?,
                "description": r.get::<_, String>(2)?,
                "user": r.get::<_, Option<String>>(3)?.unwrap_or_else(|| "Sistem".to_string()),
                "created_at": iso_dt(&r.get::<_, String>(4)?),
            }))
        }) {
            activity_rows = rows.filter_map(|r| r.ok()).collect();
        }
    }
    let (insight, insight_level) = if forecast_values[3] > forecast_values[0] {
        (
            "Prediksi menunjukkan tren peningkatan permintaan.",
            "success",
        )
    } else if forecast_values[3] < forecast_values[0] {
        ("Prediksi menunjukkan tren penurunan permintaan.", "warning")
    } else {
        (
            "Prediksi menunjukkan permintaan yang relatif stabil.",
            "info",
        )
    };
    Json(json!({
        "period": {
            "start": start.format("%Y-%m-%d").to_string(),
            "end": end.format("%Y-%m-%d").to_string(),
            "label": format!("{} - {}", start.format("%d %b"), end.format("%d %b %Y")),
            "weeks": weeks,
        },
        "kpis": {
            "revenue": round2(cur_rev),
            "revenue_delta": delta(cur_rev, prev_rev),
            "demand": cur_dem,
            "demand_delta": delta(cur_dem as f64, prev_dem as f64),
            "priority_count": priority_count,
            "mape": mape_opt,
            "wape": wape_opt,
            "accuracy": wape_opt.map(|w| round2((100.0 - w).max(0.0))),
            "wape_label": "Rata-rata WAPE model utama",
            "wape_medicine_count": wape_values.len(),
            "mape_label": "Rata-rata model utama",
            "mape_medicine_count": mape_values.len(),
        },
        "trend": {
            "labels": weeks_sorted.iter().map(|w| w.format("%d %b").to_string()).collect::<Vec<_>>(),
            "weeks": weeks_sorted.iter().map(|w| w.format("%Y-%m-%d").to_string()).collect::<Vec<_>>(),
            "actual": trend_actual,
            "predicted": trend_predicted,
        },
        "prediction_summary": {
            "weeks": forecast_values.iter().enumerate().map(|(i, v)| json!({"label": format!("Minggu {}", i + 1), "value": v})).collect::<Vec<_>>(),
            "total": total_forecast,
            "insight": insight,
            "insight_level": insight_level,
            "horizon": 4,
        },
        "top_medicines": top_medicines,
        "stock": stock,
        "activities": activity_rows,
        "is_demo": false,
        "data_label": "AKTUAL",
        "data_note": "Data aktual dari transaksi penjualan harian kasir Apotek Pahala, diagregasi mingguan untuk analitik dan prediksi.",
    })).into_response()
}
