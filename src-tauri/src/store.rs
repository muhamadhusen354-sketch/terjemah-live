//! Penyimpanan pengaturan, API keys, lisensi perangkat, dan riwayat.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager};

const SERVICE: &str = "TerjemahLive";

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    /// Sumber suara: "mic" | "system" | "both"
    pub source: String,
    /// Provider Audio STT: "groq" | "openai" | "custom"
    pub stt_provider: String,
    /// Base URL custom jika stt_provider == "custom"
    pub custom_base_url: String,
    /// Model custom jika stt_provider == "custom"
    pub custom_stt_model: String,
    /// Provider ringkasan AI: "groq" | "custom"
    pub summary_provider: String,
    /// Custom LLM Model untuk ringkasan
    pub custom_llm_model: String,
    /// Jendela selalu di depan
    pub always_on_top: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            source: "system".into(),
            stt_provider: "groq".into(),
            custom_base_url: "".into(),
            custom_stt_model: "whisper-1".into(),
            summary_provider: "groq".into(),
            custom_llm_model: "gpt-4o-mini".into(),
            always_on_top: false,
        }
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn now_s() -> u64 {
    now_ms() / 1000
}

pub fn dir(app: &AppHandle, sub: &str) -> PathBuf {
    let d = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(sub);
    let _ = fs::create_dir_all(&d);
    d
}

pub fn load_settings(app: &AppHandle) -> Settings {
    fs::read_to_string(dir(app, "").join("settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_settings(app: &AppHandle, s: &Settings) -> Result<(), String> {
    let j = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    fs::write(dir(app, "").join("settings.json"), j).map_err(|e| e.to_string())
}

pub fn update_settings(app: &AppHandle, patch: serde_json::Value) -> Result<Settings, String> {
    let mut current = load_settings(app);
    if let Some(obj) = patch.as_object() {
        if let Some(s) = obj.get("source").and_then(|v| v.as_str()) {
            if !s.is_empty() {
                current.source = s.to_string();
            }
        }
        if let Some(p) = obj.get("stt_provider").or_else(|| obj.get("provider")).and_then(|v| v.as_str()) {
            if !p.is_empty() {
                current.stt_provider = p.to_string();
            }
        }
        if let Some(u) = obj.get("custom_base_url").and_then(|v| v.as_str()) {
            current.custom_base_url = u.to_string();
        }
        if let Some(m) = obj.get("custom_stt_model").and_then(|v| v.as_str()) {
            current.custom_stt_model = m.to_string();
        }
        if let Some(sp) = obj.get("summary_provider").and_then(|v| v.as_str()) {
            current.summary_provider = sp.to_string();
        }
        if let Some(lm) = obj.get("custom_llm_model").and_then(|v| v.as_str()) {
            current.custom_llm_model = lm.to_string();
        }
        if let Some(v) = obj.get("always_on_top").and_then(|v| v.as_bool()) {
            current.always_on_top = v;
        }
    }
    save_settings(app, &current)?;
    Ok(current)
}

// ---- API Key: Windows Credential Manager ----
pub fn key_get(provider: &str) -> Option<String> {
    keyring::Entry::new(SERVICE, provider)
        .ok()?
        .get_password()
        .ok()
        .filter(|k| !k.trim().is_empty())
}

pub fn key_set(provider: &str, key: &str) -> Result<(), String> {
    let e = keyring::Entry::new(SERVICE, provider).map_err(|e| e.to_string())?;
    if key.trim().is_empty() {
        let _ = e.delete_credential();
        return Ok(());
    }
    e.set_password(key.trim()).map_err(|e| e.to_string())
}

// ---- Lisensi & Trial 7 Hari ----
#[derive(Serialize, Deserialize, Default)]
pub struct LicFile {
    pub first_run: u64,
    pub key: String,
}

pub fn lic_load(app: &AppHandle) -> LicFile {
    let p = dir(app, "").join("lisensi.json");
    let mut l: LicFile = fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if l.first_run == 0 {
        l.first_run = now_s();
        lic_save(app, &l);
    }
    l
}

pub fn lic_save(app: &AppHandle, l: &LicFile) {
    if let Ok(j) = serde_json::to_string(l) {
        let _ = fs::write(dir(app, "").join("lisensi.json"), j);
    }
}
