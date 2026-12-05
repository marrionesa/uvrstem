//! STFT / ISTFT kernels equivalent to librosa / torch implementations.
//!
//! STFT and inverse STFT processing:
//! - `center=true` semantics (librosa.stft pad_mode='constant', torch.stft pad_mode='reflect')
//! - periodic Hann window
//! - WOLA synthesis (window applied twice, normalized by squared-window envelope) —
//!   the same normalization torch.istft and librosa.istft perform.

use rustfft::num_complex::Complex;
use rustfft::num_traits::Zero;

use uvr_stem_core::{Error, Result};

use crate::window::{hann_window, sqrt_hann_window};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Hann,
    SqrtHann,
}

impl WindowKind {
    fn build(&self, n: usize) -> Vec<f32> {
        match self {
            WindowKind::Hann => hann_window(n),
            WindowKind::SqrtHann => sqrt_hann_window(n),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadMode {
    Constant,
    Reflect,
}

#[derive(Debug, Clone, Copy)]
pub struct StftConfig {
    pub n_fft: usize,
    pub hop_length: usize,
    pub center: bool,
    pub pad_mode: PadMode,
    pub window: WindowKind,
}

impl StftConfig {
    /// librosa-compatible defaults: hann, center, constant pad.
    pub fn new(n_fft: usize, hop_length: usize) -> Self {
        Self {
            n_fft,
            hop_length,
            center: true,
            pad_mode: PadMode::Constant,
            window: WindowKind::Hann,
        }
    }
}

pub type Spectrogram = Vec<Vec<Complex<f32>>>; // [frame][bin], bins = n_fft/2+1

fn pad_reflect(data: &[f32], pad: usize) -> Vec<f32> {
    if pad == 0 {
        return data.to_vec();
    }
    let n = data.len();
    let mut out = Vec::with_capacity(n + 2 * pad);
    // left reflect (no repeating the edge sample: torch reflect semantics)
    for i in (1..=pad).rev() {
        let idx = i.min(n - 1);
        out.push(data[idx]);
    }
    out.extend_from_slice(data);
    // right: data[n-2], data[n-3], ..., data[n-1-pad] (torch reflect semantics)
    for i in 1..=pad {
        let idx = i.min(n - 1);
        out.push(data[n - 1 - idx]);
    }
    out
}

/// Real STFT. Returns frames × (n_fft/2 + 1) complex spectrum.
pub fn stft(input: &[f32], config: &StftConfig) -> Result<Spectrogram> {
    if config.n_fft == 0 || config.hop_length == 0 {
        return Err(Error::dsp("n_fft and hop_length must be > 0"));
    }
    let n_fft = config.n_fft;
    let hop = config.hop_length;
    let window = config.window.build(n_fft);

    let padded: Vec<f32> = if config.center {
        let pad = n_fft / 2;
        match config.pad_mode {
            PadMode::Constant => {
                let mut v = vec![0.0f32; pad];
                v.extend_from_slice(input);
                v.extend(std::iter::repeat_n(0.0f32, pad));
                v
            }
            PadMode::Reflect => pad_reflect(input, pad),
        }
    } else {
        input.to_vec()
    };

    let mut padded = padded;

    if padded.len() < n_fft {
        // pad tail with zeros so at least one frame exists (torch.stft behavior with center)
        padded.resize(n_fft, 0.0);
    }

    let n_frames = 1 + (padded.len() - n_fft) / hop;
    let mut planner = rustfft::FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n_fft);

    let mut spectrum: Spectrogram = Vec::with_capacity(n_frames);
    let mut buf: Vec<Complex<f32>> = vec![Complex::zero(); n_fft];
    let mut scratch: Vec<rustfft::num_complex::Complex<f32>> =
        vec![rustfft::num_complex::Complex::new(0.0f32, 0.0f32); fft.get_inplace_scratch_len()];

    for f in 0..n_frames {
        let start = f * hop;
        for (i, b) in buf.iter_mut().enumerate() {
            *b = Complex::new(padded[start + i] * window[i], 0.0);
        }
        fft.process_with_scratch(&mut buf, &mut scratch);
        // Keep bins 0..=n_fft/2 (real-input redundancy dropped)
        spectrum.push(buf[..n_fft / 2 + 1].to_vec());
    }
    Ok(spectrum)
}

/// Inverse STFT with WOLA normalization (torch.istft / librosa.istft equivalent).
/// `expected_len` is the target output length; if `None`, full reconstruction length is used.
pub fn istft(
    spec: &Spectrogram,
    config: &StftConfig,
    expected_len: Option<usize>,
) -> Result<Vec<f32>> {
    let n_fft = config.n_fft;
    let hop = config.hop_length;
    if n_fft == 0 || hop == 0 {
        return Err(Error::dsp("n_fft and hop_length must be > 0"));
    }
    if spec.is_empty() {
        return Err(Error::dsp("empty spectrogram"));
    }
    let bins = n_fft / 2 + 1;
    if spec[0].len() != bins {
        return Err(Error::dsp(format!(
            "spectrogram bin mismatch: expected {bins}, got {}",
            spec[0].len()
        )));
    }

    let window = config.window.build(n_fft);
    let n_frames = spec.len();

    // Reconstruct full complex spectrum by conjugate symmetry.
    let mut planner = rustfft::FftPlanner::<f32>::new();
    let ifft = planner.plan_fft_inverse(n_fft);
    let mut scratch: Vec<rustfft::num_complex::Complex<f32>> =
        vec![rustfft::num_complex::Complex::new(0.0f32, 0.0f32); ifft.get_inplace_scratch_len()];

    let out_len = n_fft + (n_frames - 1) * hop;
    let mut accum = vec![0.0f32; out_len];
    let mut wsum = vec![0.0f32; out_len];

    for (f, frame) in spec.iter().enumerate() {
        // Rebuild mirror bins.
        let mut full: Vec<Complex<f32>> = vec![Complex::zero(); n_fft];
        for (i, c) in frame.iter().enumerate() {
            full[i] = *c;
        }
        for i in bins..n_fft {
            full[i] = frame[n_fft - i].conj();
        }
        // IFFT (rustfft expects forward-normalized plans; scale by 1/n_fft manually)
        ifft.process_with_scratch(&mut full, &mut scratch);
        let norm = 1.0 / n_fft as f32;

        let start = f * hop;
        for i in 0..n_fft {
            let w = window[i];
            accum[start + i] += full[i].re * norm * w;
            wsum[start + i] += w * w;
        }
    }

    // Remove center padding and normalize by squared-window envelope.
    let pad = if config.center { n_fft / 2 } else { 0 };
    let target = expected_len.unwrap_or(out_len - 2 * pad);
    let mut out = vec![0.0f32; target];
    for i in 0..target {
        let idx = i + pad;
        if idx >= out_len {
            break;
        }
        if wsum[idx] > 1e-11 {
            out[i] = accum[idx] / wsum[idx];
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(n: usize, sr: f32, freq: f32, amp: f32) -> Vec<f32> {
        (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * freq * i as f32 / sr).sin() * amp)
            .collect()
    }

    #[test]
    fn stft_shape() {
        let x = sine(44100, 44100.0, 440.0, 0.5);
        let cfg = StftConfig::new(2048, 512);
        let s = stft(&x, &cfg).unwrap();
        assert_eq!(s[0].len(), 1025);
        // frames ≈ 1 + (44100+2048-2048)/512 = 1+44100/512 ≈ 87
        assert!(s.len() >= 85 && s.len() <= 90, "frames={}", s.len());
    }

    #[test]
    fn stft_istft_roundtrip_constant() {
        let x = sine(22050, 44100.0, 440.0, 0.5);
        let cfg = StftConfig::new(2048, 512);
        let s = stft(&x, &cfg).unwrap();
        let y = istft(&s, &cfg, Some(x.len())).unwrap();
        // WOLA with hann and hop=n_fft/4 is perfect-reconstruction; allow small tolerance.
        let max_err = x
            .iter()
            .zip(y.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(max_err < 1e-3, "max_err={max_err}");
    }

    #[test]
    fn stft_istft_roundtrip_reflect() {
        let x = sine(22050, 44100.0, 1000.0, 0.8);
        let cfg = StftConfig {
            n_fft: 1024,
            hop_length: 256,
            center: true,
            pad_mode: PadMode::Reflect,
            window: WindowKind::Hann,
        };
        let s = stft(&x, &cfg).unwrap();
        let y = istft(&s, &cfg, Some(x.len())).unwrap();
        let max_err = x
            .iter()
            .zip(y.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(max_err < 1e-3, "max_err={max_err}");
    }

    #[test]
    fn stft_detects_frequency() {
        // 440 Hz sine at 44100 sr: bin with max magnitude ≈ 440/44100 * 2048 ≈ 20.4
        let x = sine(44100, 44100.0, 440.0, 0.5);
        let cfg = StftConfig::new(2048, 512);
        let s = stft(&x, &cfg).unwrap();
        let mut best = (0usize, 0.0f32);
        for (i, c) in s[10].iter().enumerate() {
            let m = c.norm_sqr();
            if m > best.1 {
                best = (i, m);
            }
        }
        let expected_bin = 440.0 / 44100.0 * 2048.0;
        assert!(
            (best.0 as f32 - expected_bin).abs() <= 1.5,
            "bin={}",
            best.0
        );
    }

    #[test]
    fn hop_half_nfft_roundtrip() {
        // hop = n_fft/2 (50% overlap) is the minimum overlap with perfect WOLA
        // reconstruction for a periodic Hann window. hop == n_fft (no overlap) is
        // NOT perfectly reconstructable with Hann because w[i] hits 0 within every
        // block (the squared-window envelope wsum has zeros) — documented as an
        // accepted difference in docs/DEVELOPMENT.md, matching torch.istft behavior.
        let x = sine(16384, 44100.0, 300.0, 0.3);
        let cfg = StftConfig {
            n_fft: 1024,
            hop_length: 512,
            center: true,
            pad_mode: PadMode::Constant,
            window: WindowKind::Hann,
        };
        let s = stft(&x, &cfg).unwrap();
        let y = istft(&s, &cfg, Some(x.len())).unwrap();
        let max_err = x
            .iter()
            .zip(y.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(max_err < 1e-3, "max_err={max_err}");
    }
}
