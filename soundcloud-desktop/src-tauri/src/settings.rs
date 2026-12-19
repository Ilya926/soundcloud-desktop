use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub volume: f32,
    pub eq: [f32; 3],
    pub discord_app_id: String,
    pub notifications: bool,
    pub close_to_tray: bool,
    pub cache_mb: u64,
    pub oauth_client_id: String,
    pub oauth_port: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            volume: 0.8,
            eq: [0.0; 3],
            discord_app_id: String::new(),
            notifications: false,
            close_to_tray: false,
            cache_mb: 500,
            oauth_client_id: String::new(),
            oauth_port: 17653,
        }
    }
}

pub fn load(dir: &Path) -> Settings {
    fs::read_to_string(dir.join("settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(dir: &Path, s: &Settings) {
    if let Ok(txt) = serde_json::to_string_pretty(s) {
        let _ = fs::write(dir.join("settings.json"), txt);
    }
}
