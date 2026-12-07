//! Terjemahan EN -> ID secara offline memakai MarianMT "opus-mt-en-id" (~300 MB).
//!
//! Berbeda dari versi sebelumnya yang memakai M2M100 (~1,7 GB), model ini jauh lebih
//! kecil & cepat. Model diunduh sekali oleh aplikasi (dengan progres) ke folder data
//! pengguna, lalu dimuat dari berkas lokal saat dibutuhkan.
//!
//! Catatan teknis: rust-bert hanya dapat memuat bobot dalam format TorchScript
//! (`rust_model.ot`). Model `Helsinki-NLP/opus-mt-en-id` di HuggingFace hanya
//! menyediakan `pytorch_model.bin`, sehingga berkas `.ot` dihasilkan sekali lewat
//! skrip resmi rust-bert (lihat `.github/workflows/convert-model.yml`) lalu diunggah
//! sebagai aset GitHub Release yang diunduh oleh aplikasi.
use rust_bert::pipelines::common::{ModelResource, ModelType};
use rust_bert::pipelines::translation::{Language, TranslationConfig, TranslationModel};
use rust_bert::resources::LocalResource;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

use crate::store;

/// Jenis model terjemahan yang dapat digunakan secara offline.
pub type OfflineTranslator = TranslationModel;

/// Nama folder penyimpanan model terjemahan di folder data aplikasi.
const MODEL_DIR: &str = "marian_en_id";
/// Berkas bobot TorchScript (unduhan utama, ~300 MB).
pub const WEIGHTS_FILE: &str = "rust_model.ot";
/// Konfigurasi arsitektur Marian.
const CONFIG_FILE: &str = "config.json";
/// Kosakata tokenizer.
const VOCAB_FILE: &str = "vocab.json";
/// Model SentencePiece sumber (tokenizer Marian).
const SPM_FILE: &str = "source.spm";

/// Ukuran minimum berkas bobot yang dianggap valid (menolak unduhan yang gagal).
const WEIGHTS_MIN_BYTES: u64 = 100 * 1024 * 1024;

/// Pangkalan URL aset model (diunggah ke GitHub Release repo ini oleh
/// `.github/workflows/convert-model.yml`). Tag rilis harus sama dengan workflow tsb.
const RELEASE_BASE: &str =
    "https://github.com/muhamadhusen354-sketch/terjemah-live/releases/download/model-en-id-v1";

/// Folder penyimpanan model terjemahan offline.
pub fn model_dir(app: &AppHandle) -> PathBuf {
    store::dir(app, "models").join(MODEL_DIR)
}

/// Lokasi berkas bobot model.
fn weights_path(app: &AppHandle) -> PathBuf {
    model_dir(app).join(WEIGHTS_FILE)
}

/// Apakah model terjemahan offline sudah terpasang di disk.
pub fn is_installed(app: &AppHandle) -> bool {
    match std::fs::metadata(weights_path(app)) {
        Ok(m) => m.len() > WEIGHTS_MIN_BYTES,
        Err(_) => false,
    }
}

/// Apakah model terjemahan offline siap dipakai (berkasnya sudah ada di disk).
///
/// Catatan: model tidak dimuat ke memori saat pengecekan; pemuatan sesungguhnya
/// terjadi saat pengguna menekan tombol unduh atau saat fallback pertama dipakai.
pub fn is_ready(app: &AppHandle) -> bool {
    is_installed(app)
}

/// Muat model terjemahan offline dari berkas lokal.
pub fn load(app: &AppHandle) -> Result<OfflineTranslator, String> {
    if !is_installed(app) {
        return Err("Model terjemahan offline belum diunduh.".to_string());
    }
    let dir = model_dir(app);
    let local = |file: &str| LocalResource {
        local_path: dir.join(file),
    };

    let config = TranslationConfig::new(
        ModelType::Marian,
        ModelResource::Torch(Box::new(local(WEIGHTS_FILE))),
        local(CONFIG_FILE),
        local(VOCAB_FILE),
        Some(local(SPM_FILE)),
        [Language::English],
        [Language::Indonesian],
        tch::Device::Cpu,
    );

    TranslationModel::new(config)
        .map_err(|e| format!("Gagal memuat model terjemahan offline: {e}"))
}

/// Terjemahkan satu kalimat Inggris -> Indonesia secara offline.
pub fn translate(model: &OfflineTranslator, text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(String::new());
    }
    let output = model
        .translate(&[text], None, Language::Indonesian)
        .map_err(|e| format!("Terjemahan offline gagal: {e}"))?;
    output
        .into_iter()
        .next()
        .map(|s| s.trim().to_string())
        .ok_or_else(|| "Hasil terjemahan offline kosong".to_string())
}

/// Muat model (bila belum ada) lalu terjemahkan, seluruhnya sambil memegang kunci.
/// WAJIB dipanggil dari thread blocking: `MutexGuard` tidak boleh melewati `.await`,
/// dan `MutexGuard` juga tidak `Send`.
pub fn translate_with_store(
    app: &AppHandle,
    store: &std::sync::Mutex<Option<OfflineTranslator>>,
    text: &str,
) -> Result<String, String> {
    let mut guard = store
        .lock()
        .map_err(|_| "Kunci model terjemahan offline rusak".to_string())?;
    if guard.is_none() {
        *guard = Some(load(app)?);
    }
    translate(guard.as_ref().expect("model baru saja dimuat"), text)
}

/// Unduh satu berkas ke `dest` dengan laporan progres teks (event `offline_translate_status`).
async fn fetch_to(app: &AppHandle, url: &str, dest: &Path, label: &str) -> Result<(), String> {
    let tmp = dest.with_extension("part");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(1800))
        .build()
        .map_err(|e| e.to_string())?;
    let mut res = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Koneksi unduhan {label} gagal: {e}"))?;
    if !res.status().is_success() {
        return Err(format!(
            "Server model {label} menolak (HTTP {}).",
            res.status()
        ));
    }

    let total = res.content_length().unwrap_or(0);
    let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut downloaded: u64 = 0;
    let mut last_pct: u64 = 0;
    let _ = app.emit("offline_translate_status", format!("Mengunduh {label}..."));

    while let Some(chunk) = res
        .chunk()
        .await
        .map_err(|e| format!("Unduhan {label} terputus: {e}"))?
    {
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        downloaded += chunk.len() as u64;
        if total > 0 {
            let pct = downloaded * 100 / total;
            if pct >= last_pct + 2 || pct == 100 {
                last_pct = pct;
                let _ = app.emit(
                    "offline_translate_status",
                    format!("Mengunduh {label}... {pct}%"),
                );
            }
        }
    }
    file.flush().map_err(|e| e.to_string())?;
    drop(file);

    std::fs::rename(&tmp, dest).map_err(|e| format!("Gagal menyimpan {label}: {e}"))?;
    Ok(())
}

/// Unduh seluruh berkas model bila belum ada (berkas kecil lebih dulu, lalu bobot besar).
async fn download_all(app: &AppHandle) -> Result<(), String> {
    let dir = model_dir(app);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for (file, label) in [
        (CONFIG_FILE, "konfigurasi"),
        (VOCAB_FILE, "kosakata"),
        (SPM_FILE, "tokenizer"),
        (WEIGHTS_FILE, "bobot model (~300 MB)"),
    ] {
        let dest = dir.join(file);
        if dest.exists() {
            continue;
        }
        let url = format!("{RELEASE_BASE}/{file}");
        fetch_to(app, &url, &dest, label).await?;
    }
    Ok(())
}

/// Perintah Tauri: siapkan (unduh) model terjemahan offline.
/// Mengembalikan Ok ketika model sudah ter-unduh dan siap dipakai.
pub async fn prepare_offline_translation(app: AppHandle) -> Result<(), String> {
    let _ = app.emit("offline_translate_status", "Memeriksa model terjemahan...");
    download_all(&app).await?;

    let _ = app.emit(
        "offline_translate_status",
        "Memuat model terjemahan (mohon tunggu)...",
    );
    // Muat model di thread blocking (rust_bert bersifat sync/CPU-bound).
    let app_load = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let model = load(&app_load)?;
        // Tes cepat agar model benar-benar termuat.
        let _ = translate(&model, "hello world")?;
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("Gagal menyiapkan model: {e}"))?;

    if result.is_ok() {
        let _ = app.emit("offline_translate_status", "Model terjemahan offline siap.");
    }
    result
}
