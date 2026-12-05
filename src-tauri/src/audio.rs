//! Audio murni Rust: perekam mikrofon live (cpal) -> mono 16 kHz, potongan kecil untuk terjemahan.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread::JoinHandle,
    time::Duration,
};

pub const RATE: u32 = 16_000;
pub const SPEC: hound::WavSpec = hound::WavSpec {
    channels: 1,
    sample_rate: RATE,
    bits_per_sample: 16,
    sample_format: hound::SampleFormat::Int,
};

fn e2s<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}
fn to_i16(x: f32) -> i16 {
    (x.clamp(-1.0, 1.0) * 32767.0) as i16
}

/// Resampler penurun sampel (rata-rata kotak) — cukup untuk ucapan, tanpa dependensi tambahan.
pub struct Resampler {
    step: f64,
    pos: f64,
    sum: f32,
    n: u32,
    last: f32,
}
impl Resampler {
    pub fn new(in_rate: u32) -> Self {
        Self { step: in_rate as f64 / RATE as f64, pos: 0.0, sum: 0.0, n: 0, last: 0.0 }
    }
    pub fn push(&mut self, x: f32, out: &mut Vec<i16>) {
        self.sum += x;
        self.n += 1;
        self.pos += 1.0;
        while self.pos >= self.step {
            let v = if self.n > 0 { self.sum / self.n as f32 } else { self.last };
            self.last = v;
            out.push(to_i16(v));
            self.sum = 0.0;
            self.n = 0;
            self.pos -= self.step;
        }
    }
}

/// Bungkus sampel i16 menjadi byte WAV mono 16 kHz (untuk diunggah ke API).
pub fn wav_bytes(s: &[i16]) -> Result<Vec<u8>, String> {
    let mut cur = std::io::Cursor::new(Vec::new());
    {
        let mut w = hound::WavWriter::new(&mut cur, SPEC).map_err(e2s)?;
        for &x in s {
            w.write_sample(x).map_err(e2s)?;
        }
        w.finalize().map_err(e2s)?;
    }
    Ok(cur.into_inner())
}

// ------------------------------------------------------------------ perekam
struct Sink {
    rs: Resampler,
    buf: Vec<i16>,
}

fn push_frames<T: SizedSample>(sink: &Mutex<Sink>, data: &[T], ch: usize)
where
    f32: FromSample<T>,
{
    let mut g = sink.lock().unwrap();
    let Sink { rs, buf } = &mut *g;
    for frame in data.chunks(ch.max(1)) {
        let mut acc = 0.0f32;
        for &x in frame {
            acc += f32::from_sample(x);
        }
        rs.push(acc / frame.len().max(1) as f32, buf);
    }
}

fn open_stream(
    dev: &cpal::Device,
    cfg: &cpal::SupportedStreamConfig,
    sink: Arc<Mutex<Sink>>,
) -> Result<cpal::Stream, String> {
    let ch = cfg.channels() as usize;
    let sc: cpal::StreamConfig = cfg.clone().into();
    let err = |e: cpal::StreamError| eprintln!("stream audio: {e}");
    let s = match cfg.sample_format() {
        SampleFormat::F32 => dev.build_input_stream(&sc, move |d: &[f32], _| push_frames(&sink, d, ch), err, None),
        SampleFormat::I16 => dev.build_input_stream(&sc, move |d: &[i16], _| push_frames(&sink, d, ch), err, None),
        SampleFormat::U16 => dev.build_input_stream(&sc, move |d: &[u16], _| push_frames(&sink, d, ch), err, None),
        SampleFormat::I32 => dev.build_input_stream(&sc, move |d: &[i32], _| push_frames(&sink, d, ch), err, None),
        f => return Err(format!("Format sampel {f:?} belum didukung")),
    }
    .map_err(e2s)?;
    s.play().map_err(e2s)?;
    Ok(s)
}

/// Perekam mikrofon live. Sampel 16 kHz mono mengalir ke buffer bersama yang bisa
/// dikuras (drain) oleh pekerja transkripsi.
pub struct LiveCapture {
    stop: Arc<AtomicBool>,
    handle: JoinHandle<Result<(), String>>,
    buf: Arc<Mutex<Vec<i16>>>,
}

impl LiveCapture {
    pub fn start() -> Result<LiveCapture, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let buf = Arc::new(Mutex::new(Vec::<i16>::new()));
        let (stop2, buf2) = (stop.clone(), buf.clone());
        let (tx, rx) = mpsc::sync_channel::<Result<(), String>>(1);
        let handle = std::thread::spawn(move || {
            // Stream cpal tidak boleh pindah thread -> semuanya hidup di thread ini.
            let host = cpal::default_host();
            let mic = host.default_input_device().ok_or("Mikrofon tidak ditemukan.")?;
            let cfg = mic.default_input_config().map_err(e2s)?;
            let sink = Arc::new(Mutex::new(Sink { rs: Resampler::new(cfg.sample_rate().0), buf: Vec::new() }));
            let stream = match open_stream(&mic, &cfg, sink.clone()) {
                Ok(s) => {
                    let _ = tx.send(Ok(()));
                    s
                }
                Err(e) => {
                    let _ = tx.send(Err(e.clone()));
                    return Err(e);
                }
            };
            while !stop2.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(100));
                let got = std::mem::take(&mut sink.lock().unwrap().buf);
                if !got.is_empty() {
                    buf2.lock().unwrap().extend(got);
                }
            }
            drop(stream);
            Ok(())
        });
        rx.recv().map_err(e2s)??;
        Ok(LiveCapture { stop, handle, buf })
    }

    /// Buffer bersama berisi sampel audio terbaru (belum diambil).
    pub fn buffer(&self) -> Arc<Mutex<Vec<i16>>> {
        self.buf.clone()
    }

    /// Penanda berhenti (dipakai pekerja transkripsi).
    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }

    pub fn stop(self) -> Result<(), String> {
        self.stop.store(true, Ordering::Relaxed);
        self.handle.join().map_err(|_| "Thread audio error.".to_string())?
    }
}
