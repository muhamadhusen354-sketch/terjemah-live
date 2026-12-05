// Tahap 2: kelola API Key, Start/Stop, dan tampilkan hasil transkripsi langsung.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const statusEl = document.getElementById("status");
const btnStart = document.getElementById("btnStart");
const btnStop = document.getElementById("btnStop");
const btnSettings = document.getElementById("btnSettings");
const settingsEl = document.getElementById("settings");
const apiKeyEl = document.getElementById("apiKey");
const btnSaveKey = document.getElementById("btnSaveKey");
const keyStatusEl = document.getElementById("keyStatus");
const outEn = document.getElementById("outEn");
const sourceEl = document.getElementById("source");

function setRunning(on) {
  statusEl.textContent = on ? "Berjalan" : "Siap";
  statusEl.className = "status " + (on ? "on" : "off");
  btnStart.disabled = on;
  btnStop.disabled = !on;
  sourceEl.disabled = on;
  btnStop.classList.toggle("danger", on);
}

function appendEn(text) {
  if (outEn.classList.contains("placeholder")) {
    outEn.textContent = "";
    outEn.classList.remove("placeholder");
  }
  outEn.textContent += (outEn.textContent ? "\n" : "") + text;
  outEn.scrollTop = outEn.scrollHeight;
}

async function refreshKey() {
  try {
    const has = await invoke("has_api_key");
    keyStatusEl.textContent = has ? "API Key tersimpan \u2713" : "API Key belum diisi";
    keyStatusEl.className = "muted " + (has ? "ok" : "warn");
  } catch (_) {
    keyStatusEl.textContent = "Gagal memeriksa API Key";
  }
}

btnSettings.addEventListener("click", () => settingsEl.classList.toggle("hidden"));

sourceEl.addEventListener("change", async () => {
  try {
    await invoke("set_source", { source: sourceEl.value });
  } catch (e) {
    alert("Gagal menyimpan sumber suara: " + e);
  }
});

btnSaveKey.addEventListener("click", async () => {
  const key = apiKeyEl.value.trim();
  if (!key) {
    alert("Tempel API Key terlebih dahulu.");
    return;
  }
  try {
    await invoke("save_api_key", { key });
    apiKeyEl.value = "";
    await refreshKey();
    alert("API Key tersimpan.");
  } catch (e) {
    alert("Gagal menyimpan: " + e);
  }
});

btnStart.addEventListener("click", async () => {
  btnStart.disabled = true;
  try {
    await invoke("start_translate", {});
    setRunning(true);
  } catch (e) {
    btnStart.disabled = false;
    alert(String(e));
  }
});

btnStop.addEventListener("click", async () => {
  try {
    await invoke("stop_translate", {});
    setRunning(false);
  } catch (e) {
    alert("Gagal menghentikan: " + e);
  }
});

window.addEventListener("DOMContentLoaded", async () => {
  await listen("transcript", (ev) => {
    const p = ev.payload || {};
    if (p.en) appendEn(p.en);
  });
  await listen("error", (ev) => {
    statusEl.textContent = "Gangguan";
    statusEl.className = "status off";
    alert("Terjadi gangguan: " + (ev.payload || ""));
  });
  await refreshKey();
  try {
    const s = await invoke("get_settings", {});
    if (s && s.source) sourceEl.value = s.source;
  } catch (_) {}
  try {
    setRunning(await invoke("is_running", {}));
  } catch (_) {
    setRunning(false);
  }
});
