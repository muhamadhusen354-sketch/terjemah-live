#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Sumber suara (Speaker Loopback / Mikrofon) -> STT (Groq/Deepgram/Gemini/OpenAI/Custom) -> Terjemahan Instan Indonesia (Google NMT) -> Ringkasan Notulensi AI (.docx & .txt).

mod audio;
mod docx;
mod license;
mod llm;
mod offline;
mod offline_translate;
mod store;
mod stt;

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use tauri::{AppHandle, State, Window};
use tauri_plugin_dialog::DialogExt;

pub struct AppState {
    running: AtomicBool,
    capture: Mutex<Option<audio::LiveCapture>>,
}

// ---- API Keys (Groq, Deepgram, Gemini, OpenAI, Custom) ----

#[tauri::command]
fn save_api_key(provider: String, key: String) -> Result<(), String> {
    store::key_set(&provider, &key)
}

#[tauri::command]
fn get_api_key(provider: String) -> Option<String> {
    store::key_get(&provider)
}

#[tauri::command]
fn has_api_key(provider: String) -> bool {
    store::key_get(&provider).is_some()
}

// ---- Pengaturan ----

#[tauri::command]
fn get_settings(app: AppHandle) -> store::Settings {
    store::load_settings(&app)
}

#[tauri::command]
fn save_settings(app: AppHandle, settings: serde_json::Value) -> Result<store::Settings, String> {
    // Gabungkan perubahan parsial ke pengaturan yang ada (tidak menimpa field lain).
    store::update_settings(&app, settings)
}

#[tauri::command]
fn set_always_on_top(app: AppHandle, window: Window, on: bool) -> Result<(), String> {
    window.set_always_on_top(on).map_err(|e| e.to_string())?;
    let _ = store::update_settings(&app, serde_json::json!({ "always_on_top": on }));
    Ok(())
}

// ---- Mode Mini / Floating Window Resize ----

#[tauri::command]
fn set_mini_mode(app: AppHandle, window: Window, mini: bool) -> Result<(), String> {
    use tauri::{LogicalSize, Size};
    if mini {
        // Mode mini subtitle transparan selalu mengambang di depan
        window
            .set_size(Size::Logical(LogicalSize::new(820.0, 160.0)))
            .map_err(|e| e.to_string())?;
        window.set_always_on_top(true).map_err(|e| e.to_string())?;
    } else {
        // Kembali ke mode penuh: patuhi preferensi "Selalu di Depan" pengguna.
        window
            .set_size(Size::Logical(LogicalSize::new(960.0, 700.0)))
            .map_err(|e| e.to_string())?;
        let on_top = store::load_settings(&app).always_on_top;
        window.set_always_on_top(on_top).map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ---- Lisensi & Trial 7 Hari ----

#[tauri::command]
fn get_license_status(app: AppHandle) -> license::Status {
    license::status(&app)
}

#[tauri::command]
fn activate_license(app: AppHandle, key: String) -> Result<license::Status, String> {
    license::activate(&app, &key)
}

// ---- Mulai / Berhenti Terjemahan ----

#[tauri::command]
fn start_translate(
    app: AppHandle,
    state: State<AppState>,
    source: Option<String>,
    provider: Option<String>,
) -> Result<(), String> {
    license::ensure(&app)?;

    let mut current_settings = store::load_settings(&app);
    let mut changed = false;
    if let Some(s) = source {
        if !s.trim().is_empty() && s != current_settings.source {
            current_settings.source = s;
            changed = true;
        }
    }
    if let Some(p) = provider {
        if !p.trim().is_empty() && p != current_settings.stt_provider {
            current_settings.stt_provider = p;
            changed = true;
        }
    }
    if changed {
        let _ = store::save_settings(&app, &current_settings);
    }

    if state.running.swap(true, Ordering::SeqCst) {
        return Err("Sesi sudah berjalan.".into());
    }
    if let Err(e) = start_inner(&app, &state) {
        state.running.store(false, Ordering::SeqCst);
        return Err(e);
    }
    Ok(())
}

fn start_inner(app: &AppHandle, state: &State<AppState>) -> Result<(), String> {
    let settings = store::load_settings(app);

    // Ambil endpoint dan key sesuai provider STT aktif
    let (provider, base, key, stt_model, offline_model) = match settings.stt_provider.as_str() {
        "offline" => {
            if !offline::is_installed(app) {
                return Err("Model offline belum diunduh. Buka ⚙️ Pengaturan → mode 100% Offline, lalu klik \"Unduh Model Sekali Klik\".".into());
            }
            (
                "offline".to_string(),
                String::new(),
                String::new(),
                String::new(),
                Some(offline::model_path(app)),
            )
        }
        "deepgram" => {
            let k = store::key_get("deepgram")
                .ok_or("API Key Deepgram belum diisi. Buka Pengaturan untuk mengisi atau klaim saldo $200.")?;
            ("deepgram".to_string(), "".to_string(), k, "nova-2".to_string(), None)
        }
        "gemini" => {
            let k = store::key_get("gemini")
                .ok_or("API Key Gemini belum diisi di Pengaturan.")?;
            ("gemini".to_string(), "".to_string(), k, "gemini-2.0-flash".to_string(), None)
        }
        "openai" => {
            let k = store::key_get("openai")
                .ok_or("API Key OpenAI belum diisi di Pengaturan.")?;
            ("openai".to_string(), "https://api.openai.com/v1".to_string(), k, "whisper-1".to_string(), None)
        }
        "custom" => {
            let base = if settings.custom_base_url.trim().is_empty() {
                return Err("Base URL custom belum diisi di Pengaturan.".into());
            } else {
                settings.custom_base_url.trim().to_string()
            };
            let k = store::key_get("custom").unwrap_or_default();
            let m = if settings.custom_stt_model.trim().is_empty() {
                "whisper-1".to_string()
            } else {
                settings.custom_stt_model.trim().to_string()
            };
            ("custom".to_string(), base, k, m, None)
        }
        _ => {
            // Default Groq
            let k = store::key_get("groq")
                .ok_or("API Key Groq belum diisi. Buka Pengaturan untuk memasukkan kunci gratis Anda.")?;
            ("groq".to_string(), "https://api.groq.com/openai/v1".to_string(), k, "whisper-large-v3-turbo".to_string(), None)
        }
    };

    // Sumber suara: mic (meeting offline), system (speaker loopback Zoom/GMeet), atau both
    let (use_mic, use_sys) = match settings.source.as_str() {
        "mic" => (true, false),
        "both" => (true, true),
        _ => (false, true), // Default: speaker laptop / system loopback
    };

    let cap = audio::LiveCapture::start(use_mic, use_sys)?;
    let buf = cap.buffer();
    let stop = cap.stop_flag();
    *state.capture.lock().unwrap() = Some(cap);

    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        stt::live_loop(app2, provider, base, key, stt_model, buf, stop, offline_model).await;
    });
    Ok(())
}

#[tauri::command]
fn stop_translate(state: State<AppState>) -> Result<(), String> {
    state.running.store(false, Ordering::SeqCst);
    let cap = state.capture.lock().unwrap().take();
    if let Some(c) = cap {
        c.stop()?;
    }
    Ok(())
}

#[tauri::command]
fn is_running(state: State<AppState>) -> bool {
    state.running.load(Ordering::SeqCst)
}

// ---- Ringkasan Notulensi & Ekspor Word / TXT ----

#[tauri::command]
async fn generate_meeting_summary(
    app: AppHandle,
    en_transcript: String,
    id_transcript: String,
) -> Result<String, String> {
    if en_transcript.trim().is_empty() && id_transcript.trim().is_empty() {
        return Err("Transkrip percakapan masih kosong, belum ada yang bisa diringkas.".into());
    }

    let settings = store::load_settings(&app);
    let (base, key, model) = match settings.summary_provider.as_str() {
        "custom" => {
            let base = if settings.custom_base_url.trim().is_empty() {
                "https://api.groq.com/openai/v1".to_string()
            } else {
                settings.custom_base_url.trim().to_string()
            };
            let k = store::key_get("custom")
                .or_else(|| store::key_get("groq"))
                .ok_or("API Key belum tersedia untuk membuat ringkasan.")?;
            let m = if settings.custom_llm_model.trim().is_empty() {
                "openai/gpt-oss-20b".to_string()
            } else {
                settings.custom_llm_model.trim().to_string()
            };
            (base, k, m)
        }
        _ => {
            let k = store::key_get("groq")
                .or_else(|| store::key_get("openai"))
                .ok_or("API Key Groq / OpenAI diperlukan untuk merangkum hasil rapat.")?;
            (
                "https://api.groq.com/openai/v1".to_string(),
                k,
                "llama-3.3-70b-versatile".to_string(),
            )
        }
    };

    llm::generate_summary(&base, &key, &model, &en_transcript, &id_transcript).await
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &url])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
async fn save_summary_file(app: AppHandle, content: String, format: String) -> Result<Option<String>, String> {
    use std::time::{SystemTime, UNIX_EPOCH};
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let default_name = format!("Ringkasan_Rapat_{ts}.{format}");
    let ext_str = format.clone();

    let file_path = app
        .dialog()
        .file()
        .set_file_name(&default_name)
        .add_filter(format.to_uppercase(), &[&ext_str])
        .blocking_save_file();

    if let Some(path) = file_path {
        let p_str = path.to_string();
        if format.eq_ignore_ascii_case("docx") {
            let bytes = docx::markdown_to_docx(&content)?;
            std::fs::write(&p_str, bytes).map_err(|e| e.to_string())?;
        } else {
            std::fs::write(&p_str, content).map_err(|e| e.to_string())?;
        }
        Ok(Some(p_str))
    } else {
        Ok(None)
    }
}

#[tauri::command]
fn export_txt_file(path: String, content: String) -> Result<(), String> {
    std::fs::write(&path, content).map_err(|e| format!("Gagal menyimpan file TXT: {e}"))
}

#[tauri::command]
fn export_docx_file(path: String, markdown_content: String) -> Result<(), String> {
    let bytes = docx::markdown_to_docx(&markdown_content)?;
    std::fs::write(&path, bytes).map_err(|e| format!("Gagal menyimpan file Word: {e}"))
}

// ---- Model Offline (Whisper Lokal) ----

#[tauri::command]
async fn download_offline_model(app: AppHandle) -> Result<(), String> {
    offline::download(&app, offline::MODEL_URL).await
}

#[tauri::command]
fn offline_model_installed(app: AppHandle) -> bool {
    offline::is_installed(&app)
}

// ---- Model Terjemahan Offline (MarianMT opus-mt-en-id EN -> ID) ----

#[tauri::command]
async fn prepare_offline_translation(app: AppHandle) -> Result<(), String> {
    offline_translate::prepare_offline_translation(app).await
}

#[tauri::command]
fn offline_translation_ready(app: AppHandle) -> bool {
    offline_translate::is_ready(&app)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState {
            running: AtomicBool::new(false),
            capture: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            save_api_key,
            get_api_key,
            has_api_key,
            get_settings,
            save_settings,
            set_always_on_top,
            set_mini_mode,
            get_license_status,
            activate_license,
            open_external_url,
            save_summary_file,
            start_translate,
            stop_translate,
            is_running,
            generate_meeting_summary,
            export_txt_file,
            export_docx_file,
            download_offline_model,
            offline_model_installed,
            prepare_offline_translation,
            offline_translation_ready
        ])
        .run(tauri::generate_context!())
        .expect("gagal menjalankan Terjemah Live");
}
