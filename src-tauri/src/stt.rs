//! Transkripsi + terjemahan live: potongan audio -> teks Inggris -> terjemahan Indonesia.
use crate::{audio, llm};
use serde_json::json;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter};

/// Interval pemeriksaan buffer (ms).
const TICK_MS: u64 = 150;
/// Lama hening (ms) yang menandai jeda bicara (diperpendek agar responsif).
const SIL_MS: u32 = 350;
/// Simpan sedikit audio sebelum bicara agar kata pertama tidak terpotong (≈200 ms).
const PREROLL: usize = (audio::RATE as usize) * 2 / 10;
/// Batas maksimal panjang potongan suara (3 detik) agar tidak menunggu kalimat terlalu panjang.
const MAX_SEG: usize = (audio::RATE as usize) * 3;
/// Batas minimal potongan suara (0.8 detik) agar desah nafas/klik mikrofon tidak dikirim.
const MIN_SEG: usize = (audio::RATE as usize) * 8 / 10;
/// Ambang energi (RMS) di bawah ini dianggap hening.
const SILENCE_RMS: f64 = 20.0;

/// Deteksi keheningan sederhana dari energi sinyal.
pub fn is_silent(s: &[i16]) -> bool {
    if s.is_empty() {
        return true;
    }
    let e: f64 = s.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / s.len() as f64;
    e.sqrt() < SILENCE_RMS
}

/// Kirim satu potongan audio ke API transkripsi (kompatibel-OpenAI), bahasa Inggris.
pub async fn transcribe(base: &str, key: &str, model: &str, samples: &[i16]) -> Result<String, String> {
    let bytes = audio::wav_bytes(samples)?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    let url = format!("{base}/audio/transcriptions");
    let mut last_err = String::new();
    for attempt in 0..3u64 {
        let part = reqwest::multipart::Part::bytes(bytes.clone())
            .file_name("audio.wav")
            .mime_str("audio/wav")
            .map_err(|e| e.to_string())?;
        let form = reqwest::multipart::Form::new()
            .part("file", part)
            .text("model", model.to_string())
            .text("language", "en")
            .text("response_format", "text")
            .text("temperature", "0");
        match client.post(&url).bearer_auth(key).multipart(form).send().await {
            Ok(r) if r.status().is_success() => return Ok(r.text().await.map_err(|e| e.to_string())?),
            Ok(r) => {
                let st = r.status();
                last_err = format!(
                    "{st}: {}",
                    r.text().await.unwrap_or_default().chars().take(200).collect::<String>()
                );
                if st.as_u16() != 429 && !st.is_server_error() {
                    return Err(format!("API menolak ({last_err})"));
                }
            }
            Err(e) => last_err = e.to_string(),
        }
        tokio::time::sleep(Duration::from_millis(1500 * (attempt + 1))).await;
    }
    Err(format!("Gagal setelah 3 percobaan: {last_err}"))
}

/// Transkripsi satu kalimat, tampilkan teks Inggris, lalu terjemahkan ke Indonesia secara paralel.
async fn process_segment(
    app: &AppHandle,
    base: &str,
    key: &str,
    stt_model: &str,
    llm_model: &str,
    seg: &[i16],
) {
    let text = match transcribe(base, key, stt_model, seg).await {
        Ok(t) => t,
        Err(e) => {
            let _ = app.emit("error", e);
            return;
        }
    };
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    // Pancarkan teks Inggris seketika
    let _ = app.emit("transcript", json!({ "en": text }));

    // Terjemahkan secara paralel (asinkron) agar TIDAK menahan aliran audio berikutnya!
    let app_clone = app.clone();
    let base_s = base.to_string();
    let key_s = key.to_string();
    let model_s = llm_model.to_string();
    let text_s = text.to_string();

    tauri::async_runtime::spawn(async move {
        match llm::translate(&base_s, &key_s, &model_s, &text_s).await {
            Ok(id) => {
                let id = id.trim();
                if !id.is_empty() {
                    let _ = app_clone.emit("translation", json!({ "id": id }));
                }
            }
            Err(e) => {
                let _ = app_clone.emit("error", e);
            }
        }
    });
}

/// Pekerja latar: mengumpulkan audio dari buffer, memotongnya per kalimat (VAD sederhana),
/// lalu menerjemahkan tiap kalimat dan memancarkan hasilnya ke tampilan.
pub async fn live_loop(
    app: AppHandle,
    base: String,
    key: String,
    stt_model: String,
    llm_model: String,
    buf: Arc<Mutex<Vec<i16>>>,
    stop: Arc<AtomicBool>,
) {
    let mut pending: Vec<i16> = Vec::new();
    let mut preroll: Vec<i16> = Vec::new();
    let mut silence_ms: u32 = 0;

    while !stop.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(TICK_MS)).await;
        let new = {
            let mut g = buf.lock().unwrap();
            std::mem::take(&mut *g)
        };

        if new.is_empty() {
            if !pending.is_empty() {
                silence_ms += TICK_MS as u32;
            }
        } else if is_silent(&new) {
            if pending.is_empty() {
                // Simpan ekor hening sebagai "preroll" agar awalan kata tidak hilang.
                preroll.extend_from_slice(&new);
                if preroll.len() > PREROLL {
                    let cut = preroll.len() - PREROLL;
                    preroll.drain(0..cut);
                }
            } else {
                pending.extend_from_slice(&new);
                silence_ms += TICK_MS as u32;
            }
        } else {
            if pending.is_empty() {
                pending.extend_from_slice(&preroll);
                preroll.clear();
            }
            pending.extend_from_slice(&new);
            silence_ms = 0;
        }

        if !pending.is_empty() && (silence_ms >= SIL_MS || pending.len() >= MAX_SEG) {
            let seg = std::mem::take(&mut pending);
            silence_ms = 0;
            preroll.clear();
            if seg.len() >= MIN_SEG && !is_silent(&seg) {
                process_segment(&app, &base, &key, &stt_model, &llm_model, &seg).await;
            }
        }
    }

    // Sisa terakhir saat dihentikan.
    if !pending.is_empty() && pending.len() >= MIN_SEG && !is_silent(&pending) {
        process_segment(&app, &base, &key, &stt_model, &llm_model, &pending).await;
    }
}
