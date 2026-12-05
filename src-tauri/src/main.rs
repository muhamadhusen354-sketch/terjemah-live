#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Tahap 1: rangka aplikasi. Tombol Start/Stop hanya menyalakan/mematikan "sesi".
// Mesin suara (mic/speaker) dan terjemahan akan ditambahkan pada tahap berikutnya.

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::State;

pub struct AppState {
    running: AtomicBool,
}

/// Mulai sesi terjemahan.
#[tauri::command]
fn start_translate(state: State<AppState>) -> Result<(), String> {
    if state.running.swap(true, Ordering::SeqCst) {
        return Err("Sesi sudah berjalan.".into());
    }
    Ok(())
}

/// Hentikan sesi terjemahan.
#[tauri::command]
fn stop_translate(state: State<AppState>) -> Result<(), String> {
    state.running.store(false, Ordering::SeqCst);
    Ok(())
}

/// Cek apakah sesi sedang berjalan.
#[tauri::command]
fn is_running(state: State<AppState>) -> bool {
    state.running.load(Ordering::SeqCst)
}

fn main() {
    tauri::Builder::default()
        .manage(AppState { running: AtomicBool::new(false) })
        .invoke_handler(tauri::generate_handler![start_translate, stop_translate, is_running])
        .run(tauri::generate_context!())
        .expect("gagal menjalankan Terjemah Live");
}
