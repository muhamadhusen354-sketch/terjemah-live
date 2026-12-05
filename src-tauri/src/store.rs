//! Penyimpanan API Key (Windows Credential Manager) dan pengaturan aplikasi.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// Endpoint Groq (kompatibel-OpenAI).
pub const STT_BASE: &str = "https://api.groq.com/openai/v1";
/// Model transkripsi Groq: cepat dan cukup akurat untuk ucapan.
pub const STT_MODEL: &str = "whisper-large-v3-turbo";
/// Model penerjemah Groq: ringan dan cepat, cocok untuk terjemahan langsung.
pub const LLM_MODEL: &str = "llama-3.3-8b-versatile";
/// Nama layanan pada Windows Credential Manager.
const SERVICE: &str = "TerjemahLive";

/// Pengaturan aplikasi yang disimpan di komputer pengguna.
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    /// Sumber suara: "mic" (mikrofon) | "system" (speaker/loopback) | "both".
    pub source: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self { source: "mic".into() }
    }
}

/// Ambil API Key dari Credential Manager (None jika belum diisi).
pub fn key_get(provider: &str) -> Option<String> {
    keyring::Entry::new(SERVICE, provider)
        .ok()?
        .get_password()
        .ok()
        .filter(|k| !k.trim().is_empty())
}

/// Simpan API Key ke Credential Manager (kosong = hapus).
pub fn key_set(provider: &str, key: &str) -> Result<(), String> {
    let e = keyring::Entry::new(SERVICE, provider).map_err(|e| e.to_string())?;
    if key.trim().is_empty() {
        let _ = e.delete_credential();
        return Ok(());
    }
    e.set_password(key.trim()).map_err(|e| e.to_string())
}

fn data_dir(app: &AppHandle) -> PathBuf {
    let d = app.path().app_data_dir().unwrap_or_else(|_| PathBuf::from("."));
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn load_settings(app: &AppHandle) -> Settings {
    std::fs::read_to_string(data_dir(app).join("settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_settings(app: &AppHandle, s: &Settings) -> Result<(), String> {
    let j = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    std::fs::write(data_dir(app).join("settings.json"), j).map_err(|e| e.to_string())
}
