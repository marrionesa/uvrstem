//! Non-destructive, deterministic audio tools for previews and exports.

use crate::decode::DecodedAudio;
use uvr_stem_core::{Error, Result};

fn validate_intensity(intensity: f32) -> Result<f32> {
    if !intensity.is_finite() || !(0.0..=1.0).contains(&intensity) {
        return Err(Error::Decode(
            "effect intensity must be between 0 and 1".into(),
        ));
    }
    Ok(intensity)
}

/// Reduce stationary noise using a conservative, first-quarter-second noise
/// estimate and a soft spectral-independent gate. The input is never changed.
pub fn denoise(input: &DecodedAudio, intensity: f32) -> Result<DecodedAudio> {
    let intensity = validate_intensity(intensity)?;
    if input.num_frames() == 0 || input.num_channels() == 0 {
        return Err(Error::Decode("cannot denoise empty audio".into()));
    }
    let profile_frames = (input.sample_rate as usize / 4)
        .max(1)
        .min(input.num_frames());
    let mut channels = input.channels.clone();
    for channel in &mut channels {
        let noise = channel[..profile_frames]
            .iter()
            .map(|sample| sample.abs())
            .sum::<f32>()
            / profile_frames as f32;
        let threshold = noise * (1.0 + 2.0 * intensity);
        for sample in channel {
            let magnitude = sample.abs();
            if magnitude < threshold {
                *sample *= (magnitude / threshold.max(f32::EPSILON)).powf(1.0 + intensity);
            }
        }
    }
    Ok(DecodedAudio {
        sample_rate: input.sample_rate,
        channels,
    })
}

/// Reduce sustained reverberant tails with a short delayed-prediction filter.
/// This is intentionally bounded and offline; it does not attempt room modelling.
pub fn dereverb(input: &DecodedAudio, intensity: f32) -> Result<DecodedAudio> {
    let intensity = validate_intensity(intensity)?;
    if input.num_frames() == 0 || input.num_channels() == 0 {
        return Err(Error::Decode("cannot de-reverb empty audio".into()));
    }
    let delay = ((input.sample_rate as usize) / 100).clamp(1, input.num_frames());
    let mut channels = input.channels.clone();
    for (source, output) in input.channels.iter().zip(channels.iter_mut()) {
        for index in delay..source.len() {
            output[index] = source[index] - source[index - delay] * (0.35 * intensity);
        }
    }
    Ok(DecodedAudio {
        sample_rate: input.sample_rate,
        channels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> DecodedAudio {
        DecodedAudio {
            sample_rate: 100,
            channels: vec![vec![0.01; 20], vec![0.01; 20]],
        }
    }

    #[test]
    fn effects_preserve_shape_and_reject_invalid_intensity() {
        assert!(denoise(&sample(), 1.1).is_err());
        assert!(dereverb(&sample(), -0.1).is_err());
        let output = denoise(&sample(), 0.5).unwrap();
        assert_eq!(output.sample_rate, 100);
        assert_eq!(output.channels.len(), 2);
        assert_eq!(output.channels[0].len(), 20);
    }
}
