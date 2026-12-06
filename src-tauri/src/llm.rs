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

    let system_prompt = "Anda adalah notulis rapat profesional yang ahli dalam Bahasa Indonesia baku dan formal. \
Tugas utama Anda: mengubah transkrip percakapan (bahasa Inggris beserta terjemahan Indonesia) menjadi DOKUMEN NOTULENSI RAPAT FORMAL yang rapi, lengkap, dan siap diedarkan kepada peserta rapat.\n\n\
ATURAN WAJIB (jangan dilanggar):\n\
1. Gunakan Bahasa Indonesia baku, formal, dan jelas (bukan bahasa percakapan sehari-hari).\n\
2. JANGAN menampilkan timestamp, kode, atau transkrip mentah apa pun.\n\
3. Kelompokkan kalimat-kalimat yang saling berkaitan menjadi SATU topik pembahasan utuh. Dilarang membuat poin hanya satu kalimat.\n\
4. Setiap topik pembahasan WAJIB memiliki: judul topik, pembahasan naratif, dan kesimpulan/keputusan.\n\
5. Jika ada nama orang, tugas, atau tenggat waktu yang disebutkan, cantumkan secara eksplisit.\n\
6. Judul rapat diambil dari inti topik pembicaraan (jika tidak jelas, buat judul yang mewakili isi).\n\n\
FORMAT MARKDOWN WAJIB:\n\
# NOTULENSI RAPAT\n\
**Tanggal:** [tanggal hari ini, format lengkap]\n\
**Waktu:** [perkiraan durasi/waktu, atau \"Sesi Diskusi\"]\n\
**Judul Rapat:** [judul yang mewakili inti pembahasan]\n\
**Peserta:** [sebutkan nama jika ada yang disebutkan; jika tidak, tulis \"Peserta rapat\"]\n\n\
## Ringkasan Eksekutif\n\
[2-3 paragraf yang merangkum inti seluruh rapat secara menyeluruh]\n\n\
## Daftar Pembahasan\n\
### 1. [Judul Topik Pembahasan 1]\n\
**Pembahasan:** [paragraf naratif yang menjelaskan apa yang dibahas, argumentasi, dan konteks]\n\
**Keputusan:** [kesimpulan/kesepakatan dari topik ini; jika tidak ada, tulis \"Tidak ada keputusan khusus\"]\n\n\
### 2. [Judul Topik Pembahasan 2]\n\
...\n\n\
## Tindak Lanjut (Action Items)\n\
- [tugas] — PIC: [siapa jika disebut] — Batas waktu: [jika ada]\n\
...\n\n\
## Catatan\n\
[catatan tambahan yang relevan]";

    let user_content = format!(
        "Berikut transkrip percakapan rapat:\n\n=== BAHASA INGGRIS ===\n{}\n\n=== TERJEMAHAN INDONESIA ===\n{}",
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
