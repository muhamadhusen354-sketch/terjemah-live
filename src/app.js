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
const outId = document.getElementById("outId");
const sourceEl = document.getElementById("source");
const onTopEl = document.getElementById("onTop");

function setRunning(on) {
  statusEl.textContent = on ? "Berjalan" : "Siap";
  statusEl.className = "status " + (on ? "on" : "off");
  btnStart.disabled = on;
  btnStop.disabled = !on;
  sourceEl.disabled = on;
  btnStop.classList.toggle("danger", on);
}

function append(el, text) {
  if (el.classList.contains("placeholder")) {
    el.textContent = "";
    el.classList.remove("placeholder");
  }
  el.textContent += (el.textContent ? "\n" : "") + text;
  el.scrollTop = el.scrollHeight;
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

onTopEl.addEventListener("change", async () => {
  try {
    await invoke("set_always_on_top", { on: onTopEl.checked });
  } catch (e) {
    alert("Gagal mengatur jendela: " + e);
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
    if (p.en) append(outEn, p.en);
  });
  await listen("translation", (ev) => {
    const p = ev.payload || {};
    if (p.id) append(outId, p.id);
  });
  await listen("error", (ev) => {
    const err = String(ev.payload || "");
    statusEl.textContent = "Gangguan: " + (err.length > 30 ? err.slice(0, 30) + "..." : err);
    statusEl.className = "status off";
    console.error("TerjemahLive error:", ev.payload);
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
