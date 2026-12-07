//! Terjemahan EN -> ID secara offline (MarianMT neural, tanpa internet setelah model diunduh).
//! Model diunduh otomatis oleh rust_bert ke cache lokal pada pemanggilan pertama.
use rust_bert::pipelines::translation::{Language, TranslationModel, TranslationModelBuilder};
use tauri::{AppHandle, Emitter};

/// Jenis model terjemahan yang dapat digunakan secara offline.
pub type OfflineTranslator = TranslationModel;

/// Apakah model terjemahan offline sudah tersedia.
///
/// Catatan: rust_bert menyimpan model di cache internal. Untuk menghindari
/// unduhan tak terduga saat pengecekan, fungsi ini selalu mengembalikan false.
/// Kesiapan sesungguhnya ditentukan setelah pengguna menekan tombol unduh
/// (prepare_offline_translation) yang memuat/mengunduh model.
pub fn is_ready() -> bool {
    false
}

/// Muat model terjemahan offline (akan mengunduh otomatis jika belum ada di cache).
/// Builder akan memilih model Marian EN->ID (lebih kecil & cepat) secara otomatis.
pub fn load() -> Result<OfflineTranslator, String> {
    TranslationModelBuilder::new()
        .with_source_languages([Language::English])
        .with_target_languages([Language::Indonesian])
        .create_model()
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
    store: &std::sync::Mutex<Option<OfflineTranslator>>,
    text: &str,
) -> Result<String, String> {
    let mut guard = store
        .lock()
        .map_err(|_| "Kunci model terjemahan offline rusak".to_string())?;
    if guard.is_none() {
        *guard = Some(load()?);
    }
    translate(guard.as_ref().expect("model baru saja dimuat"), text)
}

/// Perintah Tauri: siapkan (unduh) model terjemahan offline.
/// Mengembalikan Ok ketika model sudah ter-unduh dan siap dipakai.
pub async fn prepare_offline_translation(app: AppHandle) -> Result<(), String> {
    let _ = app.emit("offline_translate_status", "Memulai unduhan model terjemahan...");
    // Muat model di thread blocking (rust_bert bersifat sync/CPU-bound).
    let result = tauri::async_runtime::spawn_blocking(move || {
        let model = load()?;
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
