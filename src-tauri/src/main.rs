#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Sumber suara (mikrofon / suara sistem) -> STT (Groq/OpenAI/Custom) -> Terjemahan Instan Indonesia (Google NMT) -> Ringkasan Notulensi AI (.docx & .txt).

mod audio;
mod docx;
mod license;
mod llm;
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

// ---- API Keys (Groq, OpenAI, Custom) ----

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
fn save_settings(app: AppHandle, settings: store::Settings) -> Result<(), String> {
    store::save_settings(&app, &settings)
}

#[tauri::command]
fn set_always_on_top(window: Window, on: bool) -> Result<(), String> {
    window.set_always_on_top(on).map_err(|e| e.to_string())
}

// ---- Mode Mini / Floating Window Resize ----

#[tauri::command]
fn set_mini_mode(window: Window, mini: bool) -> Result<(), String> {
    use tauri::{LogicalPosition, LogicalSize, Position, Size};
    if mini {
        // Mode mini: bilah subtitle kecil di bagian bawah tengah layar
        window
            .set_size(Size::Logical(LogicalSize::new(680.0, 150.0)))
            .map_err(|e| e.to_string())?;
        window.set_always_on_top(true).map_err(|e| e.to_string())?;
    } else {
        // Mode penuh normal
        window
            .set_size(Size::Logical(LogicalSize::new(920.0, 680.0)))
            .map_err(|e| e.to_string())?;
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
fn start_translate(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    license::ensure(&app)?;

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

    // Ambil endpoint dan key sesuai provider STT
    let (base, key, stt_model) = match settings.stt_provider.as_str() {
        "openai" => {
            let k = store::key_get("openai")
                .ok_or("API Key OpenAI belum diisi di Pengaturan.")?;
            ("https://api.openai.com/v1".to_string(), k, "whisper-1".to_string())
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
            (base, k, m)
        }
        _ => {
            // Default Groq
            let k = store::key_get("groq")
                .ok_or("API Key Groq belum diisi. Buka Pengaturan untuk mengisi atau ambil gratis.")?;
            ("https://api.groq.com/openai/v1".to_string(), k, "whisper-large-v3-turbo".to_string())
        }
    };

    let (use_mic, use_sys) = match settings.source.as_str() {
        "system" => (false, true),
        "both" => (true, true),
        _ => (true, false),
    };

    let cap = audio::LiveCapture::start(use_mic, use_sys)?;
    let buf = cap.buffer();
    let stop = cap.stop_flag();
    *state.capture.lock().unwrap() = Some(cap);

    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        stt::live_loop(app2, base, key, stt_model, buf, stop).await;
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
                .ok_or("API Key Groq belum diisi untuk menghasilkan ringkasan.")?;
            (
                "https://api.groq.com/openai/v1".to_string(),
                k,
                "openai/gpt-oss-20b".to_string(),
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
            export_docx_file
        ])
        .run(tauri::generate_context!())
        .expect("gagal menjalankan Terjemah Live");
}
