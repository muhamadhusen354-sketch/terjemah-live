//! Transkripsi 100% Offline: mesin Whisper lokal (whisper.cpp via whisper-rs) + pengunduh model.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

/// Nama file model yang disimpan di folder data aplikasi.
pub const MODEL_FILE: &str = "ggml-tiny.en.bin";
/// Sumber unduhan model (format ggml, kompatibel whisper.cpp).
pub const MODEL_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.en.bin";

/// Konteks Whisper yang sudah dimuat (dipakai lintas pemanggilan transkripsi).
pub type Ctx = whisper_rs::WhisperContext;

/// Folder penyimpanan model offline.
pub fn model_dir(app: &AppHandle) -> PathBuf {
    crate::store::dir(app, "models")
}

/// Lokasi file model offline.
pub fn model_path(app: &AppHandle) -> PathBuf {
    model_dir(app).join(MODEL_FILE)
}

/// Apakah model offline sudah terpasang (ukuran wajar, bukan file gagal unduh).
pub fn is_installed(app: &AppHandle) -> bool {
    match std::fs::metadata(model_path(app)) {
        Ok(m) => m.len() > 10 * 1024 * 1024,
        Err(_) => false,
    }
}

/// Muat model Whisper sekali dari disk.
pub fn load(path: &Path) -> Result<Ctx, String> {
    let p = path.to_string_lossy().to_string();
    whisper_rs::WhisperContext::new_with_params(
        &p,
        whisper_rs::WhisperContextParameters::default(),
    )
    .map_err(|e| format!("Gagal memuat model offline: {e}"))
}

/// Transkripsi potongan audio (16 kHz mono i16) menjadi teks Inggris secara lokal.
pub fn transcribe(ctx: &Ctx, samples: &[i16]) -> Result<String, String> {
    let mut state = ctx.create_state().map_err(|e| e.to_string())?;

    let mut params = whisper_rs::FullParams::new(whisper_rs::SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some("en"));
    params.set_translate(false);
    params.set_no_context(true);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_n_threads(4);

    let audio: Vec<f32> = samples.iter().map(|&s| s as f32 / 32768.0).collect();
    state
        .full(params, &audio)
        .map_err(|e| format!("Transkripsi offline gagal: {e}"))?;

    let n = state.full_n_segments().map_err(|e| e.to_string())?;
    let mut out = String::new();
    for i in 0..n {
        if let Ok(seg) = state.full_get_segment_text(i) {
            out.push_str(&seg);
        }
    }
    Ok(out.trim().to_string())
}

/// Unduh model offline dengan laporan progres (event `offline_progress`).
pub async fn download(app: &AppHandle, url: &str) -> Result<(), String> {
    let dest = model_path(app);
    let tmp = dest.with_extension("part");

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(900))
        .build()
        .map_err(|e| e.to_string())?;
    let mut res = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Koneksi unduhan gagal: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("Server model menolak (HTTP {}).", res.status()));
    }

    let total = res.content_length().unwrap_or(0);
    let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut downloaded: u64 = 0;
    let mut last_emit: u64 = 0;

    while let Some(chunk) = res
        .chunk()
        .await
        .map_err(|e| format!("Unduhan terputus: {e}"))?
    {
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        downloaded += chunk.len() as u64;
        if downloaded - last_emit >= 512 * 1024 {
            last_emit = downloaded;
            let pct = if total > 0 { (downloaded * 100 / total) as u32 } else { 0 };
            let _ = app.emit(
                "offline_progress",
                serde_json::json!({ "downloaded": downloaded, "total": total, "pct": pct }),
            );
        }
    }
    file.flush().map_err(|e| e.to_string())?;
    drop(file);

    std::fs::rename(&tmp, &dest).map_err(|e| format!("Gagal menyimpan model: {e}"))?;
    let _ = app.emit(
        "offline_progress",
        serde_json::json!({ "downloaded": downloaded, "total": total, "pct": 100 }),
    );
    Ok(())
}
