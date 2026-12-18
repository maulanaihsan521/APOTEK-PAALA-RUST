use axum::Json;
use axum::extract::{Multipart, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

use crate::batch_d::{log_activity, notify, now_stamp};
use crate::export;
use crate::native::{db, err};

pub const REQUIRED: [(&str, &[&str]); 4] = [
    ("sales", &["sale_date", "medicine_code", "quantity"]),
    (
        "weather",
        &["weather_date", "temperature", "rainfall", "humidity"],
    ),
    ("medicines", &["code", "name", "price"]),
    (
        "inventory",
        &["medicine_code", "system_stock", "physical_stock"],
    ),
];

const ALIASES: [(&str, &[&str]); 21] = [
    (
        "sale_date",
        &["sale_date", "tanggal", "tgl", "date", "tanggal penjualan"],
    ),
    (
        "medicine_code",
        &[
            "medicine_code",
            "kode obat",
            "kode",
            "code",
            "kode barang",
            "kode_obat",
        ],
    ),
    (
        "medicine_name",
        &["medicine_name", "nama obat", "nama", "name", "nama_obat"],
    ),
    (
        "quantity",
        &["quantity", "jumlah", "qty", "terjual", "kuantitas"],
    ),
    (
        "unit_price",
        &[
            "unit_price",
            "harga satuan",
            "harga",
            "price",
            "harga_satuan",
        ],
    ),
    (
        "transaction_code",
        &[
            "transaction_code",
            "id transaksi",
            "no transaksi",
            "kode transaksi",
            "transaction",
        ],
    ),
    ("weather_date", &["weather_date", "tanggal", "tgl", "date"]),
    (
        "temperature",
        &["temperature", "suhu", "suhu rata-rata", "temp"],
    ),
    ("rainfall", &["rainfall", "curah hujan", "hujan", "rain"]),
    (
        "humidity",
        &["humidity", "kelembapan", "kelembaban", "humidity (%)"],
    ),
    ("code", &["code", "kode", "kode obat", "kode_obat"]),
    ("name", &["name", "nama", "nama obat", "nama_obat"]),
    ("category", &["category", "kategori"]),
    ("unit", &["unit", "satuan"]),
    ("price", &["price", "harga", "harga satuan"]),
    (
        "min_stock",
        &["min_stock", "minimum stok", "stok minimum", "min stok"],
    ),
    (
        "safety_stock",
        &["safety_stock", "stok pengaman", "safety stok"],
    ),
    (
        "system_stock",
        &["system_stock", "stok sistem", "stok_sistem"],
    ),
    (
        "physical_stock",
        &["physical_stock", "stok fisik", "stok_fisik"],
    ),
    (
        "last_opname_date",
        &["last_opname_date", "tanggal opname", "tgl opname"],
    ),
    ("__unused__", &[]),
];

pub fn slug(value: &str) -> String {
    let lower = value.to_lowercase();
    let mut out = String::new();
    let mut last_was_sep = true;
    for ch in lower.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            last_was_sep = false;
        } else if !last_was_sep {
            out.push(' ');
            last_was_sep = true;
        }
    }
    out.trim().to_string()
}

pub fn suggest_mapping(columns: &[String]) -> Map<String, Value> {
    let mut normalized: HashMap<String, String> = HashMap::new();
    for c in columns {
        normalized.insert(slug(c), c.clone());
    }
    let mut mapping = Map::new();
    for (target, aliases) in ALIASES {
        if target == "__unused__" {
            continue;
        }
        for alias in aliases {
            if let Some(col) = normalized.get(&slug(alias)) {
                mapping.insert(target.to_string(), json!(col));
                break;
            }
        }
    }
    mapping
}

pub fn parse_csv_text(text: &str) -> Vec<Vec<String>> {
    let first_line = text.lines().find(|l| !l.is_empty()).unwrap_or("");
    let mut best_delim = ',';
    let mut best_count = 0usize;
    for d in [',', ';', '\t', '|'] {
        let n = first_line.matches(d).count();
        if n > best_count {
            best_count = n;
            best_delim = d;
        }
    }
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    let mut field_started = false;
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else if ch == '"' && field.is_empty() && !field_started {
            in_quotes = true;
            field_started = true;
        } else if ch == best_delim {
            row.push(field.clone());
            field.clear();
            field_started = false;
        } else if ch == '\n' || ch == '\r' {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(field.clone());
            field.clear();
            field_started = false;
            rows.push(row.clone());
            row.clear();
        } else {
            field.push(ch);
            field_started = true;
        }
    }
    if in_quotes || !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|r| !(r.len() == 1 && r[0].is_empty()));
    rows
}

pub fn decode_csv_bytes(bytes: &[u8]) -> String {
    let bytes = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &bytes[3..]
    } else {
        bytes
    };
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|b| *b as char).collect(),
    }
}

fn cell_to_string(d: &calamine::Data) -> String {
    use calamine::Data;
    match d {
        Data::Empty => String::new(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => {
            if f.fract() == 0.0 && f.is_finite() {
                format!("{f:.1}")
            } else {
                f.to_string()
            }
        }
        Data::String(s) => s.clone(),
        Data::Bool(b) => {
            if *b {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        Data::DateTime(dt) => dt.to_string(),
        Data::DurationIso(s) => s.clone(),
        Data::DateTimeIso(s) => s.clone(),
        Data::Error(_) => String::new(),
    }
}

pub fn read_table(bytes: &[u8], ext: &str) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    if ext == ".csv" {
        let text = decode_csv_bytes(bytes);
        let records = parse_csv_text(&text);
        if records.is_empty() {
            return Ok((Vec::new(), Vec::new()));
        }
        let headers: Vec<String> = records[0].iter().map(|h| h.trim().to_string()).collect();
        let width = headers.len();
        let mut rows: Vec<Vec<String>> = Vec::new();
        for rec in records.iter().skip(1) {
            let mut r = rec.clone();
            r.resize(width, String::new());
            r.truncate(width);
            rows.push(r);
        }
        return Ok((headers, rows));
    }
    let cursor = std::io::Cursor::new(bytes.to_vec());
    let sheets: Vec<(String, calamine::Range<calamine::Data>)> = if ext == ".xls" {
        use calamine::Reader;
        let mut wb: calamine::Xls<_> =
            calamine::open_workbook_from_rs::<calamine::Xls<_>, _>(cursor)
                .map_err(|e| e.to_string())?;
        wb.worksheets()
    } else {
        use calamine::Reader;
        let mut wb: calamine::Xlsx<_> =
            calamine::open_workbook_from_rs::<calamine::Xlsx<_>, _>(cursor)
                .map_err(|e| e.to_string())?;
        wb.worksheets()
    };
    let Some((_name, range)) = sheets.into_iter().next() else {
        return Ok((Vec::new(), Vec::new()));
    };
    let all: Vec<Vec<String>> = range
        .rows()
        .map(|row| row.iter().map(cell_to_string).collect())
        .collect();
    if all.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let headers: Vec<String> = all[0].iter().map(|h| h.trim().to_string()).collect();
    let width = headers.len();
    let mut rows: Vec<Vec<String>> = Vec::new();
    for rec in all.iter().skip(1) {
        let mut r = rec.clone();
        r.resize(width, String::new());
        r.truncate(width);
        rows.push(r);
    }
    Ok((headers, rows))
}

pub fn to_float(value: &str) -> Result<f64, String> {
    let mut text = value.trim().replace("Rp", "").replace(' ', "");
    if text.is_empty() {
        return Ok(0.0);
    }
    let has_comma = text.contains(',');
    let has_dot = text.contains('.');
    if has_comma && has_dot {
        if text.rfind(',').unwrap_or(0) > text.rfind('.').unwrap_or(0) {
            text = text.replace('.', "").replace(',', ".");
        } else {
            text = text.replace(',', "");
        }
    } else if has_comma {
        text = text.replace('.', "").replace(',', ".");
    }
    text.parse::<f64>().map_err(|e| e.to_string())
}

pub fn to_date(value: &str) -> Option<NaiveDate> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(d) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        return Some(d);
    }
    for fmt in [
        "%d-%m-%Y",
        "%d/%m/%Y",
        "%Y/%m/%d",
        "%d.%m.%Y",
        "%d %b %Y",
        "%d %B %Y",
        "%Y-%m-%d %H:%M:%S",
        "%d-%m-%y",
    ] {
        if fmt.contains("%H") {
            if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(text, fmt) {
                return Some(dt.date());
            }
        } else if let Ok(d) = NaiveDate::parse_from_str(text, fmt) {
            return Some(d);
        }
    }
    None
}

#[derive(Clone)]
pub struct MedLite {
    pub id: i64,
    pub name: String,
    pub code: String,
    pub price: f64,
}

pub fn medicine_lookup(conn: &Connection) -> HashMap<String, MedLite> {
    let mut map: HashMap<String, MedLite> = HashMap::new();
    if let Ok(mut stmt) = conn.prepare("SELECT id, name, code, price FROM medicines") {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok(MedLite {
                id: r.get(0)?,
                name: r.get(1)?,
                code: r.get(2)?,
                price: r.get(3)?,
            })
        }) {
            for r in rows.flatten() {
                map.insert(r.code.to_lowercase(), r.clone());
                map.insert(r.name.to_lowercase(), r);
            }
        }
    }
    map
}

pub enum Clean {
    Sales {
        date: NaiveDate,
        med: MedLite,
        quantity: i64,
        unit_price: f64,
        trans_code: String,
    },
    Weather {
        date: NaiveDate,
        temperature: f64,
        rainfall: f64,
        humidity: f64,
    },
    Medicines {
        code: String,
        name: String,
        category: String,
        unit: String,
        price: f64,
        min_stock: i64,
        safety_stock: i64,
    },
    Inventory {
        med: MedLite,
        system_stock: i64,
        physical_stock: i64,
        last_opname: Option<NaiveDate>,
    },
}

fn row_get<'a>(row: &'a HashMap<String, String>, key: &str) -> &'a str {
    row.get(key).map(|s| s.as_str()).unwrap_or("")
}

pub fn validate_row(
    import_type: &str,
    row: &HashMap<String, String>,
    lookup: &HashMap<String, MedLite>,
) -> Result<Clean, String> {
    match import_type {
        "sales" => {
            let sale_date = to_date(row_get(row, "sale_date"))
                .ok_or_else(|| "Tanggal tidak valid.".to_string())?;
            let code = row_get(row, "medicine_code").trim().to_string();
            let med = lookup
                .get(&code.to_lowercase())
                .cloned()
                .ok_or_else(|| format!("Kode obat '{code}' tidak terdaftar."))?;
            let qty_text = row_get(row, "quantity").replace('.', "").replace(',', ".");
            let quantity = qty_text
                .trim()
                .parse::<f64>()
                .map(|f| f as i64)
                .map_err(|_| "Jumlah bukan angka yang valid.".to_string())?;
            if quantity <= 0 {
                return Err("Jumlah harus lebih dari nol.".to_string());
            }
            let raw_price = row_get(row, "unit_price");
            let price = if raw_price.is_empty() {
                med.price
            } else {
                to_float(raw_price).map_err(|_| "Harga satuan tidak valid.".to_string())?
            };
            if price < 0.0 {
                return Err("Harga tidak boleh negatif.".to_string());
            }
            Ok(Clean::Sales {
                date: sale_date,
                med,
                quantity,
                unit_price: price,
                trans_code: row_get(row, "transaction_code").trim().to_string(),
            })
        }
        "weather" => {
            let weather_date = to_date(row_get(row, "weather_date"))
                .ok_or_else(|| "Tanggal cuaca tidak valid.".to_string())?;
            let temperature = to_float(row_get(row, "temperature"))
                .map_err(|_| "Nilai cuaca harus berupa angka.".to_string())?;
            let rainfall = to_float(row_get(row, "rainfall"))
                .map_err(|_| "Nilai cuaca harus berupa angka.".to_string())?;
            let humidity = to_float(row_get(row, "humidity"))
                .map_err(|_| "Nilai cuaca harus berupa angka.".to_string())?;
            if !(-10.0..=60.0).contains(&temperature) {
                return Err("Suhu di luar rentang wajar (-10 sampai 60 \u{b0}C).".to_string());
            }
            if !(0.0..=100.0).contains(&humidity) {
                return Err("Kelembapan harus 0-100%.".to_string());
            }
            if rainfall < 0.0 {
                return Err("Curah hujan tidak boleh negatif.".to_string());
            }
            Ok(Clean::Weather {
                date: weather_date,
                temperature,
                rainfall,
                humidity,
            })
        }
        "medicines" => {
            let code = row_get(row, "code").trim().to_string();
            let name = row_get(row, "name").trim().to_string();
            if code.is_empty() {
                return Err("Kode obat wajib diisi.".to_string());
            }
            if name.is_empty() {
                return Err("Nama obat wajib diisi.".to_string());
            }
            let price = to_float(row_get(row, "price"))
                .map_err(|_| "Harga/stok minimum tidak valid.".to_string())?;
            let min_stock = int_from(row_get(row, "min_stock"))
                .ok_or_else(|| "Harga/stok minimum tidak valid.".to_string())?;
            let safety = int_from(row_get(row, "safety_stock")).unwrap_or(0);
            let category = {
                let v = row_get(row, "category").trim();
                if v.is_empty() {
                    "Umum".to_string()
                } else {
                    v.to_string()
                }
            };
            let unit = {
                let v = row_get(row, "unit").trim();
                if v.is_empty() {
                    "Strip".to_string()
                } else {
                    v.to_string()
                }
            };
            Ok(Clean::Medicines {
                code,
                name,
                category,
                unit,
                price,
                min_stock,
                safety_stock: safety,
            })
        }
        "inventory" => {
            let code = row_get(row, "medicine_code").trim().to_string();
            let med = lookup
                .get(&code.to_lowercase())
                .cloned()
                .ok_or_else(|| format!("Kode obat '{code}' tidak terdaftar."))?;
            let system_stock = int_from(row_get(row, "system_stock"))
                .ok_or_else(|| "Stok harus berupa angka bulat.".to_string())?;
            let physical_stock = int_from(row_get(row, "physical_stock"))
                .ok_or_else(|| "Stok harus berupa angka bulat.".to_string())?;
            if system_stock < 0 || physical_stock < 0 {
                return Err("Stok tidak boleh negatif.".to_string());
            }
            Ok(Clean::Inventory {
                med,
                system_stock,
                physical_stock,
                last_opname: to_date(row_get(row, "last_opname_date")),
            })
        }
        _ => Err("Jenis import tidak dikenal.".to_string()),
    }
}

fn int_from(s: &str) -> Option<i64> {
    let t = s.trim();
    if t.is_empty() {
        return Some(0);
    }
    t.parse::<f64>().ok().map(|f| f as i64)
}

pub fn mapped_row(
    headers: &[String],
    rec: &[String],
    mapping: &Map<String, Value>,
) -> HashMap<String, String> {
    let mut row: HashMap<String, String> = HashMap::new();
    for (target, col_val) in mapping.iter() {
        let col = col_val.as_str().unwrap_or("");
        let value = headers
            .iter()
            .position(|h| h == col)
            .and_then(|idx| rec.get(idx))
            .cloned()
            .unwrap_or_default();
        row.insert(target.clone(), value);
    }
    row
}

pub fn upload_dir() -> std::path::PathBuf {
    let v = crate::config::env_or("APOTEK_STORAGE_DIR", "");
    let base = if v.is_empty() {
        crate::config::root().join("storage")
    } else {
        std::path::PathBuf::from(v)
    };
    base.join("uploads")
}

pub fn file_token_hex() -> String {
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
    h.finalize()
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub async fn collect_multipart(
    mut mp: Multipart,
) -> Result<(HashMap<String, String>, Option<(String, Vec<u8>)>), Response> {
    let mut fields: HashMap<String, String> = HashMap::new();
    let mut file: Option<(String, Vec<u8>)> = None;
    loop {
        let Some(field) = mp
            .next_field()
            .await
            .map_err(|e| err(StatusCode::BAD_REQUEST, &e.to_string()))?
        else {
            break;
        };
        let name = field.name().unwrap_or("").to_string();
        let file_name = field.file_name().map(|s| s.to_string());
        let bytes = field
            .bytes()
            .await
            .map_err(|e| err(StatusCode::BAD_REQUEST, &e.to_string()))?;
        if let Some(fname) = file_name {
            file = Some((fname, bytes.to_vec()));
        } else {
            fields.insert(name, String::from_utf8_lossy(&bytes).to_string());
        }
    }
    Ok((fields, file))
}

// ---------- template / preview / commit ----------

pub async fn download_template(
    headers: HeaderMap,
    axum::extract::Path(import_type): axum::extract::Path<String>,
) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = crate::batch_a::require_admin(&headers, &conn) {
        return r;
    }
    let map = [
        ("sales", "template_penjualan.csv"),
        ("weather", "template_cuaca.csv"),
        ("medicines", "template_obat.csv"),
        ("inventory", "template_stok.csv"),
    ];
    let Some((_, fname)) = map.iter().find(|(k, _)| *k == import_type) else {
        return err(StatusCode::NOT_FOUND, "Jenis template tidak dikenal.");
    };
    let path = crate::config::root().join("datasets").join(fname);
    if !path.exists() {
        return err(
            StatusCode::NOT_FOUND,
            "Template belum tersedia. Jalankan seeder terlebih dahulu.",
        );
    }
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let (headers_v, rows) = match read_table(&bytes, ".csv") {
        Ok(v) => v,
        Err(e) => {
            return err(
                StatusCode::UNPROCESSABLE_ENTITY,
                &format!("Berkas tidak dapat dibaca: {e}"),
            );
        }
    };
    let value_rows: Vec<Vec<Value>> = rows
        .iter()
        .map(|r| r.iter().map(|c| json!(c)).collect())
        .collect();
    export::csv_response(&headers_v, &value_rows, &format!("Template_{import_type}"))
}

fn required_list(import_type: &str) -> Option<Vec<String>> {
    REQUIRED
        .iter()
        .find(|(k, _)| *k == import_type)
        .map(|(_, v)| v.iter().map(|s| s.to_string()).collect())
}

pub async fn preview_import(headers: HeaderMap, multipart: Multipart) -> Response {
    let (fields, file) = match collect_multipart(multipart).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    if let Err(r) = crate::batch_a::require_admin(&headers, &conn) {
        return r;
    }
    let import_type = fields.get("import_type").cloned().unwrap_or_default();
    let Some(required) = required_list(&import_type) else {
        return err(StatusCode::BAD_REQUEST, "Jenis import tidak dikenal.");
    };
    let Some((file_name, content)) = file else {
        return err(StatusCode::BAD_REQUEST, "Berkas wajib diunggah.");
    };
    let ext = std::path::Path::new(&file_name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let ext_dot = format!(".{ext}");
    if ![".csv", ".xlsx", ".xls"].contains(&ext_dot.as_str()) {
        return err(
            StatusCode::BAD_REQUEST,
            "Format berkas harus CSV, XLS, atau XLSX.",
        );
    }
    if content.len() > 15 * 1024 * 1024 {
        return err(StatusCode::BAD_REQUEST, "Ukuran berkas melebihi 15 MB.");
    }
    let token = file_token_hex();
    let dir = upload_dir();
    let _ = std::fs::create_dir_all(&dir);
    let target = dir.join(format!("{token}{ext_dot}"));
    if let Err(e) = std::fs::write(&target, &content) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string());
    }
    let (columns, rows) = match read_table(&content, &ext_dot) {
        Ok(v) => v,
        Err(e) => {
            return err(
                StatusCode::UNPROCESSABLE_ENTITY,
                &format!("Berkas tidak dapat dibaca: {e}"),
            );
        }
    };
    if columns.is_empty() || rows.is_empty() {
        return err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Berkas tidak berisi data.",
        );
    }
    if rows.len() > 50_000 {
        return err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Maksimal 50.000 baris per import.",
        );
    }
    let mapping = suggest_mapping(&columns);
    let missing: Vec<Value> = required
        .iter()
        .filter(|f| !mapping.contains_key(f.as_str()))
        .map(|f| json!(f))
        .collect();
    let lookup = medicine_lookup(&conn);
    let mut errors: Vec<Value> = Vec::new();
    let mut valid = 0usize;
    for (index, rec) in rows.iter().take(200).enumerate() {
        let row = mapped_row(&columns, rec, &mapping);
        match validate_row(&import_type, &row, &lookup) {
            Ok(_) => valid += 1,
            Err(msg) => errors.push(json!({"row": index + 2, "message": msg})),
        }
    }
    errors.truncate(20);
    let sample_rows: Vec<Value> = rows
        .iter()
        .take(8)
        .map(|rec| {
            let mut obj = Map::new();
            for (i, col) in columns.iter().enumerate() {
                obj.insert(col.clone(), json!(rec.get(i).cloned().unwrap_or_default()));
            }
            Value::Object(obj)
        })
        .collect();
    Json(json!({
        "file_token": token,
        "file_name": file_name,
        "import_type": import_type,
        "columns": columns,
        "mapping": mapping,
        "required": required,
        "missing": missing,
        "total_rows": rows.len(),
        "sample_rows": sample_rows,
        "valid_preview": valid,
        "error_preview": errors,
    }))
    .into_response()
}

pub async fn commit_import(headers: HeaderMap, multipart: Multipart) -> Response {
    let (fields, _file) = match collect_multipart(multipart).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let user = match crate::batch_a::require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let import_type = fields.get("import_type").cloned().unwrap_or_default();
    let Some(required) = required_list(&import_type) else {
        return err(StatusCode::BAD_REQUEST, "Jenis import tidak dikenal.");
    };
    let mapping: Map<String, Value> = match fields
        .get("mapping_json")
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .and_then(|v| {
            if let Value::Object(m) = v {
                Some(m)
            } else {
                None
            }
        }) {
        Some(m) => m,
        None => return err(StatusCode::BAD_REQUEST, "Pemetaan kolom tidak valid."),
    };
    let missing: Vec<String> = required
        .iter()
        .filter(|f| {
            mapping
                .get(f.as_str())
                .and_then(|v| v.as_str())
                .map(|s| s.is_empty())
                .unwrap_or(true)
        })
        .cloned()
        .collect();
    if !missing.is_empty() {
        return err(
            StatusCode::BAD_REQUEST,
            &format!("Kolom wajib belum dipetakan: {}", missing.join(", ")),
        );
    }
    let file_token = fields.get("file_token").cloned().unwrap_or_default();
    let skip_duplicates = matches!(
        fields
            .get("skip_duplicates")
            .map(|s| s.to_lowercase())
            .as_deref(),
        Some("true") | Some("1") | Some("yes") | Some("on")
    );
    let dir = upload_dir();
    let mut path_opt: Option<std::path::PathBuf> = None;
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if let Some(rest) = name.strip_prefix(&file_token) {
                if rest.starts_with('.') {
                    path_opt = Some(entry.path());
                    break;
                }
            }
        }
    }
    let Some(path) = path_opt else {
        return err(
            StatusCode::NOT_FOUND,
            "Berkas pratinjau tidak ditemukan. Unggah ulang.",
        );
    };
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let (columns, rows) = match read_table(&bytes, &ext) {
        Ok(v) => v,
        Err(e) => {
            return err(
                StatusCode::UNPROCESSABLE_ENTITY,
                &format!("Berkas tidak dapat dibaca: {e}"),
            );
        }
    };
    let mut lookup = medicine_lookup(&conn);
    let mut inserted = 0i64;
    let mut skipped = 0i64;
    let mut errors: Vec<Value> = Vec::new();
    let batch_code = format!(
        "IMP-{}",
        chrono::Utc::now().naive_utc().format("%Y%m%d%H%M%S")
    );
    let mut seen_codes: HashSet<(String, i64)> = HashSet::new();
    let mut seen_dates: HashSet<String> = HashSet::new();
    for (index, rec) in rows.iter().enumerate() {
        let row = mapped_row(&columns, rec, &mapping);
        let clean = match validate_row(&import_type, &row, &lookup) {
            Ok(c) => c,
            Err(msg) => {
                if errors.len() < 100 {
                    errors.push(json!({"row": index + 2, "message": msg}));
                }
                skipped += 1;
                continue;
            }
        };
        match clean {
            Clean::Sales {
                date,
                med,
                quantity,
                unit_price,
                trans_code,
            } => {
                let code = if !trans_code.is_empty() {
                    trans_code
                } else {
                    format!(
                        "IMP-{}-{}-{:05}-{}-{}",
                        date.format("%Y%m%d"),
                        med.code,
                        index,
                        quantity,
                        unit_price as i64
                    )
                };
                let key = (code.clone(), med.id);
                let dup_db: i64 = conn.query_row("SELECT COUNT(*) FROM sales WHERE transaction_code = ?1 AND medicine_id = ?2", rusqlite::params![code, med.id], |r| r.get(0)).unwrap_or(0);
                if seen_codes.contains(&key) || dup_db > 0 {
                    skipped += 1;
                    continue;
                }
                seen_codes.insert(key);
                let total = (quantity as f64 * unit_price * 100.0).round_ties_even() / 100.0;
                let _ = conn.execute(
                    "INSERT INTO sales (transaction_code, sale_date, medicine_id, quantity, unit_price, total_price, is_demo, source, created_by, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, 'import', ?7, ?8)",
                    rusqlite::params![code, date.format("%Y-%m-%d").to_string(), med.id, quantity, unit_price, total, user.id, now_stamp()],
                );
                inserted += 1;
            }
            Clean::Weather {
                date,
                temperature,
                rainfall,
                humidity,
            } => {
                let ds = date.format("%Y-%m-%d").to_string();
                let dup_db: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM weather_data WHERE weather_date = ?1",
                        [&ds],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                if seen_dates.contains(&ds) || dup_db > 0 {
                    skipped += 1;
                    continue;
                }
                seen_dates.insert(ds);
                let _ = conn.execute(
                    "INSERT INTO weather_data (weather_date, temperature, rainfall, humidity, source, is_demo, updated_at) VALUES (?1, ?2, ?3, ?4, 'Import berkas', 0, ?5)",
                    rusqlite::params![date.format("%Y-%m-%d").to_string(), temperature, rainfall, humidity, now_stamp()],
                );
                inserted += 1;
            }
            Clean::Medicines {
                code,
                name,
                category,
                unit,
                price,
                min_stock,
                safety_stock,
            } => {
                let dup: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM medicines WHERE code = ?1",
                        [&code],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                if dup > 0 {
                    skipped += 1;
                    continue;
                }
                let stamp = now_stamp();
                let _ = conn.execute(
                    "INSERT INTO medicines (code, name, category, unit, price, cost_price, min_stock, safety_stock, lead_time_days, purchase_unit, is_priority, is_demo, is_active, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7, 7, 'Strip', 0, 0, 1, ?8, ?8)",
                    rusqlite::params![code, name, category, unit, price, min_stock, safety_stock, stamp],
                );
                let new_id = conn.last_insert_rowid();
                let _ = conn.execute(
                    "INSERT INTO inventory (medicine_id, system_stock, physical_stock, last_opname_date, updated_at) VALUES (?1, 0, 0, NULL, ?2)",
                    rusqlite::params![new_id, stamp],
                );
                let med = MedLite {
                    id: new_id,
                    name: name.clone(),
                    code: code.clone(),
                    price,
                };
                lookup.insert(code.to_lowercase(), med.clone());
                lookup.insert(name.to_lowercase(), med);
                inserted += 1;
            }
            Clean::Inventory {
                med,
                system_stock,
                physical_stock,
                last_opname,
            } => {
                let inv: Option<(i64, i64, i64)> = conn.query_row(
                    "SELECT id, system_stock, physical_stock FROM inventory WHERE medicine_id = ?1", [med.id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                ).ok();
                let (inv_id, _cur_sys, cur_phys) = match inv {
                    Some(v) => v,
                    None => {
                        let _ = conn.execute(
                            "INSERT INTO inventory (medicine_id, system_stock, physical_stock, last_opname_date, updated_at) VALUES (?1, 0, 0, NULL, ?2)",
                            rusqlite::params![med.id, now_stamp()],
                        );
                        (conn.last_insert_rowid(), 0, 0)
                    }
                };
                let cur_sys: i64 = conn
                    .query_row(
                        "SELECT system_stock FROM inventory WHERE id = ?1",
                        [inv_id],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                if skip_duplicates && cur_sys == system_stock && cur_phys == physical_stock {
                    skipped += 1;
                    continue;
                }
                let mut sql =
                    "UPDATE inventory SET system_stock = ?1, physical_stock = ?2, updated_at = ?3"
                        .to_string();
                if let Some(opname_date) = last_opname {
                    sql.push_str(", last_opname_date = ?4 WHERE id = ?5");
                    let _ = conn.execute(
                        &sql,
                        rusqlite::params![
                            system_stock,
                            physical_stock,
                            now_stamp(),
                            opname_date.format("%Y-%m-%d").to_string(),
                            inv_id
                        ],
                    );
                } else {
                    sql.push_str(" WHERE id = ?4");
                    let _ = conn.execute(
                        &sql,
                        rusqlite::params![system_stock, physical_stock, now_stamp(), inv_id],
                    );
                }
                let _ = conn.execute(
                    "INSERT INTO inventory_movements (medicine_id, movement_date, stock_before, stock_after, change_type, quantity_change, user_id, note) VALUES (?1, ?2, ?3, ?4, 'import', ?5, ?6, ?7)",
                    rusqlite::params![med.id, now_stamp(), cur_phys, physical_stock, physical_stock - cur_phys, user.id, format!("Import stok {batch_code}")],
                );
                inserted += 1;
            }
        }
    }
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let errors_text =
        serde_json::to_string(&Value::Array(errors.clone())).unwrap_or_else(|_| "[]".to_string());
    let _ = conn.execute(
        "INSERT INTO import_batches (batch_code, import_type, file_name, total_rows, inserted_rows, skipped_rows, errors_json, user_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        rusqlite::params![batch_code, import_type, file_name, rows.len() as i64, inserted, skipped, errors_text, user.id, now_stamp()],
    );
    log_activity(
        &conn,
        Some(user.id),
        "import",
        &format!("Import {import_type} selesai: {inserted} baris masuk, {skipped} dilewati."),
        Some("import"),
        None,
    );
    notify(
        &conn,
        "import",
        "Import data selesai",
        &format!("{inserted} baris {import_type} berhasil diimpor, {skipped} dilewati."),
        if inserted > 0 { "success" } else { "warning" },
    );
    let _ = std::fs::remove_file(&path);
    Json(json!({
        "batch_code": batch_code,
        "import_type": import_type,
        "total_rows": rows.len(),
        "inserted": inserted,
        "skipped": skipped,
        "errors": errors,
    }))
    .into_response()
}

// ---------- restore & BMKG ----------

#[derive(Deserialize)]
pub struct RestoreParams {
    #[serde(default)]
    pub confirm: Option<bool>,
}

pub async fn restore_database(
    headers: HeaderMap,
    Query(p): Query<RestoreParams>,
    multipart: Multipart,
) -> Response {
    let (_fields, file) = match collect_multipart(multipart).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let admin = match crate::batch_a::require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let _ = admin;
    if !p.confirm.unwrap_or(false) {
        return err(
            StatusCode::BAD_REQUEST,
            "Konfirmasi restore diperlukan. Centang konfirmasi terlebih dahulu.",
        );
    }
    let Some((file_name, content)) = file else {
        return err(StatusCode::BAD_REQUEST, "Berkas wajib diunggah.");
    };
    if !file_name.ends_with(".db") {
        return err(
            StatusCode::BAD_REQUEST,
            "Berkas restore harus berekstensi .db.",
        );
    }
    if content.len() < 4096 {
        return err(StatusCode::BAD_REQUEST, "Berkas database tidak valid.");
    }
    let temp_path = std::env::temp_dir().join(format!(
        "apotek_restore_{}.db",
        chrono::Utc::now().naive_utc().format("%Y%m%d%H%M%S")
    ));
    if let Err(e) = std::fs::write(&temp_path, &content) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string());
    }
    let validation: Result<(), Response> = (|| {
        let tconn = Connection::open(&temp_path).map_err(|e| {
            err(
                StatusCode::BAD_REQUEST,
                &format!("Berkas database tidak dapat dibaca: {e}"),
            )
        })?;
        let check: String = tconn
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .map_err(|e| {
                err(
                    StatusCode::BAD_REQUEST,
                    &format!("Berkas database tidak dapat dibaca: {e}"),
                )
            })?;
        let mut tables: std::collections::HashSet<String> = std::collections::HashSet::new();
        if let Ok(mut stmt) = tconn.prepare("SELECT name FROM sqlite_master WHERE type='table'") {
            if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
                for r in rows.flatten() {
                    tables.insert(r);
                }
            }
        }
        if check != "ok" {
            return Err(err(
                StatusCode::BAD_REQUEST,
                "Berkas database rusak (integrity check gagal).",
            ));
        }
        let required_tables = ["users", "medicines", "sales", "weather_data", "inventory"];
        if !required_tables.iter().all(|t| tables.contains(*t)) {
            return Err(err(
                StatusCode::BAD_REQUEST,
                "Berkas bukan database Apotek Pahala yang valid.",
            ));
        }
        let required_columns: [(&str, &[&str]); 3] = [
            ("medicines", &["code", "name"]),
            ("sales", &["sale_date", "quantity", "medicine_id"]),
            ("weather_data", &["weather_date", "temperature"]),
        ];
        for (table_name, columns) in required_columns {
            let mut actual: std::collections::HashSet<String> = std::collections::HashSet::new();
            if let Ok(mut stmt) = tconn.prepare(&format!("PRAGMA table_info({table_name})")) {
                if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(1)) {
                    for r in rows.flatten() {
                        actual.insert(r);
                    }
                }
            }
            if !columns.iter().all(|c| actual.contains(*c)) {
                return Err(err(
                    StatusCode::BAD_REQUEST,
                    "Skema database tidak cocok dengan versi aplikasi.",
                ));
            }
        }
        Ok(())
    })();
    if let Err(resp) = validation {
        let _ = std::fs::remove_file(&temp_path);
        return resp;
    }
    let backup_dir = {
        let v = crate::config::env_or("APOTEK_BACKUP_DIR", "");
        if v.is_empty() {
            crate::config::root().join("backups")
        } else {
            std::path::PathBuf::from(v)
        }
    };
    let _ = std::fs::create_dir_all(&backup_dir);
    let backup_name = format!(
        "before_restore_{}.db",
        chrono::Utc::now().naive_utc().format("%Y%m%d_%H%M%S_%6f")
    );
    let backup_path = backup_dir.join(&backup_name);
    let dbp = crate::config::db_path();
    let escaped = backup_path.display().to_string().replace('\'', "''");
    let _ = conn.execute(&format!("VACUUM INTO '{escaped}'"), []);
    drop(conn);
    let copy_result = std::fs::copy(&temp_path, &dbp);
    let _ = std::fs::remove_file(&temp_path);
    match copy_result {
        Ok(_) => {
            for suffix in ["-wal", "-shm"] {
                let wal = std::path::PathBuf::from(format!("{}{suffix}", dbp.display()));
                let _ = std::fs::remove_file(wal);
            }
            Json(json!({
                "message": "Database berhasil direstore. Silakan masuk kembali.",
                "backup_before_restore": backup_name,
            }))
            .into_response()
        }
        Err(e) => err(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("Restore gagal: {e}"),
        ),
    }
}

fn bmkg_parse_date(raw: &Value) -> Option<NaiveDate> {
    let text = raw.as_str()?.trim().replace('T', " ");
    for fmt in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M", "%Y-%m-%d"] {
        if fmt.contains("%H") {
            if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(&text, fmt) {
                return Some(dt.date());
            }
        } else if let Ok(d) = NaiveDate::parse_from_str(&text, fmt) {
            return Some(d);
        }
    }
    if text.len() >= 19 {
        if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(&text[..19], "%Y-%m-%d %H:%M:%S") {
            return Some(dt.date());
        }
    }
    None
}

fn bmkg_number(v: &Value) -> Option<f64> {
    match v {
        Value::Bool(_) => None,
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s
            .trim()
            .replace(' ', "")
            .replace(',', ".")
            .parse::<f64>()
            .ok(),
        _ => None,
    }
}

pub async fn bmkg_update(headers: HeaderMap) -> Response {
    let conn = match db() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let admin = match crate::batch_a::require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return err(
                StatusCode::BAD_GATEWAY,
                &format!("Gagal mengambil data BMKG Banjar: {e}"),
            );
        }
    };
    let resp = match client
        .get("https://api.bmkg.go.id/publik/prakiraan-cuaca")
        .query(&[("adm4", "33.04.06.1012")])
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return err(
                StatusCode::BAD_GATEWAY,
                &format!("Gagal mengambil data BMKG Banjar: {e}"),
            );
        }
    };
    let status = resp.status();
    if status.as_u16() >= 400 {
        return err(
            StatusCode::BAD_GATEWAY,
            &format!("BMKG mengembalikan status {}.", status.as_u16()),
        );
    }
    let payload: Value = match resp.bytes().await {
        Ok(b) => match serde_json::from_slice(&b) {
            Ok(v) => v,
            Err(_) => {
                return err(
                    StatusCode::BAD_GATEWAY,
                    "Respons BMKG tidak dapat di-decode.",
                );
            }
        },
        Err(_) => {
            return err(
                StatusCode::BAD_GATEWAY,
                "Respons BMKG tidak dapat di-decode.",
            );
        }
    };
    let mut buckets: std::collections::BTreeMap<NaiveDate, (Vec<f64>, Vec<f64>, Vec<f64>)> =
        std::collections::BTreeMap::new();
    let sections = payload
        .get("data")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    for section in &sections {
        let Some(forecasts) = section.get("cuaca").and_then(|v| v.as_array()) else {
            continue;
        };
        for day in forecasts {
            let Some(entries) = day.as_array() else {
                continue;
            };
            for entry in entries {
                let raw_date = entry
                    .get("local_datetime")
                    .filter(|v| !v.is_null())
                    .or_else(|| entry.get("utc_datetime"))
                    .or_else(|| entry.get("datetime"));
                let Some(raw_date) = raw_date else { continue };
                let Some(entry_date) = bmkg_parse_date(raw_date) else {
                    continue;
                };
                let bucket = buckets
                    .entry(entry_date)
                    .or_insert_with(|| (Vec::new(), Vec::new(), Vec::new()));
                if let Some(n) = entry.get("t").and_then(bmkg_number) {
                    if (-10.0..=60.0).contains(&n) {
                        bucket.0.push(n);
                    }
                }
                if let Some(n) = entry.get("hu").and_then(bmkg_number) {
                    if (0.0..=100.0).contains(&n) {
                        bucket.1.push(n);
                    }
                }
                if let Some(n) = entry.get("tp").and_then(bmkg_number) {
                    if n >= 0.0 {
                        bucket.2.push(n);
                    }
                }
            }
        }
    }
    let jakarta_today = (chrono::Utc::now() + chrono::Duration::hours(7)).date_naive();
    let round1 = |x: f64| (x * 10.0).round_ties_even() / 10.0;
    let mut updated = 0i64;
    let mut skipped_past = 0i64;
    for (entry_date, (temps, hums, rains)) in &buckets {
        if temps.is_empty() {
            continue;
        }
        let temperature = round1(temps.iter().sum::<f64>() / temps.len() as f64);
        let rainfall = round1(rains.iter().sum::<f64>());
        let humidity = if hums.is_empty() {
            82.0
        } else {
            round1(hums.iter().sum::<f64>() / hums.len() as f64)
        };
        if *entry_date < jakarta_today {
            skipped_past += 1;
            continue;
        }
        let ds = entry_date.format("%Y-%m-%d").to_string();
        let existing: Option<i64> = conn
            .query_row(
                "SELECT id FROM weather_data WHERE weather_date = ?1",
                [&ds],
                |r| r.get(0),
            )
            .ok();
        match existing {
            Some(id) => {
                let _ = conn.execute(
                    "UPDATE weather_data SET temperature = ?1, rainfall = ?2, humidity = ?3, source = 'BMKG Banjarnegara (Krandegan, Banjarnegara)', updated_at = ?4 WHERE id = ?5",
                    rusqlite::params![temperature, rainfall, humidity, now_stamp(), id],
                );
            }
            None => {
                let _ = conn.execute(
                    "INSERT INTO weather_data (weather_date, temperature, rainfall, humidity, source, is_demo, updated_at) VALUES (?1, ?2, ?3, ?4, 'BMKG Banjarnegara (Krandegan, Banjarnegara)', 0, ?5)",
                    rusqlite::params![ds, temperature, rainfall, humidity, now_stamp()],
                );
            }
        }
        updated += 1;
    }
    if updated == 0 {
        return err(StatusCode::NOT_FOUND, "BMKG tidak mengembalikan hari data.");
    }
    log_activity(
        &conn,
        Some(admin.id),
        "weather",
        &format!("Data cuaca diperbarui dari BMKG Banjarnegara: {updated} hari."),
        Some("weather"),
        None,
    );
    Json(json!({
        "message": format!("{updated} hari data cuaca BMKG Banjar diperbarui."),
        "count": updated,
        "skipped_past": skipped_past,
        "location": "Krandegan, Banjarnegara",
    }))
    .into_response()
}
