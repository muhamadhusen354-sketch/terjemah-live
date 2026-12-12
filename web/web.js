/* Terjemah Live Web — lapisan versi web (PWA statis, browser-only).
   Menggantikan perintah Rust (Tauri) dengan JavaScript murni sehingga app.js yang
   sama berjalan apa adanya di browser tanpa build step, tanpa server, dan tanpa CDN.
   Perintah Tauri ditiru lewat window.__TAURI__ (core.invoke + event.listen).
   Catatan: tidak ada kunci privat di sini; hanya kunci publik Ed25519 untuk verifikasi. */
(function () {
'use strict';

// ===== PENGATURAN LISENSI =====
// Kunci publik Ed25519 (32 byte) yang sama dengan src-tauri/src/license.rs
const PUBKEY = [164, 164, 52, 191, 157, 91, 18, 113, 146, 56, 164, 93, 136, 150, 227, 184, 49, 222, 158, 49, 44, 51, 159, 180, 152, 255, 128, 117, 196, 120, 83, 72];
const TRIAL_DAYS = 7;

// ===== KONSTANTA PENYIMPANAN (localStorage) =====
const K_SETTINGS = 'tl_settings';   // JSON pengaturan
const K_LIC = 'tl_lic';             // JSON { first_run, key, machine }
const keyName = p => 'tl_key_' + p; // tl_key_<provider>

// ===== KONSTANTA ENDPOINT =====
const PROVIDER_BASE = { groq: 'https://api.groq.com/openai/v1', openai: 'https://api.openai.com/v1' };
const GEMINI = 'https://generativelanguage.googleapis.com/v1beta';

// ===== PARAMETER LIVE TRANSLATION =====
const CHUNK_MS = 5000;   // Panjang potongan audio rolling (≈5 detik)
const STT_TIMEOUT_MS = 7000; // Batas toleransi request STT sebelum di-drop (anti-lag)
const MIN_CHUNK_BYTES = 2000; // Abaikan potongan yang terlalu kecil
const SILENCE_AVG = 12;  // Ambang rata-rata energi AnalyserNode (di atas ini = ada bicara)

// =============================================================================
// FUNGSI MURNI (dapat diuji di Node; diambil dari paket-web notulen)
// =============================================================================

// ---------- ZIP tanpa kompresi (cukup untuk .docx)
const CRC_T = (() => { const t = new Uint32Array(256); for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xEDB88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; } return t; })();
function crc32(b) { let c = 0xFFFFFFFF; for (let i = 0; i < b.length; i++) c = CRC_T[(c ^ b[i]) & 255] ^ (c >>> 8); return (c ^ 0xFFFFFFFF) >>> 0; }
function zipStore(files) {
  const enc = new TextEncoder(), now = new Date();
  const dt = ((now.getFullYear() - 1980) << 9) | ((now.getMonth() + 1) << 5) | now.getDate();
  const tm = (now.getHours() << 11) | (now.getMinutes() << 5) | (now.getSeconds() >> 1);
  const parts = [], cd = []; let off = 0;
  for (const [name, text] of files) {
    const nb = enc.encode(name), data = enc.encode(text), crc = crc32(data);
    const lh = new DataView(new ArrayBuffer(30));
    lh.setUint32(0, 0x04034b50, true); lh.setUint16(4, 20, true); lh.setUint16(6, 0x0800, true); lh.setUint16(8, 0, true);
    lh.setUint16(10, tm, true); lh.setUint16(12, dt, true); lh.setUint32(14, crc, true);
    lh.setUint32(18, data.length, true); lh.setUint32(22, data.length, true); lh.setUint16(26, nb.length, true); lh.setUint16(28, 0, true);
    parts.push(new Uint8Array(lh.buffer), nb, data);
    const ch = new DataView(new ArrayBuffer(46));
    ch.setUint32(0, 0x02014b50, true); ch.setUint16(4, 20, true); ch.setUint16(6, 20, true); ch.setUint16(8, 0x0800, true); ch.setUint16(10, 0, true);
    ch.setUint16(12, tm, true); ch.setUint16(14, dt, true); ch.setUint32(16, crc, true);
    ch.setUint32(20, data.length, true); ch.setUint32(24, data.length, true); ch.setUint16(28, nb.length, true);
    ch.setUint32(42, off, true);
    cd.push(new Uint8Array(ch.buffer), nb);
    off += 30 + nb.length + data.length;
  }
  const cdSize = cd.reduce((a, p) => a + p.length, 0);
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true); end.setUint16(8, files.length, true); end.setUint16(10, files.length, true);
  end.setUint32(12, cdSize, true); end.setUint32(16, off, true);
  const all = [...parts, ...cd, new Uint8Array(end.buffer)];
  const out = new Uint8Array(all.reduce((a, p) => a + p.length, 0)); let o = 0;
  for (const p of all) { out.set(p, o); o += p.length; }
  return out;
}

// ---------- DOCX (port dari docx.rs)
const xesc = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
function dRuns(text, boldAll, size) {
  let out = '';
  text.split('**').forEach((part, i) => {
    if (!part) return;
    const b = boldAll || i % 2 === 1 ? '<w:b/>' : '';
    const sz = size ? `<w:sz w:val="${size}"/>` : '';
    out += `<w:r><w:rPr>${b}${sz}</w:rPr><w:t xml:space="preserve">${xesc(part)}</w:t></w:r>`;
  });
  return out;
}
const dPara = (inner, ppr) => `<w:p><w:pPr>${ppr}</w:pPr>${inner}</w:p>`;
function dTable(rows) {
  const cols = Math.max(1, ...rows.map(r => r.length)), w = Math.floor(9638 / cols);
  const b = n => `<w:${n} w:val="single" w:sz="4" w:space="0" w:color="808080"/>`;
  let x = `<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/><w:tblBorders>${['top', 'left', 'bottom', 'right', 'insideH', 'insideV'].map(b).join('')}</w:tblBorders></w:tblPr><w:tblGrid>`;
  x += `<w:gridCol w:w="${w}"/>`.repeat(cols) + '</w:tblGrid>';
  rows.forEach((r, i) => {
    x += '<w:tr>';
    for (let c = 0; c < cols; c++) {
      const shade = i === 0 ? '<w:shd w:val="clear" w:color="auto" w:fill="D9E2F3"/>' : '';
      x += `<w:tc><w:tcPr><w:tcW w:w="${w}" w:type="dxa"/>${shade}</w:tcPr>${dPara(dRuns(r[c] || '', i === 0, 20), '')}</w:tc>`;
    }
    x += '</w:tr>';
  });
  return x + '</w:tbl><w:p/>';
}
const isSep = cells => cells.every(c => c && /^[-:]+$/.test(c));
const rowCells = s => s.replace(/^\|+|\|+$/g, '').split('|').map(c => c.trim());
function markdownToDocx(md) {
  let body = ''; let tbl = [];
  for (const line of md.split('\n')) {
    const s = line.trim();
    if (s.startsWith('|')) { const cells = rowCells(s); if (isSep(cells)) continue; tbl.push(cells); continue; }
    if (tbl.length) { body += dTable(tbl); tbl = []; }
    if (!s) continue;
    if (s.startsWith('# ')) body += dPara(dRuns(s.slice(2), true, 32), '<w:spacing w:after="200"/><w:jc w:val="center"/>');
    else if (s.startsWith('## ')) body += dPara(dRuns(s.slice(3), true, 26), '<w:keepNext/><w:spacing w:before="240" w:after="80"/>');
    else if (s.startsWith('- ') || s.startsWith('* ')) body += dPara(dRuns('• ' + s.slice(2), false, null), '<w:ind w:left="360" w:hanging="240"/>');
    else body += dPara(dRuns(s, false, null), '<w:spacing w:after="80"/>');
  }
  if (tbl.length) body += dTable(tbl);
  const ns = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"', hd = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>';
  const doc = `${hd}<w:document ${ns}><w:body>${body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1134" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:body></w:document>`;
  const styles = `${hd}<w:styles ${ns}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Calibri"/><w:sz w:val="22"/><w:lang w:val="id-ID"/></w:rPr></w:rPrDefault></w:docDefaults></w:styles>`;
  const ct = `${hd}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>`;
  const rels = `${hd}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>`;
  const drels = `${hd}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>`;
  return zipStore([['[Content_Types].xml', ct], ['_rels/.rels', rels], ['word/document.xml', doc], ['word/_rels/document.xml.rels', drels], ['word/styles.xml', styles]]);
}

// ---------- PDF (port dari pdf.rs) — disimpan untuk kelengkapan export
const PW = 595.28, PH = 841.89, MG = 56.7;
function pdfText(s) {
  let o = '';
  for (const ch of s) {
    const cp = ch.codePointAt(0); let m;
    if (cp === 0x2018 || cp === 0x2019 || cp === 0x02BC) m = 0x27;
    else if (cp === 0x201C || cp === 0x201D) m = 0x22;
    else if (cp === 0x2013 || cp === 0x2014 || cp === 0x2022) m = 0x2D;
    else if (cp === 0x2026) m = 0x2E;
    else if (cp === 0x2265) m = 0x3E;
    else if (cp === 0x2264) m = 0x3C;
    else if (cp === 0xA0 || cp < 0x20) m = 0x20;
    else if (cp < 0x80) m = cp;
    else if (cp >= 0xA1 && cp <= 0xFF) m = cp;
    else m = 0x3F;
    if (m === 0x28 || m === 0x29 || m === 0x5C) o += '\\';
    o += String.fromCharCode(m);
  }
  return o;
}
function pWrap(text, size, avail, bold) {
  const maxc = Math.max(8, Math.floor(avail / (size * (bold ? 0.55 : 0.5))));
  const out = []; let cur = '';
  const cut = word => { const ch = Array.from(word); while (ch.length > maxc) out.push(ch.splice(0, maxc).join('')); return ch.join(''); };
  for (const word of text.split(/\s+/).filter(Boolean)) {
    const wl = Array.from(word).length;
    if (cur === '') cur = wl > maxc ? cut(word) : word;
    else if (Array.from(cur).length + 1 + wl <= maxc) cur += ' ' + word;
    else { out.push(cur); cur = wl > maxc ? cut(word) : word; }
  }
  if (cur !== '' || out.length === 0) out.push(cur);
  return out;
}
function pLayout(md) {
  const out = []; let tbl = [];
  const flush = () => {
    if (!tbl.length) return;
    tbl.forEach((r, i) => out.push({ size: 9, bold: i === 0, indent: 8, text: r.join('  |  ') }));
    out.push({ size: 6, bold: false, indent: 0, text: '' }); tbl = [];
  };
  for (const raw of md.split('\n')) {
    const s = raw.trim();
    if (s.startsWith('|')) { const cells = rowCells(s); if (isSep(cells)) continue; tbl.push(cells); continue; }
    flush();
    if (!s) { out.push({ size: 6, bold: false, indent: 0, text: '' }); continue; }
    if (s.startsWith('# ')) out.push({ size: 17, bold: true, indent: 0, text: s.slice(2) });
    else if (s.startsWith('## ')) out.push({ size: 12.5, bold: true, indent: 0, text: s.slice(3) });
    else if (s.startsWith('- ') || s.startsWith('* ')) out.push({ size: 10, bold: false, indent: 14, text: '- ' + s.slice(2) });
    else out.push({ size: 10, bold: false, indent: 0, text: s });
  }
  flush();
  return out;
}
function pPaginate(lines) {
  const avail = PW - 2 * MG, pages = []; let cur = '', y = PH - MG;
  for (const ln of lines) {
    const lh = ln.size * 1.4;
    for (const w of pWrap(ln.text, ln.size, avail - ln.indent, ln.bold)) {
      if (y - lh < MG) { pages.push(cur); cur = ''; y = PH - MG; }
      y -= lh;
      cur += `BT /${ln.bold ? 'F2' : 'F1'} ${ln.size.toFixed(1)} Tf 1 0 0 1 ${(MG + ln.indent).toFixed(2)} ${y.toFixed(2)} Tm (${pdfText(w)}) Tj ET\n`;
    }
  }
  if (cur !== '' || pages.length === 0) pages.push(cur);
  return pages;
}
function markdownToPdf(md) {
  const pages = pPaginate(pLayout(md)), n = pages.length, objs = [];
  objs.push('<< /Type /Catalog /Pages 2 0 R >>');
  objs.push(`<< /Type /Pages /Kids [ ${pages.map((_, p) => `${5 + 2 * p} 0 R`).join(' ')} ] /Count ${n} >>`);
  objs.push('<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>');
  objs.push('<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>');
  pages.forEach((st, p) => {
    objs.push(`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${PW.toFixed(2)} ${PH.toFixed(2)}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents ${6 + 2 * p} 0 R >>`);
    objs.push(`<< /Length ${st.length} >>\nstream\n${st}\nendstream`);
  });
  let pdf = '%PDF-1.4\n%\xE2\xE3\xCF\xD3\n'; const off = [0];
  objs.forEach((o, i) => { off[i + 1] = pdf.length; pdf += `${i + 1} 0 obj\n${o}\nendobj\n`; });
  const xref = pdf.length;
  pdf += `xref\n0 ${objs.length + 1}\n0000000000 65535 f \n`;
  for (let i = 1; i <= objs.length; i++) pdf += `${String(off[i]).padStart(10, '0')} 00000 n \n`;
  pdf += `trailer\n<< /Size ${objs.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF`;
  const bytes = new Uint8Array(pdf.length);
  for (let i = 0; i < pdf.length; i++) bytes[i] = pdf.charCodeAt(i) & 255;
  return bytes;
}

// ---------- Deteksi halusinasi Whisper
const HALLUCINATIONS = new Set([
  'terima kasih', 'terima kasih.', 'terima kasih!', 'terima kasih banyak.',
  'terima kasih sudah menonton', 'terima kasih telah menonton.',
  'thank you', 'thank you.', 'thank you!', 'thank you very much.',
  'thanks for watching', 'thanks for watching.',
  'subtitle by', 'subtitles by', 'you', 'subtitles by the amara.org community',
  '[blank_audio]', '(blank_audio)', 'blank_audio',
]);
function isHallucination(txt) {
  if (!txt) return true;
  const norm = txt.toLowerCase().trim().replace(/[.,!?;:\"'()\[\]]/g, '');
  if (!norm || norm.length <= 1) return true;
  if (HALLUCINATIONS.has(norm)) return true;
  for (const h of HALLUCINATIONS) {
    if (norm === h || norm === h.replace(/[.,!?;:\"'()\[\]]/g, '')) return true;
  }
  return false;
}

const pure = { crc32, zipStore, markdownToDocx, markdownToPdf, isHallucination };
if (typeof module !== 'undefined' && module.exports) module.exports = pure;
if (typeof window === 'undefined') return;

// =============================================================================
// BAGIAN BROWSER
// =============================================================================

// ---------- Helper penyimpanan & utilitas
const ls = {
  get(k) { try { return localStorage.getItem(k); } catch { return null; } },
  set(k, v) { try { localStorage.setItem(k, v); } catch { throw 'Penyimpanan browser penuh atau dimatikan.'; } },
  del(k) { try { localStorage.removeItem(k); } catch { /* abaikan */ } },
};
const nowS = () => Math.floor(Date.now() / 1000);
const b64u = s => { s = String(s).replace(/-/g, '+').replace(/_/g, '/'); while (s.length % 4) s += '='; return Uint8Array.from(atob(s), c => c.charCodeAt(0)); };
const J = (k, d) => { try { const v = JSON.parse(ls.get(k)); return v == null ? d : v; } catch { return d; } };

// ---------- Bus event (meniru pola event.listen Tauri; payload dibungkus {payload})
const L = {};
const emit = (n, payload) => (L[n] || []).forEach(f => { try { f({ payload }); } catch { /* abaikan */ } });

// ---------- Unduhan berkas via blob
function download(name, data, type) {
  const a = document.createElement('a');
  a.href = data instanceof Blob ? URL.createObjectURL(data) : URL.createObjectURL(new Blob([data], { type: type || 'application/octet-stream' }));
  a.download = name; a.style.display = 'none';
  document.body.appendChild(a); a.click();
  setTimeout(() => { URL.revokeObjectURL(a.href); a.remove(); }, 5000);
}
function blobToBase64(blob) {
  return new Promise((resolve, reject) => {
    const fr = new FileReader();
    fr.onload = () => { const s = String(fr.result); resolve(s.slice(s.indexOf(',') + 1)); };
    fr.onerror = () => reject('Gagal membaca data audio.');
    fr.readAsDataURL(blob);
  });
}

// ---------- Pengaturan (merge parsial persis store.rs::update_settings)
const DEFAULT_SETTINGS = {
  source: 'system',
  stt_provider: 'groq',
  custom_base_url: '',
  custom_stt_model: 'whisper-1',
  summary_provider: 'groq',
  custom_llm_model: 'gpt-4o-mini',
  always_on_top: false,
};
function readSettings() { return Object.assign({}, DEFAULT_SETTINGS, J(K_SETTINGS, {})); }
function writeSettings(s) { ls.set(K_SETTINGS, JSON.stringify(s)); }
function updateSettings(patch) {
  const cur = readSettings();
  const o = (patch && typeof patch === 'object') ? patch : {};
  const strOf = k => (typeof o[k] === 'string' ? o[k] : undefined);
  // stt_provider boleh datang lewat alias "provider"; hanya nilai non-kosong yang menimpa
  const src = strOf('source'); if (src !== undefined && src !== '') cur.source = src;
  const stt = (typeof o.stt_provider === 'string') ? o.stt_provider : (typeof o.provider === 'string' ? o.provider : undefined);
  if (stt !== undefined && stt !== '') cur.stt_provider = stt;
  // field berikut diset bahkan bila kosong (sesuai perilaku Rust)
  const cbu = strOf('custom_base_url'); if (cbu !== undefined) cur.custom_base_url = cbu;
  const csm = strOf('custom_stt_model'); if (csm !== undefined) cur.custom_stt_model = csm;
  const sp = strOf('summary_provider'); if (sp !== undefined) cur.summary_provider = sp;
  const clm = strOf('custom_llm_model'); if (clm !== undefined) cur.custom_llm_model = clm;
  if (typeof o.always_on_top === 'boolean') cur.always_on_top = o.always_on_top;
  writeSettings(cur);
  return cur;
}

// ---------- API key (localStorage)
function getKey(p) { const k = ls.get(keyName(p)); return k && k.trim() ? k : null; }
function setKey(p, key) { if (!key || !String(key).trim()) ls.del(keyName(p)); else ls.set(keyName(p), String(key).trim()); }

// ---------- Lisensi & Trial 7 Hari (Ed25519 di browser)
function randomMachineId() {
  const b = new Uint8Array(8);
  crypto.getRandomValues(b);
  return Array.from(b).map(x => x.toString(16).padStart(2, '0')).join('').toUpperCase(); // 16 karakter hex uppercase
}
function licLoad() {
  const l = J(K_LIC, {});
  let dirty = false;
  if (!l.first_run) { l.first_run = nowS(); dirty = true; }
  if (!l.machine) { l.machine = randomMachineId(); dirty = true; }
  if (l.key == null) { l.key = ''; dirty = true; }
  if (dirty) ls.set(K_LIC, JSON.stringify(l));
  return l;
}
function trialDaysLeft(firstRun) {
  return Math.max(0, Math.trunc(((firstRun + TRIAL_DAYS * 86400) - nowS() + 86399) / 86400));
}
async function verifyKey(key, machine) {
  const parts = String(key).trim().split('.');
  if (parts.length !== 3 || (parts[0] !== 'TL1' && parts[0] !== 'NSP1')) throw 'Format kode lisensi tidak valid.';
  let msg, sig;
  try { msg = b64u(parts[1]); sig = b64u(parts[2]); } catch { throw 'Kode lisensi rusak.'; }
  if (sig.length !== 64) throw 'Kode lisensi rusak.';
  let ok = false;
  try {
    const pk = await crypto.subtle.importKey('raw', new Uint8Array(PUBKEY), { name: 'Ed25519' }, false, ['verify']);
    ok = await crypto.subtle.verify({ name: 'Ed25519' }, pk, sig, msg);
  } catch { throw 'Browser ini belum mendukung verifikasi lisensi Ed25519. Perbarui browser Anda.'; }
  if (!ok) throw 'Tanda tangan lisensi tidak cocok.';
  let pl; try { pl = JSON.parse(new TextDecoder().decode(msg)); } catch { throw 'Isi lisensi rusak.'; }
  if (pl.machine && pl.machine !== machine) throw 'Lisensi ini hanya untuk komputer/perangkat lain.';
  if (pl.exp && pl.exp < nowS()) throw 'Lisensi sudah kedaluwarsa.';
  return pl;
}
async function licStatus() {
  const l = licLoad();
  const left = trialDaysLeft(l.first_run);
  try {
    const p = await verifyKey(l.key, l.machine);
    return { licensed: true, name: p.name || '', plan: p.plan || '', exp: p.exp || 0, trial_days_left: left, machine: l.machine };
  } catch {
    return { licensed: false, name: '', plan: '', exp: 0, trial_days_left: left, machine: l.machine };
  }
}
async function ensureLic() {
  const s = await licStatus();
  if (!s.licensed && !(s.trial_days_left > 0)) {
    throw 'Masa percobaan 7 hari telah habis. Masukkan kode lisensi untuk melanjutkan.';
  }
}

// =============================================================================
// INTI LIVE TRANSLATION (rolling recorder → STT → terjemahan)
// =============================================================================
let running = false;
let paused = false; // true saat sesi dijeda (rekaman dihentikan sementara)
let recTimer = null, vadTimer = null;
let curRec = null;
let audioCtx = null, analyser = null, analyserData = null;
let tracksToStop = [];
let inFlight = false, flightStart = 0, curCtl = null;
let speechDetected = false;
let lastTranslateErrAt = 0;
let cycleRef = null; // referensi fungsi siklus rekaman, dipakai saat melanjutkan (resume)

function pickMime() {
  const list = ['audio/webm;codecs=opus', 'audio/webm', 'audio/mp4', 'audio/ogg;codecs=opus'];
  return list.find(m => window.MediaRecorder && MediaRecorder.isTypeSupported(m)) || '';
}

// —— STT per potongan (bahasa Inggris) ——
async function sttChunk(provider, blob, mime, signal) {
  if (provider === 'offline') throw 'Mesin offline tidak tersedia di versi web. Pilih Groq/OpenAI/Deepgram/Gemini.';
  const key = getKey(provider);
  if (!key) throw `API key ${provider} belum diisi. Buka menu Pengaturan Provider.`;

  if (provider === 'deepgram') {
    const r = await fetch('https://api.deepgram.com/v1/listen?model=nova-2&language=en&smart_format=true', {
      method: 'POST',
      headers: { Authorization: 'Token ' + key, 'Content-Type': blob.type || mime || 'audio/webm' },
      body: blob,
      signal,
    });
    if (!r.ok) throw `Deepgram menolak (${r.status}).`;
    const v = await r.json().catch(() => ({}));
    return ((((v.results || {}).channels || [])[0] || {}).alternatives || [{}])[0].transcript || '';
  }

  if (provider === 'gemini') {
    const b64 = await blobToBase64(blob);
    const r = await fetch(`${GEMINI}/models/gemini-2.0-flash:generateContent`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'x-goog-api-key': key },
      body: JSON.stringify({
        contents: [{ parts: [
          { text: 'Transkripsikan audio ini ke teks bahasa Inggris. Hanya keluarkan teksnya.' },
          { inline_data: { mime_type: mime || 'audio/webm', data: b64 } },
        ] }],
      }),
      signal,
    });
    if (!r.ok) throw `Gemini menolak (${r.status}).`;
    const v = await r.json().catch(() => ({}));
    const c = (((v.candidates || [])[0] || {}).content) || {};
    return (c.parts ? c.parts.map(p => p.text || '').join('') : '');
  }

  // OpenAI-compatible: groq / openai
  const base = PROVIDER_BASE[provider] || PROVIDER_BASE.groq;
  const model = provider === 'openai' ? 'whisper-1' : 'whisper-large-v3-turbo';
  const ext = /mp4/.test(mime) ? 'mp4' : /ogg/.test(mime) ? 'ogg' : 'webm';
  const fd = new FormData();
  fd.append('file', blob, `chunk.${ext}`);
  fd.append('model', model);
  fd.append('language', 'en');
  fd.append('response_format', 'text');
  fd.append('temperature', '0');
  const r = await fetch(`${base}/audio/transcriptions`, {
    method: 'POST',
    headers: { Authorization: 'Bearer ' + key },
    body: fd,
    signal,
  });
  if (!r.ok) throw `API menolak (${r.status}).`;
  return (await r.text());
}

// —— Terjemahan EN → ID (MyMemory dulu, fallback LLM) ——
async function translateToId(text) {
  // 1) Endpoint gratis yang mendukung CORS
  try {
    const r = await fetch('https://api.mymemory.translated.net/get?q=' + encodeURIComponent(text) + '&langpair=en|id');
    if (r.ok) {
      const v = await r.json();
      const t = v && v.responseData && v.responseData.translatedText;
      if (t && String(t).trim()) return String(t).trim();
    }
  } catch { /* lanjut ke fallback LLM */ }

  // 2) Fallback LLM memakai provider LLM yang kuncinya tersedia
  try {
    const s = readSettings();
    const prov = pickSummaryProvider(s);
    const key = prov ? getKey(prov) : null;
    if (key && prov) {
      const system = 'Terjemahkan teks berikut ke Bahasa Indonesia yang natural. Keluarkan HANYA hasil terjemahan tanpa penjelasan: ' + text;
      if (prov === 'gemini') {
        const r = await fetch(`${GEMINI}/models/gemini-2.0-flash:generateContent`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json', 'x-goog-api-key': key },
          body: JSON.stringify({ contents: [{ parts: [{ text: system }] }], generationConfig: { temperature: 0 } }),
        });
        const v = await r.json().catch(() => ({}));
        if (r.ok) {
          const c = (((v.candidates || [])[0] || {}).content) || {};
          const t = c.parts ? c.parts.map(p => p.text || '').join('') : '';
          if (t && t.trim()) return t.trim();
        }
      } else {
        const base = PROVIDER_BASE[prov] || PROVIDER_BASE.groq;
        const model = prov === 'openai' ? 'gpt-4o-mini' : 'llama-3.1-8b-instant';
        const r = await fetch(`${base}/chat/completions`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json', Authorization: 'Bearer ' + key },
          body: JSON.stringify({ model, temperature: 0, messages: [{ role: 'system', content: system }, { role: 'user', content: text }] }),
        });
        const v = await r.json().catch(() => ({}));
        if (r.ok) {
          const t = (((v.choices || [])[0] || {}).message || {}).content;
          if (t && t.trim()) return t.trim();
        }
      }
    }
  } catch { /* semua fallback gagal */ }

  return null;
}

// —— Proses satu potongan: single-flight + anti-lag ——
async function processChunk(blob, mime) {
  const s = readSettings();
  const provider = s.stt_provider || 'groq';
  const ctl = new AbortController();
  curCtl = ctl;
  inFlight = true; flightStart = Date.now();
  const to = setTimeout(() => { try { ctl.abort(); } catch { /* abaikan */ } }, STT_TIMEOUT_MS);
  try {
    let txt;
    try {
      txt = await sttChunk(provider, blob, mime, ctl.signal);
    } catch (e) {
      const msg = (typeof e === 'string') ? e : ((e && e.message) || String(e));
      emit('stt_error', msg);
      emit('error', msg);
      return; // teruskan siklus, jangan matikan sesi
    }
    txt = (txt || '').trim();
    if (!txt || isHallucination(txt)) return;

    emit('transcript', txt); // payload string bahasa Inggris
    const id = await translateToId(txt);
    if (id) {
      emit('translation', { en: txt, id });
    } else {
      // Jangan hentikan sesi: tampilkan teks EN sebagai ID, beri peringatan sekali per 60 detik
      emit('translation', { en: txt, id: txt });
      const now = Date.now();
      if (now - lastTranslateErrAt > 60000) {
        lastTranslateErrAt = now;
        emit('stt_error', 'Terjemahan otomatis gagal. Teks Inggris tetap ditampilkan; periksa koneksi atau Pengaturan Provider.');
      }
    }
  } finally {
    clearTimeout(to);
    if (curCtl === ctl) { curCtl = null; inFlight = false; }
  }
}

function setupAnalyser(stream) {
  try {
    const AC = window.AudioContext || window.webkitAudioContext;
    if (!AC) return;
    audioCtx = new AC();
    const src = audioCtx.createMediaStreamSource(stream);
    analyser = audioCtx.createAnalyser();
    analyser.fftSize = 512;
    src.connect(analyser);
    analyserData = new Uint8Array(analyser.frequencyBinCount);
    vadTimer = setInterval(() => {
      if (!running || !analyser || !analyserData) return;
      analyser.getByteFrequencyData(analyserData);
      let sum = 0;
      for (let i = 0; i < analyserData.length; i++) sum += analyserData[i];
      if (sum / analyserData.length > SILENCE_AVG) speechDetected = true;
    }, 150);
  } catch { /* tanpa VAD: raw [semua potongan dianggap bersuara] */ }
}

async function startTranslate(source, provider) {
  await ensureLic();
  if (running) throw 'Sesi sudah berjalan.';

  const s = readSettings();
  const prov = provider || s.stt_provider || 'groq';
  const src = source || s.source || 'system';

  if (prov === 'offline') throw 'Mesin offline tidak tersedia di versi web. Pilih Groq/OpenAI/Deepgram/Gemini.';
  if (!getKey(prov)) throw `API key ${prov} belum diisi. Buka menu Pengaturan Provider.`;

  if (!navigator.mediaDevices || !window.MediaRecorder) {
    throw 'Browser ini tidak mendukung perekaman audio. Gunakan Chrome/Edge terbaru.';
  }

  let stream;
  if (src === 'system') {
    if (!navigator.mediaDevices.getDisplayMedia) throw 'Browser ini tidak mendukung penangkapan audio sistem.';
    let ds;
    try { ds = await navigator.mediaDevices.getDisplayMedia({ video: true, audio: true }); }
    catch { throw 'Penangkapan audio sistem dibatalkan atau izin tidak diberikan.'; }
    const audioTracks = ds.getAudioTracks();
    if (!audioTracks.length) {
      ds.getTracks().forEach(t => { try { t.stop(); } catch { /* abaikan */ } });
      throw 'Audio sistem tidak terdeteksi! Saat jendela pop-up muncul, pastikan Anda MENCENTANG kotak "Bagikan audio sistem" (Share system audio).';
    }
    tracksToStop.push(...ds.getTracks());
    stream = new MediaStream(audioTracks); // rekam audio saja
  } else {
    try { stream = await navigator.mediaDevices.getUserMedia({ audio: true }); }
    catch { throw 'Izin mikrofon ditolak atau mikrofon tidak ditemukan.'; }
    tracksToStop.push(...stream.getTracks());
  }

  running = true;
  paused = false;
  const mime = pickMime();
  setupAnalyser(stream);

  const cycle = () => {
    if (!running || paused) return;
    speechDetected = !analyser; // jika tanpa VAD, anggap selalu berbicara
    let mr;
    try { mr = new MediaRecorder(stream, Object.assign(mime ? { mimeType: mime } : {}, { audioBitsPerSecond: 32000 })); }
    catch { return; }
    const chunks = [];
    mr.ondataavailable = e => { if (e.data && e.data.size) chunks.push(e.data); };
    mr.onstop = () => {
      if (chunks.length && speechDetected && running && !paused) {
        const blob = new Blob(chunks, { type: mr.mimeType || mime || 'audio/webm' });
        if (blob.size > MIN_CHUNK_BYTES) {
          if (inFlight) {
            // Anti-lag: bila request sebelumnya tersendat > 7 detik, abort & lompat ke terbaru
            if (Date.now() - flightStart >= STT_TIMEOUT_MS) {
              if (curCtl) { try { curCtl.abort(); } catch { /* abaikan */ } curCtl = null; }
              inFlight = false;
              processChunk(blob, mime);
            }
            // selain itu: abaikan potongan ini agar antrean tidak menumpuk
          } else {
            processChunk(blob, mime);
          }
        }
      }
      if (running) cycle();
    };
    mr.start();
    curRec = mr;
    recTimer = setTimeout(() => { if (mr && mr.state === 'recording') { try { mr.stop(); } catch { /* abaikan */ } } }, CHUNK_MS);
  };
  cycleRef = cycle;
  cycle();
}

// Jeda sesi: rekaman dihentikan dan tidak ada kiriman ke STT, tetapi koneksi
// audio (stream) tetap hidup sehingga bisa dilanjutkan tanpa memilih sumber lagi.
function pauseTranslate() {
  if (!running || paused) return false;
  paused = true;
  if (recTimer) { clearTimeout(recTimer); recTimer = null; }
  if (curRec) { try { curRec.stop(); } catch { /* abaikan */ } curRec = null; }
  speechDetected = false;
  return true;
}

// Lanjutkan sesi setelah dijeda.
function resumeTranslate() {
  if (!running || !paused) return false;
  paused = false;
  speechDetected = true; // anggap langsung ada suara; VAD akan menyesuaikan
  if (cycleRef) cycleRef();
  return true;
}

async function stopTranslate() {
  running = false;
  paused = false;
  cycleRef = null;
  if (recTimer) { clearTimeout(recTimer); recTimer = null; }
  if (vadTimer) { clearInterval(vadTimer); vadTimer = null; }
  if (curRec) { try { curRec.stop(); } catch { /* abaikan */ } curRec = null; }
  if (curCtl) { try { curCtl.abort(); } catch { /* abaikan */ } curCtl = null; }
  inFlight = false;
  if (audioCtx) { try { audioCtx.close(); } catch { /* abaikan */ } audioCtx = null; }
  analyser = null; analyserData = null;
  tracksToStop.forEach(t => { try { t.stop(); } catch { /* abaikan */ } });
  tracksToStop = [];
}

// =============================================================================
// RINGKASAN NOTULENSI (LLM) & EKSPOR BERKAS
// =============================================================================
const SUMMARY_SYSTEM_PROMPT = [
  'Anda adalah Notulis Profesional yang menyusun notulen rapat dalam Bahasa Indonesia baku berformat Markdown.',
  'Tugas Anda MERINGKAS, bukan menyalin. Ubah transkrip lisan menjadi dokumen rapi, padat, dan naratif.',
  'ATURAN PENTING (WAJIB DIPATUHI):',
  '- JANGAN menyalin atau menulis ulang seluruh transkrip kata per kata. Ambil hanya inti/sari tiap topik.',
  '- Gabungkan kalimat yang berulang atau bertele-tele menjadi satu poin ringkas.',
  '- Ringkasan Eksekutif maksimal 3 paragraf singkat; setiap topik pembahasan maksimal 2-3 kalimat.',
  '- Seluruh keluaran WAJIB dalam Bahasa Indonesia (jangan menyalin teks bahasa Inggris mentah).',
  '- Jangan mengarang fakta; tulis "perlu konfirmasi" bila data tidak jelas.',
  '',
  'FORMAT DOKUMEN (MARKDOWN):',
  '# JUDUL RAPAT',
  '**Tanggal/Waktu:** [tanggal dan waktu rapat]',
  '## RINGKASAN EKSEKUTIF',
  '[2-3 paragraf ringkasan rapat]',
  '## PEMBAHASAN',
  '### 1. [Judul Topik]',
  '**Pembahasan:** [narasi pembahasan]',
  '**Keputusan:** [kesepakatan final, atau "Diskusi informatif tanpa keputusan spesifik"]',
  '## KEPUTUSAN',
  '- [daftar keputusan penting]',
  '## TINDAK LANJUT (ACTION ITEMS)',
  '| Tugas / Instruksi | Penanggung Jawab (PIC) | Batas Waktu |',
  '| :--- | :--- | :--- |',
  '| [deskripsi tugas] | [nama/jabatan] | [tanggal/segera] |',
  '## POIN PENTING',
  '- [poin-poin penting yang perlu diingat]',
].join('\n');

async function llmSummary(provider, key, settings, enTranscript, idTranscript) {
  const user = `Berikut transkrip percakapan rapat:\n\n=== BAHASA INGGRIS ===\n${enTranscript || ''}\n\n=== TERJEMAHAN INDONESIA ===\n${idTranscript || ''}`;
  const ctl = new AbortController();
  const to = setTimeout(() => { try { ctl.abort(); } catch { /* abaikan */ } }, 600000); // timeout 600 detik
  try {
    if (provider === 'gemini') {
      const r = await fetch(`${GEMINI}/models/gemini-2.0-flash:generateContent`, {
        method: 'POST', signal: ctl.signal,
        headers: { 'Content-Type': 'application/json', 'x-goog-api-key': key },
        body: JSON.stringify({ contents: [{ parts: [{ text: SUMMARY_SYSTEM_PROMPT + '\n\n' + user }] }], generationConfig: { temperature: 0.3 } }),
      });
      const v = await r.json().catch(() => ({}));
      if (!r.ok) throw `API menolak (${r.status}): ${(v.error && v.error.message) || 'kesalahan tidak diketahui'}`;
      const c = (((v.candidates || [])[0] || {}).content) || {};
      const txt = c.parts ? c.parts.map(p => p.text || '').join('') : '';
      if (!txt) throw 'Respons AI kosong.';
      return txt;
    }

    let base, model;
    if (provider === 'custom') {
      base = (settings.custom_base_url || '').trim() || PROVIDER_BASE.groq;
      model = (settings.custom_llm_model || '').trim() || 'gpt-4o-mini';
    } else if (provider === 'openai') {
      base = PROVIDER_BASE.openai; model = 'gpt-4o-mini';
    } else {
      base = PROVIDER_BASE.groq; model = 'llama-3.3-70b-versatile';
    }

    const body = { model, temperature: 0.3, messages: [{ role: 'system', content: SUMMARY_SYSTEM_PROMPT }, { role: 'user', content: user }] };
    let r = await fetch(`${base}/chat/completions`, { method: 'POST', signal: ctl.signal, headers: { 'Content-Type': 'application/json', Authorization: 'Bearer ' + key }, body: JSON.stringify(body) });
    let v = await r.json().catch(() => ({}));

    // Fallback model Groq bila model utama ditolak
    if (!r.ok && provider === 'groq') {
      body.model = 'llama-3.1-8b-instant';
      r = await fetch(`${base}/chat/completions`, { method: 'POST', signal: ctl.signal, headers: { 'Content-Type': 'application/json', Authorization: 'Bearer ' + key }, body: JSON.stringify(body) });
      v = await r.json().catch(() => ({}));
    }
    if (!r.ok) throw `API menolak (${r.status}): ${(v.error && v.error.message) || 'kesalahan tidak diketahui'}`;
    const c = (((v.choices || [])[0] || {}).message || {}).content;
    if (!c) throw 'Respons AI kosong.';
    return c;
  } catch (e) {
    if (typeof e === 'string') throw e;
    if (e && e.name === 'AbortError') throw 'Waktu pembuatan ringkasan habis (timeout 600 detik).';
    throw `Gagal terhubung: ${(e && e.message) || e} (periksa koneksi internet)`;
  } finally { clearTimeout(to); }
}

// —— Pilih provider untuk notulen/terjemahan LLM: pakai kunci yang benar-benar tersedia ——
// Urutan prioritas: provider ringkasan → provider STT aktif → groq → gemini → openai.
// (di versi web tidak ada UI khusus provider ringkasan, jadi kunci yang tersedia yang dipakai)
const PROVIDER_LLM = ['groq', 'gemini', 'openai'];
function pickSummaryProvider(s) {
  const pref = String((s && s.summary_provider) || 'groq');
  const urut = [pref, String((s && s.stt_provider) || ''), 'groq', 'gemini', 'openai'];
  for (const p of urut) {
    if (PROVIDER_LLM.includes(p) && getKey(p)) return p;
  }
  return null;
}

async function generateSummary(enTranscript, idTranscript) {
  await ensureLic();
  if (!String(enTranscript || '').trim() && !String(idTranscript || '').trim()) {
    throw 'Transkrip percakapan masih kosong, belum ada yang bisa diringkas.';
  }
  const s = readSettings();
  const provider = pickSummaryProvider(s);
  if (!provider) {
    throw 'Belum ada API Key yang bisa dipakai untuk notulen. Buka menu ⚙️ Pengaturan Provider, lalu simpan kunci Groq, Gemini, atau OpenAI.';
  }
  const key = getKey(provider);
  return await llmSummary(provider, key, s, enTranscript, idTranscript);
}

function saveSummaryFile(content, format) {
  const ts = nowS();
  const fmt = String(format || '').toLowerCase();
  if (fmt === 'docx') {
    const name = `Ringkasan_Rapat_${ts}.docx`;
    download(name, markdownToDocx(content || ''), 'application/vnd.openxmlformats-officedocument.wordprocessingml.document');
    return name;
  }
  const name = `Ringkasan_Rapat_${ts}.txt`;
  download(name, content || '', 'text/plain;charset=utf-8');
  return name;
}

// =============================================================================
// DAFTAR PERINTAH (nama persis sama dengan perintah Tauri di main.rs)
// =============================================================================
const CMD = {
  save_api_key: async a => { setKey((a || {}).provider, (a || {}).key); },
  get_api_key: async a => getKey((a || {}).provider),
  has_api_key: async a => !!getKey((a || {}).provider),
  get_settings: async () => readSettings(),
  save_settings: async a => updateSettings((a || {}).settings),
  set_always_on_top: async a => { updateSettings({ always_on_top: !!(a || {}).on }); },
  set_mini_mode: async () => { /* tidak ada jendela di browser */ },
  get_license_status: async () => licStatus(),
  activate_license: async a => {
    const l = licLoad();
    await verifyKey((a || {}).key, l.machine);
    l.key = String((a || {}).key).trim();
    ls.set(K_LIC, JSON.stringify(l));
    return licStatus();
  },
  start_translate: async a => startTranslate((a || {}).source, (a || {}).provider),
  stop_translate: async () => stopTranslate(),
  pause_translate: async () => pauseTranslate(),
  resume_translate: async () => resumeTranslate(),
  is_running: async () => running,
  is_paused: async () => paused,
  generate_meeting_summary: async a => generateSummary((a || {}).enTranscript, (a || {}).idTranscript),
  open_external_url: async a => { window.open((a || {}).url, '_blank', 'noopener'); },
  save_summary_file: async a => saveSummaryFile((a || {}).content, (a || {}).format),
  export_txt_file: async a => {
    const name = (a || {}).path || `Ringkasan_Rapat_${nowS()}.txt`;
    download(name, (a || {}).content || '', 'text/plain;charset=utf-8');
    return name;
  },
  export_docx_file: async a => {
    const name = (a || {}).path || `Ringkasan_Rapat_${nowS()}.docx`;
    download(name, markdownToDocx((a || {}).markdownContent || ''), 'application/vnd.openxmlformats-officedocument.wordprocessingml.document');
    return name;
  },
  download_offline_model: async () => { throw 'Fitur offline tidak tersedia di versi web.'; },
  offline_model_installed: async () => false,
  prepare_offline_translation: async () => { throw 'Fitur offline tidak tersedia di versi web.'; },
};

// =============================================================================
// TIRUAN window.__TAURI__ (agar app.js berjalan apa adanya)
// =============================================================================
window.__WEB__ = true;
window.__TAURI__ = {
  core: {
    invoke: (c, a) => (CMD[c]
      ? Promise.resolve().then(() => CMD[c](a || {}))
      : Promise.reject('Perintah tidak dikenal: ' + c)),
  },
  event: {
    listen: (n, cb) => { (L[n] = L[n] || []).push(cb); return Promise.resolve(() => { /* unlisten */ }); },
  },
};

// Daftarkan service worker (jangan sampai mengganggu jalannya aplikasi)
try {
  if ('serviceWorker' in navigator) {
    window.addEventListener('load', () => {
      navigator.serviceWorker.register('sw.js').catch(() => { /* abaikan */ });
    });
  }
} catch { /* abaikan */ }
})();
