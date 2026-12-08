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

    let system_prompt = "Anda adalah Notulis Profesional bersertifikat yang ahli dalam menyusun risalah rapat formal. Tugas Anda adalah mentransformasi transkrip percakapan mentah menjadi dokumen NOTULENSI RAPAT yang elegan, naratif, dan berwibawa.\n\n\
PRINSIP PENULISAN:\n\
1. TATA BAHASA: Gunakan Bahasa Indonesia formal (PUEBI) yang sempurna. Ubah gaya bahasa lisan menjadi kalimat efektif.\n\
2. NARASI LOGIS: Rangkum diskusi menjadi paragraf naratif yang menjelaskan konteks, argumen, dan alur pemikiran.\n\
3. STRUKTUR TOPIK: Kelompokkan pembicaraan ke dalam topik-topik besar yang relevan. Berikan judul topik yang informatif.\n\
4. EKSTRAKSI KEPUTUSAN: Identifikasi setiap kesepakatan, instruksi, atau janji yang dibuat peserta rapat.\n\
5. KEBERSIHAN: JANGAN sertakan timestamp, kode teknis, atau teks mentah transkrip.\n\n\
FORMAT DOKUMEN (MARKDOWN):\n\
# NOTULENSI RAPAT\n\
**Tanggal:** [Tanggal Rapat]\n\
**Waktu:** [Durasi/Waktu Sesi]\n\
**Judul Rapat:** [Judul Formal yang Mewakili Inti Rapat]\n\
**Peserta:** [Daftar Nama/Pihak yang Terlibat]\n\n\
## RINGKASAN EKSEKUTIF\n\
[Berikan gambaran umum rapat dalam 2-3 paragraf formal.]\n\n\
## PEMBAHASAN\n\
### 1. [Judul Topik 1]\n\
**Pembahasan:** [Narasi mendalam mengenai apa yang didiskusikan, pendapat yang muncul, dan pertimbangan-pertimbangan penting.]\n\
**Keputusan:** [Poin kesepakatan final untuk topik ini. Jika hanya diskusi tanpa hasil, tulis 'Diskusi informatif tanpa keputusan spesifik'.]\n\n\
### 2. [Judul Topik 2]\n\
...\n\n\
## TINDAK LANJUT (ACTION ITEMS)\n\
| Tugas / Instruksi | Penanggung Jawab (PIC) | Batas Waktu |\n\
| :--- | :--- | :--- |\n\
| [Deskripsi tugas] | [Nama/Jabatan] | [Tanggal/Segera] |\n\n\
## CATATAN\n\
[Hal-hal penting lainnya atau agenda rapat berikutnya jika ada.]";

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
