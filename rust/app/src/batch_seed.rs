use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use crate::batch_ml::{monday_of, parse_date};
use crate::config;
use crate::schema;

pub const START_DATE: &str = "2022-01-01";

pub struct Spec {
    pub code: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub unit: &'static str,
    pub priority: bool,
}

pub const MEDICINE_SPECS: [Spec; 20] = [
    Spec {
        code: "40100",
        name: "AMLODIPINE 5MG 30'S",
        category: "Kardiovaskular",
        unit: "Tablet",
        priority: true,
    },
    Spec {
        code: "2640",
        name: "VOLTADEX 50MG 50'S",
        category: "Analgesik & Antiinflamasi",
        unit: "Tablet",
        priority: true,
    },
    Spec {
        code: "695",
        name: "DEXTEEM PLUS 100'S",
        category: "Vitamin & Suplemen",
        unit: "Tablet",
        priority: true,
    },
    Spec {
        code: "4576",
        name: "AMLODIPINE 10MG 30'S",
        category: "Kardiovaskular",
        unit: "Tablet",
        priority: true,
    },
    Spec {
        code: "7059",
        name: "METFORMIN 500MG",
        category: "Antidiabetes",
        unit: "Tablet",
        priority: true,
    },
    Spec {
        code: "2970",
        name: "METHYLPREDNISOLON 4MG",
        category: "Kortikosteroid",
        unit: "Tablet",
        priority: true,
    },
    Spec {
        code: "1722",
        name: "NEURALGIN RX KAPLET 100'S",
        category: "Analgesik & Antiinflamasi",
        unit: "Kapsul",
        priority: false,
    },
    Spec {
        code: "1885",
        name: "PARACETAMOL 500MG 100'S",
        category: "Analgesik & Antiinflamasi",
        unit: "Tablet",
        priority: false,
    },
    Spec {
        code: "1264",
        name: "KALMETHASONE 200'S",
        category: "Kortikosteroid",
        unit: "Tablet",
        priority: false,
    },
    Spec {
        code: "7079",
        name: "CETIRIZINE TAB 10MG",
        category: "Antihistamin",
        unit: "Tablet",
        priority: false,
    },
    Spec {
        code: "2110",
        name: "RENADINAC 50 100'S",
        category: "Analgesik & Antiinflamasi",
        unit: "Tablet",
        priority: false,
    },
    Spec {
        code: "8908",
        name: "LICODEXON 0.5MG 200'S",
        category: "Kortikosteroid",
        unit: "Tablet",
        priority: false,
    },
    Spec {
        code: "22",
        name: "TEOSAL",
        category: "Saluran Pernapasan",
        unit: "Tablet",
        priority: false,
    },
    Spec {
        code: "8001",
        name: "DEXAHARSEN 0.5 200'S",
        category: "Kortikosteroid",
        unit: "Tablet",
        priority: false,
    },
    Spec {
        code: "73",
        name: "ALLOPURINOL 100MG 100'S",
        category: "Asam Urat",
        unit: "Tablet",
        priority: false,
    },
    Spec {
        code: "3343",
        name: "SIMVASTATIN 10MG",
        category: "Kardiovaskular",
        unit: "Tablet",
        priority: false,
    },
    Spec {
        code: "1705",
        name: "NEO RHEUMACYL 20'S",
        category: "Analgesik & Antiinflamasi",
        unit: "Tablet",
        priority: false,
    },
    Spec {
        code: "2044",
        name: "PROMAG TAB 4X30 TAB",
        category: "Saluran Cerna",
        unit: "Tablet",
        priority: false,
    },
    Spec {
        code: "1985",
        name: "NA.DIKLOFENAK 50MG 50'S",
        category: "Analgesik & Antiinflamasi",
        unit: "Tablet",
        priority: false,
    },
    Spec {
        code: "2195",
        name: "SANMOL TAB 100'S",
        category: "Analgesik & Antiinflamasi",
        unit: "Tablet",
        priority: false,
    },
];

pub fn source_dir() -> PathBuf {
    let v = config::env_or("APOTEK_SOURCE_DIR", "");
    if v.is_empty() {
        config::root().join("DATA APOTEK PAHALA")
    } else {
        PathBuf::from(v)
    }
}

pub fn cp1252_char(b: u8) -> char {
    match b {
        0x80 => '\u{20AC}',
        0x82 => '\u{201A}',
        0x83 => '\u{0192}',
        0x84 => '\u{201E}',
        0x85 => '\u{2026}',
        0x86 => '\u{2020}',
        0x87 => '\u{2021}',
        0x88 => '\u{02C6}',
        0x89 => '\u{2030}',
        0x8A => '\u{0160}',
        0x8B => '\u{2039}',
        0x8C => '\u{0152}',
        0x8E => '\u{017D}',
        0x91 => '\u{2018}',
        0x92 => '\u{2019}',
        0x93 => '\u{201C}',
        0x94 => '\u{201D}',
        0x95 => '\u{2022}',
        0x96 => '\u{2013}',
        0x97 => '\u{2014}',
        0x98 => '\u{02DC}',
        0x99 => '\u{2122}',
        0x9A => '\u{0161}',
        0x9B => '\u{203A}',
        0x9C => '\u{0153}',
        0x9E => '\u{017E}',
        0x9F => '\u{0178}',
        _ => b as char,
    }
}

pub fn decode_cp1252(bytes: &[u8]) -> String {
    bytes.iter().map(|b| cp1252_char(*b)).collect()
}

pub struct DbfHeader {
    pub count: usize,
    pub header_len: usize,
    pub record_len: usize,
    pub fields: Vec<(String, usize, usize)>, // name, offset, length
}

pub fn parse_dbf_header(
    raw: &[u8],
    wanted: Option<&std::collections::HashSet<&str>>,
) -> Result<DbfHeader, String> {
    if raw.len() < 32 {
        return Err("Berkas DBF terlalu pendek.".to_string());
    }
    let count = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]) as usize;
    let header_len = u16::from_le_bytes([raw[8], raw[9]]) as usize;
    let record_len = u16::from_le_bytes([raw[10], raw[11]]) as usize;
    let mut fields = Vec::new();
    let mut pos = 32usize;
    let mut offset = 1usize;
    while pos < header_len && pos + 32 <= raw.len() && raw[pos] != 0x0D {
        let chunk = &raw[pos..pos + 32];
        let name_bytes = chunk[..11].split(|b| *b == 0).next().unwrap_or(&[]);
        let name: String = name_bytes.iter().map(|b| *b as char).collect();
        let length = chunk[16] as usize;
        let keep = wanted.map(|w| w.contains(name.as_str())).unwrap_or(true);
        if keep {
            fields.push((name, offset, length));
        }
        offset += length;
        pos += 32;
    }
    Ok(DbfHeader {
        count,
        header_len,
        record_len,
        fields,
    })
}

pub fn read_dbf_bytes(raw: &[u8]) -> Result<Vec<HashMap<String, String>>, String> {
    let header = parse_dbf_header(raw, None)?;
    let mut rows = Vec::new();
    for index in 0..header.count {
        let start = header.header_len + index * header.record_len;
        if start >= raw.len() {
            break;
        }
        let end = (start + header.record_len).min(raw.len());
        let record = &raw[start..end];
        if record.is_empty() || record[0] == b'*' {
            continue;
        }
        let mut values = HashMap::new();
        for (name, off, len) in &header.fields {
            let seg_start = (*off).min(record.len());
            let seg_end = (*off + *len).min(record.len());
            let seg = if seg_start < seg_end {
                &record[seg_start..seg_end]
            } else {
                &record[0..0]
            };
            values.insert(name.clone(), decode_cp1252(seg).trim().to_string());
        }
        rows.push(values);
    }
    Ok(rows)
}

pub fn dbf_date(path: &Path) -> Option<NaiveDate> {
    let stem = path.file_stem()?.to_str()?;
    let chars: Vec<char> = stem.chars().collect();
    if chars.len() < 2 {
        return None;
    }
    let token: String = chars[2..].iter().collect();
    let t: Vec<char> = token.chars().collect();
    let parse_slice = |a: usize, b: usize| -> Option<i32> {
        if b > t.len() || a >= b {
            return None;
        }
        t[a..b]
            .iter()
            .collect::<String>()
            .trim()
            .parse::<i32>()
            .ok()
    };
    if t.len() == 4 {
        let yy = parse_slice(2, 4)?;
        let mm = parse_slice(0, 2)?;
        NaiveDate::from_ymd_opt(2000 + yy, mm as u32, 1)
    } else if t.len() == 6 {
        let yy = parse_slice(4, 6)?;
        let mm = parse_slice(2, 4)?;
        let dd = parse_slice(0, 2)?;
        NaiveDate::from_ymd_opt(2000 + yy, mm as u32, dd as u32)
    } else {
        None
    }
}

pub fn py_float(text_in: &str) -> Option<f64> {
    let mut text = text_in.trim().to_string();
    if text.is_empty() {
        return None;
    }
    if text.contains('_') {
        let cs: Vec<char> = text.chars().collect();
        for (i, c) in cs.iter().enumerate() {
            if *c == '_' {
                let prev_dig = i > 0 && cs[i - 1].is_ascii_digit();
                let next_dig = i + 1 < cs.len() && cs[i + 1].is_ascii_digit();
                if !prev_dig || !next_dig {
                    return None;
                }
            }
        }
        text = text.replace('_', "");
    }
    text.parse::<f64>().ok()
}

pub fn number(value: Option<&str>) -> f64 {
    let text = value.unwrap_or("0").replace(',', ".");
    py_float(&text).unwrap_or(0.0)
}

pub fn load_source_rows(kind: &str) -> Result<Vec<(NaiveDate, HashMap<String, String>)>, String> {
    let dir = source_dir();
    if !dir.exists() {
        return Err(format!("Folder sumber tidak ditemukan: {}", dir.display()));
    }
    let mut files: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let is_ext = entry
                .path()
                .extension()
                .map(|e| e.to_string_lossy().eq_ignore_ascii_case("DBF"))
                .unwrap_or(false);
            if name.starts_with(kind) && is_ext {
                files.push(entry.path());
            }
        }
    }
    files.sort();
    let total = files.len();
    let mut rows: Vec<(NaiveDate, HashMap<String, String>)> = Vec::new();
    for (index, path) in files.iter().enumerate() {
        let day = dbf_date(path);
        if let Some(day) = day {
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            let file_rows = read_dbf_bytes(&bytes)?;
            for r in file_rows {
                rows.push((day, r));
            }
        }
        if (index + 1) % 200 == 0 {
            println!("  {kind}: {}/{} file", index + 1, total);
        }
    }
    Ok(rows)
}

#[derive(Default, Clone)]
pub struct Obs {
    pub pc: f64,
    pub physical: f64,
    pub price: f64,
    pub prices: Vec<f64>,
    pub costs: Vec<f64>,
    pub names: Vec<(String, i64)>,
    pub rows: i64,
}

pub fn most_common_name(names: &[(String, i64)]) -> String {
    let mut best: Option<&(String, i64)> = None;
    for item in names {
        match best {
            None => best = Some(item),
            Some(b) if item.1 > b.1 => best = Some(item),
            _ => {}
        }
    }
    best.map(|b| b.0.clone()).unwrap_or_default()
}

pub fn aggregate_observations(
    st_rows: &[(NaiveDate, HashMap<String, String>)],
) -> HashMap<String, BTreeMap<NaiveDate, Obs>> {
    let start = parse_date(START_DATE).unwrap_or_default();
    let mut observations: HashMap<String, BTreeMap<NaiveDate, Obs>> = HashMap::new();
    for (day, row) in st_rows {
        if *day < start {
            continue;
        }
        let code = row
            .get("ST_KODEBR")
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if code.is_empty() {
            continue;
        }
        let target = observations
            .entry(code)
            .or_default()
            .entry(*day)
            .or_default();
        target.pc += number(row.get("ST_PC").map(|s| s.as_str()));
        target.physical += number(row.get("ST_PHISIC").map(|s| s.as_str()));
        target.rows += 1;
        let name = row
            .get("ST_NAMABRG")
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if !name.is_empty() {
            if let Some(entry) = target.names.iter_mut().find(|e| e.0 == name) {
                entry.1 += 1;
            } else {
                target.names.push((name, 1));
            }
        }
        let price = number(row.get("ST_PRICE").map(|s| s.as_str()));
        if price > 0.0 {
            target.price = price;
            target.prices.push(price);
        }
        let cost = number(row.get("ST_COST").map(|s| s.as_str()));
        if cost > 0.0 {
            target.costs.push(cost);
        }
    }
    observations
}

pub fn aggregate_purchases(
    bl_rows: &[(NaiveDate, HashMap<String, String>)],
) -> HashMap<String, BTreeMap<NaiveDate, f64>> {
    let start = parse_date(START_DATE).unwrap_or_default();
    let mut purchases: HashMap<String, BTreeMap<NaiveDate, f64>> = HashMap::new();
    for (day, row) in bl_rows {
        if *day < start {
            continue;
        }
        let code = row
            .get("BL_KODEBR")
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if code.is_empty() {
            continue;
        }
        *purchases
            .entry(code)
            .or_default()
            .entry(*day)
            .or_insert(0.0) += number(row.get("BL_JML").map(|s| s.as_str()));
    }
    purchases
}

// ---------- derive weekly from opname intervals ----------

#[derive(Default)]
pub struct DeriveStats {
    pub observations: usize,
    pub negative_intervals: i64,
    pub sum_negative: f64,
    pub max_gap_days: i64,
    pub first_date: Option<NaiveDate>,
    pub last_date: Option<NaiveDate>,
    pub last_stock: f64,
    pub last_system: f64,
    pub last_price: f64,
    pub last_cost: f64,
    pub last_name: String,
    pub coverage_days: usize,
}

fn median_upper(sorted: &[f64]) -> f64 {
    if sorted.is_empty() {
        0.0
    } else {
        sorted[sorted.len() / 2]
    }
}

pub fn derive_weekly(
    code: &str,
    observations: &HashMap<String, BTreeMap<NaiveDate, Obs>>,
    purchases: &HashMap<String, BTreeMap<NaiveDate, f64>>,
) -> (Option<Vec<(NaiveDate, i64)>>, DeriveStats) {
    let empty_map: BTreeMap<NaiveDate, Obs> = BTreeMap::new();
    let records_map = observations.get(code).unwrap_or(&empty_map);
    let records: Vec<(&NaiveDate, &Obs)> = records_map.iter().collect();
    let mut stats = DeriveStats::default();
    stats.observations = records.len();
    stats.first_date = records.first().map(|r| *r.0);
    stats.last_date = records.last().map(|r| *r.0);
    if records.len() < 2 {
        return (None, stats);
    }
    let latest = records.last().unwrap().1;
    stats.last_stock = latest.physical;
    stats.last_system = latest.pc;
    let mut prices = latest.prices.clone();
    prices.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    stats.last_price = if !prices.is_empty() {
        median_upper(&prices)
    } else {
        latest.price
    };
    let mut costs = latest.costs.clone();
    costs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    stats.last_cost = if !costs.is_empty() {
        median_upper(&costs)
    } else {
        0.0
    };
    stats.last_name = most_common_name(&latest.names);
    if stats.last_price <= 0.0 {
        for (_, v) in records.iter().rev() {
            if v.price > 0.0 {
                stats.last_price = v.price;
                break;
            }
        }
    }
    if stats.last_cost <= 0.0 {
        for (_, v) in records.iter().rev() {
            if !v.costs.is_empty() {
                let mut cs = v.costs.clone();
                cs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                stats.last_cost = median_upper(&cs);
                break;
            }
        }
    }
    if stats.last_name.is_empty() {
        for (_, v) in records.iter().rev() {
            if !v.names.is_empty() {
                stats.last_name = most_common_name(&v.names);
                break;
            }
        }
    }
    let empty_p: BTreeMap<NaiveDate, f64> = BTreeMap::new();
    let purchase_map = purchases.get(code).unwrap_or(&empty_p);
    let purchase_days: Vec<NaiveDate> = purchase_map.keys().cloned().collect();
    let mut prefix: Vec<f64> = vec![0.0];
    for d in &purchase_days {
        prefix.push(prefix.last().unwrap() + purchase_map.get(d).copied().unwrap_or(0.0));
    }
    let bought_between = |start: NaiveDate, end: NaiveDate| -> f64 {
        let left = purchase_days.partition_point(|d| *d <= start);
        let right = purchase_days.partition_point(|d| *d <= end);
        prefix[right] - prefix[left]
    };
    let mut daily: BTreeMap<NaiveDate, f64> = BTreeMap::new();
    let mut covered: std::collections::HashSet<NaiveDate> = std::collections::HashSet::new();
    for w in records.windows(2) {
        let (d1, v1) = (*w[0].0, w[0].1);
        let (d2, v2) = (*w[1].0, w[1].1);
        let span = (d2 - d1).num_days();
        if span <= 0 {
            continue;
        }
        stats.max_gap_days = stats.max_gap_days.max(span);
        let bought = bought_between(d1, d2);
        let mut demand = v1.pc + bought - v2.pc;
        if demand < 0.0 {
            demand = v1.physical + bought - v2.physical;
        }
        if demand < 0.0 {
            stats.negative_intervals += 1;
            stats.sum_negative += demand;
            continue;
        }
        let rate = demand / span as f64;
        for offset in 1..=span {
            let day = d1 + chrono::Duration::days(offset);
            daily.insert(day, rate);
            covered.insert(day);
        }
    }
    if daily.is_empty() {
        return (None, stats);
    }
    stats.coverage_days = covered.len();
    let mut weekly_sum: BTreeMap<NaiveDate, f64> = BTreeMap::new();
    for (day, val) in &daily {
        *weekly_sum.entry(monday_of(*day)).or_insert(0.0) += *val;
    }
    let mut coverage: BTreeMap<NaiveDate, i64> = BTreeMap::new();
    for day in &covered {
        *coverage.entry(monday_of(*day)).or_insert(0) += 1;
    }
    let weekly_filtered: Vec<(NaiveDate, f64)> = weekly_sum
        .iter()
        .filter(|(k, _)| coverage.get(*k).copied().unwrap_or(0) >= 7)
        .map(|(k, v)| (*k, *v))
        .collect();
    if weekly_filtered.is_empty() {
        return (None, stats);
    }
    let first = weekly_filtered.first().unwrap().0;
    let last = weekly_filtered.last().unwrap().0;
    let wmap: BTreeMap<NaiveDate, f64> = weekly_filtered.iter().cloned().collect();
    let mut weeks: Vec<NaiveDate> = Vec::new();
    let mut cur = first;
    while cur <= last {
        weeks.push(cur);
        cur += chrono::Duration::days(7);
    }
    let mut vals: Vec<Option<f64>> = weeks.iter().map(|w| wmap.get(w).copied()).collect();
    interpolate_both(&mut vals);
    let present: Vec<f64> = vals.iter().filter_map(|v| *v).collect();
    let median = {
        let mut s = present.clone();
        s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        if s.is_empty() {
            0.0
        } else if s.len() % 2 == 1 {
            s[s.len() / 2]
        } else {
            (s[s.len() / 2 - 1] + s[s.len() / 2]) / 2.0
        }
    };
    if median > 20.0 {
        for v in vals.iter_mut() {
            if let Some(x) = v {
                if *x <= 0.0 {
                    *v = None;
                }
            }
        }
        interpolate_both(&mut vals);
    }
    let out: Vec<(NaiveDate, i64)> = weeks
        .iter()
        .zip(vals.iter())
        .map(|(w, v)| {
            let x = v.unwrap_or(0.0).max(0.0);
            (*w, x.round_ties_even() as i64)
        })
        .collect();
    (Some(out), stats)
}

fn interpolate_both(vals: &mut Vec<Option<f64>>) {
    let n = vals.len();
    // fill ends first with nearest present
    let mut first_present: Option<usize> = None;
    let mut last_present: Option<usize> = None;
    for i in 0..n {
        if vals[i].is_some() {
            if first_present.is_none() {
                first_present = Some(i);
            }
            last_present = Some(i);
        }
    }
    let (Some(fp), Some(lp)) = (first_present, last_present) else {
        return;
    };
    for i in 0..fp {
        vals[i] = vals[fp];
    }
    for i in (lp + 1)..n {
        vals[i] = vals[lp];
    }
    let mut i = fp;
    while i <= lp {
        if vals[i].is_some() {
            i += 1;
            continue;
        }
        let start = i - 1;
        let mut end = i;
        while end <= lp && vals[end].is_none() {
            end += 1;
        }
        let v0 = vals[start].unwrap_or(0.0);
        let v1 = vals[end].unwrap_or(0.0);
        let gap = (end - start) as f64;
        for k in start + 1..end {
            vals[k] = Some(v0 + (v1 - v0) * ((k - start) as f64 / gap));
        }
        i = end;
    }
}

// ---------- daily sales (kasir ZIP) ----------

pub fn parse_qty_rs(raw: Option<&str>) -> Option<f64> {
    let text: String = raw
        .unwrap_or("")
        .chars()
        .filter(|c| !(c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(c)))
        .map(|c| if c == ',' { '.' } else { c })
        .collect();
    if text.is_empty() {
        return None;
    }
    // ASCII-focused Python float() (DBF quantities are ASCII); underscores between digits allowed.
    let t = text.trim();
    py_float(t)
}

pub fn parse_date8_rs(raw: Option<&str>) -> Option<NaiveDate> {
    let text: String = raw
        .unwrap_or("")
        .chars()
        .filter(|c| !(c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(c)))
        .collect();
    let cs: Vec<char> = text.chars().collect();
    if cs.len() != 8 {
        return None;
    }
    let digit = |c: char| -> Option<u32> {
        if c.is_ascii_digit() {
            return Some(c as u32 - '0' as u32);
        }
        let v = c as u32;
        let starts: &[u32] = &[
            0x660, 0x6F0, 0x966, 0x9E6, 0xA66, 0xAE6, 0xB66, 0xBE6, 0xC66, 0xCE6, 0xD66, 0xE50,
            0xED0, 0xF20, 0x1040, 0x17E0, 0xFF10,
        ];
        for &s in starts {
            if (s..s + 10).contains(&v) {
                return Some(v - s);
            }
        }
        if matches!(c, '²' | '³' | '¹' | '¼' | '½' | '¾' | '①' | '②' | '③') {
            // Python isdigit() true but int() fails for these -> None overall below via digit conversion mismatch:
            // emulate int() failure by returning a sentinel handled by caller checks on the string parse.
            return None;
        }
        None
    };
    let mut digits = String::new();
    for c in &cs {
        // int() also rejects non-Nd digits Python isdigit accepts; requiring Nd here covers valid dates.
        match digit(*c) {
            Some(d) => digits.push_str(&d.to_string()),
            None => return None,
        }
    }
    let year: i32 = digits[0..4].parse().ok()?;
    let month: u32 = digits[4..6].parse().ok()?;
    let day: u32 = digits[6..8].parse().ok()?;
    NaiveDate::from_ymd_opt(year, month, day)
}

fn money(raw: Option<&str>) -> f64 {
    match parse_qty_rs(raw) {
        Some(v) if v > 0.0 => v,
        _ => 0.0,
    }
}

fn median_py(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut s = values.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    Some(s[s.len() / 2])
}

#[derive(Default, Clone)]
pub struct Bucket {
    pub quantity: f64,
    pub revenue: f64,
    pub cost: f64,
}

pub struct DailyAgg {
    pub daily: HashMap<String, BTreeMap<NaiveDate, Bucket>>,
    #[allow(dead_code)]
    pub descriptions: HashMap<String, HashMap<String, i64>>,
    pub prices: HashMap<String, HashMap<String, Option<f64>>>,
    pub by_status_qty: HashMap<String, HashMap<String, f64>>,
    pub quality: std::collections::BTreeMap<String, Value>,
}

const WANTED_FIELDS: [&str; 14] = [
    "TR_URUT",
    "TR_CODE",
    "TR_QTTY",
    "TR_JUML",
    "TR_DATE",
    "TR_TIME",
    "TR_OPER",
    "TR_ECRN",
    "TR_STAT",
    "TR_HJL",
    "TR_HBL",
    "TR_DESC",
    "TR_SATUAN",
    "TR_NFAKTUR",
];

pub fn iter_dbf_rows_rs(raw: &[u8]) -> Result<Vec<HashMap<String, String>>, String> {
    let wanted: std::collections::HashSet<&str> = WANTED_FIELDS.iter().cloned().collect();
    let header = parse_dbf_header(raw, Some(&wanted))?;
    let mut rows = Vec::new();
    for index in 0..header.count {
        let start = header.header_len + index * header.record_len;
        let end = start + header.record_len;
        if end > raw.len() {
            continue;
        }
        let record = &raw[start..end];
        if record.is_empty() || record[0] == b'*' {
            continue;
        }
        let mut values = HashMap::new();
        for (name, off, len) in &header.fields {
            let seg = &record[*off..(*off + *len).min(record.len())];
            values.insert(name.clone(), decode_cp1252(seg).trim().to_string());
        }
        rows.push(values);
    }
    Ok(rows)
}

fn zip_sort_key(name: &str) -> (i32, i32, String) {
    let base = std::path::Path::new(name)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let bytes: Vec<char> = base.chars().collect();
    let is_digit = |c: char| c.is_ascii_digit();
    if bytes.len() == 11
        && base.starts_with("KZ")
        && bytes[8] == '.'
        && bytes[2..8].iter().all(|c| is_digit(*c))
        && bytes[9..11].iter().all(|c| is_digit(*c))
    {
        let suffix: String = bytes[9..11].iter().collect();
        let ord = match suffix.as_str() {
            "001" => 0,
            "101" => 1,
            "201" => 2,
            "002" => 3,
            "102" => 4,
            "202" => 5,
            _ => 9,
        };
        return (0, ord, base);
    }
    (1, 9, base)
}

pub fn aggregate_daily_sales<I>(rows: I, target_codes: &[String]) -> DailyAgg
where
    I: Iterator<Item = (String, usize, HashMap<String, String>)>,
{
    let targets: std::collections::HashSet<String> =
        target_codes.iter().map(|c| c.trim().to_string()).collect();
    let mut daily: HashMap<String, BTreeMap<NaiveDate, Bucket>> = HashMap::new();
    for code in &targets {
        daily.insert(code.clone(), BTreeMap::new());
    }
    let mut descriptions: HashMap<String, HashMap<String, i64>> = HashMap::new();
    let mut sell_samples: HashMap<String, Vec<(NaiveDate, f64)>> = HashMap::new();
    let mut cost_samples: HashMap<String, Vec<(NaiveDate, f64)>> = HashMap::new();
    let mut by_status_qty: HashMap<String, HashMap<String, f64>> = HashMap::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut quality_counts: HashMap<String, f64> = HashMap::new();
    let mut first_date: Option<NaiveDate> = None;
    let mut last_date: Option<NaiveDate> = None;
    let getv = |values: &HashMap<String, String>, key: &str| -> String {
        values.get(key).cloned().unwrap_or_default()
    };
    for (_source, _index, values) in rows {
        *quality_counts.entry("rows_seen".to_string()).or_insert(0.0) += 1.0;
        let stat = getv(&values, "TR_STAT").trim().to_uppercase();
        let stat_key = if stat.is_empty() {
            "KOSONG".to_string()
        } else {
            stat.clone()
        };
        *quality_counts
            .entry(format!("status_{stat_key}"))
            .or_insert(0.0) += 1.0;
        let code = getv(&values, "TR_CODE").trim().to_string();
        if stat != "TR" && stat != "RT" {
            *quality_counts
                .entry("excluded_status_rows".to_string())
                .or_insert(0.0) += 1.0;
            if targets.contains(&code) {
                if let Some(qty) = parse_qty_rs(values.get("TR_QTTY").map(|s| s.as_str())) {
                    if qty > 0.0 {
                        *by_status_qty
                            .entry(code.clone())
                            .or_default()
                            .entry(stat_key.clone())
                            .or_insert(0.0) += qty;
                    }
                }
            }
            continue;
        }
        if !targets.contains(&code) {
            *quality_counts
                .entry("non_target_rows".to_string())
                .or_insert(0.0) += 1.0;
            continue;
        }
        let Some(sale_date) = parse_date8_rs(values.get("TR_DATE").map(|s| s.as_str())) else {
            *quality_counts
                .entry("invalid_date_rows".to_string())
                .or_insert(0.0) += 1.0;
            continue;
        };
        let Some(qty) =
            parse_qty_rs(values.get("TR_QTTY").map(|s| s.as_str())).filter(|q| *q > 0.0)
        else {
            *quality_counts
                .entry("bad_qty_rows".to_string())
                .or_insert(0.0) += 1.0;
            continue;
        };
        let key_fields: Vec<String> = vec![
            stat.clone(),
            getv(&values, "TR_DATE"),
            getv(&values, "TR_TIME"),
            getv(&values, "TR_OPER"),
            getv(&values, "TR_ECRN"),
            getv(&values, "TR_URUT"),
            code.clone(),
            getv(&values, "TR_QTTY"),
            getv(&values, "TR_JUML"),
            getv(&values, "TR_NFAKTUR"),
        ];
        let canon: String = key_fields
            .iter()
            .map(|f| format!("{}:{}", f.len(), f))
            .collect::<Vec<_>>()
            .join("|");
        if seen.contains(&canon) {
            *quality_counts
                .entry("duplicate_rows_dropped".to_string())
                .or_insert(0.0) += 1.0;
            *by_status_qty
                .entry(code.clone())
                .or_default()
                .entry("DUPLICATE".to_string())
                .or_insert(0.0) += qty;
            continue;
        }
        seen.insert(canon);
        let sign = if stat == "TR" { 1.0 } else { -1.0 };
        let bucket = daily
            .entry(code.clone())
            .or_default()
            .entry(sale_date)
            .or_default();
        bucket.quantity += sign * qty;
        bucket.revenue += sign * money(values.get("TR_JUML").map(|s| s.as_str()));
        let unit_cost = money(values.get("TR_HBL").map(|s| s.as_str()));
        bucket.cost += sign * unit_cost * qty;
        let accepted_key = if stat == "TR" {
            "tr_accepted_rows"
        } else {
            "rt_accepted_rows"
        };
        *quality_counts
            .entry(accepted_key.to_string())
            .or_insert(0.0) += 1.0;
        *by_status_qty
            .entry(code.clone())
            .or_default()
            .entry(stat.clone())
            .or_insert(0.0) += sign * qty;
        if first_date.map(|d| sale_date < d).unwrap_or(true) {
            first_date = Some(sale_date);
        }
        if last_date.map(|d| sale_date > d).unwrap_or(true) {
            last_date = Some(sale_date);
        }
        if stat == "TR" {
            let desc = getv(&values, "TR_DESC").trim().to_string();
            if !desc.is_empty() {
                *descriptions
                    .entry(code.clone())
                    .or_default()
                    .entry(desc)
                    .or_insert(0) += 1;
            }
            let sell = money(values.get("TR_HJL").map(|s| s.as_str()));
            if sell > 0.0 {
                sell_samples
                    .entry(code.clone())
                    .or_default()
                    .push((sale_date, sell));
            }
            if unit_cost > 0.0 {
                cost_samples
                    .entry(code.clone())
                    .or_default()
                    .push((sale_date, unit_cost));
            }
        }
    }
    let mut prices: HashMap<String, HashMap<String, Option<f64>>> = HashMap::new();
    for code in &targets {
        let sells = sell_samples.get(code).cloned().unwrap_or_default();
        let costs = cost_samples.get(code).cloned().unwrap_or_default();
        let max_sell = sells.iter().map(|s| s.0).max();
        let max_cost = costs.iter().map(|s| s.0).max();
        let recent_sells: Vec<f64> = sells
            .iter()
            .filter(|(d, _)| {
                max_sell
                    .map(|m| (m - *d).num_days() <= 365)
                    .unwrap_or(false)
            })
            .map(|s| s.1)
            .collect();
        let recent_costs: Vec<f64> = costs
            .iter()
            .filter(|(d, _)| {
                max_cost
                    .map(|m| (m - *d).num_days() <= 365)
                    .unwrap_or(false)
            })
            .map(|s| s.1)
            .collect();
        let last_sells: Vec<f64> = sells
            .iter()
            .filter(|(d, _)| Some(*d) == max_sell)
            .map(|s| s.1)
            .collect();
        let last_costs: Vec<f64> = costs
            .iter()
            .filter(|(d, _)| Some(*d) == max_cost)
            .map(|s| s.1)
            .collect();
        let mut entry: HashMap<String, Option<f64>> = HashMap::new();
        entry.insert("sell_median_recent".to_string(), median_py(&recent_sells));
        entry.insert("cost_median_recent".to_string(), median_py(&recent_costs));
        entry.insert(
            "sell_last".to_string(),
            if sells.is_empty() {
                None
            } else {
                median_py(&last_sells)
            },
        );
        entry.insert(
            "cost_last".to_string(),
            if costs.is_empty() {
                None
            } else {
                median_py(&last_costs)
            },
        );
        prices.insert(code.clone(), entry);
    }
    let mut quality: std::collections::BTreeMap<String, Value> = std::collections::BTreeMap::new();
    for (k, v) in &quality_counts {
        let iv = *v as i64;
        quality.insert(k.clone(), json!(iv));
    }
    quality.insert(
        "first_date".to_string(),
        first_date
            .map(|d| json!(d.format("%Y-%m-%d").to_string()))
            .unwrap_or(Value::Null),
    );
    quality.insert(
        "last_date".to_string(),
        last_date
            .map(|d| json!(d.format("%Y-%m-%d").to_string()))
            .unwrap_or(Value::Null),
    );
    DailyAgg {
        daily,
        descriptions,
        prices,
        by_status_qty,
        quality,
    }
}

pub fn load_daily_sales(zip_path: &Path, target_codes: &[String]) -> Result<DailyAgg, String> {
    let file = std::fs::File::open(zip_path)
        .map_err(|e| format!("ZIP penjualan tidak dapat dibuka: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("ZIP penjualan tidak dapat dibaca: {e}"))?;
    let mut names: Vec<String> = Vec::new();
    for i in 0..archive.len() {
        if let Ok(f) = archive.by_index(i) {
            let name = f.name().to_string();
            if !name.ends_with('/') {
                names.push(name);
            }
        }
    }
    let file_count = names.len();
    names.sort_by(|a, b| zip_sort_key(a).cmp(&zip_sort_key(b)));
    struct RowsIter {
        archive: Option<zip::ZipArchive<std::fs::File>>,
        names: std::vec::IntoIter<String>,
        current: std::collections::VecDeque<(String, usize, HashMap<String, String>)>,
    }
    impl Iterator for RowsIter {
        type Item = (String, usize, HashMap<String, String>);
        fn next(&mut self) -> Option<Self::Item> {
            use std::io::Read;
            loop {
                if let Some(item) = self.current.pop_front() {
                    return Some(item);
                }
                let name = self.names.next()?;
                let archive = self.archive.as_mut()?;
                let Ok(mut entry) = archive.by_name(&name) else {
                    continue;
                };
                let mut raw: Vec<u8> = Vec::new();
                if entry.read_to_end(&mut raw).is_err() {
                    continue;
                }
                drop(entry);
                if let Ok(rows) = iter_dbf_rows_rs(&raw) {
                    for (i, v) in rows.into_iter().enumerate() {
                        self.current.push_back((name.clone(), i, v));
                    }
                }
            }
        }
    }
    let iter = RowsIter {
        archive: Some(archive),
        names: names.into_iter(),
        current: std::collections::VecDeque::new(),
    };
    let mut agg = aggregate_daily_sales(iter, target_codes);
    agg.quality.insert("files".to_string(), json!(file_count));
    agg.quality.insert(
        "zip_name".to_string(),
        json!(
            zip_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        ),
    );
    Ok(agg)
}

pub fn weekly_from_daily(daily_qty: &BTreeMap<NaiveDate, f64>) -> Vec<(NaiveDate, f64)> {
    if daily_qty.is_empty() {
        return Vec::new();
    }
    let mut sums: BTreeMap<NaiveDate, f64> = BTreeMap::new();
    for (day, qty) in daily_qty {
        *sums.entry(monday_of(*day)).or_insert(0.0) += *qty;
    }
    let first = *sums.keys().next().unwrap();
    let last = *sums.keys().last().unwrap();
    let mut out = Vec::new();
    let mut cur = first;
    while cur <= last {
        out.push((cur, sums.get(&cur).copied().unwrap_or(0.0)));
        cur += chrono::Duration::days(7);
    }
    out
}

pub fn find_daily_sales_zip() -> Result<Option<PathBuf>, String> {
    let env_value = config::env_or("APOTEK_DAILY_SALES_ZIP", "");
    let env_value = env_value.trim().to_string();
    if !env_value.is_empty() {
        let p = PathBuf::from(&env_value);
        if !p.exists() {
            return Err(format!("ZIP penjualan harian tidak ditemukan: {env_value}"));
        }
        return Ok(Some(p));
    }
    let candidates = [
        config::root().join("Data Penjualan Perhari.zip"),
        home_dir()
            .join("Downloads")
            .join("Data Penjualan Perhari.zip"),
    ];
    for c in candidates {
        if c.exists() {
            return Ok(Some(c));
        }
    }
    Ok(None)
}

fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn count_source_glob(prefix: &str) -> usize {
    let dir = source_dir();
    if !dir.exists() {
        return 0;
    }
    let mut n = 0;
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let is_ext = entry
                .path()
                .extension()
                .map(|e| e.to_string_lossy().eq_ignore_ascii_case("DBF"))
                .unwrap_or(false);
            if name.starts_with(prefix) && is_ext {
                n += 1;
            }
        }
    }
    n
}

// ---------- build_dataset (real_data) ----------

pub struct SeedDataset {
    pub medicines: Vec<Map<String, Value>>,
    pub sales: Vec<Map<String, Value>>,
    pub daily_sales: Vec<Map<String, Value>>,
    pub weekly_sales: Vec<Map<String, Value>>,
    pub weather: Vec<Map<String, Value>>,
    pub metadata: Value,
}

fn obj(pairs: Vec<(&str, Value)>) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.to_string(), v);
    }
    m
}

fn resolve_weather_base() -> Result<(PathBuf, Map<String, Value>), String> {
    let dataset_dir = config::root().join("datasets");
    let banjar = Map::from_iter([
        ("name".to_string(), json!("Banjarnegara")),
        ("latitude".to_string(), json!(-7.3956)),
        ("longitude".to_string(), json!(109.6983)),
        ("source".to_string(), json!("Open-Meteo ERA5")),
    ]);
    let bandung = Map::from_iter([
        ("name".to_string(), json!("Bandung")),
        ("latitude".to_string(), json!(-6.9175)),
        ("longitude".to_string(), json!(107.6191)),
        ("source".to_string(), json!("NASA POWER MERRA-2")),
    ]);
    let candidates = [
        (dataset_dir.join("cuaca_banjarnegara_harian.csv"), banjar),
        (dataset_dir.join("cuaca_bandung_harian.csv"), bandung),
    ];
    for (path, loc) in candidates {
        if path.exists() {
            return Ok((path, loc));
        }
    }
    Err("Cuaca belum tersedia. Jalankan scripts/fetch_weather.py terlebih dahulu.".to_string())
}

pub fn build_dataset_full() -> Result<SeedDataset, String> {
    let (weather_path, weather_location) = resolve_weather_base()?;
    let weather_source_label = format!(
        "{} ({}, {}, {})",
        weather_location
            .get("source")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
        weather_location
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
        weather_location
            .get("latitude")
            .map(|v| v.to_string())
            .unwrap_or_default(),
        weather_location
            .get("longitude")
            .map(|v| v.to_string())
            .unwrap_or_default(),
    );
    println!("[1/5] Membaca file stok dan pembelian (master & stok awal) ...");
    let st_rows = load_source_rows("ST")?;
    let bl_rows = load_source_rows("BL")?;
    println!(
        "      ST {} baris, BL {} baris",
        crate::batch_e::fmt_int_dots(st_rows.len() as i64),
        crate::batch_e::fmt_int_dots(bl_rows.len() as i64)
    );
    let observations = aggregate_observations(&st_rows);
    let purchases = aggregate_purchases(&bl_rows);
    let codes: Vec<String> = MEDICINE_SPECS.iter().map(|s| s.code.to_string()).collect();
    let daily_zip = find_daily_sales_zip()?;
    let mut daily_agg: Option<DailyAgg> = None;
    if let Some(zip) = &daily_zip {
        println!(
            "[2/5] Membaca transaksi kasir harian: {} ...",
            zip.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        );
        let agg = load_daily_sales(zip, &codes)?;
        let files = agg
            .quality
            .get("files")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let rows_seen = agg
            .quality
            .get("rows_seen")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let dup = agg
            .quality
            .get("duplicate_rows_dropped")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        println!(
            "      {} berkas, {} baris terbaca, duplikat dibuang {}.",
            crate::batch_e::fmt_int_dots(files),
            crate::batch_e::fmt_int_dots(rows_seen),
            crate::batch_e::fmt_int_dots(dup)
        );
        daily_agg = Some(agg);
    } else {
        println!("[2/5] ZIP kasir harian tidak ditemukan; memakai jalur estimasi opname.");
    }
    println!("[3/5] Menyusun deret mingguan (Senin) ...");
    let mut medicine_rows: Vec<Map<String, Value>> = Vec::new();
    let mut daily_rows: Vec<Map<String, Value>> = Vec::new();
    let mut weekly_rows: Vec<Map<String, Value>> = Vec::new();
    let mut details: Vec<Value> = Vec::new();
    for spec in MEDICINE_SPECS.iter() {
        let code = spec.code;
        let (opname_weekly, stats) = derive_weekly(code, &observations, &purchases);
        let status_qty: HashMap<String, f64> = daily_agg
            .as_ref()
            .and_then(|a| a.by_status_qty.get(code))
            .cloned()
            .unwrap_or_default();
        let (weekly, price, cost, max_gap, first_sale, last_sale, negative_weeks): (
            Vec<(NaiveDate, i64)>,
            i64,
            i64,
            i64,
            String,
            String,
            i64,
        ) = if let Some(agg) = &daily_agg {
            let daily_map = agg.daily.get(code).cloned().unwrap_or_default();
            let qty_by_date: BTreeMap<NaiveDate, f64> =
                daily_map.iter().map(|(d, b)| (*d, b.quantity)).collect();
            let weekly_raw = weekly_from_daily(&qty_by_date);
            if weekly_raw.is_empty() || weekly_raw.len() < 120 {
                return Err(format!(
                    "Data {} ({}) tidak cukup: {} pekan",
                    spec.name,
                    code,
                    weekly_raw.len()
                ));
            }
            let negative_weeks = weekly_raw.iter().filter(|(_, q)| *q < 0.0).count() as i64;
            let weekly: Vec<(NaiveDate, i64)> = weekly_raw
                .iter()
                .map(|(w, q)| (*w, q.max(0.0).round_ties_even() as i64))
                .collect();
            let daily_prices = agg.prices.get(code);
            let get_price =
                |k: &str| -> Option<f64> { daily_prices.and_then(|m| m.get(k)).cloned().flatten() };
            let price_f = if stats.last_price != 0.0 {
                stats.last_price
            } else {
                get_price("sell_last")
                    .filter(|v| *v != 0.0)
                    .or_else(|| get_price("sell_median_recent").filter(|v| *v != 0.0))
                    .unwrap_or(0.0)
            };
            let price_v = price_f.round_ties_even() as i64;
            let cost_f = if stats.last_cost != 0.0 {
                stats.last_cost
            } else {
                get_price("cost_last")
                    .filter(|v| *v != 0.0)
                    .or_else(|| get_price("cost_median_recent").filter(|v| *v != 0.0))
                    .unwrap_or(price_v as f64)
            };
            let cost_v = cost_f.round_ties_even() as i64;
            for (day, bucket) in &daily_map {
                let qty_float = bucket.quantity;
                if qty_float <= 0.0 {
                    continue;
                }
                let qty_int = qty_float.round_ties_even() as i64;
                if qty_int <= 0 {
                    continue;
                }
                let unit_price = format!("{:.2}", bucket.revenue / qty_float)
                    .parse::<f64>()
                    .unwrap_or(0.0);
                daily_rows.push(obj(vec![
                    ("date", json!(day.format("%Y-%m-%d").to_string())),
                    ("medicine_code", json!(code)),
                    ("quantity", json!(qty_int)),
                    ("unit_price", json!(unit_price)),
                    (
                        "total_price",
                        json!((bucket.revenue * 100.0).round_ties_even() / 100.0),
                    ),
                ]));
            }
            let sale_days_sorted: Vec<NaiveDate> = daily_map
                .iter()
                .filter(|(_, b)| b.quantity > 0.0)
                .map(|(d, _)| *d)
                .collect();
            let mut mg = 0i64;
            for w in sale_days_sorted.windows(2) {
                mg = mg.max((w[1] - w[0]).num_days());
            }
            let first_s = sale_days_sorted
                .first()
                .map(|d| d.format("%Y-%m-%d").to_string())
                .unwrap_or_default();
            let last_s = sale_days_sorted
                .last()
                .map(|d| d.format("%Y-%m-%d").to_string())
                .unwrap_or_default();
            (weekly, price_v, cost_v, mg, first_s, last_s, negative_weeks)
        } else {
            let Some(weekly) = opname_weekly else {
                return Err(format!(
                    "Data {} ({}) tidak cukup: 0 pekan",
                    spec.name, code
                ));
            };
            if weekly.len() < 120 {
                return Err(format!(
                    "Data {} ({}) tidak cukup: {} pekan",
                    spec.name,
                    code,
                    weekly.len()
                ));
            }
            let price_v = stats.last_price.round_ties_even() as i64;
            if price_v <= 0 {
                return Err(format!("Harga {} tidak ditemukan", spec.name));
            }
            let cost_v = if stats.last_cost != 0.0 {
                stats.last_cost.round_ties_even() as i64
            } else {
                price_v
            };
            (
                weekly,
                price_v,
                cost_v,
                stats.max_gap_days,
                stats
                    .first_date
                    .map(|d| d.format("%Y-%m-%d").to_string())
                    .unwrap_or_default(),
                stats
                    .last_date
                    .map(|d| d.format("%Y-%m-%d").to_string())
                    .unwrap_or_default(),
                0,
            )
        };
        let recent: Vec<i64> = weekly.iter().rev().take(12).map(|w| w.1).collect();
        let average = recent.iter().sum::<i64>() as f64 / recent.len().max(1) as f64;
        let minimum = ((average * 1.2).ceil() as i64).max(1);
        let safety = ((average * 0.8).ceil() as i64).max(1);
        let total_demand: i64 = weekly.iter().map(|w| w.1).sum();
        medicine_rows.push(obj(vec![
            ("code", json!(code)),
            ("name", json!(spec.name)),
            ("category", json!(spec.category)),
            ("unit", json!(spec.unit)),
            ("price", json!(price)),
            ("cost_price", json!(cost)),
            ("min_stock", json!(minimum)),
            ("safety_stock", json!(safety)),
            ("lead_time_days", json!(7)),
            ("purchase_unit", json!(spec.unit)),
            ("is_priority", json!(if spec.priority { "1" } else { "0" })),
            (
                "system_stock",
                json!(stats.last_system.round_ties_even() as i64),
            ),
            (
                "physical_stock",
                json!(stats.last_stock.round_ties_even() as i64),
            ),
            (
                "last_opname_date",
                json!(
                    stats
                        .last_date
                        .map(|d| d.format("%Y-%m-%d").to_string())
                        .unwrap_or_default()
                ),
            ),
            (
                "avg_weekly_demand",
                json!((average * 10.0).round_ties_even() / 10.0),
            ),
            (
                "data_start",
                json!(
                    weekly
                        .first()
                        .map(|w| w.0.format("%Y-%m-%d").to_string())
                        .unwrap_or_default()
                ),
            ),
            (
                "data_end",
                json!(
                    weekly
                        .last()
                        .map(|w| w.0.format("%Y-%m-%d").to_string())
                        .unwrap_or_default()
                ),
            ),
            ("source_name", json!(stats.last_name.clone())),
            ("observations", json!(stats.observations)),
            ("negative_intervals", json!(stats.negative_intervals)),
            ("weeks", json!(weekly.len())),
        ]));
        for (week, quantity) in &weekly {
            if *quantity > 0 {
                weekly_rows.push(obj(vec![
                    ("week", json!(week.format("%Y-%m-%d").to_string())),
                    ("medicine_code", json!(code)),
                    ("quantity", json!(*quantity)),
                    ("unit_price", json!(price)),
                    ("total_price", json!(quantity * price)),
                ]));
            }
        }
        let avg_all = total_demand as f64 / weekly.len().max(1) as f64;
        let mut detail = obj(vec![
            ("code", json!(code)),
            ("name", json!(spec.name)),
            ("category", json!(spec.category)),
            ("unit", json!(spec.unit)),
            ("priority", json!(spec.priority)),
            ("source_name", json!(stats.last_name.clone())),
            ("observations", json!(stats.observations)),
            ("negative_intervals", json!(stats.negative_intervals)),
            ("first_date", json!(first_sale)),
            ("last_date", json!(last_sale)),
            ("weeks", json!(weekly.len())),
            ("total_demand", json!(total_demand)),
            (
                "avg_weekly",
                json!((avg_all * 10.0).round_ties_even() / 10.0),
            ),
            ("max_gap_days", json!(max_gap)),
            ("negative_weeks_clipped", json!(negative_weeks)),
            (
                "void_qty_excluded",
                json!(
                    status_qty.get("VD").copied().unwrap_or(0.0)
                        + status_qty.get("BT").copied().unwrap_or(0.0)
                ),
            ),
            (
                "return_qty_net",
                json!(status_qty.get("RT").copied().unwrap_or(0.0)),
            ),
            (
                "duplicate_qty_dropped",
                json!(status_qty.get("DUPLICATE").copied().unwrap_or(0.0)),
            ),
        ]);
        let _ = &mut detail;
        details.push(Value::Object(detail));
        println!(
            "      {:30} {:3} pekan, total {:>8}",
            spec.name,
            weekly.len(),
            crate::batch_e::fmt_int_dots(total_demand)
        );
    }
    println!("[4/5] Menyiapkan cuaca harian ...");
    let weather_bytes = std::fs::read(&weather_path).map_err(|e| e.to_string())?;
    let (_wheaders, wrows) = crate::batch_f::read_table(&weather_bytes, ".csv")?;
    let mut weather_rows: Vec<Map<String, Value>> = Vec::new();
    let round2 = |x: f64| (x * 100.0).round_ties_even() / 100.0;
    let fval = |rec: &[String], idx: usize| {
        rec.get(idx)
            .and_then(|s| s.trim().parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    for rec in &wrows {
        weather_rows.push(obj(vec![
            (
                "weather_date",
                json!(rec.first().cloned().unwrap_or_default()),
            ),
            ("temperature", json!(round2(fval(rec, 1)))),
            ("rainfall", json!(round2(fval(rec, 2)))),
            ("humidity", json!(round2(fval(rec, 3)))),
            ("source", json!(weather_source_label.clone())),
        ]));
    }
    let (sales_start, sales_end) = if let Some(agg) = &daily_agg {
        let qs = agg
            .quality
            .get("first_date")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let qe = agg
            .quality
            .get("last_date")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let fallback_s = weekly_rows
            .iter()
            .filter_map(|r| r.get("week").and_then(|v| v.as_str()))
            .min()
            .unwrap_or("")
            .to_string();
        let fallback_e = weekly_rows
            .iter()
            .filter_map(|r| r.get("week").and_then(|v| v.as_str()))
            .max()
            .unwrap_or("")
            .to_string();
        (qs.unwrap_or(fallback_s), qe.unwrap_or(fallback_e))
    } else {
        (
            weekly_rows
                .iter()
                .filter_map(|r| r.get("week").and_then(|v| v.as_str()))
                .min()
                .unwrap_or("")
                .to_string(),
            weekly_rows
                .iter()
                .filter_map(|r| r.get("week").and_then(|v| v.as_str()))
                .max()
                .unwrap_or("")
                .to_string(),
        )
    };
    let weather_start = weather_rows
        .iter()
        .filter_map(|r| r.get("weather_date").and_then(|v| v.as_str()))
        .min()
        .unwrap_or("")
        .to_string();
    let weather_end = weather_rows
        .iter()
        .filter_map(|r| r.get("weather_date").and_then(|v| v.as_str()))
        .max()
        .unwrap_or("")
        .to_string();
    println!("[5/5] Menyusun metadata ...");
    let source_folder = source_dir().display().to_string().replace('/', "\\");
    let (method_text, note_text, source_files, sales_source) = if let Some(agg) = &daily_agg {
        let method = "Penjualan harian aktual kasir (TR) dikurangi retur (RT), duplikat transaksi dibuang, void/batal (VD/BT) dan baris pembayaran dikeluarkan, lalu diagregasi per obat per hari dan per pekan Senin untuk pemodelan.".to_string();
        let note = "Data permintaan berasal dari transaksi kasir harian aktual. Stok awal dan harga/biaya master obat memakai opname terakhir bila tersedia.".to_string();
        let mut daily_q = Map::new();
        for (k, v) in &agg.quality {
            daily_q.insert(k.clone(), v.clone());
        }
        let sf = json!({
            "stock": count_source_glob("ST"),
            "purchase": count_source_glob("BL"),
            "daily_sales_zip": agg.quality.get("zip_name").cloned().unwrap_or(Value::Null),
            "daily_sales": Value::Object(daily_q),
        });
        (method, note, sf, "penjualan_harian_kasir".to_string())
    } else {
        let method = "Permintaan mingguan = perubahan stok sistem (ST_PC) + pembelian bersih (BL_JML) antara dua tanggal opname, dialokasikan merata ke hari interval. Bila hasilnya negatif, dipakai stok fisik (ST_PHISIC); bila tetap negatif, interval dianggap hilang dan minggu yang tidak tercakup penuh diinterpolasi.".to_string();
        let note = "Folder sumber tidak memiliki tabel transaksi kasir. Angka permintaan adalah estimasi dari stok opname dan pembelian, bukan penjualan harian mentah.".to_string();
        let sf = json!({
            "stock": count_source_glob("ST"),
            "purchase": count_source_glob("BL"),
        });
        (method, note, sf, "stok_opname".to_string())
    };
    let has_daily = daily_agg.is_some();
    let mut weather_value_map = weather_location.clone();
    weather_value_map.insert("rows".to_string(), json!(weather_rows.len()));
    weather_value_map.insert("note".to_string(), json!(format!("Lokasi acuan {}; prakiraan BMKG Banjarnegara dapat disinkronkan dari halaman Data Cuaca.", weather_location.get("name").and_then(|v| v.as_str()).unwrap_or(""))));
    let weather_value = Value::Object(weather_value_map);
    let metadata = json!({
        "dataset_label": "AKTUAL",
        "app_version": "1.0.0",
        "generated_at": format!("{}Z", chrono::Utc::now().naive_utc().format("%Y-%m-%dT%H:%M:%S")),
        "source_folder": source_folder,
        "source_files": source_files,
        "sales_source": sales_source,
        "sales_source_label": if has_daily { "Transaksi kasir harian" } else { "Estimasi stok opname" },
        "method": method_text,
        "important_note": note_text,
        "period": {"sales_start": sales_start, "sales_end": sales_end, "weather_start": weather_start, "weather_end": weather_end},
        "weather": weather_value,
        "medicines": details,
        "counts": {
            "medicines": medicine_rows.len(),
            "daily_sales": daily_rows.len(),
            "weekly_sales": weekly_rows.len(),
            "weather_days": weather_rows.len(),
            "total_demand": weekly_rows.iter().map(|r| r.get("quantity").and_then(|v| v.as_i64()).unwrap_or(0)).sum::<i64>(),
        },
    });
    Ok(SeedDataset {
        sales: if has_daily {
            daily_rows.clone()
        } else {
            weekly_rows.clone()
        },
        daily_sales: daily_rows,
        weekly_sales: weekly_rows,
        medicines: medicine_rows,
        weather: weather_rows,
        metadata,
    })
}

pub fn export_dataset(dataset: &SeedDataset) -> Result<(), String> {
    let out_dir = config::root().join("datasets").join("real");
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let write_csv = |name: &str, rows: &[Map<String, Value>]| -> Result<(), String> {
        if rows.is_empty() {
            return Ok(());
        }
        let headers: Vec<String> = rows[0].keys().cloned().collect();
        let mut text = String::new();
        text.push_str(
            &headers
                .iter()
                .map(|h| crate::export::csv_escape_pub(h))
                .collect::<Vec<_>>()
                .join(","),
        );
        text.push_str("\r\n");
        for row in rows {
            let cells: Vec<String> = headers
                .iter()
                .map(|h| {
                    let v = row.get(h).cloned().unwrap_or(Value::Null);
                    crate::export::csv_escape_pub(&crate::export::value_to_csv_string(&v))
                })
                .collect();
            text.push_str(&cells.join(","));
            text.push_str("\r\n");
        }
        std::fs::write(out_dir.join(name), text).map_err(|e| e.to_string())
    };
    write_csv("obat.csv", &dataset.medicines)?;
    let weekly_rows = if dataset.weekly_sales.is_empty() {
        &dataset.sales
    } else {
        &dataset.weekly_sales
    };
    write_csv("permintaan_mingguan.csv", weekly_rows)?;
    let daily_path = out_dir.join("penjualan_harian.csv");
    if !dataset.daily_sales.is_empty() {
        write_csv("penjualan_harian.csv", &dataset.daily_sales)?;
    } else {
        let _ = std::fs::remove_file(&daily_path);
    }
    write_csv("cuaca_harian.csv", &dataset.weather)?;
    let meta_text = serde_json::to_string_pretty(&dataset.metadata).map_err(|e| e.to_string())?;
    std::fs::write(out_dir.join("metadata.json"), meta_text).map_err(|e| e.to_string())?;
    println!("      Diekspor ke {}", out_dir.display());
    Ok(())
}

// ---------- seed_from_dataset ----------

fn row_str<'a>(row: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    row.get(key).and_then(|v| v.as_str())
}

fn row_f64(row: &Map<String, Value>, key: &str) -> f64 {
    match row.get(key) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn row_i64(row: &Map<String, Value>, key: &str) -> i64 {
    match row.get(key) {
        Some(Value::Number(n)) => n
            .as_i64()
            .unwrap_or_else(|| n.as_f64().unwrap_or(0.0) as i64),
        Some(Value::String(s)) => s.trim().parse::<f64>().map(|f| f as i64).unwrap_or(0),
        _ => 0,
    }
}

fn set_setting(conn: &Connection, key: &str, value: &Value) {
    let text = value.to_string();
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
            rusqlite::params![text, now_stamp_seed(), key],
        );
    } else {
        let _ = conn.execute(
            "INSERT INTO application_settings (key, value, updated_at) VALUES (?1, ?2, ?3)",
            rusqlite::params![key, text, now_stamp_seed()],
        );
    }
}

fn now_stamp_seed() -> String {
    crate::batch_d::now_stamp()
}

pub async fn seed_from_dataset(
    conn: &Connection,
    dataset: &SeedDataset,
    reset: bool,
    train: bool,
) -> Result<Value, String> {
    if reset {
        schema::drop_all_tables(conn);
    }
    schema::ensure_schema(conn)?;
    let existing: i64 = conn
        .query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))
        .unwrap_or(0);
    if existing > 0 {
        println!("Database sudah berisi data. Gunakan --reset untuk membangun ulang.");
        return Ok(json!({"seeded": false}));
    }
    println!("[1/6] Membuat akun dan peran ...");
    let stamp = now_stamp_seed();
    let _ = conn.execute_batch("INSERT INTO roles (name, description) VALUES ('admin', 'Administrator sistem dan pengadaan')");
    let admin_role = conn.last_insert_rowid();
    let _ = conn.execute_batch(
        "INSERT INTO roles (name, description) VALUES ('petugas', 'Petugas apotek / kasir')",
    );
    let staff_role = conn.last_insert_rowid();
    let _ = conn.execute(
        "INSERT INTO users (username, full_name, email, password_hash, role_id, is_active, theme, font_scale, created_at, updated_at) VALUES ('admin', 'Admin Apotek', 'admin@apotekpahala.local', ?1, ?2, 1, 'light', 'normal', ?3, ?3)",
        rusqlite::params![crate::batch_d::hash_password("admin123"), admin_role, stamp],
    );
    let admin_id = conn.last_insert_rowid();
    let _ = conn.execute(
        "INSERT INTO users (username, full_name, email, password_hash, role_id, is_active, theme, font_scale, created_at, updated_at) VALUES ('petugas', 'Petugas Apotek', 'petugas@apotekpahala.local', ?1, ?2, 1, 'light', 'normal', ?3, ?3)",
        rusqlite::params![crate::batch_d::hash_password("petugas123"), staff_role, stamp],
    );
    println!("[2/6] Membuat master obat dan stok ...");
    let _ = conn.execute_batch("BEGIN");
    let mut medicine_ids: HashMap<String, i64> = HashMap::new();
    let mut med_order: Vec<i64> = Vec::new();
    for row in &dataset.medicines {
        let code = row_str(row, "code").unwrap_or("").to_string();
        let stamp_i = now_stamp_seed();
        let _ = conn.execute(
            "INSERT INTO medicines (code, name, category, unit, price, cost_price, min_stock, safety_stock, lead_time_days, purchase_unit, is_priority, is_demo, is_active, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 0, 1, ?12, ?12)",
            rusqlite::params![
                code,
                row_str(row, "name").unwrap_or(""),
                row_str(row, "category").unwrap_or("Umum"),
                row_str(row, "unit").unwrap_or("Strip"),
                row_f64(row, "price"),
                row_f64(row, "cost_price"),
                row_i64(row, "min_stock"),
                row_i64(row, "safety_stock"),
                row_i64(row, "lead_time_days"),
                row_str(row, "purchase_unit").unwrap_or("Strip"),
                if matches!(row_str(row, "is_priority"), Some("1") | Some("true") | Some("True")) { 1 } else { 0 },
                stamp_i,
            ],
        );
        let mid = conn.last_insert_rowid();
        medicine_ids.insert(code, mid);
        med_order.push(mid);
        let last_opname = row_str(row, "last_opname_date").filter(|s| !s.is_empty());
        let _ = conn.execute(
            "INSERT INTO inventory (medicine_id, system_stock, physical_stock, last_opname_date, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![mid, row_i64(row, "system_stock"), row_i64(row, "physical_stock"), last_opname, stamp_i],
        );
    }
    let _ = conn.execute_batch("COMMIT");
    println!("[3/6] Menyimpan penjualan ...");
    let _ = conn.execute_batch("BEGIN");
    let mut sales_count: i64 = 0;
    for row in &dataset.sales {
        let Some(medicine_id) = row_str(row, "medicine_code")
            .and_then(|c| medicine_ids.get(c))
            .copied()
        else {
            continue;
        };
        let is_daily = row.contains_key("date") && !row.contains_key("week");
        let day_str = if is_daily {
            row_str(row, "date").unwrap_or("")
        } else {
            row_str(row, "week").unwrap_or("")
        };
        let Some(day) = parse_date(day_str) else {
            continue;
        };
        let quantity = row_i64(row, "quantity");
        if quantity <= 0 {
            continue;
        }
        let med_code = row_str(row, "medicine_code").unwrap_or("");
        let prefix = if is_daily { "DAILY" } else { "REAL" };
        let _ = conn.execute(
            "INSERT INTO sales (transaction_code, sale_date, medicine_id, quantity, unit_price, total_price, is_demo, source, created_by, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8, ?9)",
            rusqlite::params![
                format!("{prefix}-{}-{med_code}", day.format("%Y%m%d")),
                day.format("%Y-%m-%d").to_string(),
                medicine_id,
                quantity,
                row_f64(row, "unit_price"),
                row_f64(row, "total_price"),
                if is_daily { "penjualan_harian" } else { "stok_opname" },
                admin_id,
                now_stamp_seed(),
            ],
        );
        sales_count += 1;
    }
    for med_id in &med_order {
        let inv: Option<(i64, i64, Option<String>)> = conn.query_row(
            "SELECT system_stock, physical_stock, last_opname_date FROM inventory WHERE medicine_id = ?1", [med_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        ).ok();
        if let Some((system_stock, physical_stock, last_opname)) = inv {
            let when_date = last_opname
                .as_deref()
                .and_then(parse_date)
                .unwrap_or_else(|| chrono::Utc::now().date_naive());
            let when = format!("{} 08:00:00.000000", when_date.format("%Y-%m-%d"));
            let _ = conn.execute(
                "INSERT INTO inventory_movements (medicine_id, movement_date, stock_before, stock_after, change_type, quantity_change, user_id, note) VALUES (?1, ?2, ?3, ?4, 'opname', ?5, ?6, 'Stok opname terakhir dari data aktual Apotek Pahala.')",
                rusqlite::params![med_id, when, system_stock, physical_stock, physical_stock - system_stock, admin_id],
            );
        }
    }
    let _ = conn.execute_batch("COMMIT");
    println!("[4/6] Menyimpan cuaca harian ...");
    let _ = conn.execute_batch("BEGIN");
    let mut weather_count: i64 = 0;
    for row in &dataset.weather {
        let stamp_w = now_stamp_seed();
        let _ = conn.execute(
            "INSERT INTO weather_data (weather_date, temperature, rainfall, humidity, source, is_demo, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6)",
            rusqlite::params![
                row_str(row, "weather_date").unwrap_or(""),
                row_f64(row, "temperature"),
                row_f64(row, "rainfall"),
                row_f64(row, "humidity"),
                row_str(row, "source").unwrap_or(""),
                stamp_w,
            ],
        );
        weather_count += 1;
    }
    set_setting(
        conn,
        "model_settings",
        &Value::Object(crate::batch_b::default_model_config()),
    );
    set_setting(
        conn,
        "procurement_settings",
        &Value::Object(crate::batch_b::default_procurement_config()),
    );
    set_setting(
        conn,
        "display_settings",
        &json!({"theme": "light", "font_scale": "normal", "chart_preference": "line"}),
    );
    let weather_meta = dataset
        .metadata
        .get("weather")
        .cloned()
        .unwrap_or(json!({}));
    set_setting(
        conn,
        "weather_location",
        &json!({
            "name": weather_meta.get("name").cloned().unwrap_or(json!("Banjarnegara")),
            "latitude": weather_meta.get("latitude").cloned().unwrap_or(json!(-7.3956)),
            "longitude": weather_meta.get("longitude").cloned().unwrap_or(json!(109.6983)),
            "source": weather_meta.get("source").cloned().unwrap_or(json!("Open-Meteo ERA5")),
        }),
    );
    let counts = dataset.metadata.get("counts").cloned().unwrap_or(json!({}));
    let period = dataset.metadata.get("period").cloned().unwrap_or(json!({}));
    set_setting(
        conn,
        "data_source",
        &json!({
            "dataset_label": "AKTUAL",
            "dataset_type": dataset.metadata.get("sales_source_label").cloned().unwrap_or(json!("Data aktual Apotek Pahala")),
            "sales_method": dataset.metadata.get("method").cloned().unwrap_or(Value::Null),
            "important_note": dataset.metadata.get("important_note").cloned().unwrap_or(Value::Null),
            "weather_source": format!("{} - {}",
                weather_meta.get("source").and_then(|v| v.as_str()).unwrap_or(""),
                weather_meta.get("name").and_then(|v| v.as_str()).unwrap_or("")),
            "weather_updated_at": period.get("weather_end").cloned().unwrap_or(Value::Null),
            "sales_records": counts.get("daily_sales").cloned().unwrap_or(counts.get("weekly_sales").cloned().unwrap_or(json!(0))),
            "weekly_sales_records": counts.get("weekly_sales").cloned().unwrap_or(json!(0)),
            "medicine_count": counts.get("medicines").cloned().unwrap_or(json!(0)),
            "weather_days": counts.get("weather_days").cloned().unwrap_or(json!(0)),
            "period_start": period.get("sales_start").cloned().unwrap_or(Value::Null),
            "period_end": period.get("sales_end").cloned().unwrap_or(Value::Null),
            "source_folder": dataset.metadata.get("source_folder").cloned().unwrap_or(Value::Null),
            "generated_at": dataset.metadata.get("generated_at").cloned().unwrap_or(Value::Null),
        }),
    );
    let _ = conn.execute_batch("COMMIT");
    if train {
        println!("[5/6] Melatih model untuk {} obat ...", med_order.len());
        let admin_user = crate::auth::load_user(conn, "admin");
        for (index, med_id) in med_order.iter().enumerate() {
            let Some(med) = crate::batch_ml::load_med(conn, *med_id) else {
                continue;
            };
            match crate::batch_ml::run_prediction(
                conn,
                &med,
                4,
                None,
                admin_user.as_ref(),
                None,
                true,
                true,
            ) {
                Ok(_) => println!("      {}/{} {}", index + 1, med_order.len(), med.name),
                Err(msg) => println!("      ! Gagal melatih {}: {}", med.name, msg),
            }
        }
    }
    println!("[6/6] Membuat rekomendasi dan catatan ...");
    {
        use axum::http::HeaderMap as HMap;
        let token = crate::auth::create_token("admin", "admin");
        let mut headers = HMap::new();
        if let Ok(v) = axum::http::HeaderValue::from_str(&format!("Bearer {token}")) {
            headers.insert(axum::http::header::AUTHORIZATION, v);
        }
        let resp = crate::batch_e::procurement_generate(headers, axum::Json(json!({"period_weeks": 4, "notes": "Rekomendasi awal berbasis prakiraan empat pekan data aktual."}))).await;
        if resp.status() != axum::http::StatusCode::CREATED {
            println!("      ! Rekomendasi dilewati: status {}", resp.status());
        }
    }
    let is_daily = dataset
        .metadata
        .get("sales_source")
        .and_then(|v| v.as_str())
        == Some("penjualan_harian_kasir");
    let (first_text, notify_text) = if is_daily {
        (
            "Database data aktual Apotek Pahala disiapkan dari transaksi kasir harian.".to_string(),
            "Aplikasi memakai transaksi penjualan harian kasir Apotek Pahala. Pemodelan permintaan diagregasi mingguan dari data harian aktual.".to_string(),
        )
    } else {
        (
            "Database data aktual Apotek Pahala disiapkan dari stok opname dan pembelian.".to_string(),
            "Aplikasi memakai data stok opname dan pembelian Apotek Pahala. Permintaan merupakan estimasi, bukan transaksi kasir.".to_string(),
        )
    };
    crate::batch_d::log_activity(
        conn,
        Some(admin_id),
        "system",
        &first_text,
        Some("system"),
        None,
    );
    let med_count = counts
        .get("medicines")
        .and_then(|v| v.as_i64())
        .unwrap_or(dataset.medicines.len() as i64);
    crate::batch_d::log_activity(
        conn,
        Some(admin_id),
        "prediction",
        &format!("Model prediksi otomatis dilatih untuk {med_count} obat pada data aktual."),
        Some("prediction_run"),
        None,
    );
    crate::batch_d::notify(conn, "info", "Data aktual aktif", &notify_text, "info");
    let mut critical_names: Vec<String> = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT m.name FROM medicines m JOIN inventory i ON i.medicine_id = m.id WHERE i.physical_stock <= m.min_stock") {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            critical_names = rows.flatten().collect();
        }
    }
    if !critical_names.is_empty() {
        let joined = critical_names
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let suffix = if critical_names.len() > 3 {
            " dan lainnya."
        } else {
            " berada pada level kritis."
        };
        crate::batch_d::notify(
            conn,
            "stock",
            "Stok kritis terdeteksi",
            &format!("{joined}{suffix}"),
            "danger",
        );
    }
    Ok(
        json!({"seeded": true, "medicines": med_order.len(), "sales": sales_count, "weather_days": weather_count}),
    )
}

pub fn load_export(dir: &Path) -> Result<SeedDataset, String> {
    let read_maps = |name: &str| -> Result<Vec<Map<String, Value>>, String> {
        let path = dir.join(name);
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let (headers, rows) = crate::batch_f::read_table(&bytes, ".csv")?;
        let mut out: Vec<Map<String, Value>> = Vec::new();
        for rec in rows {
            let mut m = Map::new();
            for (i, h) in headers.iter().enumerate() {
                m.insert(h.clone(), json!(rec.get(i).cloned().unwrap_or_default()));
            }
            out.push(m);
        }
        Ok(out)
    };
    let metadata_text =
        std::fs::read_to_string(dir.join("metadata.json")).map_err(|e| e.to_string())?;
    let metadata: Value = serde_json::from_str(&metadata_text).map_err(|e| e.to_string())?;
    let daily_path = dir.join("penjualan_harian.csv");
    let weekly_path = dir.join("permintaan_mingguan.csv");
    let (sales, daily_sales, weekly_sales) = if daily_path.exists() {
        let sales = read_maps("penjualan_harian.csv")?;
        let weekly = if weekly_path.exists() {
            read_maps("permintaan_mingguan.csv")?
        } else {
            Vec::new()
        };
        let daily_clone = sales.clone();
        (sales, daily_clone, weekly)
    } else {
        let sales = if weekly_path.exists() {
            read_maps("permintaan_mingguan.csv")?
        } else {
            Vec::new()
        };
        let weekly_clone = sales.clone();
        (sales, Vec::new(), weekly_clone)
    };
    Ok(SeedDataset {
        medicines: read_maps("obat.csv")?,
        sales,
        daily_sales,
        weekly_sales,
        weather: read_maps("cuaca_harian.csv")?,
        metadata,
    })
}

pub async fn startup_ensure_and_seed() -> Result<(), String> {
    let conn = match crate::native::db() {
        Ok(c) => c,
        Err(resp) => {
            return Err(format!(
                "database tidak dapat dibuka (status {})",
                resp.status()
            ));
        }
    };
    schema::ensure_schema(&conn)?;
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM medicines", [], |r| r.get(0))
        .unwrap_or(0);
    if count == 0 {
        eprintln!("Database kosong. Menyiapkan data aktual Apotek Pahala dan melatih model ...");
        let dataset = load_export(&config::root().join("datasets").join("real"))?;
        seed_from_dataset(&conn, &dataset, false, true).await?;
        eprintln!("Data aktual siap.");
    }
    Ok(())
}

pub async fn cli_seed(args: &[String]) {
    let mut reset = false;
    let mut skip_train = false;
    let mut export_only = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--reset" => reset = true,
            "--skip-train" => skip_train = true,
            "--refresh-cache" => {}
            "--export-only" => export_only = true,
            "--daily-zip" => {
                if i + 1 >= args.len() {
                    eprintln!("error: --daily-zip membutuhkan nilai path");
                    std::process::exit(2);
                }
                // SAFETY: startup is single-threaded here; no other thread reads env concurrently yet.
                unsafe { std::env::set_var("APOTEK_DAILY_SALES_ZIP", &args[i + 1]) };
                i += 1;
            }
            other => {
                eprintln!("error: argumen tidak dikenal: {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }
    let run = async {
        let dataset = build_dataset_full()?;
        export_dataset(&dataset)?;
        if export_only {
            let counts = dataset.metadata.get("counts").cloned().unwrap_or(json!({}));
            println!(
                "{}",
                serde_json::to_string_pretty(&counts).unwrap_or_default()
            );
            return Ok::<(), String>(());
        }
        let conn = match crate::native::db() {
            Ok(c) => c,
            Err(resp) => {
                return Err(format!(
                    "database tidak dapat dibuka (status {})",
                    resp.status()
                ));
            }
        };
        let result = seed_from_dataset(&conn, &dataset, reset, !skip_train).await?;
        println!(
            "{}",
            serde_json::to_string_pretty(&result).unwrap_or_default()
        );
        Ok(())
    };
    if let Err(e) = run.await {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}
