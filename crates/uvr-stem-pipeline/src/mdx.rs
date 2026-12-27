//! MDX-Net separation pipeline with centered STFT, ONNX inference, and overlap-add.
//! Spectrogram planes are packed as [c0_re, c0_im, c1_re, c1_im].

use ndarray::{s, Array2, Array3, Array4};
use rustfft::num_complex::Complex;
use rustfft::FftPlanner;
use uvr_stem_core::{Error, Result};
use uvr_stem_dsp::window::{hann_window, symmetric_hann_window};

/// STFT/ISTFT helper for two-channel MDX model input.
pub struct MdxStft {
    n_fft: usize,
    hop_length: usize,
    dim_f: usize,
    window: Vec<f32>,
}

impl MdxStft {
    pub fn new(n_fft: usize, hop_length: usize, dim_f: usize) -> Self {
        Self {
            n_fft,
            hop_length,
            dim_f,
            window: hann_window(n_fft),
        }
    }

    /// Forward: stereo [2, t] → packed spec [4, dim_f, frames].
    /// torch.stft(center=true): pad n_fft/2 zeros both sides, window, FFT,
    /// keep bins 0..=n_fft/2, pack re/im rows per channel, crop to dim_f.
    pub fn forward(&self, mix: &Array2<f32>) -> Result<Array3<f32>> {
        self.forward_configured(mix, self.dim_f, None)
    }

    /// Forward transform with an explicit frequency crop and optional exact frame count.
    pub fn forward_configured(
        &self,
        mix: &Array2<f32>,
        dim_f: usize,
        frames_override: Option<usize>,
    ) -> Result<Array3<f32>> {
        let (c, t) = (mix.nrows(), mix.ncols());
        if c != 2 {
            return Err(Error::dsp("MDX STFT expects stereo input shaped [2, t]"));
        }
        let pad = self.n_fft / 2;
        let padded_len = t + 2 * pad;
        let frames = frames_override.unwrap_or(1 + (padded_len - self.n_fft) / self.hop_length);
        let bins = self.n_fft / 2 + 1;

        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(self.n_fft);
        let mut scratch: Vec<Complex<f32>> =
            vec![Complex::new(0.0f32, 0.0f32); fft.get_inplace_scratch_len()];
        let mut buf: Vec<Complex<f32>> = vec![Complex::new(0.0, 0.0); self.n_fft];

        let mut out = Array3::<f32>::zeros((4, dim_f, frames));
        for ch in 0..c {
            for f in 0..frames {
                let seg_start = f * self.hop_length;
                for (i, b) in buf.iter_mut().enumerate() {
                    let global = seg_start + i;
                    let s = if global >= pad && global < pad + t {
                        mix[[ch, global - pad]]
                    } else {
                        0.0
                    };
                    *b = Complex::new(s * self.window[i], 0.0);
                }
                fft.process_with_scratch(&mut buf, &mut scratch);
                for bin in 0..bins.min(dim_f) {
                    out[[ch * 2, bin, f]] = buf[bin].re;
                    out[[ch * 2 + 1, bin, f]] = buf[bin].im;
                }
            }
        }
        Ok(out)
    }

    /// Inverse: packed spec [4, dim_f, frames] → stereo [2, expected_len].
    /// Zero-pads freq dim_f..bins, WOLA synthesis, strips center pad (trim).
    pub fn inverse(&self, spec: &Array3<f32>, expected_len: usize) -> Result<Array2<f32>> {
        let shape = spec.shape();
        if shape[0] != 4 {
            return Err(Error::dsp(format!(
                "MDX inverse expects spec [4, dim_f, t], got [{}, {}, {}]",
                shape[0], shape[1], shape[2]
            )));
        }
        let (f_dim, frames) = (shape[1], shape[2]);
        let bins = self.n_fft / 2 + 1;
        if f_dim > bins {
            return Err(Error::dsp("spec dim_f larger than n_fft bins"));
        }

        let mut planner = FftPlanner::<f32>::new();
        let ifft = planner.plan_fft_inverse(self.n_fft);
        let mut scratch: Vec<Complex<f32>> =
            vec![Complex::new(0.0f32, 0.0f32); ifft.get_inplace_scratch_len()];

        let out_len = self.n_fft + (frames - 1) * self.hop_length;
        let trim = self.n_fft / 2;
        let mut result = Array2::<f32>::zeros((2, expected_len));

        for ch in 0..2usize {
            let mut accum = vec![0.0f32; out_len];
            let mut wsum = vec![0.0f32; out_len];
            let mut full: Vec<Complex<f32>> = vec![Complex::new(0.0, 0.0); self.n_fft];
            for f in 0..frames {
                for (bin, slot) in full.iter_mut().enumerate() {
                    *slot = if bin < f_dim {
                        Complex::new(spec[[ch * 2, bin, f]], spec[[ch * 2 + 1, bin, f]])
                    } else {
                        Complex::new(0.0, 0.0)
                    };
                }
                // conj-mirror for real signal reconstruction
                for bin in 1..bins {
                    full[self.n_fft - bin] = full[bin].conj();
                }
                ifft.process_with_scratch(&mut full, &mut scratch);
                let norm = 1.0 / self.n_fft as f32;
                let seg_start = f * self.hop_length;
                for i in 0..self.n_fft {
                    let w = self.window[i];
                    accum[seg_start + i] += full[i].re * norm * w;
                    wsum[seg_start + i] += w * w;
                }
            }
            // strip center pad, normalize by window energy, cut to expected_len
            for k in 0..expected_len {
                let idx = trim + k;
                if idx >= out_len {
                    break;
                }
                result[[ch, k]] = if wsum[idx] > 1e-11 {
                    accum[idx] / wsum[idx]
                } else {
                    0.0
                };
            }
        }
        Ok(result)
    }
}

/// Inference parameters for an MDX-Net ONNX model.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MdxParams {
    pub dim_f: usize,
    pub dim_t: usize, // 2^mdx_dim_t_set
    pub n_fft: usize, // mdx_n_fft_scale_set
    pub compensate: f32,
    pub primary_stem: String,
}

impl MdxParams {
    /// The MDX pipeline uses a fixed hop length of 1024 samples.
    pub fn hop(&self) -> usize {
        1024
    }
}

/// Estimate memory for six simultaneously-live packed MDX spectrogram buffers.
/// This excludes audio buffers, model weights, and ONNX Runtime allocations.
pub fn estimate_spectral_working_set_bytes(segment_size: usize, dim_f: usize) -> Option<u64> {
    if segment_size == 0 || dim_f == 0 {
        return None;
    }

    6u64.checked_mul(4)?
        .checked_mul(u64::try_from(dim_f).ok()?)?
        .checked_mul(u64::try_from(segment_size).ok()?)?
        .checked_mul(std::mem::size_of::<f32>() as u64)
}

/// Chunked separator for a single-stem MDX model.
pub struct MdxSeparator {
    pub params: MdxParams,
    pub segment_size: usize, // user setting; default 256
    pub overlap: f32,        // 0.0..0.99; zero selects the hop-based step
    pub batch_size: usize,   // mdx_batch_size (we always use 1 in CPU pipeline for now)
    pub is_normalization: bool,
}

/// A boxed inference closure: packed spec [4, dim_f, frames] → prediction [4, dim_f, frames].
pub type MdxPredictFn<'a> = dyn FnMut(&Array4<f32>) -> Result<Array4<f32>> + 'a;

impl MdxSeparator {
    pub fn new(params: MdxParams, segment_size: usize, overlap: f32) -> Self {
        Self {
            params,
            segment_size,
            overlap,
            batch_size: 1,
            is_normalization: false,
        }
    }

    /// Full demix pass: mix [2, t] → source [2, t] (primary stem estimate).
    pub fn demix(
        &self,
        mix: &Array2<f32>,
        predict: &mut MdxPredictFn<'_>,
        progress: &mut dyn FnMut(f32),
    ) -> Result<Array2<f32>> {
        let n_fft = self.params.n_fft;
        let hop = self.params.hop();
        let trim = n_fft / 2;
        let chunk_size = hop * (self.segment_size - 1);
        let gen_size = chunk_size - 2 * trim;
        let t = mix.ncols();

        // mixture = concat(zeros[2, trim], mix, zeros[2, pad]) with pad making length multiple of gen_size
        let remainder = t % gen_size;
        let pad = if remainder == 0 {
            gen_size
        } else {
            gen_size - remainder
        };
        let mixture_len = trim + t + pad;

        let stft = MdxStft::new(n_fft, hop, self.params.dim_f);

        // step: 'Default' overlap → chunk_size - n_fft; numeric → (1-overlap)*chunk_size
        let step = if self.overlap <= 0.0 {
            chunk_size - n_fft
        } else {
            ((1.0 - self.overlap) * chunk_size as f32) as usize
        };

        let mut result = Array3::<f32>::zeros((1, 2, mixture_len));
        let mut divider = Array3::<f32>::zeros((1, 2, mixture_len));
        let total_chunks = (mixture_len + step - 1) / step;
        let mut processed: usize = 0;

        let mut i = 0usize;
        while i < mixture_len {
            let start = i;
            let end = (i + chunk_size).min(mixture_len);
            let chunk_size_actual = end - start;

            // Symmetric Hann window over the actual chunk, or None if overlap=0.
            let window: Option<Vec<f32>> = if self.overlap <= 0.0 {
                None
            } else {
                Some(symmetric_hann_window(chunk_size_actual))
            };

            // extract mix_part [2, chunk_size], zero-padded at the tail
            let mut mix_part = Array2::<f32>::zeros((2, chunk_size));
            for ch in 0..2 {
                for j in 0..chunk_size_actual {
                    mix_part[[ch, j]] = if start + j < trim {
                        0.0 // leading zeros region
                    } else if start + j < trim + t {
                        mix[[ch, start + j - trim]]
                    } else {
                        0.0 // trailing pad region
                    };
                }
            }

            // STFT → model → ISTFT
            let spek = stft.forward(&mix_part)?;
            let frames_out = spek.shape()[2];
            let mut spek4 = Array4::<f32>::from_shape_vec(
                (1, 4, self.params.dim_f, frames_out),
                spek.into_iter().collect::<Vec<f32>>(),
            )
            .map_err(|e| Error::dsp(format!("shape: {e}")))?;
            spek4
                .slice_mut(s![0, .., 0..3.min(self.params.dim_f), ..])
                .fill(0.0);
            let pred = predict(&mut spek4)?;
            let pred3 = pred.slice(s![0, .., .., ..]).to_owned();
            let tar_waves = stft.inverse(&pred3, chunk_size)?; // [2, chunk_size]

            // Overlap-add with window and divider normalization.
            for ch in 0..2 {
                for j in 0..chunk_size_actual {
                    let w = window.as_ref().map_or(1.0, |w| w[j]);
                    result[[0, ch, start + j]] += tar_waves[[ch, j]] * w;
                    divider[[0, ch, start + j]] += w;
                }
            }

            processed += 1;
            progress(processed as f32 / total_chunks as f32);
            if step == 0 {
                break;
            }
            i += step;
        }

        // divide by envelope
        let mut out = Array2::<f32>::zeros((2, t));
        for ch in 0..2 {
            for k in 0..t {
                let idx = trim + k;
                let d = divider[[0, ch, idx]];
                out[[ch, k]] = if d > 1e-11 {
                    result[[0, ch, idx]] / d
                } else {
                    0.0
                };
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(n: usize, freq: f32, sr: f32) -> Vec<f32> {
        (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * freq * i as f32 / sr).sin() * 0.5)
            .collect()
    }

    #[test]
    fn mdx_stft_istft_roundtrip() {
        let n = 6 * 1024; // multiple of hop
        let l: Vec<f32> = sine(n, 440.0, 44100.0);
        let r: Vec<f32> = sine(n, 550.0, 44100.0);
        let mix = Array2::from_shape_vec((2, n), vec![l, r].concat()).unwrap();
        let stft = MdxStft::new(6144, 1024, 3072);
        let spec = stft.forward(&mix).unwrap();
        // frames = 1 + (t + 2*pad - n_fft)/hop with pad = n_fft/2 = 3072
        //        = 1 + (6144 + 6144 - 6144)/1024 = 7
        assert_eq!(spec.shape(), &[4, 3072, 7]);
        let back = stft.inverse(&spec, n).unwrap();
        let max_err = (0..n)
            .map(|i| {
                (mix[[0, i]] - back[[0, i]])
                    .abs()
                    .max((mix[[1, i]] - back[[1, i]]).abs())
            })
            .fold(0.0f32, f32::max);
        assert!(max_err < 1e-3, "max_err={max_err}");
    }

    #[test]
    fn mdx_demix_identity_predictor_reconstructs_mix() {
        // With an identity predictor (model returns input spec), demix must return
        // the mix itself (compensate=1): validates padding/windows/trim chain.
        let n = 44100;
        let l: Vec<f32> = sine(n, 440.0, 44100.0);
        let r: Vec<f32> = sine(n, 660.0, 44100.0);
        let mix = Array2::from_shape_vec((2, n), vec![l, r].concat()).unwrap();
        let params = MdxParams {
            dim_f: 3072,
            dim_t: 256,
            n_fft: 6144,
            compensate: 1.0,
            primary_stem: "Vocals".into(),
        };
        let sep = MdxSeparator::new(params, 256, 0.25);
        let out = sep
            .demix(
                &mix,
                &mut |spec: &Array4<f32>| Ok(spec.clone()),
                &mut |_| {},
            )
            .unwrap();
        // compare interior region (padding edges are zeroed by design)
        let start = 8192;
        let end = n - 8192;
        let max_err = (start..end)
            .map(|i| {
                (mix[[0, i]] - out[[0, i]])
                    .abs()
                    .max((mix[[1, i]] - out[[1, i]]).abs())
            })
            .fold(0.0f32, f32::max);
        assert!(max_err < 5e-3, "max_err={max_err}");
    }

    #[test]
    fn spectral_memory_estimate_scales_with_segment_size() {
        let estimate_128 = estimate_spectral_working_set_bytes(128, 3072).unwrap();
        let estimate_256 = estimate_spectral_working_set_bytes(256, 3072).unwrap();

        assert_eq!(estimate_256, estimate_128 * 2);
        assert_eq!(estimate_256, 72 * 1024 * 1024);
    }

    #[test]
    fn spectral_memory_estimate_rejects_zero_or_overflow() {
        assert_eq!(estimate_spectral_working_set_bytes(0, 3072), None);
        assert_eq!(estimate_spectral_working_set_bytes(256, 0), None);
        assert_eq!(
            estimate_spectral_working_set_bytes(usize::MAX, usize::MAX),
            None
        );
    }
}
