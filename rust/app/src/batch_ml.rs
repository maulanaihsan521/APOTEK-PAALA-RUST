use chrono::{Datelike, NaiveDate};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};

pub const FEATURE_COLUMNS: [&str; 20] = [
    "lag_1",
    "lag_2",
    "lag_3",
    "lag_4",
    "lag_5",
    "lag_6",
    "lag_7",
    "lag_8",
    "lag_52",
    "roll_mean_4",
    "roll_mean_8",
    "roll_mean_12",
    "roll_std_4",
    "week_of_year",
    "sin_week",
    "cos_week",
    "month",
    "temperature",
    "rainfall",
    "humidity",
];

pub fn monday_of(d: NaiveDate) -> NaiveDate {
    d - chrono::Duration::days(d.weekday().num_days_from_monday() as i64)
}

pub fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

pub struct Weekly {
    pub weeks: Vec<NaiveDate>,
    pub demand: Vec<i64>,
}

pub fn load_weekly(
    conn: &Connection,
    medicine_id: i64,
    through: Option<NaiveDate>,
) -> Result<Weekly, String> {
    let mut stmt = conn
        .prepare("SELECT sale_date, quantity FROM sales WHERE medicine_id = ?1 ORDER BY sale_date")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([medicine_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })
        .map_err(|e| e.to_string())?;
    let mut map: BTreeMap<NaiveDate, i64> = BTreeMap::new();
    for r in rows.flatten() {
        if let Some(d) = parse_date(&r.0) {
            *map.entry(monday_of(d)).or_insert(0) += r.1;
        }
    }
    if map.is_empty() {
        return Err(
            "Belum ada data permintaan untuk obat ini. Tambahkan data terlebih dahulu.".to_string(),
        );
    }
    let first = *map.keys().next().unwrap();
    let mut end_week = *map.keys().last().unwrap();
    if let Some(t) = through {
        end_week = end_week.max(monday_of(t));
    }
    let mut weeks = Vec::new();
    let mut demand = Vec::new();
    let mut cur = first;
    while cur <= end_week {
        weeks.push(cur);
        demand.push(map.get(&cur).copied().unwrap_or(0));
        cur += chrono::Duration::days(7);
    }
    Ok(Weekly { weeks, demand })
}

pub type WeatherMap = BTreeMap<NaiveDate, (f64, f64, f64)>;

pub fn load_weather_weekly(conn: &Connection, include_forecast: bool) -> WeatherMap {
    let mut stmt = match conn
        .prepare("SELECT weather_date, temperature, rainfall, humidity, source FROM weather_data")
    {
        Ok(s) => s,
        Err(_) => return BTreeMap::new(),
    };
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, f64>(1)?,
            r.get::<_, f64>(2)?,
            r.get::<_, f64>(3)?,
            r.get::<_, Option<String>>(4)?,
        ))
    });
    let mut groups: BTreeMap<NaiveDate, (f64, usize, f64, f64)> = BTreeMap::new();
    if let Ok(mut rows) = rows {
        for r in rows.by_ref().flatten() {
            let src = r.4.clone().unwrap_or_default().to_uppercase();
            let is_forecast = src.starts_with("BMKG");
            if include_forecast != is_forecast {
                continue;
            }
            let Some(d) = parse_date(&r.0) else { continue };
            let e = groups.entry(monday_of(d)).or_insert((0.0, 0, 0.0, 0.0));
            e.0 += r.1;
            e.1 += 1;
            e.2 += r.2;
            e.3 += r.3;
        }
    }
    groups
        .into_iter()
        .map(|(k, g)| (k, (g.0 / g.1 as f64, g.2, g.3 / g.1 as f64)))
        .collect()
}

#[derive(Clone)]
pub struct FeatureRow {
    pub week: NaiveDate,
    pub demand: f64,
    pub x: Vec<f64>,
}

pub struct Bundle {
    pub features: Vec<FeatureRow>,
    pub weekly: Weekly,
    pub last_week: NaiveDate,
    pub weather_hist: Vec<(NaiveDate, f64, f64, f64)>,
    pub forecast_weather: WeatherMap,
    pub scenario: String,
}

fn calendar_features(week: NaiveDate, out: &mut Vec<f64>) {
    let iso = week.iso_week().week() as f64;
    out.push(iso);
    out.push((2.0 * std::f64::consts::PI * iso / 52.0).sin());
    out.push((2.0 * std::f64::consts::PI * iso / 52.0).cos());
    out.push(week.month() as f64);
}

pub fn build_dataset(
    conn: &Connection,
    medicine_id: i64,
    through: Option<NaiveDate>,
    scenario: Option<String>,
) -> Result<Bundle, String> {
    let weekly = load_weekly(conn, medicine_id, through)?;
    if weekly.weeks.len() < 60 {
        return Err(format!(
            "Data hanya {} pekan. Minimal 60 pekan diperlukan untuk membentuk lag tahunan; obat dengan riwayat lebih pendek tidak dapat dilatih dengan fitur lag_52 saat ini.",
            weekly.weeks.len()
        ));
    }
    let weather_hist_map = load_weather_weekly(conn, false);
    let weather_hist: Vec<(NaiveDate, f64, f64, f64)> = weather_hist_map
        .iter()
        .map(|(k, v)| (*k, v.0, v.1, v.2))
        .collect();
    let weather_empty = weather_hist_map.is_empty();
    let n = weekly.demand.len();
    let mut features: Vec<FeatureRow> = Vec::new();
    for i in 0..n {
        // weather previous week (shift 1 after join)
        let (temp, rain, hum): (Option<f64>, Option<f64>, Option<f64>) = if weather_empty {
            (Some(24.0), Some(0.0), Some(82.0))
        } else {
            let prev = weekly.weeks[i] - chrono::Duration::days(7);
            match weather_hist_map.get(&prev) {
                Some(v) => (Some(v.0), Some(v.1), Some(v.2)),
                None => (None, None, None),
            }
        };
        if temp.is_none() {
            continue;
        }
        if i < 52 {
            continue;
        }
        let shifted_mean = |window: usize| -> Option<f64> {
            if i < window {
                return None;
            }
            // shifted = demand shifted 1; rolling window at i covers demand[i-window .. i-1]
            let slice = &weekly.demand[i - window..i];
            Some(slice.iter().sum::<i64>() as f64 / window as f64)
        };
        let (Some(rm12), Some(rm4)) = (shifted_mean(12), shifted_mean(4)) else {
            continue;
        };
        let rm8 = shifted_mean(8).unwrap_or(0.0);
        let roll_std_4 = {
            if i < 4 {
                continue;
            }
            let slice = &weekly.demand[i - 4..i];
            let mean = slice.iter().sum::<i64>() as f64 / 4.0;
            let var: f64 = slice
                .iter()
                .map(|v| (*v as f64 - mean).powi(2))
                .sum::<f64>()
                / 3.0;
            var.sqrt()
        };
        let mut x: Vec<f64> = Vec::with_capacity(20);
        for lag in 1..=8 {
            x.push(weekly.demand[i - lag] as f64);
        }
        x.push(weekly.demand[i - 52] as f64);
        x.push(rm4);
        x.push(rm8);
        x.push(rm12);
        x.push(roll_std_4);
        calendar_features(weekly.weeks[i], &mut x);
        x.push(temp.unwrap_or(24.0));
        x.push(rain.unwrap_or(0.0));
        x.push(hum.unwrap_or(82.0));
        features.push(FeatureRow {
            week: weekly.weeks[i],
            demand: weekly.demand[i] as f64,
            x,
        });
    }
    if features.len() < 60 {
        return Err("Data bersih tidak mencukupi setelah pembentukan fitur dan penyelarasan cuaca pekan sebelumnya.".to_string());
    }
    let scenario_s = scenario.unwrap_or_else(|| "normal_iklim".to_string());
    let forecast_weather = if scenario_s == "bmkg_forecast" {
        load_weather_weekly(conn, true)
    } else {
        BTreeMap::new()
    };
    let last_week = *weekly.weeks.last().unwrap_or(&weekly.weeks[0]);
    Ok(Bundle {
        features,
        weekly,
        last_week,
        weather_hist,
        forecast_weather,
        scenario: scenario_s,
    })
}

pub fn climatic_weather(hist: &[(NaiveDate, f64, f64, f64)], target: NaiveDate) -> (f64, f64, f64) {
    if hist.is_empty() {
        return (24.0, 0.0, 82.0);
    }
    let iso = target.iso_week().week();
    let same: Vec<&(NaiveDate, f64, f64, f64)> = hist
        .iter()
        .filter(|r| r.0.iso_week().week() == iso)
        .collect();
    let rows: Vec<&(NaiveDate, f64, f64, f64)> = if same.is_empty() {
        hist.iter().collect()
    } else {
        same
    };
    let n = rows.len() as f64;
    (
        rows.iter().map(|r| r.1).sum::<f64>() / n,
        rows.iter().map(|r| r.2).sum::<f64>() / n,
        rows.iter().map(|r| r.3).sum::<f64>() / n,
    )
}

pub fn forecast_feature_row(history: &[f64], target: NaiveDate, bundle: &Bundle) -> Vec<f64> {
    let mut x: Vec<f64> = Vec::with_capacity(20);
    let mean_hist = if history.is_empty() {
        0.0
    } else {
        history.iter().sum::<f64>() / history.len() as f64
    };
    for lag in 1..=8usize {
        if history.len() >= lag {
            x.push(history[history.len() - lag]);
        } else {
            x.push(mean_hist);
        }
    }
    if history.len() >= 52 {
        x.push(history[history.len() - 52]);
    } else {
        x.push(mean_hist);
    }
    for window in [4usize, 8, 12] {
        let slice = if history.len() >= window {
            &history[history.len() - window..]
        } else {
            history
        };
        let m = if slice.is_empty() {
            0.0
        } else {
            slice.iter().sum::<f64>() / slice.len() as f64
        };
        x.push(m);
    }
    if history.len() >= 4 {
        let slice = &history[history.len() - 4..];
        let mean = slice.iter().sum::<f64>() / 4.0;
        let var: f64 = slice.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / 3.0;
        x.push(var.sqrt());
    } else {
        x.push(0.0);
    }
    calendar_features(target, &mut x);
    let previous_week = target - chrono::Duration::days(7);
    if bundle.scenario == "bmkg_forecast" && !bundle.forecast_weather.is_empty() {
        let monday_prev = monday_of(previous_week);
        if let Some(v) = bundle.forecast_weather.get(&monday_prev) {
            x.push(v.0);
            x.push(v.1);
            x.push(v.2);
            return x;
        }
    }
    let historical: Vec<(NaiveDate, f64, f64, f64)> = bundle
        .weather_hist
        .iter()
        .filter(|r| r.0 <= bundle.last_week)
        .cloned()
        .collect();
    let (t, r, h) = climatic_weather(&historical, previous_week);
    x.push(t);
    x.push(r);
    x.push(h);
    x
}

pub fn round2(x: f64) -> f64 {
    format!("{x:.2}").parse::<f64>().unwrap_or(x)
}

// ---------- RNG (xoshiro256**, seeded from random_state) ----------

pub struct Rng {
    s: [u64; 4],
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut state = seed.wrapping_add(0x9E3779B97F4A7C15);
        let mut next = move || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            state >> 32
        };
        let mut s = [0u64; 4];
        for v in s.iter_mut() {
            *v = ((next() as u64) << 32) | next() as u64;
        }
        if s.iter().all(|v| *v == 0) {
            s[0] = 1;
        }
        Rng { s }
    }
    fn next_u64(&mut self) -> u64 {
        let result = (self.s[1].wrapping_mul(5)).rotate_left(7).wrapping_mul(9);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        (self.next_u64() % n as u64) as usize
    }
}

// ---------- regression tree (CART, best splitter) ----------

#[derive(Clone)]
pub enum Node {
    Leaf(f64),
    Split {
        feature: usize,
        threshold: f64,
        left: Box<Node>,
        right: Box<Node>,
    },
}

pub struct Tree {
    pub root: Node,
    pub importances: Vec<f64>,
}

fn variance(vals: &[f64]) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    let m = vals.iter().sum::<f64>() / vals.len() as f64;
    vals.iter().map(|v| (v - m).powi(2)).sum::<f64>() / vals.len() as f64
}

fn build_node(
    x: &[Vec<f64>],
    y: &[f64],
    idx: &[usize],
    depth: usize,
    max_depth: Option<usize>,
    min_leaf: usize,
    importances: &mut Vec<f64>,
) -> Node {
    let n = idx.len();
    let ys: Vec<f64> = idx.iter().map(|&i| y[i]).collect();
    let mean = ys.iter().sum::<f64>() / n as f64;
    let all_same = ys.iter().all(|v| *v == ys[0]);
    if all_same || n < 2 * min_leaf || max_depth.map(|d| depth >= d).unwrap_or(false) {
        return Node::Leaf(mean);
    }
    let parent_imp = variance(&ys) * n as f64;
    let n_features = if x.is_empty() { 0 } else { x[0].len() };
    let mut best: Option<(usize, f64, f64, Vec<usize>, Vec<usize>)> = None;
    for f in 0..n_features {
        let mut vals: Vec<f64> = idx.iter().map(|&i| x[i][f]).collect();
        vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        vals.dedup();
        if vals.len() < 2 {
            continue;
        }
        for w in vals.windows(2) {
            let thr = (w[0] + w[1]) / 2.0;
            let (mut left, mut right) = (Vec::new(), Vec::new());
            for &i in idx {
                if x[i][f] <= thr {
                    left.push(i);
                } else {
                    right.push(i);
                }
            }
            if left.len() < min_leaf || right.len() < min_leaf {
                continue;
            }
            let ly: Vec<f64> = left.iter().map(|&i| y[i]).collect();
            let ry: Vec<f64> = right.iter().map(|&i| y[i]).collect();
            let decrease =
                parent_imp - variance(&ly) * ly.len() as f64 - variance(&ry) * ry.len() as f64;
            let better = match &best {
                None => true,
                Some((_, _, bd, _, _)) => decrease > *bd,
            };
            if better {
                best = Some((f, thr, decrease, left, right));
            }
        }
    }
    match best {
        None => Node::Leaf(mean),
        Some((f, thr, decrease, left, right)) => {
            importances[f] += decrease;
            let l = build_node(x, y, &left, depth + 1, max_depth, min_leaf, importances);
            let r = build_node(x, y, &right, depth + 1, max_depth, min_leaf, importances);
            Node::Split {
                feature: f,
                threshold: thr,
                left: Box::new(l),
                right: Box::new(r),
            }
        }
    }
}

pub fn train_tree(
    x: &[Vec<f64>],
    y: &[f64],
    indices: &[usize],
    max_depth: Option<usize>,
    min_leaf: usize,
) -> Tree {
    let n_features = if x.is_empty() { 0 } else { x[0].len() };
    let mut importances = vec![0.0f64; n_features];
    let root = build_node(x, y, indices, 0, max_depth, min_leaf, &mut importances);
    Tree { root, importances }
}

impl Tree {
    pub fn predict_one(&self, row: &[f64]) -> f64 {
        let mut node = &self.root;
        loop {
            match node {
                Node::Leaf(v) => return *v,
                Node::Split {
                    feature,
                    threshold,
                    left,
                    right,
                } => {
                    node = if row[*feature] <= *threshold {
                        left
                    } else {
                        right
                    };
                }
            }
        }
    }
    pub fn normalized_importances(&self) -> Vec<f64> {
        let total: f64 = self.importances.iter().sum();
        if total <= 0.0 {
            return vec![0.0; self.importances.len()];
        }
        self.importances.iter().map(|v| v / total).collect()
    }
}

// ---------- linear regression (normal equations) ----------

pub struct LinearModel {
    pub coef: Vec<f64>,
    pub intercept: f64,
}

pub fn train_linear(x: &[Vec<f64>], y: &[f64]) -> LinearModel {
    let n = x.len();
    let p = if x.is_empty() { 0 } else { x[0].len() };
    let d = p + 1;
    let mut a = vec![vec![0.0f64; d]; d];
    let mut b = vec![0.0f64; d];
    for i in 0..n {
        let mut row = x[i].clone();
        row.push(1.0);
        for r in 0..d {
            b[r] += row[r] * y[i];
            for c in 0..d {
                a[r][c] += row[r] * row[c];
            }
        }
    }
    for i in 0..d {
        a[i][i] += 1e-10;
    }
    let beta = solve_linear(a, b);
    let intercept = beta.get(p).copied().unwrap_or(0.0);
    let coef = beta[..p.min(beta.len())].to_vec();
    LinearModel { coef, intercept }
}

fn solve_linear(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Vec<f64> {
    let n = b.len();
    for col in 0..n {
        let mut pivot = col;
        let mut best = a[col][col].abs();
        for r in (col + 1)..n {
            if a[r][col].abs() > best {
                best = a[r][col].abs();
                pivot = r;
            }
        }
        if best < 1e-300 {
            continue;
        }
        if pivot != col {
            a.swap(col, pivot);
            b.swap(col, pivot);
        }
        let div = a[col][col];
        for r in (col + 1)..n {
            let factor = a[r][col] / div;
            if factor == 0.0 {
                continue;
            }
            for c in col..n {
                a[r][c] -= factor * a[col][c];
            }
            b[r] -= factor * b[col];
        }
    }
    let mut x = vec![0.0f64; n];
    for i in (0..n).rev() {
        let mut sum = b[i];
        for c in (i + 1)..n {
            sum -= a[i][c] * x[c];
        }
        x[i] = if a[i][i].abs() > 1e-300 {
            sum / a[i][i]
        } else {
            0.0
        };
    }
    x
}

impl LinearModel {
    pub fn predict_one(&self, row: &[f64]) -> f64 {
        self.intercept
            + self
                .coef
                .iter()
                .zip(row.iter())
                .map(|(c, v)| c * v)
                .sum::<f64>()
    }
}

// ---------- model enum ----------

pub enum Trained {
    Linear(LinearModel),
    Tree(Tree),
    Forest(Vec<Tree>),
}

impl Trained {
    pub fn predict_one(&self, row: &[f64]) -> f64 {
        match self {
            Trained::Linear(m) => m.predict_one(row),
            Trained::Tree(t) => t.predict_one(row),
            Trained::Forest(trees) => {
                if trees.is_empty() {
                    0.0
                } else {
                    trees.iter().map(|t| t.predict_one(row)).sum::<f64>() / trees.len() as f64
                }
            }
        }
    }
    pub fn importances(&self) -> Vec<f64> {
        match self {
            Trained::Linear(m) => {
                let abs: Vec<f64> = m.coef.iter().map(|c| c.abs()).collect();
                let total: f64 = abs.iter().sum();
                if total <= 0.0 {
                    vec![0.0; abs.len()]
                } else {
                    abs.iter().map(|v| v / total).collect()
                }
            }
            Trained::Tree(t) => t.normalized_importances(),
            Trained::Forest(trees) => {
                if trees.is_empty() {
                    return Vec::new();
                }
                let dim = trees[0].importances.len();
                let mut acc = vec![0.0f64; dim];
                for t in trees {
                    for (i, v) in t.normalized_importances().iter().enumerate() {
                        acc[i] += v;
                    }
                }
                acc.iter().map(|v| v / trees.len() as f64).collect()
            }
        }
    }
}

pub fn train_random_forest(
    x: &[Vec<f64>],
    y: &[f64],
    n_trees: usize,
    max_depth: Option<usize>,
    min_leaf: usize,
    seed: u64,
) -> Trained {
    let n = x.len();
    let mut rng = Rng::new(seed);
    let mut trees = Vec::new();
    for _ in 0..n_trees.max(1) {
        let idx: Vec<usize> = (0..n).map(|_| rng.below(n)).collect();
        trees.push(train_tree(x, y, &idx, max_depth, min_leaf));
    }
    Trained::Forest(trees)
}

pub const FEATURE_LABELS: [(&str, &str); 20] = [
    ("lag_1", "Permintaan 1 pekan lalu"),
    ("lag_2", "Permintaan 2 pekan lalu"),
    ("lag_3", "Permintaan 3 pekan lalu"),
    ("lag_4", "Permintaan 4 pekan lalu"),
    ("lag_5", "Permintaan 5 pekan lalu"),
    ("lag_6", "Permintaan 6 pekan lalu"),
    ("lag_7", "Permintaan 7 pekan lalu"),
    ("lag_8", "Permintaan 8 pekan lalu"),
    ("lag_52", "Permintaan pekan sama tahun lalu"),
    ("roll_mean_4", "Rata-rata 4 pekan terakhir"),
    ("roll_mean_8", "Rata-rata 8 pekan terakhir"),
    ("roll_mean_12", "Rata-rata 12 pekan terakhir"),
    ("roll_std_4", "Fluktuasi 4 pekan terakhir"),
    ("week_of_year", "Pekan ke berapa dalam tahun"),
    ("sin_week", "Pola musiman (sinus)"),
    ("cos_week", "Pola musiman (cosinus)"),
    ("month", "Bulan"),
    ("temperature", "Suhu rata-rata"),
    ("rainfall", "Curah hujan"),
    ("humidity", "Kelembapan"),
];

pub fn feature_importance_list(model: &Trained) -> Vec<serde_json::Value> {
    let imps = model.importances();
    let mut pairs: Vec<(String, String, f64)> = FEATURE_COLUMNS
        .iter()
        .enumerate()
        .map(|(i, col)| {
            let label = FEATURE_LABELS
                .iter()
                .find(|(k, _)| k == col)
                .map(|(_, v)| *v)
                .unwrap_or(col);
            let raw = imps.get(i).copied().unwrap_or(0.0);
            let rounded = (raw * 10000.0).round_ties_even() / 10000.0;
            (col.to_string(), label.to_string(), rounded)
        })
        .collect();
    pairs.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
    pairs
        .iter()
        .map(|(f, l, v)| serde_json::json!({"feature": f, "label": l, "importance": v}))
        .collect()
}

pub fn compute_metrics(actual: &[f64], predicted_in: &[f64]) -> Map<String, Value> {
    let predicted: Vec<f64> = predicted_in.iter().map(|v| v.max(0.0)).collect();
    let n = actual.len().max(1) as f64;
    let mae = actual
        .iter()
        .zip(predicted.iter())
        .map(|(a, p)| (a - p).abs())
        .sum::<f64>()
        / n;
    let mse = actual
        .iter()
        .zip(predicted.iter())
        .map(|(a, p)| (a - p).powi(2))
        .sum::<f64>()
        / n;
    let rmse = mse.sqrt();
    let nonzero: Vec<(f64, f64)> = actual
        .iter()
        .zip(predicted.iter())
        .filter(|(a, _)| **a > 0.0)
        .map(|(a, p)| (*a, *p))
        .collect();
    let mape_opt: Option<f64> = if nonzero.is_empty() {
        None
    } else {
        Some(
            nonzero.iter().map(|(a, p)| (a - p).abs() / a).sum::<f64>() / nonzero.len() as f64
                * 100.0,
        )
    };
    let zero_count = actual.iter().filter(|a| **a <= 0.0).count() as i64;
    let total_actual: f64 = actual.iter().sum();
    let total_abs_err: f64 = actual
        .iter()
        .zip(predicted.iter())
        .map(|(a, p)| (a - p).abs())
        .sum();
    let wape_opt: Option<f64> = if total_actual > 0.0 {
        Some(total_abs_err / total_actual * 100.0)
    } else {
        None
    };
    let mut m = Map::new();
    m.insert("mae".into(), json!(round2(mae)));
    m.insert("rmse".into(), json!(round2(rmse)));
    m.insert(
        "mape".into(),
        mape_opt
            .map(round2)
            .map(|v| json!(v))
            .unwrap_or(Value::Null),
    );
    m.insert(
        "wape".into(),
        wape_opt
            .map(round2)
            .map(|v| json!(v))
            .unwrap_or(Value::Null),
    );
    m.insert("mape_zero_actual".into(), json!(zero_count));
    m.insert(
        "accuracy_indikatif".into(),
        wape_opt
            .map(|w| json!(round2((100.0 - w).max(0.0))))
            .unwrap_or(Value::Null),
    );
    m
}

// ---------- train & evaluate ----------

pub struct TrainResult {
    pub primary_model: String,
    #[allow(dead_code)]
    pub requested_model: String,
    pub metrics: Map<String, Value>,
    pub backtest: Vec<(NaiveDate, f64, f64)>,
    pub forecast: Vec<(NaiveDate, f64, f64, f64)>,
    pub feature_importance: Vec<Value>,
    pub train_size: i64,
    pub test_size: i64,
    pub train_start: NaiveDate,
    pub train_end: NaiveDate,
}

fn cfg_i64(config: &Map<String, Value>, k: &str, d: i64) -> i64 {
    config.get(k).and_then(|v| v.as_i64()).unwrap_or(d)
}

fn cfg_f64(config: &Map<String, Value>, k: &str, d: f64) -> f64 {
    config.get(k).and_then(|v| v.as_f64()).unwrap_or(d)
}

fn train_model(name: &str, config: &Map<String, Value>, x: &[Vec<f64>], y: &[f64]) -> Trained {
    let seed = cfg_i64(config, "random_state", 42) as u64;
    match name {
        "random_forest" => {
            let depth_raw = cfg_i64(config, "max_depth", 0);
            let depth = if depth_raw == 0 {
                None
            } else {
                Some(depth_raw as usize)
            };
            let n_est = cfg_i64(config, "n_estimators", 400).max(1) as usize;
            let min_leaf = cfg_i64(config, "min_samples_leaf", 2).max(1) as usize;
            train_random_forest(x, y, n_est, depth, min_leaf, seed)
        }
        "decision_tree" => {
            let depth_raw = cfg_i64(config, "max_depth", 0);
            let depth = if depth_raw == 0 {
                10usize
            } else {
                depth_raw as usize
            };
            let min_leaf = cfg_i64(config, "min_samples_leaf", 2).max(1) as usize;
            let idx: Vec<usize> = (0..x.len()).collect();
            Trained::Tree(train_tree(x, y, &idx, Some(depth), min_leaf))
        }
        _ => Trained::Linear(train_linear(x, y)),
    }
}

const MODEL_ORDER: [&str; 3] = ["random_forest", "decision_tree", "linear_regression"];

pub fn train_and_evaluate(
    bundle: &Bundle,
    config: &Map<String, Value>,
    horizon: i64,
    start_date: Option<NaiveDate>,
    primary_model: Option<String>,
) -> Result<TrainResult, String> {
    let requested = primary_model.unwrap_or_else(|| {
        config
            .get("primary_model")
            .and_then(|v| v.as_str())
            .unwrap_or("auto")
            .to_string()
    });
    let n = bundle.features.len();
    if n < 48 {
        return Err(
            "Data fitur tidak cukup untuk pemisahan latih/uji kronologis (minimal 48 baris)."
                .to_string(),
        );
    }
    let test_ratio = cfg_f64(config, "test_ratio", 0.2);
    let mut test_size = ((n as f64 * test_ratio).round_ties_even() as i64).max(8);
    test_size = test_size.min(n as i64 - 40);
    if test_size < 8 {
        return Err("Data tidak cukup untuk membentuk data uji kronologis.".to_string());
    }
    let split = n - test_size as usize;
    let (train_rows, test_rows) = bundle.features.split_at(split);
    let x_train: Vec<Vec<f64>> = train_rows.iter().map(|r| r.x.clone()).collect();
    let y_train: Vec<f64> = train_rows.iter().map(|r| r.demand).collect();
    let x_test: Vec<Vec<f64>> = test_rows.iter().map(|r| r.x.clone()).collect();
    let y_test: Vec<f64> = test_rows.iter().map(|r| r.demand).collect();
    let x_all: Vec<Vec<f64>> = bundle.features.iter().map(|r| r.x.clone()).collect();
    let y_all: Vec<f64> = bundle.features.iter().map(|r| r.demand).collect();
    let mut metrics = Map::new();
    let mut predictions: HashMap<String, Vec<f64>> = HashMap::new();
    for name in MODEL_ORDER {
        let model = train_model(name, config, &x_train, &y_train);
        let pred: Vec<f64> = x_test
            .iter()
            .map(|row| model.predict_one(row).max(0.0))
            .collect();
        let m = compute_metrics(&y_test, &pred);
        metrics.insert(name.to_string(), Value::Object(m));
        predictions.insert(name.to_string(), pred);
    }
    let primary = if requested == "auto" {
        let mut best: Option<&str> = None;
        let mut best_key = (f64::INFINITY, f64::INFINITY);
        for name in MODEL_ORDER {
            let mm = metrics.get(name).and_then(|v| v.as_object());
            let wape = mm
                .and_then(|o| o.get("wape"))
                .and_then(|v| v.as_f64())
                .unwrap_or(f64::INFINITY);
            let mae = mm
                .and_then(|o| o.get("mae"))
                .and_then(|v| v.as_f64())
                .unwrap_or(f64::INFINITY);
            let key = (wape, mae);
            if key.0 < best_key.0 || (key.0 == best_key.0 && key.1 < best_key.1) {
                best_key = key;
                best = Some(name);
            }
        }
        best.unwrap_or("random_forest").to_string()
    } else {
        requested.clone()
    };
    let final_model = train_model(&primary, config, &x_all, &y_all);
    let primary_metrics = metrics.get(&primary).cloned().unwrap_or(Value::Null);
    let residual_std = primary_metrics
        .get("rmse")
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0)
        .max(1.0);
    // forecast recursive
    let mut history: Vec<f64> = bundle.weekly.demand.iter().map(|v| *v as f64).collect();
    let start = start_date.unwrap_or_else(|| bundle.last_week + chrono::Duration::days(7));
    let mut forecast: Vec<(NaiveDate, f64, f64, f64)> = Vec::new();
    for step in 0..horizon.max(0) {
        let target = start + chrono::Duration::days(7 * step);
        let row = forecast_feature_row(&history, target, bundle);
        let pred = final_model.predict_one(&row).max(0.0);
        let lower = (pred - 1.96 * residual_std).max(0.0);
        let upper = pred + 1.96 * residual_std;
        forecast.push((target, pred, lower, upper));
        history.push(pred);
    }
    let primary_pred = predictions.get(&primary).cloned().unwrap_or_default();
    let backtest: Vec<(NaiveDate, f64, f64)> = test_rows
        .iter()
        .zip(primary_pred.iter())
        .map(|(r, p)| (r.week, r.demand, *p))
        .collect();
    Ok(TrainResult {
        primary_model: primary.clone(),
        requested_model: requested,
        metrics,
        backtest,
        forecast,
        feature_importance: feature_importance_list(&final_model),
        train_size: train_rows.len() as i64,
        test_size: test_rows.len() as i64,
        train_start: train_rows
            .first()
            .map(|r| r.week)
            .unwrap_or(bundle.last_week),
        train_end: train_rows
            .last()
            .map(|r| r.week)
            .unwrap_or(bundle.last_week),
    })
}

// ---------- run prediction (service) + endpoints ----------

use axum::Json;
use axum::extract::Json as AxJson;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::auth;
use crate::batch_a::{auth_user, require_admin};
use crate::batch_b::{model_config, serialize_run};
use crate::batch_d::{log_activity, notify, now_stamp};
use crate::native::err;

#[allow(dead_code)]
pub(crate) struct MedRow {
    pub(crate) id: i64,
    pub(crate) name: String,
    pub(crate) code: String,
    pub(crate) unit: String,
    pub(crate) category: String,
    pub(crate) is_demo: bool,
}

pub(crate) fn load_med(conn: &Connection, id: i64) -> Option<MedRow> {
    conn.query_row(
        "SELECT id, name, code, unit, category, is_demo FROM medicines WHERE id = ?1",
        [id],
        |r| {
            Ok(MedRow {
                id: r.get(0)?,
                name: r.get(1)?,
                code: r.get(2)?,
                unit: r.get(3)?,
                category: r.get(4)?,
                is_demo: r.get::<_, i64>(5)? != 0,
            })
        },
    )
    .ok()
}

pub fn run_prediction(
    conn: &Connection,
    med: &MedRow,
    horizon: i64,
    start_date: Option<NaiveDate>,
    user: Option<&auth::CurrentUser>,
    model_name: Option<String>,
    save: bool,
    silent: bool,
) -> Result<Value, String> {
    let config = model_config(conn);
    let requested = model_name.unwrap_or_else(|| {
        config
            .get("primary_model")
            .and_then(|v| v.as_str())
            .unwrap_or("auto")
            .to_string()
    });
    let last_observed: Option<NaiveDate> = conn
        .query_row("SELECT MAX(sale_date) FROM sales", [], |r| {
            r.get::<_, Option<String>>(0)
        })
        .ok()
        .flatten()
        .and_then(|s| parse_date(&s));
    let scenario = config
        .get("weather_scenario")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let bundle = build_dataset(conn, med.id, last_observed, scenario)?;
    let mut start: NaiveDate = if let Some(sd) = start_date {
        monday_of(sd)
    } else {
        let base = last_observed.unwrap_or(bundle.last_week);
        monday_of(base + chrono::Duration::days(7))
    };
    if start <= bundle.last_week {
        start = bundle.last_week + chrono::Duration::days(7);
    }
    let result = train_and_evaluate(
        &bundle,
        &config,
        horizon,
        Some(start),
        Some(requested.clone()),
    )?;
    let primary = result.primary_model.clone();
    let mut run_params = config.clone();
    run_params.insert("requested_model".into(), json!(requested));
    run_params.insert("selected_model".into(), json!(primary));
    let run_params_value = Value::Object(run_params.clone());
    let stamp = now_stamp();
    let _ = conn.execute(
        "INSERT INTO prediction_runs (medicine_id, model_name, horizon_weeks, start_date, train_start, train_end, status, params_json, metrics_json, feature_importance_json, dataset_version, is_demo, created_by, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'completed', ?7, ?8, ?9, 'pos-daily-v2', ?10, ?11, ?12)",
        rusqlite::params![
            med.id, primary, horizon,
            start.format("%Y-%m-%d").to_string(),
            result.train_start.format("%Y-%m-%d").to_string(),
            result.train_end.format("%Y-%m-%d").to_string(),
            run_params_value.to_string(),
            Value::Object(result.metrics.clone()).to_string(),
            Value::Array(result.feature_importance.clone()).to_string(),
            if med.is_demo { 1 } else { 0 },
            user.map(|u| u.id),
            stamp,
        ],
    );
    let run_id = conn.last_insert_rowid();
    for (idx, (week, actual, predicted)) in result.backtest.iter().enumerate() {
        let _ = conn.execute(
            "INSERT INTO prediction_results (run_id, kind, week_number, target_date, predicted_value, actual_value, lower_bound, upper_bound) VALUES (?1, 'backtest', ?2, ?3, ?4, ?5, NULL, NULL)",
            rusqlite::params![run_id, (idx + 1) as i64, week.format("%Y-%m-%d").to_string(), round2(*predicted), round2(*actual)],
        );
    }
    for (idx, (week, predicted, lower, upper)) in result.forecast.iter().enumerate() {
        let _ = conn.execute(
            "INSERT INTO prediction_results (run_id, kind, week_number, target_date, predicted_value, actual_value, lower_bound, upper_bound) VALUES (?1, 'forecast', ?2, ?3, ?4, NULL, ?5, ?6)",
            rusqlite::params![run_id, (idx + 1) as i64, week.format("%Y-%m-%d").to_string(), round2(*predicted), round2(*lower), round2(*upper)],
        );
    }
    for (name, mval) in &result.metrics {
        let getf = |k: &str| mval.get(k).and_then(|v| v.as_f64());
        let geti = |k: &str| mval.get(k).and_then(|v| v.as_i64()).unwrap_or(0);
        let existing: Option<i64> = conn.query_row(
            "SELECT id FROM model_evaluations WHERE medicine_id = ?1 AND model_name = ?2 LIMIT 1",
            rusqlite::params![med.id, name],
            |r| r.get(0),
        ).ok();
        let mae = getf("mae");
        let rmse = getf("rmse");
        let mape = getf("mape");
        let wape = getf("wape");
        let mz = geti("mape_zero_actual");
        match existing {
            Some(eid) => {
                let _ = conn.execute(
                    "UPDATE model_evaluations SET mae = ?1, rmse = ?2, mape = ?3, wape = ?4, train_size = ?5, test_size = ?6, mape_zero_actual = ?7, params_json = ?8, feature_importance_json = ?9, trained_at = ?10, dataset_version = 'pos-daily-v2', is_demo = ?11 WHERE id = ?12",
                    rusqlite::params![mae, rmse, mape, wape, result.train_size, result.test_size, mz, run_params_value.to_string(), Value::Array(result.feature_importance.clone()).to_string(), stamp, if med.is_demo { 1 } else { 0 }, eid],
                );
            }
            None => {
                let _ = conn.execute(
                    "INSERT INTO model_evaluations (medicine_id, model_name, mae, rmse, mape, wape, train_size, test_size, mape_zero_actual, params_json, feature_importance_json, trained_at, dataset_version, is_demo) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 'pos-daily-v2', ?13)",
                    rusqlite::params![med.id, name, mae, rmse, mape, wape, result.train_size, result.test_size, mz, run_params_value.to_string(), Value::Array(result.feature_importance.clone()).to_string(), stamp, if med.is_demo { 1 } else { 0 }],
                );
            }
        }
    }
    if !silent {
        if let Some(u) = user {
            log_activity(
                conn,
                Some(u.id),
                "prediction",
                &format!(
                    "Prediksi {} {} pekan berhasil dijalankan.",
                    med.name, horizon
                ),
                Some("prediction_run"),
                Some(run_id),
            );
        }
        notify(
            conn,
            "prediction",
            "Prediksi selesai",
            &format!(
                "Prakiraan {} untuk {} pekan telah diperbarui.",
                med.name, horizon
            ),
            "success",
        );
    }
    let _ = save;
    // payload with result (unrounded backtest/forecast, like run_payload(result=...))
    let Some(inserted_run) = crate::batch_b::latest_run_any(conn, run_id) else {
        return Err("Run baru tidak ditemukan.".to_string());
    };
    let mut data = match serialize_run(conn, &inserted_run) {
        Value::Object(m) => m,
        other => {
            let mut m = Map::new();
            m.insert("value".into(), other);
            m
        }
    };
    data.insert("metrics".into(), Value::Object(result.metrics.clone()));
    data.insert(
        "feature_importance".into(),
        Value::Array(result.feature_importance.clone()),
    );
    data.insert("train_size".into(), json!(result.train_size));
    data.insert("test_size".into(), json!(result.test_size));
    let bt: Vec<Value> = result.backtest.iter().map(|(w, a, p)| json!({"week": w.format("%Y-%m-%d").to_string(), "actual": a, "predicted": p})).collect();
    data.insert("backtest".into(), json!(bt));
    let fc: Vec<Value> = result
        .forecast
        .iter()
        .enumerate()
        .map(|(i, (w, p, lo, hi))| {
            json!({
                "week_number": i + 1,
                "date": w.format("%Y-%m-%d").to_string(),
                "predicted": p,
                "lower_bound": lo,
                "upper_bound": hi,
            })
        })
        .collect();
    data.insert("forecast".into(), json!(fc));
    Ok(Value::Object(data))
}

pub async fn pred_run(headers: HeaderMap, AxJson(body): AxJson<Value>) -> Response {
    let conn = match db_conn() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let user = match auth_user(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let medicine_id = body
        .get("medicine_id")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let Some(med) = load_med(&conn, medicine_id) else {
        return err(StatusCode::NOT_FOUND, "Obat tidak ditemukan.");
    };
    let horizon = body
        .get("horizon_weeks")
        .and_then(|v| v.as_i64())
        .unwrap_or(4);
    if ![1, 2, 4, 8, 12].contains(&horizon) {
        return err(StatusCode::UNPROCESSABLE_ENTITY, "Horizon tidak valid.");
    }
    let start_date = match body.get("start_date") {
        Some(Value::String(s)) if !s.is_empty() => match parse_date(s) {
            Some(d) => Some(d),
            None => {
                return err(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "Tanggal mulai tidak valid.",
                );
            }
        },
        _ => None,
    };
    let model_name = body
        .get("model_name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    if let Some(mn) = &model_name {
        if ![
            "auto",
            "random_forest",
            "decision_tree",
            "linear_regression",
        ]
        .contains(&mn.as_str())
        {
            return err(StatusCode::UNPROCESSABLE_ENTITY, "Model tidak valid.");
        }
    }
    let save = body.get("save").and_then(|v| v.as_bool()).unwrap_or(true);
    match run_prediction(
        &conn,
        &med,
        horizon,
        start_date,
        Some(&user),
        model_name,
        save,
        false,
    ) {
        Ok(v) => Json(v).into_response(),
        Err(msg) => err(StatusCode::UNPROCESSABLE_ENTITY, &msg),
    }
}

pub async fn pred_train_all(headers: HeaderMap) -> Response {
    let conn = match db_conn() {
        Ok(c) => c,
        Err(e) => return e,
    };
    let admin = match require_admin(&headers, &conn) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let started = std::time::Instant::now();
    let mut meds: Vec<(i64, String)> = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT id, name FROM medicines WHERE is_active = 1") {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
        {
            meds = rows.flatten().collect();
        }
    }
    let mut trained: Vec<String> = Vec::new();
    let mut failed: Vec<Value> = Vec::new();
    for (mid, mname) in &meds {
        let config = model_config(&conn);
        let horizon = config
            .get("horizon_weeks")
            .and_then(|v| v.as_i64())
            .unwrap_or(4)
            .clamp(1, 52);
        let Some(med) = load_med(&conn, *mid) else {
            continue;
        };
        match run_prediction(&conn, &med, horizon, None, Some(&admin), None, true, true) {
            Ok(_) => trained.push(mname.clone()),
            Err(msg) => failed.push(json!({"medicine": mname, "error": msg})),
        }
    }
    log_activity(
        &conn,
        Some(admin.id),
        "training",
        &format!(
            "Pelatihan ulang model selesai untuk {} obat.",
            trained.len()
        ),
        Some("model"),
        None,
    );
    notify(
        &conn,
        "training",
        "Training model selesai",
        &format!("{} obat berhasil dilatih ulang.", trained.len()),
        "success",
    );
    let duration = (started.elapsed().as_secs_f64() * 10.0).round_ties_even() / 10.0;
    Json(json!({
        "trained": trained.len(),
        "failed": failed,
        "duration_seconds": duration,
        "message": format!("{} model berhasil dilatih ulang.", trained.len()),
    }))
    .into_response()
}

fn db_conn() -> Result<Connection, Response> {
    crate::native::db()
}
