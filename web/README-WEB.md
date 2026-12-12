# Terjemah Live Web (PWA Statis, Browser-Only)

Versi web dari aplikasi desktop Tauri **TerjemahLive** — penerjemah live Inggris → Indonesia.
Tahap ini berisi inti fitur: **live translation**, **pengaturan API key**, **lisensi**, dan **ekspor ringkasan**.

- Tanpa framework, tanpa build step, tanpa CDN, tanpa server.
- Seluruh logika Rust (Tauri) digantikan `web.js` lewat tiruan `window.__TAURI__`, sehingga
  `app.js` yang sama berjalan apa adanya di browser.

## Struktur Berkas

| Berkas | Keterangan |
| --- | --- |
| `index.html` | Antarmuka (salinan dari `src/index.html` + manifest & theme-color). |
| `style.css` | Gaya tampilan (salinan dari `src/style.css`, tanpa perubahan). |
| `app.js` | Logika frontend (salinan dari `src/app.js`, tanpa perubahan). |
| `web.js` | Lapisan tiruan `window.__TAURI__` (pengganti perintah Rust). |
| `manifest.webmanifest` | Manifest PWA ("Terjemah Live Web"). |
| `sw.js` | Service worker (cache app-shell sederhana). |
| `icon-192.png`, `icon-512.png` | Ikon PWA. |

## Cara Menjalankan

Direkomendasikan lewat server statis lokal (agar service worker & `getDisplayMedia` bekerja normal):

```bash
cd "D:\5 APLIKASI\TerjemahLive\web"
python -m http.server 8080
```

Lalu buka `http://localhost:8080` di Chrome/Edge terbaru.

PWA juga dapat dipasang dari GitHub Pages: unggah seluruh isi folder `web/` lalu akses `index.html`.

## Menerbitkan ke GitHub Pages (agar bisa dipakai di HP/Android)

Repositori sudah memiliki alur otomatis `.github/workflows/deploy-web.yml` yang menerbitkan isi folder `web/` setiap ada perubahan. Alamat hasilnya:

```
https://senpro-id.github.io/terjemah-live/
```

Langkah sekali saja (dilakukan pemilik repositori):

1. Buka `https://github.com/senpro-id/terjemah-live/settings/pages`.
2. Pada **Build and deployment → Source**, pilih **GitHub Actions**.
3. Simpan. Lalu jalankan alur: tab **Actions → Deploy Web (Terjemah Live) → Run workflow** (atau tunggu push berikutnya).
4. Setelah selesai (tanda centang hijau), buka alamat di atas di HP Android memakai **Chrome**.

Di HP: buka menu Chrome → **Tambahkan ke layar utama** agar tampil seperti aplikasi.

Catatan penting untuk HP Android:

- Sumber **🎙️ Mikrofon** jalan normal.
- Sumber **🔊 Speaker (Zoom/GMeet)** **tidak bisa** di Android (Chrome Android tidak menyediakan audio sistem); untuk rapat online gunakan laptop.
- Halaman wajib HTTPS — `127.0.0.1` hanya berlaku di komputer tempat server berjalan.
- API Key harus diisi ulang di HP (tersimpan di browser HP, tidak ikut dari komputer).


## Fitur & Catatan Penting

- **Sumber audio**
  - **Speaker (Zoom/GMeet):** memakai `getDisplayMedia({video:true, audio:true})`. Saat pop-up muncul,
    centang **"Bagikan audio sistem" (Share system audio)** — jika audio sistem tidak ada, muncul pesan error.
  - **Mic:** memakai `getUserMedia({audio:true})`.
- **STT (bahasa Inggris)** mendukung provider: **Groq** (`whisper-large-v3-turbo`), **OpenAI** (`whisper-1`),
  **Deepgram** (`nova-2`), **Gemini** (`gemini-2.0-flash`). Provider **offline tidak tersedia** di versi web.
- **Terjemahan EN → ID:** mendukung CORS via MyMemory (`api.mymemory.translated.net`), dengan fallback ke LLM
  (Groq/OpenAI/Gemini) memakai key provider ringkasan. Bila semua gagal, teks Inggris tetap ditampilkan.
- **Penyimpanan:** `localStorage` — kunci `tl_settings`, `tl_key_<provider>`, `tl_lic`.
  Tidak ada data yang dikirim ke server lain selain endpoint provider yang Anda pilih.
- **Lisensi:** verifikasi **Ed25519** di browser via `crypto.subtle` (kunci publik saja; kunci privat tidak ada di web).
  Trial 7 hari; kode format `TL1`/`NSP1` + payload + signature base64url. Machine ID web dibuat acak (16 hex) dan
  disimpan permanen di `tl_lic.machine`.
- **Ekspor ringkasan:** `.txt` dan `.docx` (Markdown → DOCX murni JavaScript, tanpa library eksternal).
- **Mode offline, mini-mode jendela, dan always-on-top** tidak berlaku di browser (tidak ada jendela sistem).

## Batasan Versi Web

- Provider **100%offline** (Whisper lokal/MarianMT) tidak tersedia.
- `save_summary_file`/`export_*` mengunduh berkas (tidak menulis ke path arbitrer).
- Beberapa browser (mis. Firefox/Safari) mungkin tidak mendukung verifikasi `Ed25519` di `crypto.subtle`.
