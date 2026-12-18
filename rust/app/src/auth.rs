use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use rusqlite::Connection;
use serde_json::{Value, json};

use crate::config;

#[derive(Clone)]
pub struct CurrentUser {
    pub id: i64,
    pub username: String,
    pub full_name: String,
    pub email: Option<String>,
    pub role: String,
    pub is_active: bool,
    pub theme: Option<String>,
    pub font_scale: Option<String>,
    pub password_hash: String,
}

pub fn user_payload(u: &CurrentUser) -> Value {
    json!({
        "id": u.id,
        "username": u.username,
        "full_name": u.full_name,
        "email": u.email,
        "role": u.role,
        "is_active": u.is_active,
        "theme": u.theme.clone().unwrap_or_else(|| "light".to_string()),
        "font_scale": u.font_scale.clone().unwrap_or_else(|| "normal".to_string()),
    })
}

pub fn load_user(conn: &Connection, username: &str) -> Option<CurrentUser> {
    let mut stmt = conn
        .prepare(
            "SELECT u.id, u.username, u.full_name, u.email, u.password_hash, u.is_active, \
         u.theme, u.font_scale, r.name \
         FROM users u LEFT JOIN roles r ON r.id = u.role_id WHERE u.username = ?1",
        )
        .ok()?;
    let row = stmt
        .query_row([username], |r| {
            Ok(CurrentUser {
                id: r.get(0)?,
                username: r.get(1)?,
                full_name: r.get(2)?,
                email: r.get(3)?,
                password_hash: r.get(4)?,
                is_active: r.get::<_, i64>(5)? != 0,
                theme: r.get(6)?,
                font_scale: r.get(7)?,
                role: r.get::<_, Option<String>>(8)?.unwrap_or_default(),
            })
        })
        .ok()?;
    Some(row)
}

pub fn load_user_by_id(conn: &Connection, id: i64) -> Option<CurrentUser> {
    let mut stmt = conn.prepare(
        "SELECT u.id, u.username, u.full_name, u.email, u.password_hash, u.is_active, u.theme, u.font_scale, r.name FROM users u LEFT JOIN roles r ON r.id = u.role_id WHERE u.id = ?1",
    ).ok()?;
    stmt.query_row([id], |r| {
        Ok(CurrentUser {
            id: r.get(0)?,
            username: r.get(1)?,
            full_name: r.get(2)?,
            email: r.get(3)?,
            password_hash: r.get(4)?,
            is_active: r.get::<_, i64>(5)? != 0,
            theme: r.get(6)?,
            font_scale: r.get(7)?,
            role: r.get::<_, Option<String>>(8)?.unwrap_or_default(),
        })
    })
    .ok()
}

pub fn cred_err() -> Response {
    let mut resp = (
        StatusCode::UNAUTHORIZED,
        axum::Json(json!({"detail": "Sesi Anda telah berakhir. Silakan masuk kembali."})),
    )
        .into_response();
    if let Ok(v) = axum::http::HeaderValue::from_str("Bearer") {
        resp.headers_mut().insert(header::WWW_AUTHENTICATE, v);
    }
    resp
}

pub fn authenticate(headers: &HeaderMap, conn: &Connection) -> Result<CurrentUser, Response> {
    let value = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(cred_err)?;
    let mut parts = value.split_whitespace();
    let scheme = parts.next().ok_or_else(cred_err)?;
    let token = parts.next().ok_or_else(cred_err)?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return Err(cred_err());
    }
    let claims = verify_token(token).ok_or_else(cred_err)?;
    let sub = claims
        .get("sub")
        .and_then(|v| v.as_str())
        .ok_or_else(cred_err)?;
    let user = load_user(conn, sub).ok_or_else(cred_err)?;
    if !user.is_active {
        return Err(cred_err());
    }
    Ok(user)
}

fn hmac_sha256(key: &[u8], msg: &[u8]) -> Vec<u8> {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    type H = Hmac<Sha256>;
    let Ok(mut mac) = H::new_from_slice(key) else {
        return Vec::new();
    };
    mac.update(msg);
    mac.finalize().into_bytes().to_vec()
}

pub fn verify_password(password: &str, stored: &str) -> bool {
    let parts: Vec<&str> = stored.split('$').collect();
    if parts.len() != 4 || parts[0] != "pbkdf2_sha256" {
        return false;
    }
    let Ok(iterations) = parts[1].parse::<u32>() else {
        return false;
    };
    let (Ok(salt), Ok(expected)) = (STANDARD.decode(parts[2]), STANDARD.decode(parts[3])) else {
        return false;
    };
    let actual = pbkdf2_sha256(password.as_bytes(), &salt, iterations);
    actual.len() == expected.len()
        && actual
            .iter()
            .zip(expected.iter())
            .fold(0u8, |a, (x, y)| a | (x ^ y))
            == 0
}

pub(crate) fn pbkdf2_sha256(password: &[u8], salt: &[u8], iterations: u32) -> Vec<u8> {
    let mut block = salt.to_vec();
    block.extend_from_slice(&1u32.to_be_bytes());
    let mut u = hmac_sha256(password, &block);
    let mut t = u.clone();
    for _ in 1..iterations {
        u = hmac_sha256(password, &u);
        for i in 0..t.len() {
            t[i] ^= u[i];
        }
    }
    t
}

pub fn create_token(username: &str, role: &str) -> String {
    let now = chrono::Utc::now().timestamp();
    let exp = now + config::token_expire_minutes() * 60;
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let payload_obj = json!({"sub": username, "role": role, "iat": now, "exp": exp});
    let payload = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&payload_obj).unwrap_or_default());
    let unsigned = format!("{header}.{payload}");
    let sig = URL_SAFE_NO_PAD.encode(hmac_sha256(
        config::secret_key().as_bytes(),
        unsigned.as_bytes(),
    ));
    format!("{unsigned}.{sig}")
}

pub fn verify_token(token: &str) -> Option<Value> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let sig = URL_SAFE_NO_PAD.decode(parts[2]).ok()?;
    let expected = hmac_sha256(
        config::secret_key().as_bytes(),
        format!("{}.{}", parts[0], parts[1]).as_bytes(),
    );
    if sig.len() != expected.len()
        || sig
            .iter()
            .zip(expected.iter())
            .fold(0u8, |a, (x, y)| a | (x ^ y))
            != 0
    {
        return None;
    }
    let payload_bytes = URL_SAFE_NO_PAD.decode(parts[1]).ok()?;
    let claims: Value = serde_json::from_slice(&payload_bytes).ok()?;
    let exp = claims.get("exp")?.as_i64()?;
    if exp <= chrono::Utc::now().timestamp() {
        return None;
    }
    Some(claims)
}
