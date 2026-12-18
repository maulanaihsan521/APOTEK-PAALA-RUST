use std::collections::HashMap;
use std::path::PathBuf;

/// Repository root, mirroring `backend/app/core/config.py` (parents[3] of config.py).
pub fn root() -> PathBuf {
    if let Ok(r) = std::env::var("RUST_ANYTHING_REPO") {
        if !r.is_empty() {
            return PathBuf::from(r);
        }
    }
    // Installed/portable layouts: walk up from the executable looking for the
    // datasets marker, so the binary works on any machine (not just the build box).
    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.parent().map(|p| p.to_path_buf());
        for _ in 0..6 {
            let Some(dir) = cur else { break };
            if dir.join("datasets").join("real").join("metadata.json").exists() {
                return dir;
            }
            cur = dir.parent().map(|p| p.to_path_buf());
        }
    }
    let joined = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    match std::fs::canonicalize(&joined) {
        Ok(canon) => {
            let s = canon.display().to_string();
            PathBuf::from(s.strip_prefix("\\\\?\\").unwrap_or(&s))
        }
        Err(_) => joined,
    }
}

fn dotenv_map() -> HashMap<String, String> {
    let mut map = HashMap::new();
    let path = root().join(".env");
    if let Ok(text) = std::fs::read_to_string(path) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let v = v.trim().trim_matches('"').trim_matches('\'');
                map.insert(k.trim().to_string(), v.to_string());
            }
        }
    }
    map
}

pub fn env_or(key: &str, default: &str) -> String {
    if let Ok(v) = std::env::var(key) {
        if !v.is_empty() {
            return v;
        }
    }
    dotenv_map()
        .get(key)
        .cloned()
        .unwrap_or_else(|| default.to_string())
}

pub fn storage_dir() -> PathBuf {
    let station = env_or("APOTEK_STORAGE_DIR", "");
    if station.is_empty() {
        root().join("storage")
    } else {
        PathBuf::from(station)
    }
}

pub fn db_path() -> PathBuf {
    let v = env_or("APOTEK_DB_PATH", "");
    if v.is_empty() {
        storage_dir().join("apotek_pahala.db")
    } else {
        PathBuf::from(v)
    }
}

pub fn secret_key() -> String {
    let env_secret = env_or("SECRET_KEY", "");
    let env_secret = env_secret.trim();
    if !env_secret.is_empty() {
        return env_secret.to_string();
    }
    let dir = storage_dir();
    let file = dir.join("secret.key");
    if let Ok(text) = std::fs::read_to_string(&file) {
        let text = text.trim().to_string();
        if !text.is_empty() {
            return text;
        }
    }
    let _ = std::fs::create_dir_all(&dir);
    let value = generate_secret();
    let _ = std::fs::write(&file, &value);
    value
}

fn generate_secret() -> String {
    use sha2::{Digest, Sha256};
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut hasher = Sha256::new();
    hasher.update(nanos.to_le_bytes());
    hasher.update(std::process::id().to_le_bytes());
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    hasher.update(
        COUNTER
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            .to_le_bytes(),
    );
    let digest = hasher.finalize();
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    URL_SAFE_NO_PAD.encode(digest)
}

pub fn token_expire_minutes() -> i64 {
    env_or("ACCESS_TOKEN_EXPIRE_MINUTES", "720")
        .parse::<i64>()
        .unwrap_or(720)
}
