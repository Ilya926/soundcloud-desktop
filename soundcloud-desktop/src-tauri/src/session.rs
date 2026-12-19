use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

const SERVICE: &str = "soundcloud-desktop";

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Session {
    pub token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_at: u64,
    #[serde(default)]
    pub user_id: u64,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub avatar: Option<String>,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn entry(key: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, key).map_err(|e| e.to_string())
}

pub fn load() -> Option<Session> {
    let txt = entry("session").ok()?.get_password().ok()?;
    serde_json::from_str(&txt).ok()
}

pub fn save(s: &Session) -> Result<(), String> {
    let txt = serde_json::to_string(s).map_err(|e| e.to_string())?;
    entry("session")?.set_password(&txt).map_err(|e| format!("Хранилище ОС недоступно: {e}"))
}

pub fn clear() {
    if let Ok(e) = entry("session") {
        let _ = e.delete_credential();
    }
}

pub fn get_secret() -> String {
    entry("oauth_secret").ok().and_then(|e| e.get_password().ok()).unwrap_or_default()
}

pub fn set_secret(v: &str) -> Result<(), String> {
    let e = entry("oauth_secret")?;
    if v.is_empty() {
        let _ = e.delete_credential();
        return Ok(());
    }
    e.set_password(v).map_err(|e| format!("Хранилище ОС недоступно: {e}"))
}
