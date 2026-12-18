use rusqlite::Connection;

const DDL: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS roles (id INTEGER PRIMARY KEY, name VARCHAR(30) NOT NULL UNIQUE, description VARCHAR(200))",
    "CREATE TABLE IF NOT EXISTS users (id INTEGER PRIMARY KEY, username VARCHAR(60) NOT NULL UNIQUE, full_name VARCHAR(120) NOT NULL, email VARCHAR(150) UNIQUE, password_hash VARCHAR(255) NOT NULL, role_id INTEGER NOT NULL REFERENCES roles(id), is_active BOOLEAN DEFAULT 1, theme VARCHAR(20) DEFAULT 'light', font_scale VARCHAR(20) DEFAULT 'normal', last_login DATETIME, created_at DATETIME, updated_at DATETIME)",
    "CREATE TABLE IF NOT EXISTS medicines (id INTEGER PRIMARY KEY, code VARCHAR(30) NOT NULL UNIQUE, name VARCHAR(150) NOT NULL, category VARCHAR(80) DEFAULT 'Umum', unit VARCHAR(30) DEFAULT 'Strip', price FLOAT DEFAULT 0, cost_price FLOAT DEFAULT 0, min_stock INTEGER DEFAULT 0, safety_stock INTEGER DEFAULT 0, lead_time_days INTEGER DEFAULT 7, purchase_unit VARCHAR(30) DEFAULT 'Strip', is_priority BOOLEAN DEFAULT 0, is_demo BOOLEAN DEFAULT 0, is_active BOOLEAN DEFAULT 1, created_at DATETIME, updated_at DATETIME)",
    "CREATE TABLE IF NOT EXISTS sales (id INTEGER PRIMARY KEY, transaction_code VARCHAR(50) NOT NULL, sale_date DATE NOT NULL, medicine_id INTEGER NOT NULL REFERENCES medicines(id), quantity INTEGER NOT NULL, unit_price FLOAT NOT NULL, total_price FLOAT NOT NULL, is_demo BOOLEAN DEFAULT 0, source VARCHAR(30) DEFAULT 'manual', created_by INTEGER REFERENCES users(id), created_at DATETIME, CONSTRAINT uq_sale_txn_medicine UNIQUE (transaction_code, medicine_id))",
    "CREATE TABLE IF NOT EXISTS weather_data (id INTEGER PRIMARY KEY, weather_date DATE NOT NULL UNIQUE, temperature FLOAT NOT NULL, rainfall FLOAT DEFAULT 0, humidity FLOAT NOT NULL, source VARCHAR(80) DEFAULT 'NASA POWER MERRA-2', is_demo BOOLEAN DEFAULT 0, updated_at DATETIME)",
    "CREATE TABLE IF NOT EXISTS inventory (id INTEGER PRIMARY KEY, medicine_id INTEGER NOT NULL UNIQUE REFERENCES medicines(id), system_stock INTEGER DEFAULT 0, physical_stock INTEGER DEFAULT 0, last_opname_date DATE, updated_at DATETIME)",
    "CREATE TABLE IF NOT EXISTS inventory_movements (id INTEGER PRIMARY KEY, medicine_id INTEGER NOT NULL REFERENCES medicines(id), movement_date DATETIME, stock_before INTEGER NOT NULL, stock_after INTEGER NOT NULL, change_type VARCHAR(30) NOT NULL, quantity_change INTEGER NOT NULL, user_id INTEGER REFERENCES users(id), note VARCHAR(300))",
    "CREATE TABLE IF NOT EXISTS prediction_runs (id INTEGER PRIMARY KEY, medicine_id INTEGER NOT NULL REFERENCES medicines(id), model_name VARCHAR(50) DEFAULT 'random_forest', horizon_weeks INTEGER DEFAULT 4, start_date DATE NOT NULL, train_start DATE, train_end DATE, status VARCHAR(20) DEFAULT 'completed', params_json TEXT, metrics_json TEXT, feature_importance_json TEXT, dataset_version VARCHAR(40) DEFAULT 'real-v1', is_demo BOOLEAN DEFAULT 0, created_by INTEGER REFERENCES users(id), created_at DATETIME)",
    "CREATE TABLE IF NOT EXISTS prediction_results (id INTEGER PRIMARY KEY, run_id INTEGER NOT NULL REFERENCES prediction_runs(id), kind VARCHAR(20) DEFAULT 'forecast', week_number INTEGER NOT NULL, target_date DATE NOT NULL, predicted_value FLOAT NOT NULL, actual_value FLOAT, lower_bound FLOAT, upper_bound FLOAT, CONSTRAINT uq_pred_result UNIQUE (run_id, kind, week_number))",
    "CREATE TABLE IF NOT EXISTS model_evaluations (id INTEGER PRIMARY KEY, medicine_id INTEGER NOT NULL REFERENCES medicines(id), model_name VARCHAR(50) NOT NULL, mae FLOAT, rmse FLOAT, mape FLOAT, wape FLOAT, train_size INTEGER DEFAULT 0, test_size INTEGER DEFAULT 0, mape_zero_actual INTEGER DEFAULT 0, params_json TEXT, feature_importance_json TEXT, trained_at DATETIME, dataset_version VARCHAR(40) DEFAULT 'real-v1', is_demo BOOLEAN DEFAULT 0, CONSTRAINT uq_eval_medicine_model UNIQUE (medicine_id, model_name))",
    "CREATE TABLE IF NOT EXISTS procurement_recommendations (id INTEGER PRIMARY KEY, code VARCHAR(40) NOT NULL UNIQUE, period_weeks INTEGER DEFAULT 4, status VARCHAR(20) DEFAULT 'draft', total_estimated_cost FLOAT DEFAULT 0, assumptions_json TEXT, notes VARCHAR(300), created_by INTEGER REFERENCES users(id), created_at DATETIME, updated_at DATETIME)",
    "CREATE TABLE IF NOT EXISTS procurement_items (id INTEGER PRIMARY KEY, recommendation_id INTEGER NOT NULL REFERENCES procurement_recommendations(id), medicine_id INTEGER NOT NULL REFERENCES medicines(id), current_stock INTEGER DEFAULT 0, predicted_demand FLOAT DEFAULT 0, safety_stock INTEGER DEFAULT 0, min_stock INTEGER DEFAULT 0, recommended_qty INTEGER DEFAULT 0, final_qty INTEGER DEFAULT 0, unit_price FLOAT DEFAULT 0, urgency VARCHAR(20) DEFAULT 'rendah', reason VARCHAR(400), adjustment_reason VARCHAR(400), CONSTRAINT uq_proc_med UNIQUE (recommendation_id, medicine_id))",
    "CREATE TABLE IF NOT EXISTS application_settings (key VARCHAR(80) PRIMARY KEY, value TEXT NOT NULL, updated_at DATETIME)",
    "CREATE TABLE IF NOT EXISTS activity_logs (id INTEGER PRIMARY KEY, user_id INTEGER REFERENCES users(id), activity_type VARCHAR(50) NOT NULL, object_type VARCHAR(50), object_id INTEGER, description VARCHAR(400) NOT NULL, created_at DATETIME)",
    "CREATE TABLE IF NOT EXISTS notifications (id INTEGER PRIMARY KEY, user_id INTEGER REFERENCES users(id), category VARCHAR(40) NOT NULL, title VARCHAR(150) NOT NULL, message VARCHAR(400) NOT NULL, level VARCHAR(20) DEFAULT 'info', is_read BOOLEAN DEFAULT 0, created_at DATETIME)",
    "CREATE TABLE IF NOT EXISTS import_batches (id INTEGER PRIMARY KEY, batch_code VARCHAR(50) UNIQUE, import_type VARCHAR(30), file_name VARCHAR(200), total_rows INTEGER DEFAULT 0, inserted_rows INTEGER DEFAULT 0, skipped_rows INTEGER DEFAULT 0, errors_json TEXT, user_id INTEGER REFERENCES users(id), created_at DATETIME)",
    "CREATE INDEX IF NOT EXISTS ix_users_username ON users(username)",
    "CREATE INDEX IF NOT EXISTS ix_medicines_code ON medicines(code)",
    "CREATE INDEX IF NOT EXISTS ix_medicines_name ON medicines(name)",
    "CREATE INDEX IF NOT EXISTS ix_sales_transaction_code ON sales(transaction_code)",
    "CREATE INDEX IF NOT EXISTS ix_sales_sale_date ON sales(sale_date)",
    "CREATE INDEX IF NOT EXISTS ix_sales_is_demo ON sales(is_demo)",
    "CREATE INDEX IF NOT EXISTS ix_sales_date_medicine ON sales(sale_date, medicine_id)",
    "CREATE INDEX IF NOT EXISTS ix_weather_date ON weather_data(weather_date)",
    "CREATE INDEX IF NOT EXISTS ix_inventory_movements_medicine_id ON inventory_movements(medicine_id)",
    "CREATE INDEX IF NOT EXISTS ix_prediction_runs_medicine_id ON prediction_runs(medicine_id)",
    "CREATE INDEX IF NOT EXISTS ix_prediction_results_run_id ON prediction_results(run_id)",
    "CREATE INDEX IF NOT EXISTS ix_activity_logs_activity_type ON activity_logs(activity_type)",
    "CREATE INDEX IF NOT EXISTS ix_activity_logs_created_at ON activity_logs(created_at)",
    "CREATE INDEX IF NOT EXISTS ix_notifications_created_at ON notifications(created_at)",
];

pub fn ensure_schema(conn: &Connection) -> Result<(), String> {
    for ddl in DDL {
        conn.execute_batch(ddl).map_err(|e| e.to_string())?;
    }
    // Light migrations for older databases (mirrors database.py ensure_schema).
    add_column_if_missing(conn, "medicines", "cost_price", "FLOAT DEFAULT 0")?;
    add_column_if_missing(conn, "model_evaluations", "wape", "FLOAT")?;
    Ok(())
}

fn add_column_if_missing(
    conn: &Connection,
    table: &str,
    column: &str,
    ddl: &str,
) -> Result<(), String> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| e.to_string())?;
    for r in rows.flatten() {
        if r == column {
            return Ok(());
        }
    }
    conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {ddl}"))
        .map_err(|e| e.to_string())
}

pub fn drop_all_tables(conn: &Connection) {
    let _ = conn.execute_batch("PRAGMA foreign_keys=OFF");
    for t in [
        "procurement_items",
        "procurement_recommendations",
        "prediction_results",
        "model_evaluations",
        "prediction_runs",
        "inventory_movements",
        "sales",
        "weather_data",
        "inventory",
        "medicines",
        "import_batches",
        "notifications",
        "activity_logs",
        "users",
        "application_settings",
        "roles",
    ] {
        let _ = conn.execute_batch(&format!("DROP TABLE IF EXISTS {t}"));
    }
    let _ = conn.execute_batch("PRAGMA foreign_keys=ON");
}
