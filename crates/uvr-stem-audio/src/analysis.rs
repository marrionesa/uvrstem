//! Loudness analysis and non-destructive normalization helpers.

use crate::decode::DecodedAudio;
use serde::Serialize;
use uvr_stem_core::{Error, Result};

#[derive(Debug, Clone, Serialize)]
pub struct AudioMetrics {
    pub peak: f32,
    pub rms: f32,
    /// Approximate integrated LUFS using mean-square energy, not a full BS.1770 meter.
    pub lufs: f32,
    pub clipped_samples: u64,
    pub frames: usize,
    pub sample_rate: u32,
}

pub fn analyze(audio: &DecodedAudio) -> Result<AudioMetrics> {
    if audio.num_frames() == 0 || audio.num_channels() == 0 || audio.sample_rate == 0 {
        return Err(Error::Decode(
            "cannot analyze empty or invalid audio".into(),
        ));
    }
    let samples = audio.num_frames() * audio.num_channels();
    let mut peak: f32 = 0.0;
    let mut sum_squares = 0.0f64;
    let mut clipped_samples = 0u64;
    for channel in &audio.channels {
        for &sample in channel {
            peak = peak.max(sample.abs());
            sum_squares += f64::from(sample) * f64::from(sample);
            if sample.abs() >= 1.0 {
                clipped_samples += 1;
            }
        }
    }
    let rms = (sum_squares / samples as f64).sqrt() as f32;
    let lufs = if rms > 0.0 {
        20.0 * rms.log10() - 0.691
    } else {
        f32::NEG_INFINITY
    };
    Ok(AudioMetrics {
        peak,
        rms,
        lufs,
        clipped_samples,
        frames: audio.num_frames(),
        sample_rate: audio.sample_rate,
    })
}

pub fn normalize_loudness(
    audio: &DecodedAudio,
    target_lufs: f32,
    max_peak: f32,
) -> Result<DecodedAudio> {
    if !target_lufs.is_finite() || !(-60.0..=0.0).contains(&target_lufs) {
        return Err(Error::Dsp("target LUFS must be between -60 and 0".into()));
    }
    if !max_peak.is_finite() || !(0.1..=1.0).contains(&max_peak) {
        return Err(Error::Dsp("maximum peak must be between 0.1 and 1".into()));
    }
    let metrics = analyze(audio)?;
    if !metrics.rms.is_normal() {
        return Ok(audio.clone());
    }
    let loudness_gain = 10.0_f32.powf((target_lufs - metrics.lufs) / 20.0);
    let peak_gain = if metrics.peak > 0.0 {
        max_peak / metrics.peak
    } else {
        1.0
    };
    let gain = loudness_gain.min(peak_gain).max(0.0);
    Ok(DecodedAudio {
        sample_rate: audio.sample_rate,
        channels: audio
            .channels
            .iter()
            .map(|channel| channel.iter().map(|sample| sample * gain).collect())
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metrics_detect_peak_rms_loudness_and_clipping() {
        let audio = DecodedAudio {
            sample_rate: 48_000,
            channels: vec![vec![0.5, -1.0, 0.0]],
        };
        let metrics = analyze(&audio).unwrap();
        assert_eq!(metrics.peak, 1.0);
        assert_eq!(metrics.clipped_samples, 1);
        assert!(metrics.rms > 0.0 && metrics.lufs.is_finite());
    }
    #[test]
    fn normalization_is_non_destructive_and_respects_peak_ceiling() {
        let audio = DecodedAudio {
            sample_rate: 48_000,
            channels: vec![vec![0.1; 100]],
        };
        let normalized = normalize_loudness(&audio, -12.0, 0.9).unwrap();
        assert_eq!(audio.channels[0][0], 0.1);
        assert!(analyze(&normalized).unwrap().peak <= 0.9 + f32::EPSILON);
    }
    #[test]
    fn analyze_handles_silence_and_rejects_invalid_audio() {
        let silence = DecodedAudio {
            sample_rate: 48_000,
            channels: vec![vec![0.0; 128], vec![0.0; 128]],
        };
        let metrics = analyze(&silence).unwrap();
        assert_eq!(metrics.peak, 0.0);
        assert_eq!(metrics.rms, 0.0);
        assert_eq!(metrics.clipped_samples, 0);
        assert!(metrics.lufs.is_infinite() && metrics.lufs.is_sign_negative());

        let empty_frames = DecodedAudio {
            sample_rate: 48_000,
            channels: vec![Vec::new()],
        };
        assert!(analyze(&empty_frames).is_err());

        let no_channels = DecodedAudio {
            sample_rate: 48_000,
            channels: Vec::new(),
        };
        assert!(analyze(&no_channels).is_err());

        let zero_rate = DecodedAudio {
            sample_rate: 0,
            channels: vec![vec![0.1; 16]],
        };
        assert!(analyze(&zero_rate).is_err());
    }
}
