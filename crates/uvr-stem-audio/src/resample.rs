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
}
