use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Copy)]
pub enum SoundCue {
    /// Warm gentle ascending tone when dictation starts (hold-to-talk)
    Start,
    /// Subtle two-note harmonic chime when double-tap locks Hands-Free mode
    HandsFreeLock,
    /// Soft descending release tone when stopping dictation
    Stop,
    /// Quiet crisp confirmation chime when text is pasted
    Done,
}

/// Plays a subtle, Hann-windowed acoustic studio cue asynchronously on the default
/// audio output device (Windows WASAPI / macOS CoreAudio). Non-blocking (0ms impact).
pub fn play_cue(cue: SoundCue, enabled: bool) {
    if !enabled {
        return;
    }
    std::thread::Builder::new()
        .name("onda-sound".into())
        .spawn(move || {
            let _ = play_cue_blocking(cue);
        })
        .ok();
}

fn synthesize_cue(cue: SoundCue, sample_rate: u32) -> Vec<f32> {
    let sr = sample_rate as f32;
    let mut out = Vec::new();

    match cue {
        SoundCue::Start => {
            // Soft warm ascending pluck: 490 Hz -> 660 Hz over 70ms
            append_glide(&mut out, sr, 490.0, 660.0, 0.070, 0.14);
        }
        SoundCue::HandsFreeLock => {
            // Two calm ascending harmonic notes: 523 Hz (C5) + 784 Hz (G5)
            append_tone(&mut out, sr, 523.25, 0.065, 0.13);
            append_silence(&mut out, sr, 0.025);
            append_tone(&mut out, sr, 783.99, 0.095, 0.15);
        }
        SoundCue::Stop => {
            // Gentle descending release: 580 Hz -> 420 Hz over 55ms
            append_glide(&mut out, sr, 580.0, 420.0, 0.055, 0.11);
        }
        SoundCue::Done => {
            // Subtle warm sage completion ping: 880 Hz (A5), 65ms
            append_tone(&mut out, sr, 880.0, 0.065, 0.09);
        }
    }

    // Small tail of silence to prevent output device pop
    append_silence(&mut out, sr, 0.03);
    out
}

fn append_tone(buf: &mut Vec<f32>, sr: f32, freq: f32, duration_s: f32, amp: f32) {
    let n = (sr * duration_s) as usize;
    for i in 0..n {
        let t = i as f32 / sr;
        let progress = i as f32 / n.max(1) as f32;
        // Smooth Hann-like attack + exponential acoustic decay
        let attack = (progress * 10.0).min(1.0);
        let decay = (1.0 - progress).powf(1.6);
        let env = attack * decay;
        let fundamental = (2.0 * PI * freq * t).sin();
        let overtone = (2.0 * PI * freq * 2.0 * t).sin() * 0.18;
        buf.push((fundamental + overtone) * amp * env);
    }
}

fn append_glide(buf: &mut Vec<f32>, sr: f32, f0: f32, f1: f32, duration_s: f32, amp: f32) {
    let n = (sr * duration_s) as usize;
    let mut phase = 0.0f32;
    for i in 0..n {
        let progress = i as f32 / n.max(1) as f32;
        let freq = f0 + (f1 - f0) * progress;
        phase += 2.0 * PI * freq / sr;
        let env = (PI * progress).sin().powf(0.85);
        let sample = (phase.sin() + (phase * 2.0).sin() * 0.12) * amp * env;
        buf.push(sample);
    }
}

fn append_silence(buf: &mut Vec<f32>, sr: f32, duration_s: f32) {
    let n = (sr * duration_s) as usize;
    buf.extend(std::iter::repeat_n(0.0f32, n));
}

fn play_cue_blocking(cue: SoundCue) -> Result<(), String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| "No output audio device".to_string())?;
    let supported = device
        .default_output_config()
        .map_err(|e| e.to_string())?;

    let sample_rate = supported.sample_rate().0;
    let channels = supported.channels() as usize;
    let config: cpal::StreamConfig = supported.clone().into();

    let samples = Arc::new(synthesize_cue(cue, sample_rate));
    let total_samples = samples.len();
    let cursor = Arc::new(AtomicUsize::new(0));
    let duration_ms = ((total_samples as f64 / sample_rate as f64) * 1000.0) as u64 + 60;

    let samples_ref = samples.clone();
    let cursor_ref = cursor.clone();
    let err_fn = |_| {};

    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => device.build_output_stream(
            &config,
            move |data: &mut [f32], _| {
                let mut pos = cursor_ref.load(Ordering::Relaxed);
                for frame in data.chunks_mut(channels) {
                    let s = if pos < samples_ref.len() {
                        let val = samples_ref[pos];
                        pos += 1;
                        val
                    } else {
                        0.0
                    };
                    for ch in frame.iter_mut() {
                        *ch = s;
                    }
                }
                cursor_ref.store(pos, Ordering::Relaxed);
            },
            err_fn,
            None,
        ),
        cpal::SampleFormat::I16 => device.build_output_stream(
            &config,
            move |data: &mut [i16], _| {
                let mut pos = cursor_ref.load(Ordering::Relaxed);
                for frame in data.chunks_mut(channels) {
                    let s = if pos < samples_ref.len() {
                        let val = (samples_ref[pos].clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                        pos += 1;
                        val
                    } else {
                        0
                    };
                    for ch in frame.iter_mut() {
                        *ch = s;
                    }
                }
                cursor_ref.store(pos, Ordering::Relaxed);
            },
            err_fn,
            None,
        ),
        cpal::SampleFormat::U16 => device.build_output_stream(
            &config,
            move |data: &mut [u16], _| {
                let mut pos = cursor_ref.load(Ordering::Relaxed);
                for frame in data.chunks_mut(channels) {
                    let s = if pos < samples_ref.len() {
                        let val = ((samples_ref[pos].clamp(-1.0, 1.0) + 1.0) * 32767.5) as u16;
                        pos += 1;
                        val
                    } else {
                        32768
                    };
                    for ch in frame.iter_mut() {
                        *ch = s;
                    }
                }
                cursor_ref.store(pos, Ordering::Relaxed);
            },
            err_fn,
            None,
        ),
        _ => return Err("Unsupported output format".to_string()),
    }
    .map_err(|e| e.to_string())?;

    stream.play().map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(duration_ms));
    drop(stream);
    Ok(())
}
