//! Lisensi offline bertanda tangan Ed25519 dengan trial 7 hari per mesin.
use crate::store;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

/// Kunci publik verifikasi lisensi (cocok dengan NotulenSuaraPro / TerjemahLive).
const PUBKEY: [u8; 32] = [
    0xa4, 0xa4, 0x34, 0xbf, 0x9d, 0x5b, 0x12, 0x71, 0x92, 0x38, 0xa4, 0x5d, 0x88, 0x96, 0xe3, 0xb8,
    0x31, 0xde, 0x9e, 0x31, 0x2c, 0x33, 0x9f, 0xb4, 0x98, 0xff, 0x80, 0x75, 0xc4, 0x78, 0x53, 0x48,
];

pub const TRIAL_DAYS: i64 = 7;

#[derive(Deserialize, Serialize, Clone)]
pub struct Payload {
    pub name: String,
    pub machine: String, // kosong = berlaku di semua perangkat
    pub exp: u64,        // 0 = selamanya, selain itu unix epoch detik
    pub plan: String,
}

#[derive(Serialize)]
pub struct Status {
    pub licensed: bool,
    pub name: String,
    pub plan: String,
    pub exp: u64,
    pub trial_days_left: i64,
    pub machine: String,
}

pub fn machine_id() -> String {
    let raw = machine_uid::get().unwrap_or_else(|_| "UNKNOWN".into());
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase()
        .chars()
        .take(16)
        .collect()
}

pub fn verify(key: &str) -> Result<Payload, String> {
    let parts: Vec<&str> = key.trim().split('.').collect();
    if parts.len() != 3 || (parts[0] != "TL1" && parts[0] != "NSP1") {
        return Err("Format kode lisensi tidak valid.".into());
    }
    let msg = B64.decode(parts[1]).map_err(|_| "Kode lisensi rusak.")?;
    let sig: [u8; 64] = B64
        .decode(parts[2])
        .map_err(|_| "Kode lisensi rusak.")?
        .try_into()
        .map_err(|_| "Kode lisensi rusak.")?;
    let vk = VerifyingKey::from_bytes(&PUBKEY).map_err(|_| "Kunci publik tidak valid.")?;
    vk.verify(&msg, &Signature::from_bytes(&sig))
        .map_err(|_| "Tanda tangan lisensi tidak cocok.")?;
    let p: Payload = serde_json::from_slice(&msg).map_err(|_| "Isi lisensi rusak.")?;
    if !p.machine.is_empty() && p.machine != machine_id() {
        return Err("Lisensi ini hanya untuk komputer/perangkat lain.".into());
    }
    if p.exp != 0 && p.exp < store::now_s() {
        return Err("Lisensi sudah kedaluwarsa.".into());
    }
    Ok(p)
}

pub fn status(app: &AppHandle) -> Status {
    let l = store::lic_load(app);
    let left =
        ((l.first_run + TRIAL_DAYS as u64 * 86400) as i64 - store::now_s() as i64 + 86399) / 86400;
    match verify(&l.key) {
        Ok(p) => Status {
            licensed: true,
            name: p.name,
            plan: p.plan,
            exp: p.exp,
            trial_days_left: left.max(0),
            machine: machine_id(),
        },
        Err(_) => Status {
            licensed: false,
            name: String::new(),
            plan: String::new(),
            exp: 0,
            trial_days_left: left.max(0),
            machine: machine_id(),
        },
    }
}

pub fn ensure(app: &AppHandle) -> Result<(), String> {
    let s = status(app);
    if s.licensed || s.trial_days_left > 0 {
        Ok(())
    } else {
        Err("Masa percobaan 7 hari telah habis. Masukkan kode lisensi untuk melanjutkan.".into())
    }
}

pub fn activate(app: &AppHandle, key: &str) -> Result<Status, String> {
    verify(key)?;
    let mut l = store::lic_load(app);
    l.key = key.trim().to_string();
    store::lic_save(app, &l);
    Ok(status(app))
}
