// =============================================================================
// Terjemah Live Pro - Logika Frontend & Integrasi Tauri Desktop IPC
// =============================================================================

const tauri = window.__TAURI__;
const invoke = tauri ? tauri.core.invoke : async (cmd, args) => { console.log("Mock Invoke:", cmd, args); return {}; };
const listen = tauri ? tauri.event.listen : async () => () => {};

// Elemen Antarmuka Utama
const fullView = document.getElementById("fullView");
const miniView = document.getElementById("miniView");
const btnMini = document.getElementById("btnMini");
const btnRestoreFull = document.getElementById("btnRestoreFull");
const onTopCheck = document.getElementById("onTop");
const statusIndicator = document.getElementById("status");
const trialBadge = document.getElementById("trialBadge");

// Toolbar & Audio Switch
const btnStart = document.getElementById("btnStart");
const btnStop = document.getElementById("btnStop");
const btnSourceSpeaker = document.getElementById("btnSourceSpeaker");
const btnSourceMic = document.getElementById("btnSourceMic");
const activeProviderBadge = document.getElementById("activeProviderBadge");
const btnSummary = document.getElementById("btnSummary");
const btnClear = document.getElementById("btnClear");

// Feed Percakapan & Subtitle Mini
const streamFeed = document.getElementById("streamFeed");
const emptyStatePlaceholder = document.getElementById("emptyStatePlaceholder");
const miniSubEn = document.getElementById("miniSubEn");
const miniSubId = document.getElementById("miniSubId");
const btnMiniToggleStart = document.getElementById("btnMiniToggleStart");
const btnMiniClear = document.getElementById("btnMiniClear");

// Modal Pengaturan Provider
const settingsModal = document.getElementById("settingsModal");
const btnSettings = document.getElementById("btnSettings");
const btnCloseSettings = document.getElementById("btnCloseSettings");
const providerCards = document.querySelectorAll(".provider-card");

// Modal Lisensi
const licenseModal = document.getElementById("licenseModal");
const btnCloseLicense = document.getElementById("btnCloseLicense");
const licStatusTitle = document.getElementById("licStatusTitle");
const licStatusSubtitle = document.getElementById("licStatusSubtitle");
const licDaysNumber = document.getElementById("licDaysNumber");
const licMachineHwid = document.getElementById("licMachineHwid");
const btnCopyHwid = document.getElementById("btnCopyHwid");
const inputLicenseCode = document.getElementById("inputLicenseCode");
const btnSubmitActivation = document.getElementById("btnSubmitActivation");
const licActivationFeedback = document.getElementById("licActivationFeedback");

// Modal Notulensi
const summaryModal = document.getElementById("summaryModal");
const btnCloseSummary = document.getElementById("btnCloseSummary");
const summaryLoading = document.getElementById("summaryLoading");
const summaryText = document.getElementById("summaryText");
const btnDownloadTxt = document.getElementById("btnDownloadTxt");
const btnDownloadDocx = document.getElementById("btnDownloadDocx");

// State Aplikasi
let isRunning = false;
let isPaused = false; // true saat sesi dijeda lewat tombol Pause
let currentSource = "system"; // 'system' (speaker) atau 'mic'
let currentProvider = "groq"; // 'groq', 'deepgram', 'gemini', 'openai', 'offline'
let isMiniMode = false;
let meetingHistory = []; // { en: string, id: string, time: string }
let currentBubbleEl = null;

// =============================================================================
// INISIALISASI APLIKASI
// =============================================================================
async function initApp() {
  setupEventListeners();
  await loadLicenseStatus();
  await loadAppSettings();
  await refreshProviderKeyStatus();
  setupTauriStreams();
}

// 1. SETUP EVENT LISTENERS
function setupEventListeners() {
  // Tombol Kontrol Mulai / Stop
  btnStart.addEventListener("click", toggleStartPause);
  btnStop.addEventListener("click", stopTranslation);
  btnMiniToggleStart.addEventListener("click", () => {
    if (isRunning) stopTranslation();
    else startTranslation();
  });

  // Sakelar Sumber Suara (Speaker vs Mic)
  btnSourceSpeaker.addEventListener("click", () => switchAudioSource("system"));
  btnSourceMic.addEventListener("click", () => switchAudioSource("mic"));

  // Mode Subtitle Bening Transparan (tombolnya tidak ada di versi web)
  if (btnMini) btnMini.addEventListener("click", () => toggleMiniMode(true));
  btnRestoreFull.addEventListener("click", () => toggleMiniMode(false));

  // Checkbox Selalu di Depan (tidak ada di versi web)
  if (onTopCheck) {
    onTopCheck.addEventListener("change", async (e) => {
      try {
        await invoke("set_always_on_top", { on: e.target.checked });
      } catch (err) {
        console.error("Gagal set always on top:", err);
      }
    });
  }

  // Bersihkan Riwayat
  btnClear.addEventListener("click", clearTranscriptFeed);
  btnMiniClear.addEventListener("click", clearTranscriptFeed);

  // Modal Pengaturan Provider
  btnSettings.addEventListener("click", () => showModal(settingsModal));
  if (activeProviderBadge) activeProviderBadge.addEventListener("click", () => showModal(settingsModal));
  btnCloseSettings.addEventListener("click", () => hideModal(settingsModal));

  // Modal Lisensi & Trial
  trialBadge.addEventListener("click", () => {
    loadLicenseStatus();
    showModal(licenseModal);
  });
  btnCloseLicense.addEventListener("click", () => hideModal(licenseModal));
  btnCopyHwid.addEventListener("click", copyHwidToClipboard);
  btnSubmitActivation.addEventListener("click", activateLicenseKey);

  // Modal Notulensi Rapat
  btnSummary.addEventListener("click", openMeetingSummaryModal);
  btnCloseSummary.addEventListener("click", () => hideModal(summaryModal));
  btnDownloadTxt.addEventListener("click", () => exportSummaryFile("txt"));
  btnDownloadDocx.addEventListener("click", () => exportSummaryFile("docx"));

  // Pemilihan Kartu Provider STT
  providerCards.forEach(card => {
    card.addEventListener("click", () => {
      const p = card.getAttribute("data-provider");
      selectProvider(p);
    });
  });

  // Direct External Links ke Dashboard API Provider
  setupDirectLinkButtons();

  // Tombol Simpan Kunci Mandiri
  setupSaveKeyButtons();

  // Tombol Unduh Offline 1-Klik
  setupOfflineDownload();
}

// 2. SAKELAR AUDIO SOURCE (SPEAKER VS MIC)
async function switchAudioSource(source) {
  if (source === currentSource) return;
  currentSource = source;

  if (source === "system") {
    btnSourceSpeaker.classList.add("active");
    btnSourceMic.classList.remove("active");
  } else {
    btnSourceMic.classList.add("active");
    btnSourceSpeaker.classList.remove("active");
  }

  // Simpan ke settings Rust
  try {
    await invoke("save_settings", { settings: { source: currentSource } });
  } catch (err) {
    console.error("Gagal menyimpan setting source:", err);
  }

  // Jika sedang berjalan, restart capture agar beralih stream
  if (isRunning) {
    statusIndicator.textContent = "Beralih Audio...";
    await stopTranslation();
    setTimeout(startTranslation, 300);
  }
}

// 3. SELEKSI PROVIDER STT
async function selectProvider(provider) {
  currentProvider = provider;
  providerCards.forEach(c => {
    c.classList.toggle("selected", c.getAttribute("data-provider") === provider);
  });

  // Tampilkan detail section yang sesuai
  const detailSections = {
    groq: document.getElementById("detailGroq"),
    deepgram: document.getElementById("detailDeepgram"),
    gemini: document.getElementById("detailGemini"),
    openai: document.getElementById("detailOpenAi"),
    offline: document.getElementById("detailOffline"),
  };

  Object.keys(detailSections).forEach(k => {
    if (detailSections[k]) {
      detailSections[k].classList.toggle("hidden", k !== provider);
    }
  });

  // Update Badge di Toolbar Utama
  updateToolbarProviderBadge();

  // Simpan provider aktif ke backend
  try {
    await invoke("save_settings", { settings: { provider: currentProvider } });
  } catch (err) {
    console.error("Gagal simpan provider:", err);
  }

  refreshProviderKeyStatus();
}

function updateToolbarProviderBadge() {
  const map = {
    groq: "⚡ STT: Groq Whisper (Gratis)",
    deepgram: "🎙️ STT: Deepgram Nova-2 ($200 Saldo)",
    gemini: "✨ STT: Google Gemini 2.0 (Free)",
    openai: "🌐 STT: OpenAI Whisper (Berbayar)",
    offline: "💻 STT: 100% Offline Lokal",
  };
  if (activeProviderBadge) activeProviderBadge.textContent = map[currentProvider] || `STT: ${currentProvider}`;
}

// 4. DIRECT LINKS KE WEB DASHBOARD API
function setupDirectLinkButtons() {
  const openUrl = async (url) => {
    try {
      await invoke("open_external_url", { url });
    } catch {
      window.open(url, "_blank");
    }
  };

  document.getElementById("btnLinkGroq")?.addEventListener("click", () => {
    openUrl("https://console.groq.com/keys");
  });
  document.getElementById("btnLinkDeepgram")?.addEventListener("click", () => {
    openUrl("https://console.deepgram.com");
  });
  document.getElementById("btnLinkGemini")?.addEventListener("click", () => {
    openUrl("https://aistudio.google.com/apikey");
  });
  document.getElementById("btnLinkOpenAi")?.addEventListener("click", () => {
    openUrl("https://platform.openai.com/api-keys");
  });
}

// 5. PENYIMPANAN KEY MANDIRI TIAP PROVIDER
function setupSaveKeyButtons() {
  const saveKey = async (provider, inputId, statusId) => {
    const input = document.getElementById(inputId);
    const status = document.getElementById(statusId);
    const key = (input.value || "").trim();

    if (!key) {
      status.textContent = "Kunci tidak boleh kosong.";
      status.className = "key-hint-status warn";
      return;
    }

    status.textContent = "Menyimpan ke Windows Credential Manager...";
    status.className = "key-hint-status";

    try {
      await invoke("save_api_key", { provider, key });
      status.textContent = "✓ Kunci berhasil disimpan aman!";
      status.className = "key-hint-status ok";
      input.value = "";
      refreshProviderKeyStatus();
    } catch (err) {
      status.textContent = "Gagal menyimpan: " + err;
      status.className = "key-hint-status err";
    }
  };

  document.getElementById("btnSaveKeyGroq")?.addEventListener("click", () => {
    saveKey("groq", "inputKeyGroq", "statusKeyGroq");
  });
  document.getElementById("btnSaveKeyDeepgram")?.addEventListener("click", () => {
    saveKey("deepgram", "inputKeyDeepgram", "statusKeyDeepgram");
  });
  document.getElementById("btnSaveKeyGemini")?.addEventListener("click", () => {
    saveKey("gemini", "inputKeyGemini", "statusKeyGemini");
  });
  document.getElementById("btnSaveKeyOpenAi")?.addEventListener("click", () => {
    saveKey("openai", "inputKeyOpenAi", "statusKeyOpenAi");
  });
}

// 6. PERIKSA STATUS KUNCI DI WINDOWS CREDENTIAL MANAGER
async function refreshProviderKeyStatus() {
  const check = async (provider, statusId) => {
    const el = document.getElementById(statusId);
    if (!el) return;
    try {
      const hasKey = await invoke("has_api_key", { provider });
      if (hasKey) {
        el.textContent = "✓ API Key aktif tersimpan di Credential Manager.";
        el.className = "key-hint-status ok";
      } else {
        el.textContent = "Belum ada kunci tersimpan. Masukkan API Key di atas.";
        el.className = "key-hint-status warn";
      }
    } catch {
      el.textContent = "Status kunci siap diisi.";
    }
  };

  await check("groq", "statusKeyGroq");
  await check("deepgram", "statusKeyDeepgram");
  await check("gemini", "statusKeyGemini");
  await check("openai", "statusKeyOpenAi");
}

// 7. OFFLINE DOWNLOAD 1-KLIK (unduhan model Whisper lokal yang sesungguhnya)
async function setupOfflineDownload() {
  const btn = document.getElementById("btnDownloadOfflineModel");
  const progressBox = document.getElementById("offlineProgressBar");
  const fill = document.getElementById("offlineProgressFill");
  const msg = document.getElementById("offlineStatusMsg");
  const badge = document.getElementById("badgeOfflineStatus");

  const fmtMB = (b) => (b ? (b / (1024 * 1024)).toFixed(1) + " MB" : "...");

  const markInstalled = () => {
    if (badge) {
      badge.textContent = "Terpasang";
      badge.style.background = "rgba(16, 185, 129, 0.2)";
      badge.style.color = "#34d399";
    }
    if (msg) {
      msg.textContent = "✓ Model offline siap. Transkripsi dapat berjalan tanpa internet.";
      msg.className = "key-hint-status ok";
    }
    if (btn) {
      btn.textContent = "✓ Model Siap Digunakan";
      btn.disabled = false;
    }
  };

  // Cek apakah model sudah terpasang saat aplikasi dibuka.
  try {
    if (await invoke("offline_model_installed")) markInstalled();
  } catch (err) {
    console.error("Gagal cek model offline:", err);
  }

  // Progres unduhan asli dari backend Rust.
  listen("offline_progress", (event) => {
    const { pct = 0, downloaded = 0, total = 0 } = event.payload || {};
    if (progressBox) progressBox.classList.remove("hidden");
    if (fill) fill.style.width = pct + "%";
    if (msg) {
      msg.textContent = `Mengunduh model lokal... ${fmtMB(downloaded)} / ${fmtMB(total)} (${pct}%)`;
      msg.className = "key-hint-status";
    }
  });

  btn?.addEventListener("click", async () => {
    btn.disabled = true;
    if (progressBox) progressBox.classList.remove("hidden");
    if (fill) fill.style.width = "0%";
    if (msg) {
      msg.textContent = "Mengunduh model AI lokal (~75 MB)...";
      msg.className = "key-hint-status";
    }
    try {
      await invoke("download_offline_model");
      if (fill) fill.style.width = "100%";
      markInstalled();
    } catch (err) {
      console.error("Unduhan model offline gagal:", err);
      if (msg) {
        msg.textContent = "Gagal mengunduh model: " + err;
        msg.className = "key-hint-status err";
      }
      btn.disabled = false;
    }
  });

  setupOfflineTranslateDownload();
}

// 7b. UNDUH MODEL TERJEMAHAN OFFLINE (MarianMT opus-mt-en-id EN -> ID, ~300 MB)
async function setupOfflineTranslateDownload() {
  const btn = document.getElementById("btnDownloadTranslateModel");
  const msg = document.getElementById("offlineTranslateStatusMsg");
  const badge = document.getElementById("badgeOfflineTranslate");

  const markReady = () => {
    if (badge) {
      badge.textContent = "Siap";
      badge.style.background = "rgba(16, 185, 129, 0.2)";
      badge.style.color = "#34d399";
    }
    if (msg) {
      msg.textContent = "✓ Model terjemahan offline siap. Aplikasi dapat menerjemahkan tanpa internet.";
      msg.className = "key-hint-status ok";
    }
    if (btn) {
      btn.textContent = "✓ Model Siap Digunakan";
      btn.disabled = false;
    }
  };

  // Model terjemahan hanya disiapkan saat pengguna klik tombol (untuk menghindari
  // unduhan tak terduga saat startup). Status "Siap" ditampilkan setelah berhasil.

  listen("offline_translate_status", (event) => {
    if (msg && event.payload) {
      msg.textContent = String(event.payload);
      msg.className = "key-hint-status";
    }
  });

  btn?.addEventListener("click", async () => {
    btn.disabled = true;
    if (msg) {
      msg.textContent = "Menyiapkan model terjemahan (unduhan otomatis)...";
      msg.className = "key-hint-status";
    }
    try {
      await invoke("prepare_offline_translation");
      markReady();
    } catch (err) {
      console.error("Gagal menyiapkan model terjemahan:", err);
      if (msg) {
        msg.textContent = "Gagal menyiapkan model: " + err;
        msg.className = "key-hint-status err";
      }
      btn.disabled = false;
    }
  });
}

// =============================================================================
// STREAM TRANSLATION & TAURI IPC
// =============================================================================
// Tombol Mulai beralih fungsi: Mulai -> Pause -> Lanjut (3 status)
function toggleStartPause() {
  if (!isRunning) return startTranslation();
  if (isPaused) return resumeTranslation();
  return pauseTranslation();
}

async function startTranslation() {
  if (isRunning) return;

  statusIndicator.textContent = "Memulai...";
  statusIndicator.className = "status-indicator on";

  try {
    await invoke("start_translate", {
      source: currentSource,
      provider: currentProvider,
    });

    isRunning = true;
    isPaused = false;
    btnStart.disabled = false;
    btnStart.textContent = "⏸ Pause";
    btnStop.disabled = false;
    btnMiniToggleStart.textContent = "⏸";
    statusIndicator.textContent = currentSource === "mic" ? "Mendengarkan Offline..." : "Mendengarkan Suara Online...";

    // Hapus placeholder jika ada
    if (emptyStatePlaceholder) emptyStatePlaceholder.style.display = "none";
  } catch (err) {
    console.error("Gagal start_translate:", err);
    statusIndicator.textContent = "Error";
    statusIndicator.className = "status-indicator off";
    alert("Gagal memulai terjemahan: " + err + "\nPastikan API Key sudah disimpan di menu Pengaturan.");
  }
}

async function pauseTranslation() {
  if (!isRunning || isPaused) return;

  try {
    await invoke("pause_translate");
  } catch (err) {
    console.error("Gagal pause_translate:", err);
    alert("Gagal menjeda terjemahan: " + err);
    return;
  }

  isPaused = true;
  btnStart.textContent = "▶ Lanjut";
  statusIndicator.textContent = "Dijeda";
  statusIndicator.className = "status-indicator off";
}

async function resumeTranslation() {
  if (!isRunning || !isPaused) return;

  try {
    await invoke("resume_translate");
  } catch (err) {
    console.error("Gagal resume_translate:", err);
    alert("Gagal melanjutkan terjemahan: " + err);
    return;
  }

  isPaused = false;
  btnStart.textContent = "⏸ Pause";
  statusIndicator.textContent = currentSource === "mic" ? "Mendengarkan Offline..." : "Mendengarkan Suara Online...";
  statusIndicator.className = "status-indicator on";
}

async function stopTranslation() {
  if (!isRunning) return;

  try {
    await invoke("stop_translate");
  } catch (err) {
    console.error("Gagal stop_translate:", err);
  }

  isRunning = false;
  isPaused = false;
  btnStart.disabled = false;
  btnStart.textContent = "▶ Mulai";
  btnStop.disabled = true;
  btnMiniToggleStart.textContent = "▶";
  statusIndicator.textContent = "Siap";
  statusIndicator.className = "status-indicator off";

  // Finalisasi bubble aktif
  if (currentBubbleEl) {
    currentBubbleEl.classList.remove("active-bubble");
    currentBubbleEl = null;
  }
}

// FEED PERCAKAPAN: FORMAT EN KECIL DI ATAS + ID TEBAL DI BAWAH
function setupTauriStreams() {
  // 1. Event Transkripsi Asli (Bahasa Inggris)
  listen("transcript", (event) => {
    let textEn = "";
    if (typeof event.payload === "string") {
      textEn = event.payload.trim();
    } else if (event.payload && typeof event.payload === "object") {
      textEn = (event.payload.en || "").trim();
    }
    if (!textEn) return;

    // Tampilkan di Mode Mini Subtitle Bening
    miniSubEn.textContent = textEn;

    // Buat Bubble Baru di Feed Percakapan
    createOrUpdateFeedBubble(textEn, "");
  });

  // 2. Event Terjemahan Instan (Bahasa Indonesia)
  listen("translation", (event) => {
    let textId = "";
    let textEn = "";
    if (typeof event.payload === "string") {
      textId = event.payload.trim();
    } else if (event.payload && typeof event.payload === "object") {
      textId = (event.payload.id || "").trim();
      textEn = (event.payload.en || "").trim();
    }
    if (!textId) return;

    // Tampilkan di Mode Mini Subtitle Bening
    miniSubId.textContent = textId;

    // Update Bubble Aktif dengan Terjemahan Tebal
    if (currentBubbleEl) {
      const idEl = currentBubbleEl.querySelector(".speech-id-bold");
      if (idEl) idEl.textContent = textId;
      currentBubbleEl.scrollIntoView({ behavior: "smooth", block: "nearest" });

      // Simpan ke riwayat pertemuan
      const enEl = currentBubbleEl.querySelector(".speech-en-text");
      const savedEn = (enEl ? enEl.textContent : "") || textEn;
      meetingHistory.push({
        en: savedEn,
        id: textId,
        time: new Date().toLocaleTimeString(),
      });
    }
  });

  // 3. Event Kesalahan STT / API
  const errorHandler = (event) => {
    let errMsg = "";
    if (typeof event.payload === "string") {
      errMsg = event.payload;
    } else if (event.payload && typeof event.payload === "object") {
      errMsg = event.payload.message || JSON.stringify(event.payload);
    } else {
      errMsg = "Kesalahan koneksi / API Key";
    }

    miniSubId.textContent = `[Peringatan: ${errMsg}]`;
    statusIndicator.textContent = "Koneksi Bermasalah";
    statusIndicator.className = "status-indicator off";

    // Tampilkan notifikasi error di feed jika ada kegagalan API key
    if (errMsg.toLowerCase().includes("invalid api key") || errMsg.toLowerCase().includes("401") || errMsg.toLowerCase().includes("403")) {
      createOrUpdateFeedBubble(
        "Audio terdeteksi, tetapi API Key ditolak oleh server.",
        "⚠️ Silakan masukkan API Key yang valid melalui menu ⚙️ Pengaturan Provider."
      );
    }
  };

  listen("stt_error", errorHandler);
  listen("error", errorHandler);
}

function createOrUpdateFeedBubble(textEn, textId) {
  if (emptyStatePlaceholder) emptyStatePlaceholder.style.display = "none";

  // Tandai bubble sebelumnya sebagai selesai
  if (currentBubbleEl) {
    currentBubbleEl.classList.remove("active-bubble");
  }

  const bubble = document.createElement("div");
  bubble.className = "speech-bubble active-bubble";

  bubble.innerHTML = `
    <div class="speech-en-small">
      <span class="tag-en">EN</span>
      <span class="speech-en-text">${escapeHtml(textEn)}</span>
    </div>
    <div class="speech-id-bold">${escapeHtml(textId || "Menerjemahkan ke Bahasa Indonesia...")}</div>
  `;

  streamFeed.appendChild(bubble);
  bubble.scrollIntoView({ behavior: "smooth", block: "nearest" });
  currentBubbleEl = bubble;
}

function clearTranscriptFeed() {
  streamFeed.innerHTML = `
    <div class="empty-state" id="emptyStatePlaceholder">
      <div class="empty-icon">🎧</div>
      <h3>Siap Menerjemahkan Percakapan Live</h3>
      <p>Pilih sumber suara (Speaker atau Mic), lalu klik tombol <strong>Mulai Terjemah</strong>.<br/>Teks bahasa Inggris dan terjemahan bahasa Indonesia akan mengalir otomatis di bawah ini.</p>
    </div>
  `;
  miniSubEn.textContent = "Waiting for speech...";
  miniSubId.textContent = "Menunggu pembicara bahasa Inggris...";
  meetingHistory = [];
  currentBubbleEl = null;
}

// =============================================================================
// MODE MINI (SUBTITLE BENING TRANSPARAN)
// =============================================================================
async function toggleMiniMode(mini) {
  isMiniMode = mini;
  if (mini) {
    fullView.classList.add("hidden");
    miniView.classList.remove("hidden");
    document.body.style.background = "transparent";
  } else {
    miniView.classList.add("hidden");
    fullView.classList.remove("hidden");
  }

  try {
    await invoke("set_mini_mode", { mini });
  } catch (err) {
    console.error("Gagal toggle mini mode:", err);
  }
}

// =============================================================================
// SISTEM LISENSI & TRIAL 7 HARI (ED25519 & HWID)
// =============================================================================
async function loadLicenseStatus() {
  try {
    const status = await invoke("get_license_status");
    if (!status) return;

    // HWID (ID Perangkat) — nama field mengikuti struct Rust `machine`.
    if (status.machine && licMachineHwid) {
      licMachineHwid.textContent = status.machine;
    }

    if (status.licensed) {
      // Lisensi Permanen Aktif
      trialBadge.textContent = "⭐ Pro";
      trialBadge.className = "license-badge pro";
      licStatusTitle.textContent = "Lisensi Komersial Aktif (Pro)";
      licStatusSubtitle.textContent = "Aplikasi terdaftar permanen seumur hidup untuk perangkat ini.";
      licDaysNumber.textContent = "∞";
      licActivationFeedback.textContent = "✓ Lisensi aktif dan valid untuk perangkat ini.";
      licActivationFeedback.className = "key-hint-status ok";
    } else {
      // Mode Percobaan
      const days = status.trial_days_left !== undefined ? status.trial_days_left : 7;
      licDaysNumber.textContent = days;
      if (days <= 0) {
        trialBadge.textContent = "⚠️ Habis";
        trialBadge.className = "license-badge expired";
        licStatusTitle.textContent = "Masa Percobaan Telah Berakhir";
        licStatusSubtitle.textContent = "Silakan hubungi pengembang (Zaki Zain) untuk mendapatkan kode lisensi permanen.";
      } else {
        trialBadge.textContent = `⏳ ${days} Hari`;
        trialBadge.className = "license-badge";
        licStatusTitle.textContent = `Masa Percobaan Aktif (${days} Hari Tersisa)`;
      }
    }
  } catch (err) {
    console.error("Gagal membaca status lisensi:", err);
  }
}

async function copyHwidToClipboard() {
  const hwid = licMachineHwid.textContent;
  try {
    await navigator.clipboard.writeText(hwid);
    btnCopyHwid.textContent = "✓ Disalin!";
    setTimeout(() => { btnCopyHwid.textContent = "📋 Salin ID"; }, 2000);
  } catch {
    alert("Hardware ID: " + hwid);
  }
}

async function activateLicenseKey() {
  const code = (inputLicenseCode.value || "").trim();
  if (!code) {
    licActivationFeedback.textContent = "Silakan masukkan kode lisensi.";
    licActivationFeedback.className = "key-hint-status warn";
    return;
  }

  licActivationFeedback.textContent = "Memverifikasi kriptografi Ed25519...";
  licActivationFeedback.className = "key-hint-status";

  try {
    const status = await invoke("activate_license", { key: code });
    if (status && status.licensed) {
      licActivationFeedback.textContent = "✓ Berhasil! Lisensi komersial Pro aktif permanen.";
      licActivationFeedback.className = "key-hint-status ok";
      inputLicenseCode.value = "";
      await loadLicenseStatus();
    } else {
      licActivationFeedback.textContent = "Kode lisensi tidak valid untuk Hardware ID perangkat ini.";
      licActivationFeedback.className = "key-hint-status err";
    }
  } catch (err) {
    licActivationFeedback.textContent = "Gagal aktivasi: " + err;
    licActivationFeedback.className = "key-hint-status err";
  }
}

// =============================================================================
// MODAL NOTULENSI RAPAT (.DOCX & .TXT)
// =============================================================================
async function openMeetingSummaryModal() {
  showModal(summaryModal);

  if (meetingHistory.length === 0) {
    summaryText.value = "Belum ada riwayat percakapan yang tercatat.\nMulai sesi terjemah terlebih dahulu untuk menghasilkan percakapan rapat.";
    return;
  }

  summaryLoading.classList.remove("hidden");
  summaryText.value = "";

  // Pisahkan transkrip bahasa Inggris dan terjemahan Indonesia.
  const enTranscript = meetingHistory.map(m => m.en).filter(Boolean).join("\n");
  const idTranscript = meetingHistory.map(m => m.id).filter(Boolean).join("\n");

  try {
    const summary = await invoke("generate_meeting_summary", {
      enTranscript: enTranscript,
      idTranscript: idTranscript,
    });
    summaryLoading.classList.add("hidden");
    summaryText.value = (summary && summary.trim()) ? summary : "";
  } catch (err) {
    summaryLoading.classList.add("hidden");
    console.error("Gagal generate ringkasan AI:", err);
    // Tampilkan pesan kegagalan yang sebenarnya agar mudah didiagnosis.
    const pesanAsli = (typeof err === "string") ? err : ((err && err.message) ? err.message : String(err));
    summaryText.value = [
      "# NOTULENSI RAPAT",
      "",
      `⚠️ **Gagal membuat notulen: ${pesanAsli}**`,
      "",
      "Kemungkinan penyebab:",
      "1. API Key provider ringkasan belum tersimpan atau tidak valid — buka menu ⚙️ Pengaturan Provider.",
      "2. Kuota API habis / kunci ditolak server (401, 403, 429).",
      "3. Koneksi internet terputus saat proses berjalan.",
      "",
      "Catatan: versi web memerlukan API Key; mode 100% offline tidak tersedia di browser.",
    ].join("\n");
  }
}

// Membangun Notulensi Rapat terstruktur secara lokal (tanpa AI/kuota)
function buildLocalSummary() {
  const tanggal = new Date().toLocaleDateString("id-ID", {
    weekday: "long", day: "numeric", month: "long", year: "numeric",
  });
  
  // Ambil konten asli dari meeting history (bukan hanya ID)
  const poinId = meetingHistory
    .filter(m => m.id && m.id.trim().length > 0)
    .map(m => m.id.trim());

  // Buat narasi paragraf dengan kalimat yang relevan
  const narasi = poinId.length ? poinId.join(" ") : "";
  
  // Pecah menjadi topik dengan kalimat yang relevan (kelompok 3-5 kalimat)
  const topik = [];
  for (let i = 0; i < poinId.length; i += 3) {
    const topikKalimat = poinId.slice(i, Math.min(i + 5, poinId.length));
    if (topikKalimat.length > 0) {
      topik.push(topikKalimat);
    }
  }
  
  const daftarPembahasan = topik.map((g, i) => 
    `### ${i + 1}. Topik Pembahasan ${i + 1}\n**Pembahasan:** ${g.join(" ")}`
  );

  return [
    "# NOTULENSI RAPAT",
    `**Tanggal:** ${tanggal}`,
    "**Waktu:** Sesi Diskusi",
    "**Judul Rapat:** Ringkasan Pembahasan",
    "**Peserta:** Peserta rapat",
    "",
    "## Ringkasan Eksekutif",
    narasi || "(Belum ada percakapan yang tercatat.)",
    "",
    "## Daftar Pembahasan",
    ...(daftarPembahasan.length ? daftarPembahasan : ["### 1. (Belum ada pembahasan)"]),
    "",
    "## Tindak Lanjut (Action Items)",
    "- (Tidak ada tindak lanjut yang terdeteksi secara otomatis)",
    "",
    "## Catatan",
    "- Dokumen ini disusun secara lokal tanpa layanan AI. Untuk notulen yang lebih akurat dan naratif, aktifkan koneksi internet dan API Key provider ringkasan.",
  ].join("\n");
}

async function exportSummaryFile(format) {
  const content = summaryText.value.trim();
  if (!content) {
    alert("Tidak ada teks ringkasan untuk diekspor.");
    return;
  }

  try {
    const savedPath = await invoke("save_summary_file", {
      format: format,
      content: content,
    });
    alert(`✓ Notulensi rapat berhasil disimpan di:\n${savedPath}`);
  } catch (err) {
    console.error("Gagal simpan file notulensi:", err);
    alert("Gagal menyimpan file notulensi: " + err);
  }
}

// =============================================================================
// PENGATURAN UMUM
// =============================================================================
async function loadAppSettings() {
  try {
    const settings = await invoke("get_settings");
    if (settings) {
      if (settings.source) {
        currentSource = settings.source;
        if (currentSource === "mic") {
          btnSourceMic.classList.add("active");
          btnSourceSpeaker.classList.remove("active");
        } else {
          btnSourceSpeaker.classList.add("active");
          btnSourceMic.classList.remove("active");
        }
      }
      if (settings.stt_provider) {
        selectProvider(settings.stt_provider);
      }
      if (settings.always_on_top !== undefined && onTopCheck) {
        onTopCheck.checked = settings.always_on_top;
      }
    }
  } catch (err) {
    console.error("Gagal memuat pengaturan:", err);
  }
}

// Helper Modal
function showModal(el) {
  if (el) el.classList.remove("hidden");
}

function hideModal(el) {
  if (el) el.classList.add("hidden");
}

function escapeHtml(text) {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#039;");
}

// Jalankan inisialisasi saat DOM siap
window.addEventListener("DOMContentLoaded", initApp);
