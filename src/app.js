// Tahap 1: memanggil perintah Rust Start/Stop dan memperbarui tampilan.
const { invoke } = window.__TAURI__.core;

const statusEl = document.getElementById("status");
const btnStart = document.getElementById("btnStart");
const btnStop = document.getElementById("btnStop");

function setRunning(on) {
  statusEl.textContent = on ? "Berjalan" : "Siap";
  statusEl.className = "status " + (on ? "on" : "off");
  btnStart.disabled = on;
  btnStop.disabled = !on;
  btnStop.classList.toggle("danger", on);
}

btnStart.addEventListener("click", async () => {
  try {
    await invoke("start_translate", {});
    setRunning(true);
  } catch (e) {
    alert("Gagal memulai: " + e);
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

// Sinkronkan tampilan dengan status sebenarnya saat jendela dibuka.
window.addEventListener("DOMContentLoaded", async () => {
  try {
    setRunning(await invoke("is_running", {}));
  } catch (_) {
    setRunning(false);
  }
});
