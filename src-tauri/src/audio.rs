use crate::types::AudioLevelPayload;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::io::Cursor;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::sync::oneshot;

pub struct RecordedAudio {
    pub wav_bytes: Vec<u8>,
    pub duration_ms: u64,
    pub raw_samples: Vec<f32>,
    pub sample_rate: u32,
}

impl RecordedAudio {
    /// Encodes only the remaining tail starting from `offset_samples` into 16 kHz mono WAV.
    /// Returns `Ok(None)` when the tail is shorter than `min_duration_ms` or completely silent.
    pub fn wav_since(
        &self,
        offset_samples: usize,
        min_duration_ms: u64,
        whisper_mode: bool,
    ) -> Result<Option<(Vec<u8>, u64)>, String> {
        if offset_samples >= self.raw_samples.len() || self.sample_rate == 0 {
            return Ok(None);
        }
        let slice = &self.raw_samples[offset_samples..];
        let tail_ms = ((slice.len() as u64) * 1000) / (self.sample_rate as u64);
        if tail_ms < min_duration_ms || is_effectively_silent(slice) {
            return Ok(None);
        }
        let resampled = resample_to_16khz(slice, self.sample_rate);
        let wav = encode_wav_16k(&resampled, whisper_mode)?;
        Ok(Some((wav, tail_ms)))
    }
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
        whisper_mode: bool,
        reply: oneshot::Sender<Result<RecordedAudio, String>>,
    },
    CancelRecording,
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

    /// Takes a streaming chunk snapshot from the live recording buffer starting at `offset_samples`.
    /// Only triggers once at least 3.5s of unprocessed audio exist, preferring a natural pause/silence
    /// boundary so words are never cut mid-syllable.
    /// Returns `Some((wav_bytes, new_offset_samples))`. If the chunk is pure silence, `wav_bytes` is empty
    /// so the caller can advance `offset_samples` without calling STT.
    pub fn snapshot_wav_since(
        &self,
        offset_samples: usize,
        whisper_mode: bool,
    ) -> Option<(Vec<u8>, usize)> {
        let (samples_arc, sample_rate) = {
            let guard = self.active_capture.lock().ok()?;
            let handle = guard.as_ref()?;
            (handle.samples.clone(), handle.sample_rate)
        };

        if sample_rate == 0 {
            return None;
        }

        let min_samples = (sample_rate as usize * 35) / 10; // 3.5 s
        let max_samples = sample_rate as usize * 5; // 5.0 s
        let search_floor_offset = (sample_rate as usize * 26) / 10; // 2.6 s
        let window_len = ((sample_rate as usize) * 120 / 1000).max(160); // 120 ms window
        let step = (window_len / 2).max(1);

        let (chunk, split_end) = {
            let guard = samples_arc.lock().ok()?;
            let total = guard.len();
            if total < offset_samples + min_samples {
                return None;
            }

            let search_start = (offset_samples + search_floor_offset)
                .min(total.saturating_sub(window_len));
            let mut chosen_split: Option<usize> = None;
            let mut quietest_rms = f32::MAX;
            let mut quietest_mid = total;

            if total >= window_len && search_start + window_len <= total {
                let mut pos = total - window_len;
                loop {
                    let slice = &guard[pos..pos + window_len];
                    let rms = window_rms(slice);
                    let mid = pos + window_len / 2;

                    if rms < quietest_rms {
                        quietest_rms = rms;
                        quietest_mid = mid;
                    }

                    // Natural speech pause detected
                    if rms < 0.015 {
                        chosen_split = Some(mid);
                        break;
                    }

                    if pos < search_start + step {
                        break;
                    }
                    pos -= step;
                }
            }

            let split_end = if let Some(mid) = chosen_split {
                mid
            } else if total >= offset_samples + max_samples {
                quietest_mid
            } else {
                // Wait a bit longer for a natural pause before forcing a split
                return None;
            };

            if split_end <= offset_samples {
                return None;
            }

            (guard[offset_samples..split_end].to_vec(), split_end)
        };

        if is_effectively_silent(&chunk) {
            return Some((Vec::new(), split_end));
        }

        let resampled = resample_to_16khz(&chunk, sample_rate);
        let wav = encode_wav_16k(&resampled, whisper_mode).ok()?;
        Some((wav, split_end))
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

    pub async fn stop_recording(&self, whisper_mode: bool) -> Result<RecordedAudio, String> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(AudioCmd::StopRecording {
                whisper_mode,
                reply: reply_tx,
            })
            .map_err(|_| "Audio worker disconnected".to_string())?;
        reply_rx
            .await
            .map_err(|_| "Audio worker dropped reply".to_string())?
    }

    pub fn cancel_recording(&self) {
        let _ = self.tx.send(AudioCmd::CancelRecording);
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
    _stream: cpal::Stream,
    samples: Arc<Mutex<Vec<f32>>>,
    sample_rate: u32,
    started_at: Instant,
}

fn audio_worker(
    rx: mpsc::Receiver<AudioCmd>,
    active_capture: Arc<Mutex<Option<CaptureReadHandle>>>,
) {
    let mut recording: Option<ActiveCapture> = None;
    let mut mic_test: Option<cpal::Stream> = None;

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

                match open_input_stream(device_name.as_deref(), true, app) {
                    Ok((stream, samples, sample_rate)) => {
                        *active_capture.lock().unwrap() = Some(CaptureReadHandle {
                            samples: samples.clone(),
                            sample_rate,
                        });
                        recording = Some(ActiveCapture {
                            _stream: stream,
                            samples,
                            sample_rate,
                            started_at: Instant::now(),
                        });
                        let _ = reply.send(Ok(()));
                    }
                    Err(e) => {
                        let _ = reply.send(Err(e));
                    }
                }
            }
            AudioCmd::StopRecording {
                whisper_mode,
                reply,
            } => {
                *active_capture.lock().unwrap() = None;
                if let Some(cap) = recording.take() {
                    drop(cap._stream);
                    let duration_ms = cap.started_at.elapsed().as_millis() as u64;
                    let raw_samples = cap.samples.lock().unwrap().clone();
                    if raw_samples.is_empty() {
                        let _ = reply.send(Err("Keine Audiodaten aufgenommen".to_string()));
                    } else {
                        let resampled = resample_to_16khz(&raw_samples, cap.sample_rate);
                        match encode_wav_16k(&resampled, whisper_mode) {
                            Ok(wav_bytes) => {
                                let _ = reply.send(Ok(RecordedAudio {
                                    wav_bytes,
                                    duration_ms,
                                    raw_samples,
                                    sample_rate: cap.sample_rate,
                                }));
                            }
                            Err(e) => {
                                let _ = reply.send(Err(e));
                            }
                        }
                    }
                } else {
                    let _ = reply.send(Err("Keine aktive Aufnahme".to_string()));
                }
            }
            AudioCmd::CancelRecording => {
                *active_capture.lock().unwrap() = None;
                recording = None;
            }
            AudioCmd::StartMicTest {
                device_name,
                app,
                reply,
            } => {
                drop(mic_test.take());
                match open_input_stream(device_name.as_deref(), false, app) {
                    Ok((stream, _, _)) => {
                        mic_test = Some(stream);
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

fn open_input_stream(
    device_name: Option<&str>,
    collect_samples: bool,
    app: AppHandle,
) -> Result<(cpal::Stream, Arc<Mutex<Vec<f32>>>, u32), String> {
    let host = cpal::default_host();
    let device = if let Some(target) = device_name {
        host.input_devices()
            .ok()
            .and_then(|mut iter| iter.find(|d| d.name().ok().as_deref() == Some(target)))
            .or_else(|| host.default_input_device())
    } else {
        host.default_input_device()
    }
    .ok_or_else(|| "Kein Mikrofon gefunden. Bitte prüfe deine Audio-Einstellungen.".to_string())?;

    let supported = device
        .default_input_config()
        .map_err(|e| format!("Mikrofon-Konfiguration nicht lesbar: {}", e))?;

    let sample_rate = supported.sample_rate().0;
    let channels = supported.channels() as usize;
    let config: cpal::StreamConfig = supported.clone().into();

    let samples = Arc::new(Mutex::new(Vec::<f32>::with_capacity(sample_rate as usize * 15)));
    let samples_clone = samples.clone();
    let started_at = Instant::now();
    let last_emit = Arc::new(Mutex::new(Instant::now() - Duration::from_millis(50)));
    let prev_bars = Arc::new(Mutex::new(vec![0.08f32; 18]));

    let handle_chunk = move |mono: Vec<f32>| {
        if collect_samples {
            if let Ok(mut guard) = samples_clone.lock() {
                guard.extend_from_slice(&mono);
            }
        }

        let should_emit = {
            if let Ok(mut t) = last_emit.lock() {
                if t.elapsed().as_millis() >= 38 {
                    *t = Instant::now();
                    true
                } else {
                    false
                }
            } else {
                false
            }
        };

        if should_emit && !mono.is_empty() {
            let sum_sq: f32 = mono.iter().map(|s| s * s).sum();
            let rms = (sum_sq / mono.len() as f32).sqrt();
            let norm_rms = (rms * 5.2).clamp(0.0, 1.0);

            // Derive 18 smooth harmonic-shaped visual bars from sub-windows of the chunk
            let bar_count = 18usize;
            let step = (mono.len() / bar_count).max(1);
            let mut next_bars = vec![0.08f32; bar_count];

            if let Ok(mut prev) = prev_bars.lock() {
                for i in 0..bar_count {
                    let start = (i * step).min(mono.len() - 1);
                    let end = ((i + 1) * step).min(mono.len());
                    let slice = &mono[start..end];
                    let peak = slice
                        .iter()
                        .fold(0.0f32, |acc, s| acc.max(s.abs()));
                    // Gentle center-weighted window for organic wave silhouette
                    let dist_center = ((i as f32 - 8.5).abs() / 9.0).clamp(0.0, 1.0);
                    let taper = 1.0 - dist_center * 0.42;
                    let target = (peak * 3.8 * taper).clamp(0.08, 1.0);
                    let smoothed = prev[i] * 0.45 + target * 0.55;
                    prev[i] = smoothed;
                    next_bars[i] = (smoothed * 100.0).round() / 100.0;
                }
            }

            let _ = app.emit(
                "onda://audio-level",
                AudioLevelPayload {
                    rms: (norm_rms * 100.0).round() / 100.0,
                    bars: next_bars,
                    elapsed_ms: started_at.elapsed().as_millis() as u64,
                },
            );
        }
    };

    let err_fn = |err| {
        eprintln!("[onda-audio] stream error: {}", err);
    };

    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => {
            let cb = handle_chunk;
            device.build_input_stream(
                &config,
                move |data: &[f32], _| {
                    let mono = downmix_f32(data, channels);
                    cb(mono);
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::I16 => {
            let cb = handle_chunk;
            device.build_input_stream(
                &config,
                move |data: &[i16], _| {
                    let mono = downmix_i16(data, channels);
                    cb(mono);
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::U16 => {
            let cb = handle_chunk;
            device.build_input_stream(
                &config,
                move |data: &[u16], _| {
                    let mono = downmix_u16(data, channels);
                    cb(mono);
                },
                err_fn,
                None,
            )
        }
        other => {
            return Err(format!("Unsupported audio sample format: {:?}", other));
        }
    }
    .map_err(|e| format!("Audio-Stream konnte nicht gestartet werden: {}", e))?;

    stream
        .play()
        .map_err(|e| format!("Mikrofon-Aufnahme fehlgeschlagen: {}", e))?;

    Ok((stream, samples, sample_rate))
}

fn downmix_f32(data: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return data.to_vec();
    }
    data.chunks(channels)
        .map(|frame| frame.iter().copied().sum::<f32>() / frame.len() as f32)
        .collect()
}

fn downmix_i16(data: &[i16], channels: usize) -> Vec<f32> {
    let scale = 1.0 / i16::MAX as f32;
    if channels <= 1 {
        return data.iter().map(|&s| s as f32 * scale).collect();
    }
    data.chunks(channels)
        .map(|frame| {
            let sum: f32 = frame.iter().map(|&s| s as f32 * scale).sum();
            sum / frame.len() as f32
        })
        .collect()
}

fn downmix_u16(data: &[u16], channels: usize) -> Vec<f32> {
    let to_f32 = |s: u16| (s as f32 / 32768.0) - 1.0;
    if channels <= 1 {
        return data.iter().map(|&s| to_f32(s)).collect();
    }
    data.chunks(channels)
        .map(|frame| {
            let sum: f32 = frame.iter().map(|&s| to_f32(s)).sum();
            sum / frame.len() as f32
        })
        .collect()
}

fn resample_to_16khz(input: &[f32], src_rate: u32) -> Vec<f32> {
    const TARGET_RATE: u32 = 16_000;
    if src_rate == TARGET_RATE || input.len() < 2 {
        return input.to_vec();
    }
    let ratio = src_rate as f64 / TARGET_RATE as f64;
    let out_len = ((input.len() as f64) / ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let idx = pos.floor() as usize;
        let frac = (pos - idx as f64) as f32;
        let a = input[idx.min(input.len() - 1)];
        let b = input[(idx + 1).min(input.len() - 1)];
        out.push(a + (b - a) * frac);
    }
    out
}

fn window_rms(slice: &[f32]) -> f32 {
    if slice.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = slice.iter().map(|s| s * s).sum();
    (sum_sq / slice.len() as f32).sqrt()
}

fn is_effectively_silent(slice: &[f32]) -> bool {
    if slice.is_empty() {
        return true;
    }
    let mut max_abs = 0.0f32;
    let mut sum_sq = 0.0f32;
    for &s in slice {
        let a = s.abs();
        if a > max_abs {
            max_abs = a;
        }
        sum_sq += s * s;
    }
    let rms = (sum_sq / slice.len() as f32).sqrt();
    max_abs < 0.008 && rms < 0.0015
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

fn encode_wav_16k(samples: &[f32], whisper_mode: bool) -> Result<Vec<u8>, String> {
    let processed;
    let slice = if whisper_mode {
        processed = apply_whisper_gain(samples);
        processed.as_slice()
    } else {
        samples
    };

    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 16_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = Cursor::new(Vec::<u8>::new());
    {
        let mut writer =
            hound::WavWriter::new(&mut cursor, spec).map_err(|e| e.to_string())?;
        for &s in slice {
            let clamped = s.clamp(-1.0, 1.0);
            writer
                .write_sample((clamped * i16::MAX as f32) as i16)
                .map_err(|e| e.to_string())?;
        }
        writer.finalize().map_err(|e| e.to_string())?;
    }
    Ok(cursor.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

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
