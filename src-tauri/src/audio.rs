use crate::dsp::{
    encode_wav_16k, find_split, is_silent, normalize_speech, pause_goes_on, resample_to_16k,
    speech_end, split_all, ChannelMixer,
};
use crate::types::AudioLevelPayload;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::{AppHandle, Emitter};
use tokio::sync::oneshot;

/// Live chunks are only cut once this much audio exists. Shorter pieces cost accuracy: the model
/// loses context, and every seam risks a wrong full stop or a wrong capital letter.
const LIVE_CHUNK_MIN_S: f32 = 12.0;
/// Speech models work on windows of about 30 s, so nothing longer is sent in one piece.
const LIVE_CHUNK_MAX_S: f32 = 25.0;
const FINAL_CHUNK_MAX_S: f32 = 28.0;
/// Whoever is about to release the key stops talking first. A pause this long is worth a guess that
/// the dictation is over.
const DRAFT_PAUSE_S: f32 = 0.24;
const DRAFT_MIN_S: f32 = 0.5;

pub struct RecordedAudio {
    pub duration_ms: u64,
    /// Time from pressing the key until the microphone delivered its first samples.
    pub mic_ready_ms: u64,
    pub raw_samples: Vec<f32>,
    pub sample_rate: u32,
}

impl RecordedAudio {
    pub fn seconds_since(&self, offset_samples: usize) -> f32 {
        if self.sample_rate == 0 {
            return 0.0;
        }
        self.raw_samples.len().saturating_sub(offset_samples) as f32 / self.sample_rate as f32
    }

    /// True when nothing was said after `end`, so a transcript of `start..end` is complete.
    pub fn is_complete(&self, start: usize, end: usize) -> bool {
        start < end
            && end <= self.raw_samples.len()
            && pause_goes_on(&self.raw_samples[start..], end - start, self.sample_rate)
    }

    /// Encodes everything from `offset_samples` on as 16 kHz WAV pieces that are cut at pauses.
    /// Empty when nothing was said.
    pub fn wavs_since(
        &self,
        offset_samples: usize,
        whisper_mode: bool,
    ) -> Result<Vec<Vec<u8>>, String> {
        if self.sample_rate == 0 || offset_samples >= self.raw_samples.len() {
            return Ok(Vec::new());
        }
        let tail = &self.raw_samples[offset_samples..];
        split_all(tail, self.sample_rate, LIVE_CHUNK_MIN_S, FINAL_CHUNK_MAX_S)
            .into_iter()
            .map(|(a, b)| &tail[a..b])
            .filter(|part| !is_silent(part, self.sample_rate))
            .map(|part| prepare_wav(part, self.sample_rate, whisper_mode))
            .collect()
    }
}

/// Turns captured audio into what the speech model gets to hear.
pub fn prepare_wav(samples: &[f32], rate: u32, whisper_mode: bool) -> Result<Vec<u8>, String> {
    let mut mono = resample_to_16k(samples, rate);
    if whisper_mode {
        mono = apply_whisper_gain(&mono);
    } else {
        normalize_speech(&mut mono, crate::dsp::STT_RATE);
    }
    encode_wav_16k(&mono)
}

struct CaptureReadHandle {
    samples: Arc<Mutex<Vec<f32>>>,
    sample_rate: u32,
}

enum AudioCmd {
    StartRecording {
        device_name: Option<String>,
        app: AppHandle,
        reply: oneshot::Sender<Result<(), String>>,
    },
    StopRecording {
        reply: oneshot::Sender<Result<RecordedAudio, String>>,
    },
    StartMicTest {
        device_name: Option<String>,
        app: AppHandle,
        reply: oneshot::Sender<Result<(), String>>,
    },
    StopMicTest,
}

pub struct AudioManager {
    tx: Sender<AudioCmd>,
    active_capture: Arc<Mutex<Option<CaptureReadHandle>>>,
}

impl AudioManager {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        let active_capture = Arc::new(Mutex::new(None));
        let worker_capture = active_capture.clone();
        std::thread::Builder::new()
            .name("onda-audio".into())
            .spawn(move || audio_worker(rx, worker_capture))
            .expect("Failed to spawn audio thread");
        Self { tx, active_capture }
    }

    /// Takes the next finished chunk from the running recording, starting at `offset_samples`.
    ///
    /// Returns `Some((wav, next_offset))` once enough audio exists and the speaker paused. The WAV
    /// is empty when the chunk held no speech, so the caller can move on without calling the model.
    pub fn snapshot_wav_since(
        &self,
        offset_samples: usize,
        whisper_mode: bool,
    ) -> Option<(Vec<u8>, usize)> {
        let (pending, sample_rate) = self.recorded_since(offset_samples, LIVE_CHUNK_MIN_S)?;
        let cut = find_split(&pending, sample_rate, LIVE_CHUNK_MIN_S, LIVE_CHUNK_MAX_S)?;
        if cut == 0 {
            return None;
        }
        let chunk = &pending[..cut];
        if is_silent(chunk, sample_rate) {
            return Some((Vec::new(), offset_samples + cut));
        }
        let wav = prepare_wav(chunk, sample_rate, whisper_mode).ok()?;
        Some((wav, offset_samples + cut))
    }

    /// Takes everything since `offset_samples` when the speaker pauses and has said something after
    /// `heard_until`. Returns the WAV and the position it reaches to.
    pub fn snapshot_at_pause(
        &self,
        offset_samples: usize,
        heard_until: usize,
        whisper_mode: bool,
    ) -> Option<(Vec<u8>, usize)> {
        let (pending, sample_rate) = self.recorded_since(offset_samples, DRAFT_MIN_S)?;
        let end = speech_end(&pending, sample_rate)?;
        let pause = (DRAFT_PAUSE_S * sample_rate as f32) as usize;
        if offset_samples + end <= heard_until
            || pending.len() - end < pause
            || is_silent(&pending, sample_rate)
        {
            return None;
        }
        let wav = prepare_wav(&pending, sample_rate, whisper_mode).ok()?;
        Some((wav, offset_samples + pending.len()))
    }

    /// Copies the running recording from `offset_samples` on, once that is at least `min_s` long.
    /// It is analysed outside the lock, because the audio callback needs the lock too.
    fn recorded_since(&self, offset_samples: usize, min_s: f32) -> Option<(Vec<f32>, u32)> {
        let (samples, sample_rate) = {
            let guard = self.active_capture.lock().ok()?;
            let handle = guard.as_ref()?;
            (handle.samples.clone(), handle.sample_rate)
        };
        if sample_rate == 0 {
            return None;
        }
        let guard = samples.lock().ok()?;
        let min = (min_s * sample_rate as f32) as usize;
        (guard.len() >= offset_samples + min)
            .then(|| (guard[offset_samples..].to_vec(), sample_rate))
    }

    pub fn list_microphones() -> Vec<String> {
        let host = cpal::default_host();
        let Ok(devices) = host.input_devices() else {
            return vec![];
        };
        let mut names = Vec::new();
        for d in devices {
            if let Ok(name) = d.name() {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }

    pub async fn start_recording(
        &self,
        device_name: Option<String>,
        app: AppHandle,
    ) -> Result<(), String> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(AudioCmd::StartRecording {
                device_name,
                app,
                reply: reply_tx,
            })
            .map_err(|_| "Audio worker disconnected".to_string())?;
        reply_rx
            .await
            .map_err(|_| "Audio worker dropped reply".to_string())?
    }

    pub async fn stop_recording(&self) -> Result<RecordedAudio, String> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(AudioCmd::StopRecording { reply: reply_tx })
            .map_err(|_| "Audio worker disconnected".to_string())?;
        reply_rx
            .await
            .map_err(|_| "Audio worker dropped reply".to_string())?
    }

    pub async fn start_mic_test(
        &self,
        device_name: Option<String>,
        app: AppHandle,
    ) -> Result<(), String> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(AudioCmd::StartMicTest {
                device_name,
                app,
                reply: reply_tx,
            })
            .map_err(|_| "Audio worker disconnected".to_string())?;
        reply_rx
            .await
            .map_err(|_| "Audio worker dropped reply".to_string())?
    }

    pub fn stop_mic_test(&self) {
        let _ = self.tx.send(AudioCmd::StopMicTest);
    }
}

struct ActiveCapture {
    stream: Capture,
    samples: Arc<Mutex<Vec<f32>>>,
    sample_rate: u32,
    first_audio_ms: Arc<AtomicU64>,
}

fn audio_worker(
    rx: mpsc::Receiver<AudioCmd>,
    active_capture: Arc<Mutex<Option<CaptureReadHandle>>>,
) {
    let mut recording: Option<ActiveCapture> = None;
    let mut mic_test: Option<ActiveCapture> = None;
    let mut devices = DeviceCache::default();

    while let Ok(cmd) = rx.recv() {
        match cmd {
            AudioCmd::StartRecording {
                device_name,
                app,
                reply,
            } => {
                // Stop any active test stream so we don't contend on exclusive devices
                drop(mic_test.take());
                drop(recording.take());
                *active_capture.lock().unwrap() = None;

                match open_metered_mic(&mut devices, device_name.as_deref(), true, app) {
                    Ok(cap) => {
                        *active_capture.lock().unwrap() = Some(CaptureReadHandle {
                            samples: cap.samples.clone(),
                            sample_rate: cap.sample_rate,
                        });
                        recording = Some(cap);
                        let _ = reply.send(Ok(()));
                    }
                    Err(e) => {
                        let _ = reply.send(Err(e));
                    }
                }
            }
            AudioCmd::StopRecording { reply } => {
                *active_capture.lock().unwrap() = None;
                let result = match recording.take() {
                    None => Err("Keine aktive Aufnahme".to_string()),
                    Some(cap) => {
                        drop(cap.stream);
                        let raw_samples = std::mem::take(&mut *cap.samples.lock().unwrap());
                        if raw_samples.is_empty() {
                            Err("Das Mikrofon hat keinen Ton geliefert.".to_string())
                        } else {
                            Ok(RecordedAudio {
                                duration_ms: raw_samples.len() as u64 * 1000
                                    / cap.sample_rate.max(1) as u64,
                                mic_ready_ms: cap.first_audio_ms.load(Ordering::Relaxed),
                                raw_samples,
                                sample_rate: cap.sample_rate,
                            })
                        }
                    }
                };
                let _ = reply.send(result);
            }
            AudioCmd::StartMicTest {
                device_name,
                app,
                reply,
            } => {
                drop(mic_test.take());
                match open_metered_mic(&mut devices, device_name.as_deref(), false, app) {
                    Ok(cap) => {
                        mic_test = Some(cap);
                        let _ = reply.send(Ok(()));
                    }
                    Err(e) => {
                        let _ = reply.send(Err(e));
                    }
                }
            }
            AudioCmd::StopMicTest => {
                drop(mic_test.take());
            }
        }
    }
}

/// Remembers the last opened microphone. Looking a device up by name walks through every audio
/// device in the system, and that time would be missing at the start of the recording.
#[derive(Default)]
pub struct DeviceCache {
    last: Option<(String, cpal::Device)>,
}

impl DeviceCache {
    fn microphone(&mut self, name: Option<&str>) -> Result<cpal::Device, String> {
        let host = cpal::default_host();
        if let Some(target) = name {
            if let Some((cached, device)) = &self.last {
                if cached == target {
                    return Ok(device.clone());
                }
            }
            let found = host
                .input_devices()
                .ok()
                .and_then(|mut it| it.find(|d| d.name().ok().as_deref() == Some(target)));
            if let Some(device) = found {
                self.last = Some((target.to_string(), device.clone()));
                return Ok(device);
            }
        }
        host.default_input_device().ok_or_else(|| {
            "Kein Mikrofon gefunden. Bitte prüfe deine Audio-Einstellungen.".to_string()
        })
    }
}

pub enum CaptureSource<'a> {
    Microphone(Option<&'a str>),
    /// What the computer is playing, recorded from the default output device (Windows only).
    SystemAudio,
}

/// An open audio source. Dropping it ends the recording.
pub enum Capture {
    Device(#[allow(dead_code)] cpal::Stream),
    #[cfg(debug_assertions)]
    File(Arc<std::sync::atomic::AtomicBool>),
}

#[cfg(debug_assertions)]
impl Drop for Capture {
    fn drop(&mut self) {
        if let Self::File(stop) = self {
            stop.store(true, Ordering::SeqCst);
        }
    }
}

/// Debug builds can play a WAV file instead of listening to a device. That way the whole app can
/// be tried out without recording anybody: `ONDA_FAKE_MIC` and `ONDA_FAKE_SYSTEM`.
#[cfg(debug_assertions)]
fn open_file_capture(
    source: &CaptureSource,
    mut on_audio: impl FnMut(Vec<f32>) + Send + 'static,
) -> Result<Result<(Capture, u32), String>, impl FnMut(Vec<f32>) + Send + 'static> {
    let variable = match source {
        CaptureSource::Microphone(_) => "ONDA_FAKE_MIC",
        CaptureSource::SystemAudio => "ONDA_FAKE_SYSTEM",
    };
    let Some(path) = std::env::var_os(variable) else {
        return Err(on_audio);
    };
    let read = || -> Result<(Vec<f32>, u32), String> {
        let mut reader = hound::WavReader::open(&path).map_err(|e| e.to_string())?;
        let rate = reader.spec().sample_rate;
        let samples = reader
            .samples::<i16>()
            .map(|s| s.map(|s| s as f32 / 32_768.0).map_err(|e| e.to_string()))
            .collect::<Result<Vec<f32>, String>>()?;
        Ok((samples, rate))
    };
    Ok(read().map(|(samples, rate)| {
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stopped = stop.clone();
        std::thread::spawn(move || {
            let begun = Instant::now();
            let step = rate as usize / 100;
            let mut at = 0;
            while !stopped.load(Ordering::SeqCst) {
                let due = (begun.elapsed().as_secs_f64() * rate as f64) as usize;
                while at + step <= due {
                    let block: Vec<f32> = (at..at + step)
                        .map(|i| samples.get(i).copied().unwrap_or(0.0))
                        .collect();
                    on_audio(block);
                    at += step;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        });
        (Capture::File(stop), rate)
    }))
}

/// Opens an audio source and hands mono samples at the device's own rate to `on_audio`.
pub fn open_capture(
    devices: &mut DeviceCache,
    source: CaptureSource,
    on_audio: impl FnMut(Vec<f32>) + Send + 'static,
    on_error: impl Fn(String) + Send + 'static,
) -> Result<(Capture, u32), String> {
    #[cfg(debug_assertions)]
    let on_audio = match open_file_capture(&source, on_audio) {
        Ok(result) => return result,
        Err(on_audio) => on_audio,
    };
    let (device, supported) = match source {
        CaptureSource::Microphone(name) => {
            let mut device = devices.microphone(name)?;
            let mut config = device.default_input_config();
            if config.is_err() && devices.last.take().is_some() {
                // The remembered device was unplugged: look it up again.
                device = devices.microphone(name)?;
                config = device.default_input_config();
            }
            let config =
                config.map_err(|e| format!("Mikrofon-Konfiguration nicht lesbar: {}", e))?;
            (device, config)
        }
        CaptureSource::SystemAudio => {
            if !cfg!(target_os = "windows") {
                return Err("Systemton lässt sich bisher nur unter Windows aufnehmen.".to_string());
            }
            let device = cpal::default_host()
                .default_output_device()
                .ok_or_else(|| "Kein Ausgabegerät für den Systemton gefunden.".to_string())?;
            let config = device
                .default_output_config()
                .map_err(|e| format!("Ausgabegerät nicht lesbar: {}", e))?;
            (device, config)
        }
    };

    let sample_rate = supported.sample_rate().0;
    let mixer = ChannelMixer::new(supported.channels() as usize);
    let config: cpal::StreamConfig = supported.clone().into();
    let err_fn = move |err: cpal::StreamError| on_error(err.to_string());

    fn build<T: cpal::SizedSample + Send + 'static>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        mut mixer: ChannelMixer,
        to_f32: fn(T) -> f32,
        mut on_audio: impl FnMut(Vec<f32>) + Send + 'static,
        err_fn: impl FnMut(cpal::StreamError) + Send + 'static,
    ) -> Result<cpal::Stream, cpal::BuildStreamError> {
        device.build_input_stream(
            config,
            move |data: &[T], _| on_audio(mixer.mix(data, to_f32)),
            err_fn,
            None,
        )
    }

    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => {
            build::<f32>(&device, &config, mixer, |s| s, on_audio, err_fn)
        }
        cpal::SampleFormat::I16 => build::<i16>(
            &device,
            &config,
            mixer,
            |s| s as f32 / 32_768.0,
            on_audio,
            err_fn,
        ),
        cpal::SampleFormat::I32 => build::<i32>(
            &device,
            &config,
            mixer,
            |s| (s as f64 / 2_147_483_648.0) as f32,
            on_audio,
            err_fn,
        ),
        cpal::SampleFormat::U16 => build::<u16>(
            &device,
            &config,
            mixer,
            |s| s as f32 / 32_768.0 - 1.0,
            on_audio,
            err_fn,
        ),
        other => return Err(format!("Audioformat wird nicht unterstützt: {:?}", other)),
    }
    .map_err(|e| format!("Audio-Stream konnte nicht gestartet werden: {}", e))?;

    stream
        .play()
        .map_err(|e| format!("Aufnahme fehlgeschlagen: {}", e))?;
    Ok((Capture::Device(stream), sample_rate))
}

/// Opens the microphone, keeps the samples if asked to, and feeds the level meter of the UI.
fn open_metered_mic(
    devices: &mut DeviceCache,
    device_name: Option<&str>,
    collect_samples: bool,
    app: AppHandle,
) -> Result<ActiveCapture, String> {
    let started_at = Instant::now();
    let samples = Arc::new(Mutex::new(Vec::<f32>::new()));
    let first_audio_ms = Arc::new(AtomicU64::new(0));
    let rate_cell = Arc::new(std::sync::OnceLock::<u32>::new());

    let sink = samples.clone();
    let first = first_audio_ms.clone();
    let rate = rate_cell.clone();
    let mut meter: Option<AudioMeter> = None;
    let on_audio = move |mono: Vec<f32>| {
        if mono.is_empty() {
            return;
        }
        if first.load(Ordering::Relaxed) == 0 {
            first.store((started_at.elapsed().as_millis() as u64).max(1), Ordering::Relaxed);
        }
        if collect_samples {
            if let Ok(mut guard) = sink.lock() {
                guard.extend_from_slice(&mono);
            }
        }
        // The rate is known right after the stream was opened.
        let Some(&sr) = rate.get() else { return };
        let meter = meter.get_or_insert_with(|| AudioMeter::new(sr));
        if let Some(frame) = meter.push_samples(&mono) {
            let _ = app.emit(
                "onda://audio-level",
                AudioLevelPayload {
                    rms: frame.level,
                    level: frame.level,
                    peak: frame.peak,
                    bands: frame.bands.to_vec(),
                    bars: frame.bars.to_vec(),
                    elapsed_ms: started_at.elapsed().as_millis() as u64,
                },
            );
        }
    };

    let (stream, sample_rate) = open_capture(
        devices,
        CaptureSource::Microphone(device_name),
        on_audio,
        |e| eprintln!("[onda-audio] stream error: {}", e),
    )?;
    let _ = rate_cell.set(sample_rate);
    Ok(ActiveCapture {
        stream,
        samples,
        sample_rate,
        first_audio_ms,
    })
}

fn window_rms(slice: &[f32]) -> f32 {
    crate::dsp::rms(slice)
}

fn soft_knee_tanh(x: f32) -> f32 {
    const THRESHOLD: f32 = 0.70;
    let ax = x.abs();
    if ax <= THRESHOLD {
        x
    } else {
        let excess = (ax - THRESHOLD) / (1.0 - THRESHOLD);
        let limited = THRESHOLD + (1.0 - THRESHOLD) * excess.tanh();
        x.signum() * limited
    }
}

/// Applies quiet-voice auto-gain normalization for Whisper Mode.
/// When the slice RMS is in the quiet speech band `[0.002, 0.09]`, gently boosts
/// toward target RMS `0.14` (capped at `8.0x`) with smooth soft-knee `tanh` limiting.
pub fn apply_whisper_gain(samples: &[f32]) -> Vec<f32> {
    if samples.is_empty() {
        return Vec::new();
    }
    let rms = window_rms(samples);
    if !(0.002..=0.09).contains(&rms) {
        return samples.to_vec();
    }
    let gain = (0.14 / rms).min(8.0);
    samples
        .iter()
        .map(|&s| soft_knee_tanh(s * gain))
        .collect()
}

pub const AUDIO_BAND_COUNT: usize = 9;
pub const AUDIO_BAR_COUNT: usize = 18;

const METER_TARGET_HZ: u32 = 50; // 20 ms sample-accurate hop
const METER_HPF_HZ: f32 = 80.0;

const NOISE_FLOOR_INIT_DB: f32 = -58.0;
const NOISE_FLOOR_MIN_DB: f32 = -74.0;
const NOISE_FLOOR_MAX_DB: f32 = -51.0;
const NOISE_FLOOR_TAU_DOWN_S: f32 = 0.15;
const NOISE_FLOOR_TAU_UP_S: f32 = 0.40;

const GATE_LOW_DB: f32 = 1.8;
const GATE_HIGH_DB: f32 = 6.5;

const DB_FLOOR: f32 = -55.5;
const DB_SPAN: f32 = 37.5;
const CURVE_GAMMA: f32 = 0.75;
const SOFT_KNEE: f32 = 0.70;

const AGC_TARGET_DB: f32 = -28.0;
const AGC_BOOST_SLOPE: f32 = 0.45;
const AGC_ATTEN_SLOPE: f32 = 0.25;
const AGC_MAX_BOOST_DB: f32 = 9.0;
const AGC_MAX_ATTEN_DB: f32 = -5.0;
const AGC_ELIG_LOW_DB: f32 = -52.5;
const AGC_ELIG_HIGH_DB: f32 = -47.5;
const AGC_REF_TAU_DOWN_S: f32 = 0.85;
const AGC_REF_TAU_UP_S: f32 = 0.30;
const AGC_REF_TAU_IDLE_S: f32 = 6.0;
const AGC_BOOST_TAU_S: f32 = 0.28;

const LEVEL_ATTACK_S: f32 = 0.024;
const LEVEL_RELEASE_S: f32 = 0.165;
const PEAK_ATTACK_S: f32 = 0.012;
const PEAK_RELEASE_S: f32 = 0.200;
const BAND_ATTACK_S: f32 = 0.022;
const BAND_RELEASE_LOW_S: f32 = 0.175;
const BAND_RELEASE_HIGH_S: f32 = 0.115;

/// 9 logarithmically spaced speech-band center frequencies (Hz):
/// male/female fundamentals (F0), vowel formants (F1/F2/F3), and fricatives/sibilants.
const BAND_FREQS_HZ: [f32; AUDIO_BAND_COUNT] = [
    130.0, 210.0, 330.0, 500.0, 760.0, 1150.0, 1720.0, 2550.0, 3800.0,
];
const BAND_Q: f32 = 2.0;
/// Base band-split energy compensation (+4 dB) + natural speech spectral-tilt lift.
const BAND_GAIN_DB: [f32; AUDIO_BAND_COUNT] = [
    4.0, 4.0, 4.5, 5.5, 6.5, 7.8, 9.2, 10.8, 12.2,
];

/// Symmetric, slightly staggered mapping from 9 voice bands into 18 legacy `LiveWaveform` bars.
const BAR_BAND_MAP: [(usize, usize, f32); AUDIO_BAR_COUNT] = [
    (8, 7, 0.62),
    (7, 6, 0.70),
    (6, 5, 0.78),
    (5, 4, 0.85),
    (4, 3, 0.90),
    (3, 2, 0.94),
    (0, 2, 0.97),
    (2, 1, 1.00),
    (1, 2, 1.00),
    (2, 3, 1.00),
    (1, 0, 1.00),
    (3, 4, 0.97),
    (4, 5, 0.94),
    (5, 6, 0.90),
    (6, 7, 0.85),
    (7, 8, 0.78),
    (8, 7, 0.70),
    (8, 6, 0.62),
];

#[inline]
fn exp_alpha(dt: f32, tau: f32) -> f32 {
    if tau <= 0.0 || dt <= 0.0 {
        return 1.0;
    }
    1.0 - (-dt / tau).exp()
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn soft_saturate_unit(y: f32) -> f32 {
    if y <= 0.0 || !y.is_finite() {
        return 0.0;
    }
    if y <= SOFT_KNEE {
        y
    } else {
        let excess = (y - SOFT_KNEE) / (1.0 - SOFT_KNEE);
        SOFT_KNEE + (1.0 - SOFT_KNEE) * excess.tanh()
    }
}

#[inline]
fn perceptual_db_to_unit(effective_db: f32) -> f32 {
    if !effective_db.is_finite() || effective_db <= DB_FLOOR {
        return 0.0;
    }
    let u = (effective_db - DB_FLOOR) / DB_SPAN;
    let lifted = u.powf(CURVE_GAMMA);
    soft_saturate_unit(lifted).clamp(0.0, 1.0)
}

#[inline]
fn rms_to_dbfs(rms: f32) -> f32 {
    20.0 * rms.max(1e-7).log10()
}

#[inline]
fn round3(v: f32) -> f32 {
    if !v.is_finite() {
        return 0.0;
    }
    (v.clamp(0.0, 1.0) * 1000.0).round() / 1000.0
}

#[derive(Debug, Clone, Copy)]
struct BiquadBand {
    b0: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl BiquadBand {
    /// RBJ constant-0dB-peak-gain bandpass filter (Direct Form II Transposed).
    fn new(center_hz: f32, sample_rate: f32, q: f32) -> Self {
        let fc = center_hz.clamp(20.0, sample_rate * 0.42);
        let w0 = 2.0 * std::f32::consts::PI * fc / sample_rate;
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self {
            b0: alpha / a0,
            b2: -alpha / a0,
            a1: (-2.0 * w0.cos()) / a0,
            a2: (1.0 - alpha) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.z2 - self.a1 * y;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

#[derive(Debug, Clone)]
pub struct AudioMeterFrame {
    pub level: f32,
    pub peak: f32,
    pub bands: [f32; AUDIO_BAND_COUNT],
    pub bars: [f32; AUDIO_BAR_COUNT],
}

/// Real-time perceptual speech meter operating read-only on captured PCM audio.
///
/// Pipeline per 20 ms sample-accurate hop (50 Hz):
/// 1. 80 Hz 1-pole high-pass filter (removes DC offset, 50/60 Hz hum, desk rumble).
/// 2. Adaptive ambient noise-floor tracking (`-74..-51 dBFS`) + smoothstep SNR gate.
/// 3. Perceptual dBFS curve with gentle bounded speech AGC (`-5..+9 dB`) & soft-knee saturation.
/// 4. 9 constant-Q biquad voice-band filters (130 Hz – 3800 Hz) with speech-tilt compensation.
/// 5. Asymmetric musical attack/release ballistics (level ~24/165 ms, peak ~12/200 ms).
pub struct AudioMeter {
    hop_samples: usize,
    hop_dt: f32,

    // 1-pole high-pass filter state
    hpf_alpha: f32,
    hpf_prev_x: f32,
    hpf_prev_y: f32,

    // Decimator for lightweight 9-band voice filterbank (~12–16 kHz effective rate)
    decim: usize,
    decim_acc: f32,
    decim_count: usize,
    biquads: [BiquadBand; AUDIO_BAND_COUNT],

    // Current hop accumulators
    hop_sum_sq: f32,
    hop_peak: f32,
    hop_count: usize,
    band_sum_sq: [f32; AUDIO_BAND_COUNT],
    band_count: usize,

    // Adaptive metering states
    noise_floor_db: f32,
    speech_ref_db: f32,
    agc_boost_db: f32,

    // Smoothed visual envelopes
    level: f32,
    peak: f32,
    bands: [f32; AUDIO_BAND_COUNT],
}

impl AudioMeter {
    pub fn new(sample_rate: u32) -> Self {
        let sr = if sample_rate == 0 { 16_000 } else { sample_rate };
        let hop_samples = ((sr as usize) / METER_TARGET_HZ as usize).max(1);
        let hop_dt = hop_samples as f32 / sr as f32;

        let rc = 1.0 / (2.0 * std::f32::consts::PI * METER_HPF_HZ);
        let dt = 1.0 / sr as f32;
        let hpf_alpha = rc / (rc + dt);

        let decim = (sr as usize / 12_000).max(1);
        let band_sr = sr as f32 / decim as f32;
        let biquads = std::array::from_fn(|i| BiquadBand::new(BAND_FREQS_HZ[i], band_sr, BAND_Q));

        Self {
            hop_samples,
            hop_dt,
            hpf_alpha,
            hpf_prev_x: 0.0,
            hpf_prev_y: 0.0,
            decim,
            decim_acc: 0.0,
            decim_count: 0,
            biquads,
            hop_sum_sq: 0.0,
            hop_peak: 0.0,
            hop_count: 0,
            band_sum_sq: [0.0; AUDIO_BAND_COUNT],
            band_count: 0,
            noise_floor_db: NOISE_FLOOR_INIT_DB,
            speech_ref_db: AGC_TARGET_DB,
            agc_boost_db: 0.0,
            level: 0.0,
            peak: 0.0,
            bands: [0.0; AUDIO_BAND_COUNT],
        }
    }

    /// Feeds a mono PCM slice (read-only) into the meter.
    /// Processes every complete 20 ms hop continuously and returns the latest frame if at least
    /// one hop completed (producing a steady ~50 Hz cadence without dropping audio callbacks).
    pub fn push_samples(&mut self, samples: &[f32]) -> Option<AudioMeterFrame> {
        let mut latest: Option<AudioMeterFrame> = None;

        for &raw in samples {
            let x = if raw.is_finite() {
                raw.clamp(-1.0, 1.0)
            } else {
                0.0
            };

            // 80 Hz 1-pole high-pass filter (metering branch only)
            let y = self.hpf_alpha * (self.hpf_prev_y + x - self.hpf_prev_x);
            self.hpf_prev_x = x;
            self.hpf_prev_y = y;

            self.hop_sum_sq += y * y;
            let ay = y.abs();
            if ay > self.hop_peak {
                self.hop_peak = ay;
            }
            self.hop_count += 1;

            // Boxcar decimation into 9-band voice filterbank
            self.decim_acc += y;
            self.decim_count += 1;
            if self.decim_count >= self.decim {
                let yd = self.decim_acc / self.decim as f32;
                self.decim_acc = 0.0;
                self.decim_count = 0;

                for b in 0..AUDIO_BAND_COUNT {
                    let by = self.biquads[b].process(yd);
                    self.band_sum_sq[b] += by * by;
                }
                self.band_count += 1;
            }

            if self.hop_count >= self.hop_samples {
                latest = Some(self.finalize_hop());
            }
        }

        latest
    }

    fn finalize_hop(&mut self) -> AudioMeterFrame {
        let dt = self.hop_dt;
        let hop_rms = (self.hop_sum_sq / self.hop_count.max(1) as f32).sqrt();
        let hop_peak = self.hop_peak;
        let band_denom = self.band_count.max(1) as f32;

        let mut band_rms = [0.0f32; AUDIO_BAND_COUNT];
        for b in 0..AUDIO_BAND_COUNT {
            band_rms[b] = (self.band_sum_sq[b] / band_denom).sqrt();
            self.band_sum_sq[b] = 0.0;
        }
        self.hop_sum_sq = 0.0;
        self.hop_peak = 0.0;
        self.hop_count = 0;
        self.band_count = 0;

        let frame_db = rms_to_dbfs(hop_rms);

        // 1. Adaptive noise-floor tracking: drops quickly on quieter rooms, climbs gently ONLY
        //    within the ambient noise region (<= NOISE_FLOOR_MAX_DB) so quiet speech is never eaten.
        if frame_db < self.noise_floor_db {
            let a = exp_alpha(dt, NOISE_FLOOR_TAU_DOWN_S);
            self.noise_floor_db = (self.noise_floor_db + a * (frame_db - self.noise_floor_db))
                .clamp(NOISE_FLOOR_MIN_DB, NOISE_FLOOR_MAX_DB);
        } else if frame_db <= NOISE_FLOOR_MAX_DB {
            let a = exp_alpha(dt, NOISE_FLOOR_TAU_UP_S);
            self.noise_floor_db = (self.noise_floor_db + a * (frame_db - self.noise_floor_db))
                .clamp(NOISE_FLOOR_MIN_DB, NOISE_FLOOR_MAX_DB);
        }

        // 2. Smoothstep SNR noise gate above adaptive ambient floor
        let snr_db = (frame_db - self.noise_floor_db).max(0.0);
        let gate = smoothstep(GATE_LOW_DB, GATE_HIGH_DB, snr_db);

        // 3. Gentle bounded AGC tracking active speech only (never boosts sub-speech noise)
        let agc_elig = smoothstep(AGC_ELIG_LOW_DB, AGC_ELIG_HIGH_DB, frame_db);
        if gate > 0.70 && frame_db > -50.0 {
            let tau = if frame_db > self.speech_ref_db {
                AGC_REF_TAU_UP_S
            } else {
                AGC_REF_TAU_DOWN_S
            };
            let a = exp_alpha(dt, tau);
            self.speech_ref_db += a * (frame_db - self.speech_ref_db);
        } else {
            let a = exp_alpha(dt, AGC_REF_TAU_IDLE_S);
            self.speech_ref_db += a * (AGC_TARGET_DB - self.speech_ref_db);
        }

        let target_agc_db = if self.speech_ref_db < AGC_TARGET_DB {
            ((AGC_TARGET_DB - self.speech_ref_db) * AGC_BOOST_SLOPE).clamp(0.0, AGC_MAX_BOOST_DB)
        } else {
            ((AGC_TARGET_DB - self.speech_ref_db) * AGC_ATTEN_SLOPE).clamp(AGC_MAX_ATTEN_DB, 0.0)
        };
        let agc_alpha = exp_alpha(dt, AGC_BOOST_TAU_S);
        self.agc_boost_db += agc_alpha * (target_agc_db - self.agc_boost_db);

        let applied_agc_db = self.agc_boost_db * gate * agc_elig;

        // 4. Primary perceptual level & fast transient peak targets
        let level_target = perceptual_db_to_unit(frame_db + applied_agc_db) * gate;

        let peak_equiv_rms = (hop_peak * 0.5).max(hop_rms);
        let peak_db = rms_to_dbfs(peak_equiv_rms);
        let peak_target = perceptual_db_to_unit(peak_db + applied_agc_db) * gate;

        // 5. Asymmetric musical attack/release smoothing
        let level_tau = if level_target > self.level {
            LEVEL_ATTACK_S
        } else {
            LEVEL_RELEASE_S
        };
        self.level += exp_alpha(dt, level_tau) * (level_target - self.level);
        if self.level < 0.002 && level_target == 0.0 {
            self.level = 0.0;
        }

        let peak_tau = if peak_target > self.peak {
            PEAK_ATTACK_S
        } else {
            PEAK_RELEASE_S
        };
        self.peak += exp_alpha(dt, peak_tau) * (peak_target - self.peak);
        if self.peak < 0.002 && peak_target == 0.0 {
            self.peak = 0.0;
        }

        // 6. 9-band voice filterbank envelopes (spectral energy + subtle broadband body blend)
        let mut out_bands = [0.0f32; AUDIO_BAND_COUNT];
        for b in 0..AUDIO_BAND_COUNT {
            let b_db = rms_to_dbfs(band_rms[b]) + BAND_GAIN_DB[b] + applied_agc_db;
            let spectral = perceptual_db_to_unit(b_db) * gate;
            // 78% pure band energy + 22% broadband level keeps waveform cohesive even on narrow vowels
            let band_target = (spectral * 0.78 + level_target * 0.22).clamp(0.0, 1.0);

            let frac = b as f32 / (AUDIO_BAND_COUNT - 1) as f32;
            let release_s = BAND_RELEASE_LOW_S + frac * (BAND_RELEASE_HIGH_S - BAND_RELEASE_LOW_S);
            let tau = if band_target > self.bands[b] {
                BAND_ATTACK_S
            } else {
                release_s
            };
            self.bands[b] += exp_alpha(dt, tau) * (band_target - self.bands[b]);
            if self.bands[b] < 0.002 && band_target == 0.0 {
                self.bands[b] = 0.0;
            }
            out_bands[b] = round3(self.bands[b]);
        }

        // 7. Backward-compatible 18 center-weighted bars derived from the 9 voice bands
        let mut out_bars = [0.0f32; AUDIO_BAR_COUNT];
        for (i, &(b0, b1, taper)) in BAR_BAND_MAP.iter().enumerate() {
            let v = (self.bands[b0] * 0.65 + self.bands[b1] * 0.35) * taper;
            out_bars[i] = round3(v);
        }

        AudioMeterFrame {
            level: round3(self.level),
            peak: round3(self.peak),
            bands: out_bands,
            bars: out_bars,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Generates a deterministic voice-like harmonic signal (F0 + vowel formants + consonant shimmer)
    /// scaled to an exact target RMS.
    fn make_voice_signal(sample_rate: u32, duration_ms: usize, target_rms: f32) -> Vec<f32> {
        let len = (sample_rate as usize * duration_ms) / 1000;
        let sr = sample_rate as f32;
        let raw: Vec<f32> = (0..len)
            .map(|i| {
                let t = i as f32 / sr;
                let f0 = (2.0 * std::f32::consts::PI * 190.0 * t).sin() * 0.50;
                let f1 = (2.0 * std::f32::consts::PI * 520.0 * t + 0.4).sin() * 0.35;
                let f2 = (2.0 * std::f32::consts::PI * 1450.0 * t + 1.1).sin() * 0.22;
                let f3 = (2.0 * std::f32::consts::PI * 2700.0 * t + 2.0).sin() * 0.12;
                f0 + f1 + f2 + f3
            })
            .collect();
        let cur_rms = window_rms(&raw).max(1e-7);
        let scale = target_rms / cur_rms;
        raw.into_iter().map(|s| s * scale).collect()
    }

    /// Generates deterministic pseudo-random ambient room noise scaled to an exact target RMS.
    fn make_ambient_noise(sample_rate: u32, duration_ms: usize, target_rms: f32) -> Vec<f32> {
        let len = (sample_rate as usize * duration_ms) / 1000;
        let mut state: u32 = 0x1234_5678;
        let mut raw = Vec::with_capacity(len);
        for _ in 0..len {
            // xorshift32 -> approximate zero-mean broadband noise
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let u = (state as f32 / u32::MAX as f32) * 2.0 - 1.0;
            raw.push(u);
        }
        let cur_rms = window_rms(&raw).max(1e-7);
        let scale = target_rms / cur_rms;
        raw.into_iter().map(|s| s * scale).collect()
    }

    fn feed_in_chunks(meter: &mut AudioMeter, samples: &[f32], chunk_len: usize) -> Vec<AudioMeterFrame> {
        let mut frames = Vec::new();
        for chunk in samples.chunks(chunk_len) {
            if let Some(frame) = meter.push_samples(chunk) {
                frames.push(frame);
            }
        }
        frames
    }

    #[test]
    fn meter_silence_and_steady_ambient_noise_stay_calm() {
        let sr = 48_000;
        let mut meter = AudioMeter::new(sr);

        // 1. Pure digital silence
        let silence = vec![0.0f32; sr as usize / 2];
        let frames = feed_in_chunks(&mut meter, &silence, 480);
        assert!(!frames.is_empty());
        let last = frames.last().unwrap();
        assert_eq!(last.level, 0.0);
        assert_eq!(last.peak, 0.0);
        assert!(last.bands.iter().all(|&b| b == 0.0));
        assert!(last.bars.iter().all(|&b| b == 0.0));

        // 2. Typical steady room noise (RMS 0.0012 / -58.4 dBFS)
        let quiet_room = make_ambient_noise(sr, 1200, 0.0012);
        let frames = feed_in_chunks(&mut meter, &quiet_room, 480);
        let tail_max = frames
            .iter()
            .skip(frames.len() / 2)
            .map(|f| f.level)
            .fold(0.0f32, f32::max);
        assert!(
            tail_max <= 0.06,
            "steady quiet room noise (RMS 0.0012) must stay <= 0.06, got {}",
            tail_max
        );

        // 3. Louder steady laptop-fan room floor (RMS 0.0022 / -53.2 dBFS) adapts and stays calm
        let mut fan_meter = AudioMeter::new(sr);
        let fan_noise = make_ambient_noise(sr, 2000, 0.0022);
        let fan_frames = feed_in_chunks(&mut fan_meter, &fan_noise, 480);
        let settled_fan = fan_frames.last().unwrap();
        assert!(
            settled_fan.level <= 0.06,
            "steady ambient fan noise (RMS 0.0022) must settle <= 0.06, got {}",
            settled_fan.level
        );
        assert!(
            settled_fan.bands.iter().all(|&b| b <= 0.06),
            "ambient noise bands must stay calm, got {:?}",
            settled_fan.bands
        );
    }

    #[test]
    fn meter_quiet_distant_speech_yields_lively_deflection() {
        let sr = 48_000;
        let test_levels = [0.004f32, 0.005, 0.010, 0.015];
        let mut results = Vec::new();

        for &rms in &test_levels {
            let mut meter = AudioMeter::new(sr);
            // Warm up on realistic ambient room floor (RMS 0.0012)
            let room = make_ambient_noise(sr, 800, 0.0012);
            feed_in_chunks(&mut meter, &room, 480);

            // Distant speech superimposed on room noise (600 ms)
            let voice = make_voice_signal(sr, 600, rms);
            let bg = make_ambient_noise(sr, 600, 0.0012);
            let mixed: Vec<f32> = voice.iter().zip(bg.iter()).map(|(v, n)| v + n).collect();
            let frames = feed_in_chunks(&mut meter, &mixed, 480);
            let settled = frames.last().unwrap().clone();

            println!(
                "[quiet_distant] rms={:.4} ({:.1} dBFS) -> level={:.3}, peak={:.3}, max_band={:.3}",
                rms,
                rms_to_dbfs(rms),
                settled.level,
                settled.peak,
                settled.bands.iter().copied().fold(0.0f32, f32::max)
            );

            assert!(
                settled.level >= 0.35 && settled.level <= 0.85,
                "quiet distant speech at RMS {} must produce clear deflection >= 0.35, got {}",
                rms,
                settled.level
            );
            let max_band = settled.bands.iter().copied().fold(0.0f32, f32::max);
            assert!(
                max_band >= 0.35,
                "quiet distant speech bands at RMS {} should be lively (>= 0.35), got {:?}",
                rms,
                settled.bands
            );
            results.push(settled.level);
        }

        assert!(
            results[0] < results[1] && results[1] < results[2] && results[2] < results[3],
            "quiet speech levels must increase monotonically with RMS: {:?}",
            results
        );

        // Inter-word pause after quiet distant speech (when AGC boost is elevated) must STILL return to calm room noise without noise-pumping
        let mut cadence = AudioMeter::new(sr);
        let room = make_ambient_noise(sr, 800, 0.0012);
        feed_in_chunks(&mut cadence, &room, 480);
        let distant_word = make_voice_signal(sr, 800, 0.005);
        let bg_word = make_ambient_noise(sr, 800, 0.0012);
        let word_mix: Vec<f32> = distant_word.iter().zip(bg_word.iter()).map(|(v, n)| v + n).collect();
        let word_frames = feed_in_chunks(&mut cadence, &word_mix, 480);
        assert!(word_frames.last().unwrap().level >= 0.35);

        let pause_room = make_ambient_noise(sr, 800, 0.0012);
        let pause_frames = feed_in_chunks(&mut cadence, &pause_room, 480);
        let pause_end = pause_frames.last().unwrap().level;
        println!("[quiet_pause_after_agc] room_rms=0.0012 -> level={:.3}", pause_end);
        assert!(
            pause_end <= 0.06,
            "pause after boosted quiet speech must settle <= 0.06 (no AGC noise pumping), got {}",
            pause_end
        );
    }

    #[test]
    fn meter_normal_and_loud_speech_preserve_dynamic_range_and_bounds() {
        let sr = 48_000;
        let levels_rms = [0.005f32, 0.030, 0.080, 0.200, 0.500];
        let mut measured = Vec::new();

        for &rms in &levels_rms {
            let mut meter = AudioMeter::new(sr);
            let voice = make_voice_signal(sr, 700, rms);
            let frames = feed_in_chunks(&mut meter, &voice, 480);
            let last = frames.last().unwrap();

            println!(
                "[dynamic_range] rms={:.4} ({:.1} dBFS) -> level={:.3}, peak={:.3}",
                rms,
                rms_to_dbfs(rms),
                last.level,
                last.peak
            );

            assert!(last.level.is_finite() && (0.0..=1.0).contains(&last.level));
            assert!(last.peak.is_finite() && (0.0..=1.0).contains(&last.peak));
            for &b in &last.bands {
                assert!(b.is_finite() && (0.0..=1.0).contains(&b));
            }
            for &b in &last.bars {
                assert!(b.is_finite() && (0.0..=1.0).contains(&b));
            }
            measured.push(last.level);
        }

        // Normal speech (0.03..0.08) sits in rich dynamic band (0.60..0.95)
        assert!(
            measured[1] >= 0.60 && measured[1] <= 0.90,
            "normal speech (RMS 0.03) expected in 0.60..=0.90, got {}",
            measured[1]
        );
        assert!(
            measured[2] >= 0.75 && measured[2] <= 0.95,
            "normal-strong speech (RMS 0.08) expected in 0.75..=0.95, got {}",
            measured[2]
        );
        // Loud speech softly saturates near 1.0 without harsh early flat-topping
        assert!(
            measured[3] > measured[2] && measured[3] < 0.995,
            "loud speech (RMS 0.20) must sit above 0.08 without harsh flat-topping: {:?}",
            measured
        );
        assert!(
            measured[4] >= measured[3] && measured[4] <= 1.0,
            "very loud speech (RMS 0.50) must softly approach 1.0: {:?}",
            measured
        );

        // Guard against NaN, Inf, and out-of-range spikes
        let mut dirty_meter = AudioMeter::new(sr);
        let mut dirty = vec![f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 10.0, -10.0];
        dirty.resize(2400, 0.25);
        let dirty_frames = feed_in_chunks(&mut dirty_meter, &dirty, 480);
        for f in &dirty_frames {
            assert!(f.level.is_finite() && (0.0..=1.0).contains(&f.level));
            assert!(f.peak.is_finite() && (0.0..=1.0).contains(&f.peak));
            assert!(f.bands.iter().all(|&b| b.is_finite() && (0.0..=1.0).contains(&b)));
            assert!(f.bars.iter().all(|&b| b.is_finite() && (0.0..=1.0).contains(&b)));
        }
    }

    #[test]
    fn meter_attack_is_brisk_and_release_decays_smoothly() {
        let sr = 48_000;
        let mut meter = AudioMeter::new(sr);

        // Start in silence
        let silence = vec![0.0f32; sr as usize / 2];
        feed_in_chunks(&mut meter, &silence, 480);

        // Sudden syllable onset at normal speech level (RMS 0.04)
        let burst = make_voice_signal(sr, 300, 0.04);
        let attack_frames = feed_in_chunks(&mut meter, &burst, 480);
        assert!(attack_frames.len() >= 15);
        let steady = attack_frames.last().unwrap().level;

        // After 40 ms (frame index 1) and 60 ms (frame index 2), attack should reach most of steady level
        assert!(
            attack_frames[1].level >= steady * 0.65,
            "40 ms attack must be brisk (>= 65% of steady {}), got {}",
            steady,
            attack_frames[1].level
        );
        assert!(
            attack_frames[2].level >= steady * 0.80,
            "60 ms attack should reach >= 80% of steady {}, got {}",
            steady,
            attack_frames[2].level
        );

        // Cut to silence and inspect release decay over 700 ms (35 frames at 50 Hz)
        let tail_silence = vec![0.0f32; (sr as usize * 700) / 1000];
        let release_frames = feed_in_chunks(&mut meter, &tail_silence, 480);
        assert!(release_frames.len() >= 30);

        // Must NOT drop abruptly on the very first 20 ms frame
        assert!(
            release_frames[0].level >= steady * 0.70,
            "release must hold smoothly after 20 ms (steady {}), got {}",
            steady,
            release_frames[0].level
        );
        // Should decay monotonically
        for w in release_frames.windows(2) {
            assert!(
                w[1].level <= w[0].level + 0.001,
                "release must decay monotonically: {} -> {}",
                w[0].level,
                w[1].level
            );
        }
        // Musical mid-decay around 160-200 ms (frame index 8..10)
        assert!(
            release_frames[8].level < steady * 0.55 && release_frames[8].level > steady * 0.15,
            "180 ms release should sit smoothly mid-decay (steady {}), got {}",
            steady,
            release_frames[8].level
        );
        // Calm near zero by 700 ms
        assert!(
            release_frames.last().unwrap().level <= 0.04,
            "release should settle near 0 by 700 ms, got {}",
            release_frames.last().unwrap().level
        );
    }

    #[test]
    fn meter_bands_differentiate_voice_frequencies_and_emit_at_50hz() {
        let sr = 48_000;

        // 1. Verify steady 50 Hz emission cadence on 10 ms WASAPI-style callbacks
        let mut cadence_meter = AudioMeter::new(sr);
        let one_sec = make_voice_signal(sr, 1000, 0.02);
        let frames = feed_in_chunks(&mut cadence_meter, &one_sec, 480);
        assert_eq!(frames.len(), 50, "1s of 48kHz audio in 10ms chunks must emit 50 frames");

        // 2. Low fundamental tone (210 Hz -> band 1) vs high formant/sibilant tone (2550 Hz -> band 7)
        let make_tone = |hz: f32| -> Vec<f32> {
            let len = (sr as usize * 400) / 1000;
            let amp = 0.02 * std::f32::consts::SQRT_2;
            (0..len)
                .map(|i| amp * (2.0 * std::f32::consts::PI * hz * i as f32 / sr as f32).sin())
                .collect()
        };

        let mut low_meter = AudioMeter::new(sr);
        let low_frames = feed_in_chunks(&mut low_meter, &make_tone(210.0), 480);
        let low_bands = low_frames.last().unwrap().bands;
        assert!(
            low_bands[1] > low_bands[7] + 0.20,
            "210 Hz tone must excite band[1] clearly more than band[7]: {:?}",
            low_bands
        );

        let mut high_meter = AudioMeter::new(sr);
        let high_frames = feed_in_chunks(&mut high_meter, &make_tone(2550.0), 480);
        let high_bands = high_frames.last().unwrap().bands;
        assert!(
            high_bands[7] > high_bands[1] + 0.20,
            "2550 Hz tone must excite band[7] clearly more than band[1]: {:?}",
            high_bands
        );

        // 3. Bluetooth HFP 8 kHz & CD 44.1 kHz sample rates work cleanly without NaN
        for &rate in &[8_000u32, 16_000, 44_100] {
            let mut m = AudioMeter::new(rate);
            let sig = make_voice_signal(rate, 400, 0.01);
            let out = feed_in_chunks(&mut m, &sig, (rate as usize / 100).max(1));
            assert!(!out.is_empty());
            let last = out.last().unwrap();
            assert!(last.level >= 0.35 && last.level.is_finite());
        }
    }

    #[test]
    fn whisper_gain_boosts_quiet_speech_toward_target_rms() {
        // Sine wave with amplitude 0.04 => RMS ~ 0.02828 (inside [0.002, 0.09])
        let quiet: Vec<f32> = (0..1600)
            .map(|i| 0.04 * (2.0 * std::f32::consts::PI * 220.0 * i as f32 / 16000.0).sin())
            .collect();
        let before_rms = window_rms(&quiet);
        assert!(before_rms > 0.02 && before_rms < 0.035);

        let boosted = apply_whisper_gain(&quiet);
        let after_rms = window_rms(&boosted);
        assert!(
            (after_rms - 0.14).abs() < 0.01,
            "expected boosted RMS near 0.14, got {}",
            after_rms
        );
    }

    #[test]
    fn whisper_gain_caps_at_8x_and_soft_limits_peaks() {
        // Very quiet speech: RMS ~ 0.005 => uncapped gain would be 28x, capped to 8x => RMS ~ 0.04
        let mut very_quiet: Vec<f32> = (0..1600)
            .map(|i| 0.007 * (2.0 * std::f32::consts::PI * 200.0 * i as f32 / 16000.0).sin())
            .collect();
        // Inject a sudden transient spike that would clip past 1.0 at 8x gain
        very_quiet[100] = 0.25;

        let boosted = apply_whisper_gain(&very_quiet);
        assert!(boosted[100] < 1.0 && boosted[100] > 0.85);
        for &s in &boosted {
            assert!(s.abs() < 1.0, "soft limiter must keep samples strictly below 1.0");
        }
    }

    #[test]
    fn whisper_gain_leaves_silence_and_normal_speech_untouched() {
        let silence = vec![0.0005f32; 800];
        assert_eq!(apply_whisper_gain(&silence), silence);

        let loud = vec![0.20f32; 800];
        assert_eq!(apply_whisper_gain(&loud), loud);
    }
}
