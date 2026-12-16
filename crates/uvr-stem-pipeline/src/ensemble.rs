//! Deterministic ensemble helpers for combining compatible model outputs.

use ndarray::{Array2, Array3};
use uvr_stem_core::{Error, Result};

/// A model output with the identity used for diagnostics and reproducibility.
#[derive(Debug, Clone)]
pub struct EnsembleMember<T> {
    pub model_id: String,
    pub output: T,
    pub weight: f32,
}

fn validate_weights<T>(members: &[EnsembleMember<T>]) -> Result<f32> {
    if members.is_empty() {
        return Err(Error::dsp("ensemble requires at least one model output"));
    }
    let total: f32 = members.iter().map(|member| member.weight).sum();
    if !total.is_finite()
        || total <= 0.0
        || members
            .iter()
            .any(|m| !m.weight.is_finite() || m.weight < 0.0)
    {
        return Err(Error::dsp(
            "ensemble weights must be finite, non-negative, and non-zero",
        ));
    }
    Ok(total)
}

/// Combine aligned audio outputs using normalized model weights.
pub fn weighted_audio(members: &[EnsembleMember<Array2<f32>>]) -> Result<Array2<f32>> {
    let total = validate_weights(members)?;
    let shape = members[0].output.raw_dim();
    if shape[0] == 0 || shape[1] == 0 || members.iter().any(|m| m.output.raw_dim() != shape) {
        return Err(Error::dsp(
            "audio ensemble outputs must have identical non-empty shapes",
        ));
    }
    let mut result = Array2::zeros(shape);
    for member in members {
        result += &(&member.output * (member.weight / total));
    }
    Ok(result)
}

/// Combine compatible packed spectra. Real and imaginary planes are averaged
/// independently, preserving phase information instead of averaging magnitudes.
pub fn weighted_spectral(members: &[EnsembleMember<Array3<f32>>]) -> Result<Array3<f32>> {
    let total = validate_weights(members)?;
    let shape = members[0].output.raw_dim();
    if shape[0] == 0
        || shape[1] == 0
        || shape[2] == 0
        || members.iter().any(|m| m.output.raw_dim() != shape)
    {
        return Err(Error::dsp(
            "spectral ensemble outputs must have identical non-empty shapes",
        ));
    }
    let mut result = Array3::zeros(shape);
    for member in members {
        result += &(&member.output * (member.weight / total));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ndarray::array;

    #[test]
    fn audio_weights_are_normalized() {
        let members = vec![
            EnsembleMember {
                model_id: "a".into(),
                output: array![[1.0, 3.0]],
                weight: 1.0,
            },
            EnsembleMember {
                model_id: "b".into(),
                output: array![[3.0, 5.0]],
                weight: 3.0,
            },
        ];
        assert_eq!(weighted_audio(&members).unwrap(), array![[2.5, 4.5]]);
    }

    #[test]
    fn spectral_ensemble_preserves_shape_and_averages_planes() {
        let members = vec![
            EnsembleMember {
                model_id: "a".into(),
                output: Array3::from_elem((4, 2, 1), 2.0),
                weight: 1.0,
            },
            EnsembleMember {
                model_id: "b".into(),
                output: Array3::from_elem((4, 2, 1), 6.0),
                weight: 1.0,
            },
        ];
        let result = weighted_spectral(&members).unwrap();
        assert_eq!(result.shape(), &[4, 2, 1]);
        assert!(result.iter().all(|value| *value == 4.0));
    }

    #[test]
    fn incompatible_outputs_and_weights_are_rejected() {
        let members = vec![
            EnsembleMember {
                model_id: "a".into(),
                output: array![[1.0]],
                weight: 0.0,
            },
            EnsembleMember {
                model_id: "b".into(),
                output: array![[2.0, 3.0]],
                weight: 1.0,
            },
        ];
        assert!(weighted_audio(&members).is_err());
    }
}
