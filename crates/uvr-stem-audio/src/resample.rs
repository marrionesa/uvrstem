//! Resampling with Rubato.

use uvr_stem_core::{Error, Result};

use crate::decode::DecodedAudio;

/// Resample planar audio to `target_rate` using Rubato SincFixedIn (high quality).
pub fn resample_stereo(audio: &DecodedAudio, target_rate: u32) -> Result<DecodedAudio> {
    if audio.sample_rate == target_rate {
        return Ok(audio.clone());
    }
    use rubato::{
        Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
    };

    let channels = audio.num_channels();
    let params = SincInterpolationParameters {
        sinc_len: 256,
        f_cutoff: 0.95,
        oversampling_factor: 128,
        interpolation: SincInterpolationType::Linear,
        window: WindowFunction::BlackmanHarris2,
    };
    let chunk = 4096usize;
    let mut resampler = SincFixedIn::<f32>::new(
        target_rate as f64 / audio.sample_rate as f64,
        2.0,
        params,
        chunk,
        channels,
    )
    .map_err(|e| Error::Dsp(format!("resampler init: {e}")))?;

    let frames = audio.num_frames();
    let padded_len = frames.div_ceil(chunk) * chunk;
    let mut input: Vec<Vec<f32>> = audio.channels.clone();
    for ch in input.iter_mut() {
        ch.resize(padded_len, 0.0);
    }

    let mut out: Vec<Vec<f32>> = vec![Vec::new(); channels];
    let mut pos = 0usize;
    while pos < padded_len {
        let chunk_view: Vec<Vec<f32>> =
            input.iter().map(|c| c[pos..pos + chunk].to_vec()).collect();
        let processed = resampler
            .process(&chunk_view, None)
            .map_err(|e| Error::Dsp(format!("resample: {e}")))?;
        for (ci, seg) in processed.into_iter().enumerate() {
            out[ci].extend_from_slice(&seg);
        }
        pos += chunk;
    }
    // Trim/pad to the mathematically expected output length.
    let expected = ((frames as u64) * (target_rate as u64) + (audio.sample_rate as u64) - 1)
        / (audio.sample_rate as u64);
    let expected = expected as usize;
    for ch in out.iter_mut() {
        ch.resize(expected, 0.0);
        ch.truncate(expected);
    }

    Ok(DecodedAudio {
        sample_rate: target_rate,
        channels: out,
    })
}

/// Change duration while keeping the sample rate. This bounded linear
/// interpolator is deterministic and suitable for previews and offline tools.
pub fn time_stretch(audio: &DecodedAudio, factor: f32) -> Result<DecodedAudio> {
    if !factor.is_finite() || !(0.25..=4.0).contains(&factor) {
        return Err(Error::Dsp(
            "time-stretch factor must be between 0.25 and 4".into(),
        ));
    }
    if audio.num_frames() == 0 || audio.num_channels() == 0 {
        return Err(Error::Dsp("cannot time-stretch empty audio".into()));
    }
    let output_frames = ((audio.num_frames() as f32) * factor).round().max(1.0) as usize;
    let channels = audio
        .channels
        .iter()
        .map(|channel| {
            (0..output_frames)
                .map(|index| {
                    let source = index as f32 / factor;
                    let left = source.floor() as usize;
                    let right = (left + 1).min(channel.len() - 1);
                    let fraction = source - left as f32;
                    channel[left.min(channel.len() - 1)] * (1.0 - fraction)
                        + channel[right] * fraction
                })
                .collect()
        })
        .collect();
    Ok(DecodedAudio {
        sample_rate: audio.sample_rate,
        channels,
    })
}

/// Shift pitch by semitones while preserving duration. Values are bounded to
/// avoid pathological resampling ratios and report invalid configurations.
pub fn pitch_shift(audio: &DecodedAudio, semitones: f32) -> Result<DecodedAudio> {
    if !semitones.is_finite() || !(-24.0..=24.0).contains(&semitones) {
        return Err(Error::Dsp(
            "pitch shift must be between -24 and 24 semitones".into(),
        ));
    }
    let ratio = 2.0_f32.powf(semitones / 12.0);
    let shifted_rate = ((audio.sample_rate as f32 * ratio).round() as u32).max(1);
    let shifted = resample_stereo(audio, shifted_rate)?;
    time_stretch(&shifted, 1.0 / ratio)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::DecodedAudio;

    fn sine(channels: usize, seconds: f32, sr: u32, freq: f32) -> DecodedAudio {
        let n = (seconds * sr as f32) as usize;
        DecodedAudio {
            sample_rate: sr,
            channels: (0..channels)
                .map(|c| {
                    (0..n)
                        .map(|i| {
                            (2.0 * std::f32::consts::PI * freq * i as f32 / sr as f32
                                + c as f32 * 0.1)
                                .sin()
                                * 0.5
                        })
                        .collect()
                })
                .collect(),
        }
    }

    #[test]
    fn identity_when_same_rate() {
        let a = sine(2, 0.2, 44100, 440.0);
        let b = resample_stereo(&a, 44100).unwrap();
        assert_eq!(b.sample_rate, 44100);
        assert_eq!(b.num_frames(), a.num_frames());
    }

    #[test]
    fn upsample_441_to_48k() {
        let a = sine(2, 1.0, 44100, 440.0);
        let b = resample_stereo(&a, 48000).unwrap();
        assert_eq!(b.sample_rate, 48000);
        let expected = ((a.num_frames() as u64) * 48000 + 44099) / 44100;
        assert_eq!(b.num_frames() as u64, expected);
        // 440 Hz stays 440 Hz: count positive-going zero crossings over first 0.5 s
        let ch = &b.channels[0];
        let half = ch.len() / 2;
        let crossings = ch[..half]
            .windows(2)
            .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
            .count();
        assert!((crossings as i32 - 220).abs() <= 4, "crossings={crossings}");
    }

    #[test]
    fn time_stretch_accepts_inclusive_factor_limits() {
        let audio = sine(1, 1.0, 8, 1.0);
        for factor in [0.25, 4.0] {
            assert!(time_stretch(&audio, factor).is_ok(), "factor={factor}");
        }
    }

    #[test]
    fn time_stretch_rejects_invalid_factors() {
        let audio = sine(1, 1.0, 8, 1.0);
        for factor in [0.249, 4.001, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(time_stretch(&audio, factor).is_err(), "factor={factor}");
        }
    }

    #[test]
    fn time_stretch_rejects_empty_audio() {
        for channels in [vec![vec![]], vec![]] {
            let audio = DecodedAudio {
                sample_rate: 8,
                channels,
            };
            assert!(
                time_stretch(&audio, 1.0).is_err(),
                "channels={}",
                audio.num_channels()
            );
        }
    }

    #[test]
    fn time_stretch_changes_duration_and_pitch_shift_preserves_it() {
        let a = sine(2, 0.2, 44100, 440.0);
        let slower = time_stretch(&a, 1.5).unwrap();
        assert_eq!(
            slower.num_frames(),
            (a.num_frames() as f32 * 1.5).round() as usize
        );
        let shifted = pitch_shift(&a, 7.0).unwrap();
        assert!((shifted.num_frames() as i64 - a.num_frames() as i64).abs() < 4);
    }
}
