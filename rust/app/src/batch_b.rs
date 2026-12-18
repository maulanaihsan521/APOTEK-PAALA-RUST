use axum::Json;
use axum::extract::Query;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::batch_a::{auth_user, iso_dt, iso_opt, model_label, round1};
use crate::native::{db, err};

fn round2(x: f64) -> f64 {
    (x * 100.0).round_ties_even() / 100.0
}

pub fn parse_json_or(text: &Option<String>, default: Value) -> Value {
    match text {
        Some(t) if !t.is_empty() => serde_json::from_str(t).unwrap_or(default),
        _ => default,
    }
}

pub fn get_json_setting(
    conn: &Connection,
    key: &str,
    defaults: &Map<String, Value>,
) -> Map<String, Value> {
    let mut out = defaults.clone();
    let stored: Option<String> = conn
        .query_row(
            "SELECT value FROM application_settings WHERE key = ?1",
            [key],
            |r| r.get(0),
        )
        .ok();
    if let Some(text) = stored {
        if let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(&text) {
            for (k, v) in obj {
                out.insert(k, v);
            }
        }
    }
    out
}

pub fn default_model_config() -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("primary_model".into(), json!("auto"));
    m.insert("n_estimators".into(), json!(400));
    m.insert("max_depth".into(), json!(4));
    m.insert("min_samples_leaf".into(), json!(3));
    m.insert("random_state".into(), json!(42));
    m.insert("test_ratio".into(), json!(0.2));
    m.insert("horizon_weeks".into(), json!(4));
    m.insert("weather_scenario".into(), json!("normal_iklim"));
    m.insert("n_jobs".into(), json!(-1));
    m
}

pub fn default_procurement_config() -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("lead_time_days".into(), json!(7));
    m.insert("safety_stock_days".into(), json!(14));
    m.insert("review_period_days".into(), json!(7));
    m.insert("rounding_unit".into(), json!(1));
    m.insert("default_horizon_weeks".into(), json!(4));
    m
}

pub fn model_config(conn: &Connection) -> Map<String, Value> {
    get_json_setting(conn, "model_settings", &default_model_config())
}

pub(crate) struct Run {
    pub(crate) id: i64,
    pub(crate) medicine_id: i64,
    pub(crate) model_name: String,
    pub(crate) horizon_weeks: i64,
    pub(crate) start_date: Option<String>,
    pub(crate) train_start: Option<String>,
    pub(crate) train_end: Option<String>,
    pub(crate) is_demo: bool,
    pub(crate) params_json: Option<String>,
    pub(crate) metrics_json: Option<String>,
    pub(crate) feature_importance_json: Option<String>,
    pub(crate) created_at: Option<String>,
}

const RUN_COLS: &str = "id, medicine_id, model_name, horizon_weeks, start_date, train_start, train_end, is_demo, params_json, metrics_json, feature_importance_json, created_at";

fn run_from_row(row: &rusqlite::Row) -> rusqlite::Result<Run> {
    Ok(Run {
        id: row.get(0)?,
        medicine_id: row.get(1)?,
        model_name: row.get(2)?,
        horizon_weeks: row.get(3)?,
        start_date: row.get(4)?,
        train_start: row.get(5)?,
        train_end: row.get(6)?,
        is_demo: row.get::<_, i64>(7)? != 0,
        params_json: row.get(8)?,
        metrics_json: row.get(9)?,
        feature_importance_json: row.get(10)?,
        created_at: row.get(11)?,
    })
}

pub(crate) fn latest_run(conn: &Connection, medicine_id: i64) -> Option<Run> {
    let sql = format!(
        "SELECT {RUN_COLS} FROM prediction_runs WHERE medicine_id = ?1 AND status = 'completed' ORDER BY created_at DESC, id DESC LIMIT 1"
    );
    conn.query_row(&sql, [medicine_id], run_from_row).ok()
}

fn run_results(
    conn: &Connection,
    run_id: i64,
) -> Vec<(
    String,
    i64,
    String,
    Option<f64>,
    Option<f64>,
    Option<f64>,
    Option<f64>,
)> {
    let mut stmt = match conn.prepare(
        "SELECT kind, week_number, target_date, predicted_value, actual_value, lower_bound, upper_bound FROM prediction_results WHERE run_id = ?1 ORDER BY week_number ASC",
    ) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let rows = stmt.query_map([run_id], |r| {
        Ok((
            r.get(0)?,
            r.get(1)?,
            r.get(2)?,
            r.get(3)?,
            r.get(4)?,
            r.get(5)?,
            r.get(6)?,
        ))
    });
    match rows {
        Ok(rows) => rows.filter_map(|r| r.ok()).collect(),
        Err(_) => Vec::new(),
    }
}

pub(crate) fn serialize_run(conn: &Connection, run: &Run) -> Value {
    let mut data = Map::new();
    let med: Option<(String, String, String, String)> = conn
        .query_row(
            "SELECT code, name, unit, category FROM medicines WHERE id = ?1",
            [run.medicine_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .ok();
    if let Some((code, name, unit, category)) = med {
        let results = run_results(conn, run.id);
        let forecast: Vec<Value> = results
            .iter()
            .filter(|r| r.0 == "forecast")
            .map(|r| {
                json!({
                    "week_number": r.1,
                    "date": r.2,
                    "predicted": r.3,
                    "lower_bound": r.5,
                    "upper_bound": r.6,
                })
            })
            .collect();
        data.insert("run_id".into(), json!(run.id));
        data.insert("medicine".into(), json!({"id": run.medicine_id, "code": code, "name": name, "unit": unit, "category": category}));
        data.insert("model_name".into(), json!(run.model_name));
        data.insert("model_label".into(), json!(model_label(&run.model_name)));
        data.insert("horizon_weeks".into(), json!(run.horizon_weeks));
        data.insert("start_date".into(), json!(run.start_date));
        data.insert("train_start".into(), json!(run.train_start));
        data.insert("train_end".into(), json!(run.train_end));
        data.insert(
            "created_at".into(),
            json!(run.created_at.as_deref().map(iso_dt)),
        );
        data.insert("is_demo".into(), json!(run.is_demo));
        data.insert(
            "metrics".into(),
            parse_json_or(&run.metrics_json, json!({})),
        );
        data.insert(
            "feature_importance".into(),
            parse_json_or(&run.feature_importance_json, json!([])),
        );
        data.insert("train_size".into(), Value::Null);
        data.insert("test_size".into(), Value::Null);
        data.insert("backtest".into(), json!([]));
        data.insert("forecast".into(), json!(forecast));
        data.insert("params".into(), parse_json_or(&run.params_json, json!({})));
    }
    let results = run_results(conn, run.id);
    let actuals: Vec<Value> = results
        .iter()
        .filter(|r| r.0 == "backtest")
        .map(|r| json!({"week": r.2, "value": r.4}))
        .collect();
    data.insert("actuals".into(), json!(actuals));
    let backtest: Vec<Value> = results
        .iter()
        .filter(|r| r.0 == "backtest")
        .map(
            |r| json!({"week": r.2, "actual": r.4.unwrap_or(0.0), "predicted": r.3.unwrap_or(0.0)}),
        )
        .collect();
    data.insert("backtest".into(), json!(backtest));
    let ev: Option<(Option<i64>, Option<i64>)> = conn
        .query_row(
            "SELECT test_size, train_size FROM model_evaluations WHERE medicine_id = ?1 AND model_name = ?2 LIMIT 1",
            rusqlite::params![run.medicine_id, run.model_name],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok();
    if let Some((test_size, train_size)) = ev {
        data.insert("test_size".into(), json!(test_size));
        data.insert("train_size".into(), json!(train_size));
    }
    Value::Object(data)
}

#[derive(Deserialize)]
pub struct MedQuery {
    #[serde(default)]
    pub medicine_id: Option<i64>,
    #[serde(default)]
    pub weeks: Option<i64>,
    #[serde(default)]
    pub limit: Option<i64>,
}

pub async fn pred_options(headers: HeaderMap) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let mut stmt = match conn.prepare(
        "SELECT m.id, m.name, m.code, m.unit, m.is_priority, COUNT(DISTINCT s.sale_date) FROM medicines m LEFT JOIN sales s ON s.medicine_id = m.id WHERE m.is_active = 1 GROUP BY m.id ORDER BY m.is_priority DESC, m.name",
    ) { Ok(s) => s, Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()) };
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, i64>(4)? != 0,
            row.get::<_, i64>(5)?,
        ))
    });
    let mut meds: Vec<(i64, String, String, String, bool, i64)> = Vec::new();
    match rows {
        Ok(mut rows) => {
            for r in rows.by_ref() {
                match r {
                    Ok(v) => meds.push(v),
                    Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
                }
            }
        }
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
    let mut latest_map: std::collections::HashMap<i64, String> = std::collections::HashMap::new();
    if let Ok(mut stmt2) =
        conn.prepare("SELECT medicine_id, created_at FROM prediction_runs ORDER BY created_at DESC")
    {
        if let Ok(rows2) = stmt2.query_map([], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?))
        }) {
            for r in rows2.flatten() {
                latest_map
                    .entry(r.0)
                    .or_insert_with(|| r.1.map(|s| iso_dt(&s)).unwrap_or_default());
            }
        }
    }
    let out: Vec<Value> = meds
        .iter()
        .map(|(id, name, code, unit, priority, days)| {
            json!({
                "id": id, "name": name, "code": code, "unit": unit,
                "is_priority": priority, "sales_days": days,
                "last_prediction": latest_map.get(id).cloned(),
            })
        })
        .collect();
    Json(Value::Array(out)).into_response()
}

pub async fn pred_latest(headers: HeaderMap, Query(p): Query<MedQuery>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    if let Some(mid) = p.medicine_id {
        if mid != 0 {
            return match latest_run(&conn, mid) {
                Some(run) => {
                    let mut obj = match serialize_run(&conn, &run) {
                        Value::Object(m) => m,
                        other => {
                            let mut m = Map::new();
                            m.insert("value".into(), other);
                            m
                        }
                    };
                    let mut out = Map::new();
                    out.insert("available".into(), json!(true));
                    out.append(&mut obj);
                    Json(Value::Object(out)).into_response()
                }
                None => Json(
                    json!({"available": false, "message": "Belum ada prediksi untuk obat ini."}),
                )
                .into_response(),
            };
        }
    }
    let mut med_ids: Vec<i64> = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT id FROM medicines WHERE is_active = 1") {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, i64>(0)) {
            med_ids = rows.filter_map(|r| r.ok()).collect();
        }
    }
    let mut runs = Map::new();
    for id in &med_ids {
        if let Some(run) = latest_run(&conn, *id) {
            runs.insert(id.to_string(), serialize_run(&conn, &run));
        }
    }
    let available = !runs.is_empty();
    Json(json!({"available": available, "runs": Value::Object(runs)})).into_response()
}

pub async fn pred_history(headers: HeaderMap, Query(p): Query<MedQuery>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let limit = p.limit.unwrap_or(20).clamp(1, 100);
    let sql = format!(
        "SELECT r.id, r.medicine_id, m.name, r.model_name, r.horizon_weeks, r.start_date, r.status, r.created_at, r.metrics_json, r.is_demo \
         FROM prediction_runs r JOIN medicines m ON m.id = r.medicine_id{} ORDER BY r.created_at DESC LIMIT ?",
        if p.medicine_id.unwrap_or(0) != 0 {
            " WHERE r.medicine_id = ?"
        } else {
            ""
        }
    );
    let mut stmt = match conn.prepare(&sql) {
        Ok(s) => s,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let rows = if p.medicine_id.unwrap_or(0) != 0 {
        stmt.query_map(
            rusqlite::params![p.medicine_id.unwrap_or(0), limit],
            hist_row,
        )
    } else {
        stmt.query_map([limit], hist_row)
    };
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

fn hist_row(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let model: String = row.get(3)?;
    let metrics_text: Option<String> = row.get(8)?;
    Ok(json!({
        "id": row.get::<_, i64>(0)?,
        "medicine_id": row.get::<_, i64>(1)?,
        "medicine_name": row.get::<_, String>(2)?,
        "model_name": model.clone(),
        "model_label": model_label(&model),
        "horizon_weeks": row.get::<_, i64>(4)?,
        "start_date": row.get::<_, String>(5)?,
        "status": row.get::<_, String>(6)?,
        "created_at": iso_dt(&row.get::<_, String>(7)?),
        "metrics": parse_json_or(&metrics_text, json!({})),
        "is_demo": row.get::<_, i64>(9)? != 0,
    }))
}

pub async fn pred_comparison(headers: HeaderMap, Query(p): Query<MedQuery>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let sql = format!(
        "SELECT ev.medicine_id, m.name, ev.model_name, ev.mae, ev.rmse, ev.mape, ev.wape, ev.train_size, ev.test_size, ev.mape_zero_actual, ev.trained_at, ev.is_demo \
         FROM model_evaluations ev JOIN medicines m ON m.id = ev.medicine_id{}",
        if p.medicine_id.unwrap_or(0) != 0 {
            " WHERE ev.medicine_id = ?"
        } else {
            ""
        }
    );
    let mut stmt = match conn.prepare(&sql) {
        Ok(s) => s,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let rows = if p.medicine_id.unwrap_or(0) != 0 {
        stmt.query_map([p.medicine_id.unwrap_or(0)], comp_row)
    } else {
        stmt.query_map([], comp_row)
    };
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

fn comp_row(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let model: String = row.get(2)?;
    let wape: Option<f64> = row.get(6)?;
    Ok(json!({
        "medicine_id": row.get::<_, i64>(0)?,
        "medicine_name": row.get::<_, String>(1)?,
        "model_name": model.clone(),
        "model_label": model_label(&model),
        "mae": row.get::<_, Option<f64>>(3)?,
        "rmse": row.get::<_, Option<f64>>(4)?,
        "mape": row.get::<_, Option<f64>>(5)?,
        "wape": wape,
        "accuracy_indikatif": wape.map(|w| round2((100.0 - w).max(0.0))),
        "train_size": row.get::<_, i64>(7)?,
        "test_size": row.get::<_, i64>(8)?,
        "mape_zero_actual": row.get::<_, i64>(9)?,
        "trained_at": iso_opt(row.get::<_, Option<String>>(10)?),
        "is_demo": row.get::<_, i64>(11)? != 0,
    }))
}

pub async fn pred_evaluations_summary(headers: HeaderMap) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let mut stmt = match conn.prepare(
        "SELECT model_name, AVG(mae), AVG(rmse), AVG(mape), AVG(wape), COUNT(id), MAX(trained_at) FROM model_evaluations GROUP BY model_name",
    ) { Ok(s) => s, Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()) };
    let rows = stmt.query_map([], |row| {
        let name: String = row.get(0)?;
        let wape: Option<f64> = row.get(4)?;
        Ok(json!({
            "model_name": name.clone(),
            "model_label": model_label(&name),
            "mae": row.get::<_, Option<f64>>(1)?.map(round2),
            "rmse": row.get::<_, Option<f64>>(2)?.map(round2),
            "mape": row.get::<_, Option<f64>>(3)?.map(round2),
            "wape": wape.map(round2),
            "accuracy_indikatif": wape.map(|w| round2((100.0 - w).max(0.0))),
            "medicine_count": row.get::<_, i64>(5)?,
            "trained_at": iso_opt(row.get::<_, Option<String>>(6)?),
            "_ord": match name.as_str() { "random_forest" => 0, "linear_regression" => 1, "decision_tree" => 2, _ => 9 },
        }))
    });
    let mut items: Vec<Value> = Vec::new();
    match rows {
        Ok(mut rows) => {
            for r in rows.by_ref() {
                match r {
                    Ok(mut v) => {
                        if let Value::Object(m) = &mut v {
                            m.remove("_ord");
                        }
                        items.push(v);
                    }
                    Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
                }
            }
        }
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
    items.sort_by_key(|v| {
        v.get("model_name")
            .and_then(|x| x.as_str())
            .map(|n| match n {
                "random_forest" => 0,
                "linear_regression" => 1,
                "decision_tree" => 2,
                _ => 9,
            })
            .unwrap_or(9)
    });
    Json(Value::Array(items)).into_response()
}

pub async fn pred_model_status(headers: HeaderMap) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let config = model_config(&conn);
    let latest_trained: Option<String> = conn
        .query_row(
            "SELECT trained_at FROM model_evaluations ORDER BY trained_at DESC LIMIT 1",
            [],
            |r| r.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten();
    let sales_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM sales", [], |r| r.get(0))
        .unwrap_or(0);
    let bounds: Option<(Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT MIN(sale_date), MAX(sale_date) FROM sales",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok();
    let (min_date, max_date) = match bounds {
        Some((a, b)) => (a, b),
        None => (None, None),
    };
    let unique_meds: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM (SELECT DISTINCT medicine_id FROM sales)",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let trained_meds: i64 = conn
        .query_row(
            "SELECT COUNT(DISTINCT medicine_id) FROM model_evaluations",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let eval_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM model_evaluations", [], |r| r.get(0))
        .unwrap_or(0);
    let primary = config
        .get("primary_model")
        .and_then(|v| v.as_str())
        .unwrap_or("auto")
        .to_string();
    let primary_label = if primary == "auto" {
        "Otomatis (WAPE terkecil)".to_string()
    } else {
        model_label(&primary)
    };
    Json(json!({
        "ready": eval_count > 0,
        "model_config": Value::Object(config),
        "primary_model": primary,
        "primary_model_label": primary_label,
        "trained_medicines": trained_meds,
        "last_trained_at": latest_trained.map(|s| iso_dt(&s)),
        "dataset": {
            "sales_records": sales_count,
            "date_start": min_date,
            "date_end": max_date,
            "medicines_with_sales": unique_meds,
            "label": "AKTUAL",
        },
        "metrics_note": "MAE dan RMSE dalam satuan unit. WAPE adalah ukuran kesalahan utama (total selisih dibagi total permintaan aktual) dan lebih stabil daripada MAPE saat permintaan mingguan sangat rendah. MAPE dihitung hanya pada pekan dengan nilai aktual lebih dari nol. Data aktual berasal dari transaksi penjualan harian kasir Apotek Pahala.",
    })).into_response()
}

pub async fn pred_feature_importance(headers: HeaderMap, Query(p): Query<MedQuery>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let mid = p.medicine_id.unwrap_or(0);
    let Some(run) = latest_run(&conn, mid) else {
        return Json(json!({"available": false, "features": []})).into_response();
    };
    let features = parse_json_or(&run.feature_importance_json, json!([]));
    let sliced = match &features {
        Value::Array(a) => Value::Array(a.iter().take(12).cloned().collect()),
        other => other.clone(),
    };
    let available = matches!(&features, Value::Array(a) if !a.is_empty());
    Json(json!({
        "available": available,
        "medicine_id": mid,
        "model_name": run.model_name,
        "features": sliced,
        "trained_at": run.created_at.as_deref().map(iso_dt),
    }))
    .into_response()
}

pub async fn pred_series(headers: HeaderMap, Query(p): Query<MedQuery>) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let mid = p.medicine_id.unwrap_or(0);
    let weeks = p.weeks.unwrap_or(52).clamp(8, 104);
    let mut stmt = match conn
        .prepare("SELECT sale_date, quantity FROM sales WHERE medicine_id = ?1 ORDER BY sale_date")
    {
        Ok(s) => s,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let rows = stmt.query_map([mid], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    });
    let mut sales: Vec<(String, i64)> = Vec::new();
    match rows {
        Ok(mut rows) => {
            for r in rows.by_ref() {
                match r {
                    Ok(v) => sales.push(v),
                    Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
                }
            }
        }
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
    if sales.is_empty() {
        return Json(json!({"available": false, "message": "Belum ada data permintaan untuk obat ini. Tambahkan data terlebih dahulu.", "history": []})).into_response();
    }
    use chrono::{Datelike, NaiveDate};
    let mut weekly_map: std::collections::BTreeMap<NaiveDate, i64> =
        std::collections::BTreeMap::new();
    for (ds, qty) in &sales {
        if let Ok(d) = NaiveDate::parse_from_str(ds, "%Y-%m-%d") {
            let monday = d - chrono::Duration::days(d.weekday().num_days_from_monday() as i64);
            *weekly_map.entry(monday).or_insert(0) += *qty;
        }
    }
    let first = *weekly_map
        .keys()
        .next()
        .unwrap_or(&chrono::NaiveDate::default());
    let last = *weekly_map.keys().last().unwrap_or(&first);
    let total_weeks_all = ((last - first).num_days() / 7 + 1) as usize;
    if total_weeks_all < 60 {
        return Json(json!({
            "available": false,
            "message": format!("Data hanya {total_weeks_all} pekan. Minimal 60 pekan diperlukan untuk membentuk lag tahunan; obat dengan riwayat lebih pendek tidak dapat dilatih dengan fitur lag_52 saat ini."),
            "history": [],
        })).into_response();
    }
    let mut full: Vec<(NaiveDate, i64)> = Vec::new();
    let mut cur = first;
    while cur <= last {
        full.push((cur, weekly_map.get(&cur).copied().unwrap_or(0)));
        cur += chrono::Duration::days(7);
    }
    let tail: Vec<(NaiveDate, i64)> = full
        .iter()
        .rev()
        .take(weeks as usize)
        .rev()
        .cloned()
        .collect();
    let history: Vec<Value> = tail
        .iter()
        .map(|(d, q)| json!({"week": d.format("%Y-%m-%d").to_string(), "demand": q}))
        .collect();
    let sum: i64 = tail.iter().map(|t| t.1).sum();
    let average = round1(sum as f64 / tail.len().max(1) as f64);
    let maximum = tail.iter().map(|t| t.1).max().unwrap_or(0);
    let active = tail.iter().filter(|t| t.1 > 0).count();
    Json(json!({
        "available": true,
        "history": history,
        "average": average,
        "maximum": maximum,
        "active_weeks": active,
        "total_weeks": tail.len(),
    }))
    .into_response()
}

// ---------- procurement ----------

pub(crate) struct Rec {
    pub(crate) id: i64,
    pub(crate) code: String,
    pub(crate) period_weeks: i64,
    pub(crate) status: String,
    pub(crate) total_estimated_cost: Option<f64>,
    pub(crate) assumptions_json: Option<String>,
    pub(crate) notes: Option<String>,
    pub(crate) created_at: Option<String>,
    pub(crate) updated_at: Option<String>,
}

pub(crate) const REC_COLS: &str = "id, code, period_weeks, status, total_estimated_cost, assumptions_json, notes, created_at, updated_at";

pub(crate) fn rec_row(row: &rusqlite::Row) -> rusqlite::Result<Rec> {
    Ok(Rec {
        id: row.get(0)?,
        code: row.get(1)?,
        period_weeks: row.get(2)?,
        status: row.get(3)?,
        total_estimated_cost: row.get(4)?,
        assumptions_json: row.get(5)?,
        notes: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

pub(crate) fn serialize_rec(conn: &Connection, rec: &Rec, detail: bool) -> Value {
    let assumptions = parse_json_or(&rec.assumptions_json, json!({}));
    let mut items_out: Vec<Value> = Vec::new();
    let mut total_units: i64 = 0;
    let mut total_items: i64 = 0;
    if let Ok(mut stmt) = conn.prepare(
        "SELECT pi.id, pi.medicine_id, m.name, m.code, pi.current_stock, pi.predicted_demand, pi.safety_stock, pi.min_stock, pi.recommended_qty, pi.final_qty, pi.unit_price, pi.urgency, pi.adjustment_reason, m.min_stock, m.unit, m.category, pi.reason FROM procurement_items pi LEFT JOIN medicines m ON m.id = pi.medicine_id WHERE pi.recommendation_id = ?1 ORDER BY pi.id",
    ) {
        if let Ok(rows) = stmt.query_map([rec.id], |row| {
            Ok(json!({
                "id": row.get::<_, i64>(0)?,
                "medicine_id": row.get::<_, i64>(1)?,
                "name": row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                "code": row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                "unit": row.get::<_, Option<String>>(14)?.unwrap_or_default(),
                "category": row.get::<_, Option<String>>(15)?.unwrap_or_default(),
                "current_stock": row.get::<_, i64>(4)?,
                "predicted_demand": row.get::<_, f64>(5)?,
                "safety_stock": row.get::<_, i64>(6)?,
                "min_stock": row.get::<_, Option<i64>>(7)?.unwrap_or(0),
                "recommended_qty": row.get::<_, i64>(8)?,
                "final_qty": row.get::<_, i64>(9)?,
                "unit_price": row.get::<_, f64>(10)?,
                "subtotal": round2(row.get::<_, i64>(9)? as f64 * row.get::<_, f64>(10)?),
                "urgency": row.get::<_, String>(11)?,
                "reason": row.get::<_, Option<String>>(16)?,
                "adjustment_reason": row.get::<_, Option<String>>(12)?,
            }))
        }) {
            for r in rows.flatten() {
                total_items += 1;
                total_units += r.get("final_qty").and_then(|v| v.as_i64()).unwrap_or(0);
                if detail {
                    items_out.push(r);
                }
            }
        }
    }
    json!({
        "id": rec.id,
        "code": rec.code,
        "period_weeks": rec.period_weeks,
        "status": rec.status,
        "total_estimated_cost": rec.total_estimated_cost,
        "created_at": iso_opt(rec.created_at.clone()),
        "updated_at": iso_opt(rec.updated_at.clone()),
        "notes": rec.notes,
        "assumptions": assumptions.clone(),
        "forecast_start": assumptions.get("forecast_start").cloned().unwrap_or(Value::Null),
        "forecast_end": assumptions.get("forecast_end").cloned().unwrap_or(Value::Null),
        "items": items_out,
        "total_items": total_items,
        "total_units": total_units,
    })
}

pub async fn procurement_latest(headers: HeaderMap) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let sql = format!(
        "SELECT {REC_COLS} FROM procurement_recommendations ORDER BY created_at DESC, id DESC LIMIT 1"
    );
    match conn.query_row(&sql, [], rec_row) {
        Ok(rec) => {
            let mut obj = match serialize_rec(&conn, &rec, true) {
                Value::Object(m) => m,
                other => {
                    let mut m = Map::new();
                    m.insert("value".into(), other);
                    m
                }
            };
            let mut out = Map::new();
            out.insert("available".into(), json!(true));
            out.append(&mut obj);
            Json(Value::Object(out)).into_response()
        }
        Err(_) => Json(json!({"available": false, "message": "Belum ada rekomendasi pengadaan."}))
            .into_response(),
    }
}

pub async fn procurement_list(headers: HeaderMap) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = auth_user(&headers, &conn) {
        return r;
    }
    let sql = format!(
        "SELECT {REC_COLS} FROM procurement_recommendations ORDER BY created_at DESC LIMIT 30"
    );
    let mut stmt = match conn.prepare(&sql) {
        Ok(s) => s,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let rows = stmt.query_map([], rec_row);
    let mut items = Vec::new();
    match rows {
        Ok(mut rows) => {
            for r in rows.by_ref() {
                match r {
                    Ok(rec) => items.push(serialize_rec(&conn, &rec, false)),
                    Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
                }
            }
        }
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
    Json(Value::Array(items)).into_response()
}

// ---------- settings ----------

fn iso_from_unix(secs: i64, nanos: u32) -> String {
    match chrono::DateTime::from_timestamp(secs, nanos) {
        Some(dt) => {
            if dt.timestamp_subsec_micros() == 0 {
                dt.format("%Y-%m-%dT%H:%M:%S+00:00").to_string()
            } else {
                dt.format("%Y-%m-%dT%H:%M:%S.%6f+00:00").to_string()
            }
        }
        None => String::new(),
    }
}

pub async fn get_settings(headers: HeaderMap) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let user = match auth_user(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let is_admin = user.role.to_lowercase() == "admin";
    let dbp = crate::config::db_path();
    let mut total_size: u64 = 0;
    for p in [
        dbp.clone(),
        std::path::PathBuf::from(format!("{}-wal", dbp.display())),
    ] {
        if let Ok(m) = std::fs::metadata(&p) {
            total_size += m.len();
        }
    }
    let counts = json!({
        "users": conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get::<_, i64>(0)).unwrap_or(0),
        "medicines": conn.query_row("SELECT COUNT(*) FROM medicines", [], |r| r.get::<_, i64>(0)).unwrap_or(0),
        "sales": conn.query_row("SELECT COUNT(*) FROM sales", [], |r| r.get::<_, i64>(0)).unwrap_or(0),
        "weather_days": conn.query_row("SELECT COUNT(*) FROM weather_data", [], |r| r.get(0)).unwrap_or(0),
        "prediction_runs": conn.query_row("SELECT COUNT(*) FROM prediction_runs", [], |r| r.get(0)).unwrap_or(0),
    });
    let (last_modified, connected) = match std::fs::metadata(&dbp) {
        Ok(m) => {
            let (secs, nanos) = match m.modified() {
                Ok(t) => match t.duration_since(std::time::UNIX_EPOCH) {
                    Ok(d) => (d.as_secs() as i64, d.subsec_nanos()),
                    Err(e) => (-(e.duration().as_secs() as i64), 0),
                },
                Err(_) => (0, 0),
            };
            (Value::String(iso_from_unix(secs, nanos)), true)
        }
        Err(_) => (Value::Null, false),
    };
    let root = crate::config::root();
    let path_str = dbp.display().to_string();
    let relative_path = if dbp.is_absolute() {
        dbp.strip_prefix(&root)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| path_str.clone())
    } else {
        path_str.clone()
    };
    let path_str = path_str.replace('/', "\\");
    let relative_path = relative_path.replace('/', "\\");
    let info = json!({
        "path": path_str,
        "relative_path": relative_path,
        "size_bytes": total_size,
        "size_label": format!("{:.2} MB", total_size as f64 / (1024.0 * 1024.0)),
        "connected": connected,
        "engine": "SQLite",
        "counts": counts,
        "last_modified": last_modified,
    });
    let mut display_defaults = Map::new();
    display_defaults.insert("theme".into(), json!("light"));
    display_defaults.insert("font_scale".into(), json!("normal"));
    display_defaults.insert("chart_preference".into(), json!("line"));
    let mut display = get_json_setting(&conn, "display_settings", &display_defaults);
    display.insert("user_theme".into(), json!(user.theme));
    display.insert("user_font_scale".into(), json!(user.font_scale));
    let (database_payload, backup_payload): (Value, Vec<Value>) = if is_admin {
        let backups = list_backups();
        (info, backups)
    } else {
        let filtered: Map<String, Value> = ["engine", "size_label", "counts", "last_modified"]
            .iter()
            .filter_map(|k| info.get(*k).map(|v| (k.to_string(), v.clone())))
            .collect();
        (Value::Object(filtered), Vec::new())
    };
    let dataset = get_json_setting(&conn, "data_source", &Map::new());
    Json(json!({
        "model": Value::Object(model_config(&conn)),
        "procurement": Value::Object(get_json_setting(&conn, "procurement_settings", &default_procurement_config())),
        "display": Value::Object(display),
        "database": database_payload,
        "dataset": Value::Object(dataset),
        "backups": backup_payload,
        "app": crate::native::app_info_json(),
        "profile": {
            "id": user.id,
            "username": user.username,
            "full_name": user.full_name,
            "email": user.email,
            "role": user.role,
        },
    })).into_response()
}

pub(crate) fn list_backups() -> Vec<Value> {
    let dir = {
        let v = crate::config::env_or("APOTEK_BACKUP_DIR", "");
        if v.is_empty() {
            crate::config::root().join("backups")
        } else {
            std::path::PathBuf::from(v)
        }
    };
    let mut entries: Vec<(std::time::SystemTime, Value)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let path = entry.path();
            let is_db = path.extension().and_then(|e| e.to_str()) == Some("db");
            if !is_db {
                continue;
            }
            if let Ok(m) = entry.metadata() {
                let (secs, nanos) = match m.modified() {
                    Ok(t) => match t.duration_since(std::time::UNIX_EPOCH) {
                        Ok(d) => (d.as_secs() as i64, d.subsec_nanos()),
                        Err(e) => (-(e.duration().as_secs() as i64), 0),
                    },
                    Err(_) => (0, 0),
                };
                let when = m.modified().ok();
                let value = json!({
                    "name": path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                    "path": path.display().to_string().replace('/', "\\"),
                    "size_bytes": m.len(),
                    "size_label": format!("{:.2} MB", m.len() as f64 / (1024.0 * 1024.0)),
                    "created_at": iso_from_unix(secs, nanos),
                });
                entries.push((when.unwrap_or(std::time::UNIX_EPOCH), value));
            }
        }
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0));
    entries.into_iter().map(|e| e.1).collect()
}

// ---------- landing ----------

pub async fn landing() -> Response {
    let index = crate::config::root()
        .join("mobile-web")
        .join("dist")
        .join("index.html");
    if let Ok(bytes) = std::fs::read(&index) {
        let (etag, lastmod) = match std::fs::metadata(&index) {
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
        return (
            [
                (axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (
                    axum::http::HeaderName::from_static("accept-ranges"),
                    "bytes",
                ),
                (axum::http::HeaderName::from_static("etag"), etag.as_str()),
                (
                    axum::http::HeaderName::from_static("last-modified"),
                    lastmod.as_str(),
                ),
            ],
            bytes,
        )
            .into_response();
    }
    let html = landing_html();
    (
        [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
        html,
    )
        .into_response()
}

fn landing_html() -> String {
    let body = r#"<html lang="id"><head><meta charset="utf-8"><title>__NAME__</title>
        <meta name="viewport" content="width=device-width, initial-scale=1">
        <style>
        body { margin:0; font-family:'Segoe UI',sans-serif; background:#F5F8FA; color:#18343D;
               display:flex; align-items:center; justify-content:center; min-height:100vh; }
        .card { background:#fff; border:1px solid #E3EBEF; border-radius:18px; padding:40px 44px;
                max-width:560px; box-shadow:0 12px 40px rgba(11,95,82,.08); }
        h1 { margin:0; color:#0B5F52; } p { color:#718096; line-height:1.6; }
        a { display:inline-block; margin-top:8px; padding:11px 20px; background:#087F6B; color:#fff;
             text-decoration:none; border-radius:10px; font-weight:600; }
        .muted { font-size:12px; color:#718096; margin-top:20px; }
        </style></head><body><div class="card">
        <h1>__NAME__</h1><p style="margin-top:2px;color:#087F6B;font-weight:600;">__SUB__</p>
        <p>Backend API berjalan. Antarmuka mobile web belum dibangun.<br>
        Jalankan <code>npm install</code> dan <code>npm run build</code> pada folder
        <code>mobile-web</code>, lalu muat ulang halaman ini.</p>
        <a href="/api/docs">Buka Dokumentasi API</a>
        <div class="muted">Versi __VER__ - Data aktual Apotek Pahala.</div>
        </div></body></html>
        "#;
    body.replace("__NAME__", "Apotek Pahala")
        .replace("__SUB__", "Pharmacy Intelligence")
        .replace("__VER__", "1.0.0")
}

pub(crate) fn latest_run_any(conn: &Connection, run_id: i64) -> Option<Run> {
    let sql = format!("SELECT {RUN_COLS} FROM prediction_runs WHERE id = ?1");
    conn.query_row(&sql, [run_id], run_from_row).ok()
}
