//! Terjemahan Inggris -> Indonesia lewat API kompatibel-OpenAI (Groq).
use serde_json::json;
use std::time::Duration;

/// Terjemahkan teks Inggris ke Bahasa Indonesia yang natural.
pub async fn translate(base: &str, key: &str, model: &str, text: &str) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let body = json!({
        "model": model,
        "temperature": 0.1,
        "max_tokens": 128,
        "messages": [
            { "role": "system", "content": "You are a real-time subtitle translator. Translate English speech subtitles to natural Indonesian immediately. Output ONLY the Indonesian translation, nothing else." },
            { "role": "user", "content": text }
        ]
    });
    let r = client
        .post(format!("{base}/chat/completions"))
        .bearer_auth(key)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Gagal terhubung: {e}"))?;
    let st = r.status();
    let v: serde_json::Value = r.json().await.map_err(|e| e.to_string())?;
    if !st.is_success() {
        let msg = v["error"]["message"].as_str().unwrap_or("kesalahan tidak diketahui");
        return Err(format!("API terjemah menolak ({st}): {msg}"));
    }
    v["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.trim().to_string())
        .ok_or_else(|| "Respons terjemahan kosong.".into())
}
