//! Transkripsi audio live Multi-Provider (Groq, Deepgram, Gemini, OpenAI, Custom) -> Terjemahan Instan Indonesia (Google NMT) + fallback offline.
use crate::{audio, llm, offline_translate};
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter};

/// Tipe model terjemahan offline yang dimuat sekali (lazy) saat internet tidak tersedia.
type OfflineTranslator = Arc<Mutex<Option<Arc<offline_translate::OfflineTranslator>>>>;

/// Interval pemeriksaan buffer (ms) — lebih kecil = potongan lebih cepat dikirim.
const TICK_MS: u64 = 120;
/// Lama hening (ms) yang menandai jeda bicara (responsif/mengurangi jeda).
const SIL_MS: u32 = 280;
/// Simpan sedikit audio sebelum bicara agar kata pertama tidak terpotong (≈200 ms).
const PREROLL: usize = (audio::RATE as usize) * 2 / 10;
/// Batas maksimal panjang potongan suara (2.5 detik) agar tidak menunggu kalimat terlalu panjang.
const MAX_SEG: usize = (audio::RATE as usize) * 5 / 2;
/// Batas minimal potongan suara (0.7 detik) agar desah nafas/klik mikrofon tidak dikirim.
const MIN_SEG: usize = (audio::RATE as usize) * 7 / 10;
/// Ambang energi (RMS) di bawah ini dianggap hening (dinaikkan untuk mencegah halusinasi).
const SILENCE_RMS: f64 = 40.0;

/// Frasa khas yang sering dikarang model Whisper saat hening/derau (bukan ucapan nyata).
const HALLUCINATIONS: &[&str] = &[
    "thank you", "thank you very much", "thanks for watching", "thank you for watching",
    "please subscribe", "subscribe", "like and subscribe", "please like and subscribe",
    "subtitles by", "subtitle by amara", "amara org", "amara", "www", "http", "https",
    "the end", "music", "applause", "laughter", "you", "bye", "bye bye",
];

/// Deteksi keheningan sederhana dari energi sinyal.
pub fn is_silent(s: &[i16]) -> bool {
    if s.is_empty() {
        return true;
    }
    let e: f64 = s.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / s.len() as f64;
    e.sqrt() < SILENCE_RMS
}

/// Deteksi teks hasil transkripsi yang merupakan halusinasi (bukan ucapan sebenarnya).
fn is_hallucination(text: &str) -> bool {
    let norm: String = text
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let t = norm.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= 2 {
        return true;
    }
    HALLUCINATIONS.iter().any(|h| t == *h)
}

/// Transkripsi via Deepgram API (Nova-2 model, hemat ~Rp 65/menit).
pub async fn transcribe_deepgram(key: &str, samples: &[i16]) -> Result<String, String> {
    let bytes = audio::wav_bytes(samples)?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;

    let url = "https://api.deepgram.com/v1/listen?model=nova-2&language=en&smart_format=true";
    let res = client
        .post(url)
        .header("Authorization", format!("Token {}", key.trim()))
        .header("Content-Type", "audio/wav")
        .body(bytes)
        .send()
        .await
        .map_err(|e| format!("Koneksi Deepgram gagal: {e}"))?;

    if !res.status().is_success() {
        let err_txt = res.text().await.unwrap_or_default();
        return Err(format!("Deepgram Error: {err_txt}"));
    }

    let val: Value = res
        .json()
        .await
        .map_err(|e| format!("Format JSON Deepgram tidak valid: {e}"))?;

    let transcript = val["results"]["channels"][0]["alternatives"][0]["transcript"]
        .as_str()
        .unwrap_or_default();

    Ok(transcript.to_string())
}

/// Transkripsi via Google Gemini 2.0 Flash (Multimodal Audio).
pub async fn transcribe_gemini(key: &str, samples: &[i16]) -> Result<String, String> {
    use base64::Engine;
    let bytes = audio::wav_bytes(samples)?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;

    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.0-flash:generateContent?key={}",
        key.trim()
    );

    let body = json!({
        "contents": [{
            "parts": [
                {
                    "text": "Transcribe the English speech in this audio exactly. Output ONLY the raw transcript in English. No explanations, no notes."
                },
                {
                    "inline_data": {
                        "mime_type": "audio/wav",
                        "data": b64
                    }
                }
            ]
        }],
        "generationConfig": {
            "temperature": 0.0,
            "maxOutputTokens": 300
        }
    });

    let res = client
        .post(&url)
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Koneksi Gemini gagal: {e}"))?;

    if !res.status().is_success() {
        let err_txt = res.text().await.unwrap_or_default();
        return Err(format!("Gemini Error: {err_txt}"));
    }

    let val: Value = res
        .json()
        .await
        .map_err(|e| format!("Format JSON Gemini tidak valid: {e}"))?;

    let text = val["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .trim();

    Ok(text.to_string())
}

/// Kirim potongan audio ke API transkripsi standar kompatibel OpenAI (Groq / OpenAI / Custom).
pub async fn transcribe_openai_compatible(
    base: &str,
    key: &str,
    model: &str,
    samples: &[i16],
) -> Result<String, String> {
    let bytes = audio::wav_bytes(samples)?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|e| e.to_string())?;
    let url = format!("{}/audio/transcriptions", base.trim_end_matches('/'));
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

        let req = if key.trim().is_empty() {
            client.post(&url).multipart(form)
        } else {
            client.post(&url).bearer_auth(key).multipart(form)
        };

        match req.send().await {
            Ok(r) if r.status().is_success() => {
                return Ok(r.text().await.map_err(|e| e.to_string())?)
            }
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
        tokio::time::sleep(Duration::from_millis(1200 * (attempt + 1))).await;
    }
    Err(format!("Gagal setelah 3 percobaan: {last_err}"))
}

/// Dispatcher Multi-Provider
pub async fn transcribe(
    provider: &str,
    base: &str,
    key: &str,
    model: &str,
    samples: &[i16],
) -> Result<String, String> {
    match provider {
        "deepgram" => transcribe_deepgram(key, samples).await,
        "gemini" => transcribe_gemini(key, samples).await,
        _ => transcribe_openai_compatible(base, key, model, samples).await,
    }
}

/// Transkripsi satu kalimat, kirim event teks Inggris, lalu jalankan terjemahan ke Bahasa Indonesia.
/// Terjemahan bersifat hybrid: Google Translate online dulu; jika gagal (tanpa internet),
/// otomatis jatuh ke model terjemahan neural offline (Marian/M2M100).
async fn process_segment(
    app: &AppHandle,
    provider: &str,
    base: &str,
    key: &str,
    stt_model: &str,
    offline_ctx: Option<&crate::offline::Ctx>,
    offline_translator: &OfflineTranslator,
    seg: &[i16],
) {
    let result = if provider == "offline" {
        match offline_ctx {
            Some(ctx) => crate::offline::transcribe(ctx, seg),
            None => Err("Model offline belum siap digunakan.".to_string()),
        }
    } else {
        transcribe(provider, base, key, stt_model, seg).await
    };
    let text = match result {
        Ok(t) => t,
        Err(e) => {
            let _ = app.emit("stt_error", &e);
            let _ = app.emit("error", &e);
            return;
        }
    };
    let text = text.trim();
    // Abaikan hasil kosong atau frasa halusinasi (teks "hantu" saat hening/derau).
    if text.is_empty() || is_hallucination(text) {
        return;
    }

    // Pancarkan teks Inggris seketika (string murni agar kompatibel langsung dengan frontend)
    let _ = app.emit("transcript", text);

    // Terjemahan hybrid: online Google Translate -> offline neural fallback.
    let app_clone = app.clone();
    let text_s = text.to_string();
    let translator = offline_translator.clone();

    tauri::async_runtime::spawn(async move {
        let id = translate_hybrid(&app_clone, &translator, &text_s).await;
        match id {
            Ok(id) => {
                let id = id.trim();
                if !id.is_empty() {
                    let _ = app_clone.emit("translation", id);
                }
            }
            Err(e) => {
                let _ = app_clone.emit("error", &e);
                let _ = app_clone.emit("stt_error", &e);
            }
        }
    });
}

/// Terjemahan hybrid: coba Google Translate (online) terlebih dahulu,
/// jika gagal (offline/error), gunakan model neural offline yang dimuat sekali (lazy).
async fn translate_hybrid(
    app: &AppHandle,
    offline_translator: &OfflineTranslator,
    text: &str,
) -> Result<String, String> {
    // 1) Coba terjemahan online (Google NMT, cepat, tanpa API key).
    if let Ok(id) = llm::translate_fast(text).await {
        return Ok(id);
    }

    // 2) Jatuh ke terjemahan offline (MarianMT). Muat model sekali saja.
    // Penting: kunci (Mutex) TIDAK boleh ditahan melewati `.await` agar future tetap `Send`.
    let needs_load = offline_translator.lock().unwrap().is_none();
    if needs_load {
        let _ = app.emit(
            "info",
            "Internet tidak tersedia. Beralih ke terjemahan offline...",
        );
        let model = tauri::async_runtime::spawn_blocking(offline_translate::load)
            .await
            .map_err(|e| format!("Gagal memuat model offline: {e}"))??;
        *offline_translator.lock().unwrap() = Some(Arc::new(model));
    }
    // Clone Arc (murah) agar bisa dipindah ke thread blocking tanpa lifetime issue.
    let model_arc = offline_translator
        .lock()
        .unwrap()
        .as_ref()
        .expect("model offline seharusnya sudah dimuat")
        .clone();
    let text = text.to_string();
    // Inferensi neural bersifat CPU-bound, jalankan di thread blocking.
    let result = tauri::async_runtime::spawn_blocking(move || offline_translate::translate(&model_arc, &text))
        .await
        .map_err(|e| format!("Terjemahan offline error: {e}"))?;
    result
}

/// Loop pekerja latar audio
pub async fn live_loop(
    app: AppHandle,
    provider: String,
    base: String,
    key: String,
    stt_model: String,
    buf: Arc<Mutex<Vec<i16>>>,
    stop: Arc<AtomicBool>,
    offline_model: Option<std::path::PathBuf>,
) {
    // Muat model Whisper lokal sekali saja (mode 100% offline).
    let offline_ctx = match offline_model.as_ref() {
        Some(p) => match crate::offline::load(p) {
            Ok(c) => Some(c),
            Err(e) => {
                let _ = app.emit("stt_error", &e);
                let _ = app.emit("error", &e);
                return;
            }
        },
        None => None,
    };

    // Model terjemahan offline dimuat secara lazy (hanya jika internet tidak tersedia).
    let offline_translator: OfflineTranslator = Arc::new(Mutex::new(None));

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
                process_segment(&app, &provider, &base, &key, &stt_model, offline_ctx.as_ref(), &offline_translator, &seg).await;
            }
        }
    }

    // Sisa terakhir saat dihentikan.
    if !pending.is_empty() && pending.len() >= MIN_SEG && !is_silent(&pending) {
        process_segment(&app, &provider, &base, &key, &stt_model, offline_ctx.as_ref(), &offline_translator, &pending).await;
    }
}
