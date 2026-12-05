//! Penyimpanan API Key (Windows Credential Manager) dan konstanta penyedia layanan.

/// Endpoint Groq (kompatibel-OpenAI).
pub const STT_BASE: &str = "https://api.groq.com/openai/v1";
/// Model transkripsi Groq: cepat dan cukup akurat untuk ucapan.
pub const STT_MODEL: &str = "whisper-large-v3-turbo";
/// Nama layanan pada Windows Credential Manager.
const SERVICE: &str = "TerjemahLive";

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
