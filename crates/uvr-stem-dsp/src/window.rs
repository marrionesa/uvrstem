//! Window functions used by the audio transforms and MDX pipeline.

/// Periodic Hann window of length `n` (matches torch.hann_window(n, periodic=true)).
pub fn hann_window(n: usize) -> Vec<f32> {
    let n_f = n as f32;
    (0..n)
        .map(|i| {
            // torch: w[i] = 0.5 * (1 - cos(2*pi*i/N)) with N = n (periodic)
            let x = 2.0 * std::f32::consts::PI * i as f32 / n_f;
            0.5 * (1.0 - x.cos())
        })
        .collect()
}

/// Square-root Hann window used by VR architecture transforms.
pub fn sqrt_hann_window(n: usize) -> Vec<f32> {
    hann_window(n).into_iter().map(|v| v.sqrt()).collect()
}

/// Symmetric Hann window — equivalent to numpy.hanning(M):
/// w[i] = 0.5 * (1 - cos(2*pi*i/(M-1))). Used by the MDX demix overlap-add.
pub fn symmetric_hann_window(n: usize) -> Vec<f32> {
    if n == 1 {
        return vec![1.0];
    }
    if n == 0 {
        return vec![];
    }
    let denom = (n - 1) as f32;
    (0..n)
        .map(|i| 0.5 * (1.0 - (2.0 * std::f32::consts::PI * i as f32 / denom).cos()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symmetric_hann_boundary_sizes() {
        assert!(symmetric_hann_window(0).is_empty());
        assert_eq!(symmetric_hann_window(1), [1.0]);
    }

    #[test]
    fn sqrt_hann_boundary_sizes() {
        assert!(sqrt_hann_window(0).is_empty());
        assert_eq!(sqrt_hann_window(1), [0.0]);
    }

    #[test]
    fn sqrt_hann_matches_periodic_hann() {
        for n in [7, 8] {
            let window = sqrt_hann_window(n);
            assert_eq!(window.len(), n);
            for (sample, periodic) in window.iter().zip(hann_window(n)) {
                assert!(sample.is_finite());
                assert!((sample - periodic.sqrt()).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn hann_energy_nonzero() {
        let w = hann_window(2048);
        let energy: f32 = w.iter().map(|x| x * x).sum();
        assert!(energy > 100.0);
        assert_eq!(w.len(), 2048);
        assert!(w[0] == 0.0);
        assert!((w[1024] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn periodic_property() {
        // periodic hann: w[n/2] = 1 when n even; w[0] = 0
        let w = hann_window(1024);
        assert!(w[0].abs() < 1e-6);
        assert!((w[512] - 1.0).abs() < 1e-6);
        // symmetry: w[i] == w[n - i]
        assert!((w[100] - w[924]).abs() < 1e-6);
    }
}
