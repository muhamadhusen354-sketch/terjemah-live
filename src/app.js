// Terjemah Live - Client Controller
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

// Element References
const fullView = document.getElementById("fullView");
const miniView = document.getElementById("miniView");
const statusEl = document.getElementById("status");
const trialBadge = document.getElementById("trialBadge");

const btnStart = document.getElementById("btnStart");
const btnStop = document.getElementById("btnStop");
const btnClear = document.getElementById("btnClear");
const btnMini = document.getElementById("btnMini");
const btnRestoreFull = document.getElementById("btnRestoreFull");
const btnMiniToggleStart = document.getElementById("btnMiniToggleStart");
const btnSettings = document.getElementById("btnSettings");
const settingsEl = document.getElementById("settings");

const onTopEl = document.getElementById("onTop");
const sourceEl = document.getElementById("source");
const outEn = document.getElementById("outEn");
const outId = document.getElementById("outId");
const miniText = document.getElementById("miniText");

// Tabs & Settings
const tabBtnApiKey = document.getElementById("tabBtnApiKey");
const tabBtnLicense = document.getElementById("tabBtnLicense");
const tabContentApiKey = document.getElementById("tabContentApiKey");
const tabContentLicense = document.getElementById("tabContentLicense");
const btnOpenGroq = document.getElementById("btnOpenGroq");

const sttProviderEl = document.getElementById("sttProvider");
const secGroqKey = document.getElementById("secGroqKey");
const secOpenAiKey = document.getElementById("secOpenAiKey");
const secCustomKey = document.getElementById("secCustomKey");

const apiKeyGroq = document.getElementById("apiKeyGroq");
const btnSaveGroqKey = document.getElementById("btnSaveGroqKey");
const keyStatusGroq = document.getElementById("keyStatusGroq");

const apiKeyOpenAi = document.getElementById("apiKeyOpenAi");
const btnSaveOpenAiKey = document.getElementById("btnSaveOpenAiKey");
const keyStatusOpenAi = document.getElementById("keyStatusOpenAi");

const customBaseUrl = document.getElementById("customBaseUrl");
const customSttModel = document.getElementById("customSttModel");
const apiKeyCustom = document.getElementById("apiKeyCustom");
const btnSaveCustomConfig = document.getElementById("btnSaveCustomConfig");

// License Elements
const licMachineId = document.getElementById("licMachineId");
const licStatusText = document.getElementById("licStatusText");
const licTrialDays = document.getElementById("licTrialDays");
const licKeyInput = document.getElementById("licKeyInput");
const btnActivateLic = document.getElementById("btnActivateLic");
const licActivateMsg = document.getElementById("licActivateMsg");

// Summary Modal Elements
const btnSummary = document.getElementById("btnSummary");
const summaryModal = document.getElementById("summaryModal");
const btnCloseModal = document.getElementById("btnCloseModal");
const summaryLoading = document.getElementById("summaryLoading");
const summaryText = document.getElementById("summaryText");
const btnDownloadTxt = document.getElementById("btnDownloadTxt");
const btnDownloadDocx = document.getElementById("btnDownloadDocx");

// Internal Transcripts Cache
let fullTranscriptEn = "";
let fullTranscriptId = "";

// Helper UI state
function setRunning(on) {
  statusEl.textContent = on ? "Berjalan" : "Siap";
  statusEl.className = "status " + (on ? "on" : "off");
  btnStart.disabled = on;
  btnStop.disabled = !on;
  sourceEl.disabled = on;
  btnStop.classList.toggle("danger", on);
  btnMiniToggleStart.innerHTML = on ? "&#x25A0;" : "&#x25B6;";
  btnMiniToggleStart.title = on ? "Stop Terjemahan" : "Mulai Terjemahan";
}

function append(el, text) {
  if (el.classList.contains("placeholder")) {
    el.textContent = "";
    el.classList.remove("placeholder");
  }
  el.textContent += (el.textContent ? "\n" : "") + text;
  el.scrollTop = el.scrollHeight;
}

// Mode Floating Mini View
async function switchMiniMode(isMini) {
  try {
    await invoke("set_mini_mode", { mini: isMini });
    if (isMini) {
      fullView.classList.add("hidden");
      miniView.classList.remove("hidden");
    } else {
      miniView.classList.add("hidden");
      fullView.classList.remove("hidden");
    }
  } catch (e) {
    alert("Gagal mengubah mode tampilan: " + e);
  }
}

btnMini.addEventListener("click", () => switchMiniMode(true));
btnRestoreFull.addEventListener("click", () => switchMiniMode(false));

// Tabs switching
tabBtnApiKey.addEventListener("click", () => {
  tabBtnApiKey.classList.add("active");
  tabBtnLicense.classList.remove("active");
  tabContentApiKey.classList.remove("hidden");
  tabContentLicense.classList.add("hidden");
});

tabBtnLicense.addEventListener("click", () => {
  tabBtnLicense.classList.add("active");
  tabBtnApiKey.classList.remove("active");
  tabContentLicense.classList.remove("hidden");
  tabContentApiKey.classList.add("hidden");
});

// Toggle Settings Panel
btnSettings.addEventListener("click", () => {
  settingsEl.classList.toggle("hidden");
});

// Buka link Groq API Keys via browser sistem
btnOpenGroq.addEventListener("click", async () => {
  try {
    await invoke("open_external_url", { url: "https://console.groq.com/keys" });
  } catch (_) {
    window.open("https://console.groq.com/keys", "_blank");
  }
});

// Provider Selector Switch
function updateProviderSections() {
  const prov = sttProviderEl.value;
  secGroqKey.classList.toggle("hidden", prov !== "groq");
  secOpenAiKey.classList.toggle("hidden", prov !== "openai");
  secCustomKey.classList.toggle("hidden", prov !== "custom");
}

sttProviderEl.addEventListener("change", async () => {
  updateProviderSections();
  try {
    const s = await invoke("get_settings", {});
    s.stt_provider = sttProviderEl.value;
    await invoke("save_settings", { settings: s });
  } catch (e) {
    console.error("Gagal menyimpan pilihan provider:", e);
  }
});

// API Key Check & Save
async function refreshKeyStatus() {
  try {
    const hasGroq = await invoke("has_api_key", { provider: "groq" });
    keyStatusGroq.textContent = hasGroq ? "API Key Groq Tersimpan \u2713" : "API Key Groq belum diisi";
    keyStatusGroq.className = "muted " + (hasGroq ? "ok" : "warn");

    const hasOpenAi = await invoke("has_api_key", { provider: "openai" });
    keyStatusOpenAi.textContent = hasOpenAi ? "API Key OpenAI Tersimpan \u2713" : "API Key OpenAI belum diisi";
    keyStatusOpenAi.className = "muted " + (hasOpenAi ? "ok" : "warn");
  } catch (e) {
    console.error("Gagal memeriksa key:", e);
  }
}

btnSaveGroqKey.addEventListener("click", async () => {
  const key = apiKeyGroq.value.trim();
  if (!key) return alert("Silakan tempel API Key Groq terlebih dahulu.");
  try {
    await invoke("save_api_key", { provider: "groq", key });
    apiKeyGroq.value = "";
    await refreshKeyStatus();
    alert("API Key Groq berhasil disimpan.");
  } catch (e) {
    alert("Gagal menyimpan Groq key: " + e);
  }
});

btnSaveOpenAiKey.addEventListener("click", async () => {
  const key = apiKeyOpenAi.value.trim();
  if (!key) return alert("Silakan tempel API Key OpenAI terlebih dahulu.");
  try {
    await invoke("save_api_key", { provider: "openai", key });
    apiKeyOpenAi.value = "";
    await refreshKeyStatus();
    alert("API Key OpenAI berhasil disimpan.");
  } catch (e) {
    alert("Gagal menyimpan OpenAI key: " + e);
  }
});

btnSaveCustomConfig.addEventListener("click", async () => {
  try {
    const s = await invoke("get_settings", {});
    s.custom_base_url = customBaseUrl.value.trim();
    s.custom_stt_model = customSttModel.value.trim() || "whisper-1";
    await invoke("save_settings", { settings: s });

    const key = apiKeyCustom.value.trim();
    if (key) {
      await invoke("save_api_key", { provider: "custom", key });
      apiKeyCustom.value = "";
    }
    alert("Konfigurasi Custom API berhasil disimpan.");
  } catch (e) {
    alert("Gagal menyimpan konfigurasi custom: " + e);
  }
});

// Lisensi & Status Trial 7 Hari
async function refreshLicense() {
  try {
    const st = await invoke("get_license_status", {});
    licMachineId.textContent = st.machine;

    if (st.licensed) {
      licStatusText.textContent = "Lisensi Pro Permanen";
      licStatusText.className = "text-green";
      licTrialDays.textContent = "Aktif Selamanya";
      trialBadge.textContent = "Pro Aktif";
      trialBadge.className = "badge pro";
    } else if (st.trial_days_left > 0) {
      licStatusText.textContent = "Trial Gratis";
      licStatusText.className = "text-green";
      licTrialDays.textContent = st.trial_days_left + " Hari Lagi";
      trialBadge.textContent = "Trial: " + st.trial_days_left + " Hari";
      trialBadge.className = "badge";
    } else {
      licStatusText.textContent = "Masa Trial Habis";
      licStatusText.className = "text-red";
      licTrialDays.textContent = "0 Hari (Expired)";
      trialBadge.textContent = "Trial Habis";
      trialBadge.className = "badge expired";
    }
  } catch (e) {
    console.error("Gagal memeriksa lisensi:", e);
  }
}

btnActivateLic.addEventListener("click", async () => {
  const key = licKeyInput.value.trim();
  if (!key) return alert("Masukkan kode lisensi.");
  try {
    const res = await invoke("activate_license", { key });
    licActivateMsg.textContent = "Lisensi berhasil diaktifkan!";
    licActivateMsg.className = "muted ok";
    licKeyInput.value = "";
    await refreshLicense();
    alert("Selamat! Lisensi Pro berhasil diaktifkan di perangkat ini.");
  } catch (e) {
    licActivateMsg.textContent = "Aktivasi gagal: " + e;
    licActivateMsg.className = "muted text-red";
    alert("Gagal aktivasi: " + e);
  }
});

// Audio & Windows Options
sourceEl.addEventListener("change", async () => {
  try {
    const s = await invoke("get_settings", {});
    s.source = sourceEl.value;
    await invoke("save_settings", { settings: s });
  } catch (e) {
    alert("Gagal menyimpan sumber suara: " + e);
  }
});

onTopEl.addEventListener("change", async () => {
  try {
    await invoke("set_always_on_top", { on: onTopEl.checked });
  } catch (e) {
    alert("Gagal mengatur jendela: " + e);
  }
});

// Start / Stop
async function startSession() {
  btnStart.disabled = true;
  try {
    await invoke("start_translate", {});
    setRunning(true);
  } catch (e) {
    btnStart.disabled = false;
    alert(String(e));
  }
}

async function stopSession() {
  try {
    await invoke("stop_translate", {});
    setRunning(false);
  } catch (e) {
    alert("Gagal menghentikan: " + e);
  }
}

btnStart.addEventListener("click", startSession);
btnStop.addEventListener("click", stopSession);

btnMiniToggleStart.addEventListener("click", async () => {
  const running = await invoke("is_running", {});
  if (running) {
    await stopSession();
  } else {
    await startSession();
  }
});

// Clear Text
btnClear.addEventListener("click", () => {
  outEn.textContent = "Teks Inggris dari suara akan muncul di sini...";
  outEn.classList.add("placeholder");
  outId.textContent = "Hasil terjemahan Indonesia langsung muncul di sini...";
  outId.classList.add("placeholder");
  miniText.textContent = "Menunggu pembicara...";
  fullTranscriptEn = "";
  fullTranscriptId = "";
});

// Ringkasan Notulensi AI (.docx & .txt)
btnSummary.addEventListener("click", async () => {
  summaryModal.classList.remove("hidden");
  summaryLoading.classList.remove("hidden");
  summaryText.value = "";

  try {
    const summary = await invoke("generate_meeting_summary", {
      enTranscript: fullTranscriptEn,
      idTranscript: fullTranscriptId,
    });
    summaryText.value = summary;
  } catch (e) {
    summaryText.value = "Gagal membuat ringkasan: " + e;
  } finally {
    summaryLoading.classList.add("hidden");
  }
});

btnCloseModal.addEventListener("click", () => {
  summaryModal.classList.add("hidden");
});

btnDownloadTxt.addEventListener("click", async () => {
  const content = summaryText.value.trim();
  if (!content) return alert("Konten ringkasan masih kosong.");
  try {
    const path = await invoke("save_summary_file", { content, format: "txt" });
    if (path) {
      alert("File TXT berhasil disimpan di:\n" + path);
    }
  } catch (e) {
    alert("Gagal menyimpan TXT: " + e);
  }
});

btnDownloadDocx.addEventListener("click", async () => {
  const content = summaryText.value.trim();
  if (!content) return alert("Konten ringkasan masih kosong.");
  try {
    const path = await invoke("save_summary_file", { content, format: "docx" });
    if (path) {
      alert("Dokumen Word (.docx) berhasil disimpan di:\n" + path);
    }
  } catch (e) {
    alert("Gagal menyimpan dokumen Word: " + e);
  }
});

// Event Listeners dari Rust Backend
window.addEventListener("DOMContentLoaded", async () => {
  await listen("transcript", (ev) => {
    const p = ev.payload || {};
    if (p.en) {
      append(outEn, p.en);
      fullTranscriptEn += (fullTranscriptEn ? "\n" : "") + p.en;
    }
  });

  await listen("translation", (ev) => {
    const p = ev.payload || {};
    if (p.id) {
      append(outId, p.id);
      miniText.textContent = p.id;
      fullTranscriptId += (fullTranscriptId ? "\n" : "") + p.id;
    }
  });

  await listen("error", (ev) => {
    const err = String(ev.payload || "");
    statusEl.textContent = "Gangguan: " + (err.length > 25 ? err.slice(0, 25) + "..." : err);
    statusEl.className = "status off";
    console.error("TerjemahLive error:", ev.payload);
  });

  // Muat status dan settings awal
  await refreshKeyStatus();
  await refreshLicense();

  try {
    const s = await invoke("get_settings", {});
    if (s.source) sourceEl.value = s.source;
    if (s.stt_provider) sttProviderEl.value = s.stt_provider;
    if (s.custom_base_url) customBaseUrl.value = s.custom_base_url;
    if (s.custom_stt_model) customSttModel.value = s.custom_stt_model;
    updateProviderSections();
  } catch (_) {}

  try {
    setRunning(await invoke("is_running", {}));
  } catch (_) {
    setRunning(false);
  }
});
