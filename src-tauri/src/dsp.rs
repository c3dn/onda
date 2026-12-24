//! Signal processing shared by dictation and meeting capture.
//!
//! Everything in here is pure (no devices, no I/O) so it can be unit tested.

pub const STT_RATE: u32 = 16_000;

/// Mixes interleaved multi-channel frames down to mono, weighting each channel by its recent
/// energy.
///
/// Plain averaging halves the level when a microphone sits on only one input of a stereo audio
/// interface. Energy weighting keeps such a signal at full level, while a real stereo signal
/// (same energy left and right) is still averaged.
pub struct ChannelMixer {
    channels: usize,
    energy: Vec<f32>,
}

impl ChannelMixer {
    pub fn new(channels: usize) -> Self {
        let channels = channels.max(1);
        Self {
            channels,
            energy: vec![1e-9; channels],
        }
    }

    pub fn mix<T: Copy>(&mut self, data: &[T], to_f32: impl Fn(T) -> f32) -> Vec<f32> {
        if self.channels == 1 {
            return data.iter().map(|&s| to_f32(s)).collect();
        }
        let frames = data.len() / self.channels;
        if frames == 0 {
            return Vec::new();
        }

        let mut block = vec![0.0f32; self.channels];
        for frame in data.chunks_exact(self.channels) {
            for (acc, &s) in block.iter_mut().zip(frame) {
                let v = to_f32(s);
                *acc += v * v;
            }
        }
        // Rise at once so the first syllable is not attenuated, decay slowly.
        for (e, b) in self.energy.iter_mut().zip(&block) {
            let now = b / frames as f32;
            *e = if now > *e { now } else { *e * 0.98 + now * 0.02 }.max(1e-9);
        }
        let total: f32 = self.energy.iter().sum();
        let weights: Vec<f32> = self.energy.iter().map(|e| e / total).collect();

        data.chunks_exact(self.channels)
            .map(|frame| {
                frame
                    .iter()
                    .zip(&weights)
                    .map(|(&s, w)| to_f32(s) * w)
                    .sum()
            })
            .collect()
    }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// Resamples to 16 kHz with a windowed-sinc polyphase low-pass.
///
/// Linear interpolation would fold everything above 8 kHz (sibilants, fan noise) back into the
/// speech band, which costs recognition accuracy.
pub fn resample_to_16k(input: &[f32], src_rate: u32) -> Vec<f32> {
    if src_rate == STT_RATE || src_rate == 0 || input.len() < 2 {
        return input.to_vec();
    }
    const ZERO_CROSSINGS: f64 = 16.0;
    let g = gcd(src_rate, STT_RATE);
    let up = (STT_RATE / g) as usize;
    let down = (src_rate / g) as usize;

    // Cutoff in cycles per input sample, a little below the lower Nyquist frequency.
    let cutoff = 0.5 * (STT_RATE as f64 / src_rate as f64).min(1.0) * 0.94;
    let half = (ZERO_CROSSINGS / (2.0 * cutoff)).ceil() as isize;
    let taps = (2 * half + 1) as usize;

    let mut table = vec![0.0f32; up * taps];
    for phase in 0..up {
        let frac = phase as f64 / up as f64;
        let row = &mut table[phase * taps..(phase + 1) * taps];
        let mut sum = 0.0;
        for (k, slot) in row.iter_mut().enumerate() {
            let x = (k as isize - half) as f64 - frac;
            let sinc = if x.abs() < 1e-9 {
                2.0 * cutoff
            } else {
                (2.0 * std::f64::consts::PI * cutoff * x).sin() / (std::f64::consts::PI * x)
            };
            let t = (x / (half as f64 + 1.0)).clamp(-1.0, 1.0);
            let window = 0.42
                + 0.5 * (std::f64::consts::PI * t).cos()
                + 0.08 * (2.0 * std::f64::consts::PI * t).cos();
            let v = sinc * window;
            sum += v;
            *slot = v as f32;
        }
        for slot in row.iter_mut() {
            *slot /= sum as f32;
        }
    }

    let out_len = (input.len() as u64 * up as u64 / down as u64) as usize;
    let last = input.len() as isize - 1;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i * down;
        let center = (pos / up) as isize;
        let row = &table[(pos % up) * taps..(pos % up + 1) * taps];
        let start = center - half;
        let v: f32 = if start >= 0 && center + half <= last {
            input[start as usize..start as usize + taps]
                .iter()
                .zip(row)
                .map(|(a, b)| a * b)
                .sum()
        } else {
            row.iter()
                .enumerate()
                .map(|(k, b)| {
                    let idx = start + k as isize;
                    if (0..=last).contains(&idx) {
                        input[idx as usize] * b
                    } else {
                        0.0
                    }
                })
                .sum()
        };
        out.push(v);
    }
    out
}

pub fn rms(slice: &[f32]) -> f32 {
    if slice.is_empty() {
        return 0.0;
    }
    (slice.iter().map(|s| s * s).sum::<f32>() / slice.len() as f32).sqrt()
}

/// Loudness statistics over 30 ms windows.
#[derive(Debug, Clone, Copy)]
pub struct LevelStats {
    /// 10th percentile: background noise between words.
    pub noise: f32,
    /// 95th percentile: level of the spoken syllables.
    pub speech: f32,
    pub peak: f32,
}

pub fn level_stats(samples: &[f32], rate: u32) -> LevelStats {
    let window = (rate as usize * 30 / 1000).max(1);
    let mut levels: Vec<f32> = samples.chunks(window).map(rms).collect();
    levels.sort_by(|a, b| a.total_cmp(b));
    let at = |q: f32| -> f32 {
        if levels.is_empty() {
            0.0
        } else {
            levels[((levels.len() - 1) as f32 * q).round() as usize]
        }
    };
    LevelStats {
        noise: at(0.10),
        speech: at(0.95),
        peak: samples.iter().fold(0.0, |m, s| m.max(s.abs())),
    }
}

/// True when a recording holds no speech: either digitally quiet, or a steady noise floor that
/// never rises above itself.
pub fn is_silent(samples: &[f32], rate: u32) -> bool {
    if samples.is_empty() {
        return true;
    }
    let s = level_stats(samples, rate);
    if s.peak < 0.004 || s.speech < 0.0009 {
        return true;
    }
    s.speech < 0.004 && s.speech < s.noise * 1.8
}

/// Position after the last sound that clearly stands out, in samples. `None` without any.
pub fn speech_end(samples: &[f32], rate: u32) -> Option<usize> {
    let window = (rate as usize * 30 / 1000).max(1);
    let stats = level_stats(samples, rate);
    let threshold = (stats.speech * 0.12)
        .max((stats.noise * 1.6).min(stats.speech * 0.5))
        .max(0.0012);
    let last = samples.chunks(window).rposition(|w| rms(w) >= threshold)?;
    Some(((last + 1) * window).min(samples.len()))
}

/// True when `samples[pause..]` only continues the pause that `samples[..pause]` ends with. The
/// click of a released key does not count as sound, a quietly spoken word does.
pub fn pause_goes_on(samples: &[f32], pause: usize, rate: u32) -> bool {
    const WORD_MS: usize = 120;
    let window = (rate as usize * 30 / 1000).max(1);
    let (before, after) = samples.split_at(pause.min(samples.len()));
    let background = rms(&before[before.len().saturating_sub(window * 5)..]);
    let threshold = (background * 2.5)
        .min(level_stats(before, rate).speech * 0.15)
        .max(0.0012);
    let loud = after.chunks(window).filter(|w| rms(w) > threshold).count();
    loud * 30 < WORD_MS
}

/// Raises quiet recordings towards a normal speech level. Never lowers the level and never clips.
pub fn normalize_speech(samples: &mut [f32], rate: u32) {
    const TARGET: f32 = 0.10;
    const MAX_GAIN: f32 = 8.0;
    let s = level_stats(samples, rate);
    if s.speech < 0.0009 || s.speech >= TARGET || s.peak <= 0.0 {
        return;
    }
    let gain = (TARGET / s.speech).min(MAX_GAIN).min(0.95 / s.peak);
    if gain > 1.02 {
        for v in samples.iter_mut() {
            *v *= gain;
        }
    }
}

/// Finds where to cut `samples` so that the cut falls into a pause.
///
/// Returns `None` while there is no reason to cut yet: either less than `min_s` has been recorded,
/// or nobody paused and `max_s` is not reached. At `max_s` the quietest spot is used.
pub fn find_split(samples: &[f32], rate: u32, min_s: f32, max_s: f32) -> Option<usize> {
    let min = (min_s * rate as f32) as usize;
    let max = (max_s * rate as f32) as usize;
    if rate == 0 || samples.len() < min {
        return None;
    }
    let end = samples.len().min(max);
    let window = (rate as usize * 30 / 1000).max(1);
    let stats = level_stats(&samples[..end], rate);
    // A pause is clearly below the speaker's level, but may sit well above digital silence.
    // Without any pause the "noise" is speech itself, so it must not reach the speaker's level.
    let threshold = (stats.speech * 0.12)
        .max((stats.noise * 1.6).min(stats.speech * 0.7))
        .max(0.0012);

    let quiet: Vec<bool> = samples[..end]
        .chunks_exact(window)
        .map(|w| rms(w) < threshold)
        .collect();

    // Longest pause after `min`, at least 300 ms, latest one wins on a tie.
    let need = 10;
    let mut best: Option<(usize, usize)> = None;
    let mut i = min / window;
    while i < quiet.len() {
        if !quiet[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < quiet.len() && quiet[i] {
            i += 1;
        }
        let len = i - start;
        if len >= need && best.is_none_or(|(_, l)| len >= l) {
            best = Some((start, len));
        }
    }
    if let Some((start, len)) = best {
        return Some((start + len / 2) * window);
    }
    if samples.len() < max {
        return None;
    }

    // No real pause: take the quietest 90 ms in the last third.
    let span = window * 3;
    let from = (min.max(end * 2 / 3)).min(end.saturating_sub(span));
    (from..=end - span)
        .step_by(window)
        .min_by(|a, b| rms(&samples[*a..*a + span]).total_cmp(&rms(&samples[*b..*b + span])))
        .map(|p| p + span / 2)
}

/// Cuts a finished recording into pieces of at most `max_s`, at pauses.
pub fn split_all(samples: &[f32], rate: u32, min_s: f32, max_s: f32) -> Vec<(usize, usize)> {
    let max = (max_s * rate as f32) as usize;
    let mut out = Vec::new();
    let mut start = 0;
    while samples.len() - start > max {
        let cut = find_split(&samples[start..], rate, min_s, max_s)
            .filter(|c| *c > 0)
            .unwrap_or(max);
        out.push((start, start + cut));
        start += cut;
    }
    if start < samples.len() {
        out.push((start, samples.len()));
    }
    out
}

/// Encodes mono 16 kHz samples as 16-bit PCM WAV.
pub fn encode_wav_16k(samples: &[f32]) -> Result<Vec<u8>, String> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: STT_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = std::io::Cursor::new(Vec::with_capacity(44 + samples.len() * 2));
    {
        let mut writer = hound::WavWriter::new(&mut cursor, spec).map_err(|e| e.to_string())?;
        for &s in samples {
            writer
                .write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)
                .map_err(|e| e.to_string())?;
        }
        writer.finalize().map_err(|e| e.to_string())?;
    }
    Ok(cursor.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f32, secs: f32, amp: f32) -> Vec<f32> {
        (0..(rate as f32 * secs) as usize)
            .map(|i| amp * (2.0 * std::f32::consts::PI * hz * i as f32 / rate as f32).sin())
            .collect()
    }

    fn mid_rms(s: &[f32]) -> f32 {
        rms(&s[s.len() / 4..s.len() * 3 / 4])
    }

    #[test]
    fn microphone_on_one_channel_keeps_its_level() {
        let mono = tone(48_000, 220.0, 0.5, 0.4);
        let stereo: Vec<f32> = mono.iter().flat_map(|&s| [s, 0.0]).collect();
        let mixed = ChannelMixer::new(2).mix(&stereo, |s| s);
        assert_eq!(mixed.len(), mono.len());
        assert!((mid_rms(&mixed) / mid_rms(&mono) - 1.0).abs() < 0.02);
    }

    #[test]
    fn true_stereo_is_averaged_not_doubled() {
        let mono = tone(48_000, 220.0, 0.5, 0.4);
        let stereo: Vec<f32> = mono.iter().flat_map(|&s| [s, s]).collect();
        let mixed = ChannelMixer::new(2).mix(&stereo, |s| s);
        assert!((mid_rms(&mixed) / mid_rms(&mono) - 1.0).abs() < 0.02);
    }

    #[test]
    fn resampler_keeps_speech_and_removes_what_would_alias() {
        for rate in [44_100, 48_000, 96_000] {
            let speech = tone(rate, 1_000.0, 1.0, 0.5);
            let out = resample_to_16k(&speech, rate);
            assert!((out.len() as i64 - 16_000).abs() <= 1, "{rate}: {}", out.len());
            assert!((mid_rms(&out) / mid_rms(&speech) - 1.0).abs() < 0.02, "{rate}");

            // 12 kHz would fold to 4 kHz, right into the speech band.
            let hiss = tone(rate, 12_000.0, 1.0, 0.5);
            assert!(mid_rms(&resample_to_16k(&hiss, rate)) < 0.002, "{rate}");
        }
    }

    #[test]
    fn upsampling_from_headset_rate_works() {
        let speech = tone(8_000, 500.0, 1.0, 0.5);
        let out = resample_to_16k(&speech, 8_000);
        assert_eq!(out.len(), 16_000);
        assert!((mid_rms(&out) / mid_rms(&speech) - 1.0).abs() < 0.02);
    }

    #[test]
    fn silence_and_steady_hum_are_silent_but_quiet_speech_is_not() {
        let rate = 16_000;
        assert!(is_silent(&[], rate));
        assert!(is_silent(&vec![0.0; 16_000], rate));
        assert!(is_silent(&tone(rate, 50.0, 1.0, 0.0045), rate));
        let mut quiet = vec![0.0; 8_000];
        quiet.extend(tone(rate, 200.0, 0.5, 0.01));
        assert!(!is_silent(&quiet, rate));
    }

    #[test]
    fn quiet_speech_is_raised_without_clipping_and_loud_speech_is_untouched() {
        let mut quiet = tone(16_000, 200.0, 1.0, 0.02);
        normalize_speech(&mut quiet, 16_000);
        let peak = quiet.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((0.12..=0.96).contains(&peak), "{peak}");

        let loud = tone(16_000, 200.0, 1.0, 0.6);
        let mut same = loud.clone();
        normalize_speech(&mut same, 16_000);
        assert_eq!(loud, same);
    }

    #[test]
    fn the_end_of_speech_is_found_and_a_key_click_is_not_speech() {
        let rate = 16_000;
        let mut s = tone(rate, 200.0, 1.0, 0.3);
        s.extend(tone(rate, 50.0, 0.3, 0.002));
        let end = speech_end(&s, rate).expect("speech");
        assert!((15_800..=16_600).contains(&end), "{end}");
        let pause = s.len();

        let mut click = s.clone();
        click.extend(tone(rate, 50.0, 0.1, 0.002));
        click.extend(tone(rate, 900.0, 0.04, 0.2));
        click.extend(tone(rate, 50.0, 0.1, 0.002));
        assert!(pause_goes_on(&click, pause, rate));

        let mut word = s.clone();
        word.extend(tone(rate, 200.0, 0.2, 0.05));
        assert!(!pause_goes_on(&word, pause, rate), "a quiet word is lost");
        assert!(pause_goes_on(&s, pause, rate));
        assert_eq!(speech_end(&[0.0; 4_000], rate), None);
    }

    #[test]
    fn split_waits_for_a_pause_and_lands_inside_it() {
        let rate = 16_000;
        let mut s = tone(rate, 200.0, 13.0, 0.3);
        assert_eq!(find_split(&s, rate, 12.0, 25.0), None, "no pause yet");
        s.extend(vec![0.0; rate as usize / 2]);
        s.extend(tone(rate, 200.0, 2.0, 0.3));
        let cut = find_split(&s, rate, 12.0, 25.0).expect("pause found");
        assert!((13 * 16_000..13 * 16_000 + 8_000).contains(&cut), "{cut}");
    }

    #[test]
    fn split_is_forced_when_nobody_pauses() {
        let s = tone(16_000, 200.0, 30.0, 0.3);
        let cut = find_split(&s, 16_000, 12.0, 25.0).expect("forced");
        assert!(cut >= 12 * 16_000 && cut <= 25 * 16_000);
    }

    #[test]
    fn split_all_covers_everything_once_and_respects_the_limit() {
        let mut s = Vec::new();
        for _ in 0..9 {
            s.extend(tone(16_000, 200.0, 8.0, 0.3));
            s.extend(vec![0.0; 6_400]);
        }
        let parts = split_all(&s, 16_000, 12.0, 28.0);
        assert!(parts.len() >= 3);
        assert_eq!(parts[0].0, 0);
        assert_eq!(parts.last().unwrap().1, s.len());
        for w in parts.windows(2) {
            assert_eq!(w[0].1, w[1].0);
        }
        assert!(parts.iter().all(|(a, b)| b - a <= 28 * 16_000));
    }
}
