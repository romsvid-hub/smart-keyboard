//! The hint sound: a short, soft tone in the spirit of a tuning fork.
//! Generated in code at startup (original for this project, no audio files).

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod win;

const SAMPLE_RATE: u32 = 44_100;
const DURATION_S: f64 = 0.42;
/// A5. A tuning fork also rings a faint, fast-fading overtone at ~2.76x.
const BASE_HZ: f64 = 880.0;
const OVERTONE_RATIO: f64 = 2.76;

/// 16-bit mono PCM WAV with peak amplitude `gain` (0.0..=1.0).
pub fn tone_wav(gain: f64) -> Vec<u8> {
    let gain = gain.clamp(0.0, 1.0);
    let n = (SAMPLE_RATE as f64 * DURATION_S) as usize;
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / SAMPLE_RATE as f64;
        let attack = (t / 0.004).min(1.0); // 4 ms fade-in, no click
        let tail = ((DURATION_S - t) / 0.03).clamp(0.0, 1.0); // fade out to zero
        let base = (2.0 * std::f64::consts::PI * BASE_HZ * t).sin() * (-t * 9.0).exp();
        let over = (2.0 * std::f64::consts::PI * BASE_HZ * OVERTONE_RATIO * t).sin()
            * (-t * 40.0).exp()
            * 0.25;
        let v = (base + over) / 1.25 * attack * tail * gain;
        samples.push((v * i16::MAX as f64) as i16);
    }

    let data_len = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}

/// Plays the hint sound at `volume` (0..=100). Non-blocking.
/// macOS: call on the main thread.
pub fn play(volume: u8) {
    if volume == 0 {
        return;
    }
    let level = volume.min(100) as f32 / 100.0;
    #[cfg(target_os = "macos")]
    macos::play(level);
    #[cfg(windows)]
    win::play(level);
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = level;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_and_length() {
        let wav = tone_wav(0.5);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        let samples = (SAMPLE_RATE as f64 * DURATION_S) as usize;
        assert_eq!(wav.len(), 44 + samples * 2);
    }

    #[test]
    fn starts_and_ends_silent() {
        let wav = tone_wav(1.0);
        let sample = |i: usize| i16::from_le_bytes([wav[44 + i * 2], wav[45 + i * 2]]);
        let last = (wav.len() - 44) / 2 - 1;
        assert_eq!(sample(0), 0);
        assert!(sample(last).abs() < 50);
    }
}
