//! MDX23C TFC-TDF waveform/spectrogram pipeline.
//! Contract follows ZFTurbo's MDX23C exporter: 44.1 kHz stereo chunks,
//! periodic Hann STFT (12288/2048), 4096 bins, four consecutive subbands,
//! and a fixed 128-frame ONNX input producing two target spectra.
use crate::mdx::MdxStft;
use ndarray::{s, Array2, Array3, Array4, ArrayD};
use uvr_stem_core::{Error, Result};

pub const MDX23C_N_FFT: usize = 12_288;
pub const MDX23C_HOP: usize = 2_048;
pub const MDX23C_DIM_F: usize = 4_096;
pub const MDX23C_FRAMES: usize = 128;
pub const MDX23C_CHUNK: usize = 260_096;
pub const MDX23C_OVERLAP_DIVISOR: usize = 8;

/// Reorders `[1, 4, F, T]` packed complex bins into consecutive 4-bin subbands.
pub fn pack_subbands(input: &Array4<f32>) -> Result<Array4<f32>> {
    if input.shape() != [1, 4, MDX23C_DIM_F, MDX23C_FRAMES] {
        return Err(Error::Inference(format!(
            "MDX23C input must be [1,4,{MDX23C_DIM_F},{MDX23C_FRAMES}], got {:?}",
            input.shape()
        )));
    }
    let mut output = Array4::zeros((1, 16, MDX23C_DIM_F / 4, MDX23C_FRAMES));
    for plane in 0..4 {
        for band in 0..4 {
            let target_plane = plane * 4 + band;
            output
                .slice_mut(s![0, target_plane, .., ..])
                .assign(&input.slice(s![
                    0,
                    plane,
                    band * (MDX23C_DIM_F / 4)..(band + 1) * (MDX23C_DIM_F / 4),
                    ..
                ]));
        }
    }
    Ok(output)
}

/// Restores `[1,16,F/4,T]` model output to packed stereo complex planes `[4,F,T]`.
pub fn unpack_subbands(input: &Array4<f32>) -> Result<Array4<f32>> {
    if input.shape() != [1, 16, MDX23C_DIM_F / 4, MDX23C_FRAMES] {
        return Err(Error::Inference(format!(
            "MDX23C network output must be [1,16,1024,128], got {:?}",
            input.shape()
        )));
    }
    let mut output = Array4::zeros((1, 4, MDX23C_DIM_F, MDX23C_FRAMES));
    for plane in 0..4 {
        for band in 0..4 {
            output
                .slice_mut(s![
                    0,
                    plane,
                    band * (MDX23C_DIM_F / 4)..(band + 1) * (MDX23C_DIM_F / 4),
                    ..
                ])
                .assign(&input.slice(s![0, plane * 4 + band, .., ..]));
        }
    }
    Ok(output)
}

/// Applies reference generic MDX23C chunking/fading and returns Vocals and Instrumental.
pub fn demix(
    mix: &Array2<f32>,
    predict: &mut dyn FnMut(&Array4<f32>) -> Result<ArrayD<f32>>,
    progress: &mut dyn FnMut(f32),
) -> Result<(Array2<f32>, Array2<f32>)> {
    if mix.nrows() != 2 || mix.ncols() == 0 {
        return Err(Error::dsp(
            "MDX23C requires non-empty stereo [2, samples] input",
        ));
    }
    let chunk = MDX23C_CHUNK;
    let step = chunk / MDX23C_OVERLAP_DIVISOR;
    let fade = chunk / 10;
    let border = chunk - step;
    let length = mix.ncols();
    let use_reflect = length > 2 * border;
    let padded_len = if use_reflect {
        length + 2 * border
    } else {
        length
    };
    let mut padded = Array2::<f32>::zeros((2, padded_len));
    if use_reflect {
        for channel in 0..2 {
            for i in 0..border {
                padded[[channel, i]] = mix[[channel, border - i]];
            }
            padded
                .slice_mut(s![channel, border..border + length])
                .assign(&mix.slice(s![channel, ..]));
            for i in 0..border {
                padded[[channel, border + length + i]] = mix[[
                    channel,
                    length.saturating_sub(2 + i.min(length.saturating_sub(2))),
                ]];
            }
        }
    } else {
        padded.slice_mut(s![.., ..length]).assign(mix);
    }

    let stft = MdxStft::new(MDX23C_N_FFT, MDX23C_HOP, MDX23C_DIM_F);
    let mut result = Array3::<f32>::zeros((2, 2, padded_len));
    let mut counter = vec![0.0f32; padded_len];
    let starts: Vec<usize> = (0..padded_len).step_by(step).collect();
    for (index, &start) in starts.iter().enumerate() {
        let count = (padded_len - start).min(chunk);
        let mut audio_chunk = Array2::<f32>::zeros((2, chunk));
        audio_chunk
            .slice_mut(s![.., ..count])
            .assign(&padded.slice(s![.., start..start + count]));
        let spec = stft.forward_configured(&audio_chunk, MDX23C_DIM_F, Some(MDX23C_FRAMES))?;
        let mut model_input = Array4::from_shape_vec(
            (1, 4, MDX23C_DIM_F, MDX23C_FRAMES),
            spec.into_iter().collect(),
        )
        .map_err(|error| Error::dsp(format!("MDX23C input shape: {error}")))?;
        // Match reference demix: suppress DC and the two lowest bins.
        model_input.slice_mut(s![0, .., 0..3, ..]).fill(0.0);
        let raw_output = predict(&pack_subbands(&model_input)?)?;
        let output = raw_output
            .into_dimensionality::<ndarray::Ix5>()
            .map_err(|error| Error::Inference(format!("MDX23C output must be rank 5: {error}")))?;
        if output.shape() != [1, 2, 16, MDX23C_DIM_F / 4, MDX23C_FRAMES] {
            return Err(Error::Inference(format!(
                "MDX23C output must be [1,2,16,1024,128], got {:?}",
                output.shape()
            )));
        }
        let mut target_chunks = Vec::with_capacity(2);
        for target in 0..2 {
            let target_subbands = output
                .slice(s![0, target, .., .., ..])
                .to_owned()
                .insert_axis(ndarray::Axis(0));
            let target_spec = unpack_subbands(&target_subbands)?;
            let packed = Array3::from_shape_vec(
                (4, MDX23C_DIM_F, MDX23C_FRAMES),
                target_spec.into_raw_vec_and_offset().0,
            )
            .map_err(|error| Error::dsp(format!("MDX23C target spectrum shape: {error}")))?;
            target_chunks.push(stft.inverse(&packed, chunk)?);
        }
        for i in 0..count {
            let window = if i < fade {
                if start == 0 {
                    1.0
                } else {
                    i as f32 / (fade - 1) as f32
                }
            } else if i >= chunk - fade {
                if start + step >= padded_len {
                    1.0
                } else {
                    (chunk - 1 - i) as f32 / (fade - 1) as f32
                }
            } else {
                1.0
            };
            for target in 0..2 {
                for channel in 0..2 {
                    result[[target, channel, start + i]] +=
                        target_chunks[target][[channel, i]] * window;
                }
            }
            counter[start + i] += window;
        }
        progress((index + 1) as f32 / starts.len() as f32);
    }
    for (i, divisor) in counter.iter().enumerate() {
        if *divisor > 1e-11 {
            for target in 0..2 {
                for channel in 0..2 {
                    result[[target, channel, i]] /= divisor;
                }
            }
        }
    }
    let cropped = if use_reflect {
        result.slice(s![.., .., border..border + length]).to_owned()
    } else {
        result.slice(s![.., .., ..length]).to_owned()
    };
    Ok((
        cropped.index_axis(ndarray::Axis(0), 0).to_owned(),
        cropped.index_axis(ndarray::Axis(0), 1).to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subband_pack_roundtrips_exactly() {
        let input = Array4::from_shape_fn((1, 4, MDX23C_DIM_F, MDX23C_FRAMES), |(_, c, f, t)| {
            (c * 1_000_000 + f * 128 + t) as f32
        });
        let packed = pack_subbands(&input).unwrap();
        assert_eq!(packed.shape(), &[1, 16, 1024, 128]);
        assert_eq!(unpack_subbands(&packed).unwrap(), input);
    }

    #[test]
    fn mdx23c_rejects_bad_tensor_shapes() {
        assert!(pack_subbands(&Array4::<f32>::zeros((1, 4, 3072, 128))).is_err());
        assert!(unpack_subbands(&Array4::<f32>::zeros((1, 16, 512, 128))).is_err());
    }
}
