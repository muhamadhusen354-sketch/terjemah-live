#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Tahap 2: mikrofon -> Groq Whisper -> teks Inggris di panel "Inggris".
// Terjemahan ke Indonesia dan sumber speaker menyusul pada tahap berikutnya.

mod audio;
mod store;
mod stt;

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use tauri::{AppHandle, State};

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
    let cap = audio::LiveCapture::start()?;
    let buf = cap.buffer();
    let stop = cap.stop_flag();
    *state.capture.lock().unwrap() = Some(cap);

    let app2 = app.clone();
    let base = store::STT_BASE.to_string();
    let model = store::STT_MODEL.to_string();
    tauri::async_runtime::spawn(async move {
        stt::live_loop(app2, base, key, model, buf, stop).await;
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
            start_translate,
            stop_translate,
            is_running
        ])
        .run(tauri::generate_context!())
        .expect("gagal menjalankan Terjemah Live");
}
