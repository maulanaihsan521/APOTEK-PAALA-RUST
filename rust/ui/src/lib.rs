use leptos::prelude::*;
use serde_json::Value;

#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn main() {
    leptos::mount::mount_to_body(|| view! { <App /> });
}

fn cell_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

async fn fetch_json(url: &str, token: &str) -> Option<Value> {
    let resp = gloo_net::http::Request::get(url)
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .ok()?;
    if !resp.ok() {
        return None;
    }
    resp.json::<Value>().await.ok()
}

async fn post_form(url: &str, username: &str, password: &str) -> Option<Value> {
    let body = format!(
        "username={}&password={}",
        url_encode(username),
        url_encode(password)
    );
    let resp = gloo_net::http::Request::post(url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .ok()?
        .send()
        .await
        .ok()?;
    if !resp.ok() {
        return None;
    }
    resp.json::<Value>().await.ok()
}

#[component]
fn DataTable(
    headers: &'static [&'static str],
    cols: &'static [&'static str],
    rows: RwSignal<Vec<Value>>,
) -> impl IntoView {
    view! {
        <table>
            <thead>
                <tr>
                    {headers.iter().map(|h| view! { <th>{*h}</th> }).collect::<Vec<_>>()}
                </tr>
            </thead>
            <tbody>
                <For
                    each=move || rows.get()
                    key=|row| row.to_string()
                    children=move |row: Value| {
                        let cells: Vec<String> = cols.iter().map(|c| cell_string(row.get(*c).unwrap_or(&Value::Null))).collect();
                        view! {
                            <tr>
                                {cells.into_iter().map(|cell| view! { <td>{cell}</td> }).collect::<Vec<_>>()}
                            </tr>
                        }
                    }
                />
            </tbody>
        </table>
    }
}

#[allow(clippy::too_many_arguments)]
fn load_all(
    token: String,
    overview: RwSignal<Value>,
    medicines: RwSignal<Vec<Value>>,
    sales: RwSignal<Vec<Value>>,
    inventory: RwSignal<Vec<Value>>,
    weather: RwSignal<Value>,
    pred_forecast: RwSignal<Vec<Value>>,
    procurement_items: RwSignal<Vec<Value>>,
    report_types: RwSignal<Vec<Value>>,
    settings_text: RwSignal<String>,
) {
    leptos::task::spawn_local(async move {
        if let Some(v) = fetch_json("/api/dashboard/overview?weeks=4", &token).await {
            overview.set(v);
        }
        if let Some(Value::Array(a)) = fetch_json("/api/medicines", &token).await {
            medicines.set(a);
        }
        if let Some(v) = fetch_json("/api/sales?page=1&page_size=10", &token).await {
            if let Some(Value::Array(a)) = v.get("items").cloned() {
                sales.set(a);
            }
        }
        if let Some(Value::Array(a)) = fetch_json("/api/inventory", &token).await {
            inventory.set(a);
        }
        if let Some(v) = fetch_json("/api/weather/summary?weeks=12", &token).await {
            weather.set(v);
        }
        if let Some(v) = fetch_json("/api/predictions/latest?medicine_id=1", &token).await {
            if let Some(Value::Array(a)) = v.get("forecast").cloned() {
                pred_forecast.set(a);
            }
        }
        if let Some(v) = fetch_json("/api/procurement/latest", &token).await {
            if let Some(Value::Array(a)) = v.get("items").cloned() {
                procurement_items.set(a);
            }
        }
        if let Some(Value::Array(a)) = fetch_json("/api/reports/types", &token).await {
            report_types.set(a);
        }
        if let Some(v) = fetch_json("/api/settings", &token).await {
            settings_text.set(serde_json::to_string_pretty(&v).unwrap_or_default());
        }
    });
}

#[component]
fn App() -> impl IntoView {
    let token = RwSignal::new(None::<String>);
    let user_label = RwSignal::new(String::new());
    let error = RwSignal::new(String::new());
    let username = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let overview = RwSignal::new(Value::Null);
    let medicines = RwSignal::new(Vec::<Value>::new());
    let sales = RwSignal::new(Vec::<Value>::new());
    let inventory = RwSignal::new(Vec::<Value>::new());
    let weather = RwSignal::new(Value::Null);
    let pred_forecast = RwSignal::new(Vec::<Value>::new());
    let procurement_items = RwSignal::new(Vec::<Value>::new());
    let report_types = RwSignal::new(Vec::<Value>::new());
    let settings_text = RwSignal::new(String::new());

    let kpi = move |path: &str| -> String {
        let ov = overview.get();
        let mut cur = Some(&ov);
        for k in path.split('.') {
            cur = cur.and_then(|x| x.get(k));
        }
        cell_string(cur.unwrap_or(&Value::Null))
    };

    view! {
        <div class="wrap">
            <header class="app">
                <h1>"Apotek Pahala"</h1>
                <p>"Pharmacy Intelligence - Rust UI"</p>
            </header>
            {move || {
                if token.get().is_none() {
                    view! {
                        <div class="card">
                            <h2>"Masuk"</h2>
                            <form on:submit=move |ev| {
                                ev.prevent_default();
                                let u = username.get();
                                let p = password.get();
                                leptos::task::spawn_local(async move {
                                    match post_form("/api/auth/login", &u, &p).await {
                                        Some(v) => {
                                            let t = v.get("access_token").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                            let uname = v.get("user").and_then(|u| u.get("username")).and_then(|x| x.as_str()).unwrap_or("").to_string();
                                            if t.is_empty() {
                                                error.set("Login gagal: token kosong.".to_string());
                                            } else {
                                                user_label.set(uname.to_string());
                                                error.set(String::new());
                                                token.set(Some(t.clone()));
                                                load_all(t, overview, medicines, sales, inventory, weather, pred_forecast, procurement_items, report_types, settings_text);
                                            }
                                        }
                                        None => error.set("Nama pengguna atau password salah.".to_string()),
                                    }
                                });
                            }>
                                <input type="text" placeholder="Username" on:input=move |ev| username.set(event_target_value(&ev)) />
                                <input type="password" placeholder="Password" on:input=move |ev| password.set(event_target_value(&ev)) />
                                <button type="submit">"Masuk"</button>
                            </form>
                            <p class="err">{move || error.get()}</p>
                        </div>
                    }.into_any()
                } else {
                    view! {
                        <div>
                            <div class="card">
                                <h2>"Ringkasan Dashboard"</h2>
                                <p class="muted">{move || format!("Masuk sebagai {}", user_label.get())}</p>
                                <div class="kpis">
                                    <div class="kpi"><b>{move || kpi("kpis.revenue")}</b><span>"Pendapatan periode"</span></div>
                                    <div class="kpi"><b>{move || kpi("kpis.demand")}</b><span>"Permintaan"</span></div>
                                    <div class="kpi"><b>{move || kpi("kpis.wape")}</b><span>"WAPE (%)"</span></div>
                                    <div class="kpi"><b>{move || kpi("kpis.accuracy")}</b><span>"Akurasi indikatif"</span></div>
                                    <div class="kpi"><b>{move || kpi("kpis.priority_count")}</b><span>"Obat prioritas"</span></div>
                                </div>
                                <button on:click=move |_| { token.set(None); overview.set(Value::Null); }>"Keluar"</button>
                            </div>
                            <div class="grid">
                                <div class="card">
                                    <h2>"Data Obat"</h2>
                                    <DataTable headers=&["Kode", "Nama", "Kategori", "Stok Fisik", "Status"] cols=&["code", "name", "category", "physical_stock", "stock_status"] rows=medicines />
                                </div>
                                <div class="card">
                                    <h2>"Inventori"</h2>
                                    <DataTable headers=&["Kode", "Nama", "Sistem", "Fisik", "Status"] cols=&["code", "name", "system_stock", "physical_stock", "status"] rows=inventory />
                                </div>
                                <div class="card">
                                    <h2>"Penjualan Terakhir"</h2>
                                    <DataTable headers=&["Tanggal", "Kode", "Nama Obat", "Jumlah", "Total"] cols=&["sale_date", "medicine_code", "medicine_name", "quantity", "total_price"] rows=sales />
                                </div>
                                <div class="card">
                                    <h2>"Cuaca"</h2>
                                    <p>{move || format!("Suhu {} \u{b0}C | Hujan {} mm | Kelembapan {}% | {} hari (sumber: {})",
                                        cell_string(weather.get().get("temperature").unwrap_or(&Value::Null)),
                                        cell_string(weather.get().get("rainfall").unwrap_or(&Value::Null)),
                                        cell_string(weather.get().get("humidity").unwrap_or(&Value::Null)),
                                        cell_string(weather.get().get("daily_count").unwrap_or(&Value::Null)),
                                        cell_string(weather.get().get("source").unwrap_or(&Value::Null)))}</p>
                                </div>
                                <div class="card">
                                    <h2>"Prediksi Obat 1 (4 Pekan)"</h2>
                                    <DataTable headers=&["Pekan", "Tanggal", "Prediksi", "Batas Bawah", "Batas Atas"] cols=&["week_number", "date", "predicted", "lower_bound", "upper_bound"] rows=pred_forecast />
                                </div>
                                <div class="card">
                                    <h2>"Rekomendasi Pengadaan Terbaru"</h2>
                                    <DataTable headers=&["Nama", "Stok", "Prediksi", "Saran", "Final", "Urgensi"] cols=&["name", "current_stock", "predicted_demand", "recommended_qty", "final_qty", "urgency"] rows=procurement_items />
                                </div>
                            </div>
                            <div class="card">
                                <h2>"Jenis Laporan"</h2>
                                <ul>
                                    <For each=move || report_types.get() key=|r| r.to_string() children=move |r: Value| view! { <li>{cell_string(r.get("label").unwrap_or(&Value::Null))}</li> } />
                                </ul>
                            </div>
                            <div class="card">
                                <h2>"Pengaturan"</h2>
                                <pre>{move || settings_text.get()}</pre>
                            </div>
                        </div>
                    }.into_any()
                }
            }}
        </div>
    }
}
