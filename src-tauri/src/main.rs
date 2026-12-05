#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Sumber suara (mikrofon / suara sistem) -> Groq Whisper (Inggris) -> Groq LLM (Indonesia).

mod audio;
mod llm;
mod store;
mod stt;

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use tauri::{AppHandle, State, Window};

/// Penyedia layanan yang dipakai untuk menyimpan API Key.
const PROVIDER: &str = "groq";

pub struct AppState {
    running: AtomicBool,
    capture: Mutex<Option<audio::LiveCapture>>,
}

/// Simpan API Key ke penyimpanan aman OS.
#[tauri::command]
fn save_api_key(key: String) -> Result<(), String> {
    store::key_set(PROVIDER, &key)
}

/// Apakah API Key sudah tersimpan?
#[tauri::command]
fn has_api_key() -> bool {
    store::key_get(PROVIDER).is_some()
}

/// Ambil pengaturan aplikasi (mis. sumber suara).
#[tauri::command]
fn get_settings(app: AppHandle) -> store::Settings {
    store::load_settings(&app)
}

/// Simpan pilihan sumber suara: "mic" | "system" | "both".
#[tauri::command]
fn set_source(app: AppHandle, source: String) -> Result<(), String> {
    let mut s = store::load_settings(&app);
    s.source = match source.as_str() {
        "system" => "system".into(),
        "both" => "both".into(),
        _ => "mic".into(),
    };
    store::save_settings(&app, &s)
}

/// Atur agar jendela selalu berada di atas aplikasi lain.
#[tauri::command]
fn set_always_on_top(window: Window, on: bool) -> Result<(), String> {
    window.set_always_on_top(on).map_err(|e| e.to_string())
}

/// Mulai sesi terjemahan: nyalakan mikrofon dan pekerja transkripsi.
#[tauri::command]
fn start_translate(app: AppHandle, state: State<AppState>) -> Result<(), String> {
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
    let key = store::key_get(PROVIDER)
        .ok_or("API Key Groq belum diisi. Buka Pengaturan dan tempel key Anda.")?;
    let (use_mic, use_sys) = match store::load_settings(app).source.as_str() {
        "system" => (false, true),
        "both" => (true, true),
        _ => (true, false),
    };
    let cap = audio::LiveCapture::start(use_mic, use_sys)?;
    let buf = cap.buffer();
    let stop = cap.stop_flag();
    *state.capture.lock().unwrap() = Some(cap);

    let app2 = app.clone();
    let base = store::STT_BASE.to_string();
    let stt_model = store::STT_MODEL.to_string();
    let llm_model = store::LLM_MODEL.to_string();
    tauri::async_runtime::spawn(async move {
        stt::live_loop(app2, base, key, stt_model, llm_model, buf, stop).await;
    });
    Ok(())
}

/// Hentikan sesi terjemahan.
#[tauri::command]
fn stop_translate(state: State<AppState>) -> Result<(), String> {
    state.running.store(false, Ordering::SeqCst);
    let cap = state.capture.lock().unwrap().take();
    if let Some(c) = cap {
        c.stop()?;
    }
    Ok(())
}

/// Cek apakah sesi sedang berjalan.
#[tauri::command]
fn is_running(state: State<AppState>) -> bool {
    state.running.load(Ordering::SeqCst)
}

fn main() {
    tauri::Builder::default()
        .manage(AppState {
            running: AtomicBool::new(false),
            capture: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            save_api_key,
            has_api_key,
            get_settings,
            set_source,
            set_always_on_top,
            start_translate,
            stop_translate,
            is_running
        ])
        .run(tauri::generate_context!())
        .expect("gagal menjalankan Terjemah Live");
}
