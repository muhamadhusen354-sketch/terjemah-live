//! Mesin Terjemahan Cepat Instan (Google Translate NMT) & Ringkasan Notulensi AI.
use reqwest::Client;
use serde_json::Value;

/// Menerjemahkan teks Inggris ke Bahasa Indonesia secara instan (latensi ~50-80ms).
/// Menggunakan Google Neural Machine Translation gratis tanpa API key dan tanpa batasan LLM.
pub async fn translate_fast(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(String::new());
    }

    let url = "https://translate.googleapis.com/translate_a/single";
    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .build()
        .map_err(|e| e.to_string())?;

    let res = client
        .get(url)
        .query(&[
            ("client", "gtx"),
            ("sl", "en"),
            ("tl", "id"),
            ("dt", "t"),
            ("q", text),
        ])
        .header("User-Agent", "Mozilla/5.0")
        .send()
        .await
        .map_err(|e| format!("Gagal memanggil terjemahan instan: {e}"))?;

    if !res.status().is_success() {
        return Err(format!("Google Translate HTTP error {}", res.status()));
    }

    let val: Value = res
        .json()
        .await
        .map_err(|e| format!("Format respon terjemahan salah: {e}"))?;

    // Struktur respon: [[["hasil terjemahan", "teks asli", ...]], ...]
    let mut out = String::new();
    if let Some(sentences) = val.get(0).and_then(|v| v.as_array()) {
        for s in sentences {
            if let Some(part) = s.get(0).and_then(|v| v.as_str()) {
                out.push_str(part);
            }
        }
    }

    if out.trim().is_empty() {
        Err("Hasil terjemahan kosong.".into())
    } else {
        Ok(out)
    }
}

/// Menghasilkan Ringkasan Notulensi Rapi dalam Bahasa Indonesia menggunakan OpenAI-compatible LLM.
pub async fn generate_summary(
    base: &str,
    key: &str,
    model: &str,
    en_transcript: &str,
    id_transcript: &str,
) -> Result<String, String> {
    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;

    let url = format!("{}/chat/completions", base.trim_end_matches('/'));

    let system_prompt = "Anda adalah asisten notulis rapat profesional. \
Tugas Anda adalah merangkum percakapan/meeting bahasa Inggris dan terjemahan Indonesia berikut menjadi dokumen Notulensi Rapat yang rapi, profesional, dan berstruktur dalam Bahasa Indonesia.\n\n\
Format dokumen WAJIB Markdown rapi dengan struktur:\n\
# NOTULENSI RAPAT / RINGKASAN DISKUSI\n\
## Ringkasan Eksekutif\n\
(Tulis 2-3 paragraf ringkas inti pembicaraan)\n\n\
## Poin-Poin Utama Pembahasan\n\
- (Gunakan bullet point detail dan jelas)\n\n\
## Keputusan & Tindak Lanjut (Action Items)\n\
- (Rincian tugas atau kesepakatan penting jika ada)\n\n\
Gunakan bahasa Indonesia baku yang formal, jelas, dan mudah dipahami.";

    let user_content = format!(
        "Berikut transkrip percakapan:\n\n=== BAHASA INGGRIS ===\n{}\n\n=== TERJEMAHAN INDONESIA ===\n{}",
        en_transcript, id_transcript
    );

    let body = serde_json::json!({
        "model": model,
        "temperature": 0.3,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_content }
        ]
    });

    let res = client
        .post(&url)
        .header("Authorization", format!("Bearer {}", key.trim()))
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Koneksi ke API Ringkasan gagal: {e}"))?;

    let status = res.status();
    let text = res
        .text()
        .await
        .unwrap_or_else(|_| "Gagal membaca balasan".into());

    if !status.is_success() {
        return Err(format!("API Ringkasan menolak ({status}): {text}"));
    }

    let val: Value = serde_json::from_str(&text)
        .map_err(|_| format!("Format balasan API Ringkasan tidak valid: {text}"))?;

    let content = val["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| "Isi respon ringkasan kosong.".to_string())?;

    Ok(content.to_string())
}
