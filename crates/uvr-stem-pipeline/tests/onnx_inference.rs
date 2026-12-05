//! Real ONNX inference test for the MDX-Net pipeline.
//!
//! This test requires the model file `models/downloaded/UVR-MDX-NET-Voc_FT.onnx`
//! (see docs/MODELS.md for compatibility and licensing notes).
//! If the model is absent the test is skipped (not failed) so `cargo test` works
//! on clean checkouts.

use ndarray::Array4;
use std::path::{Path, PathBuf};

fn model_path() -> Option<PathBuf> {
    // Cargo runs tests with CWD = crate dir (crates/uvr-stem-pipeline); walk up variants.
    let candidates = [
        "models/downloaded/UVR-MDX-NET-Voc_FT.onnx",
        "../../models/downloaded/UVR-MDX-NET-Voc_FT.onnx",
        "../../../models/downloaded/UVR-MDX-NET-Voc_FT.onnx",
    ];
    candidates
        .iter()
        .map(Path::new)
        .find(|p| p.exists())
        .map(Path::to_path_buf)
}

// Verified empirically against the downloaded ONNX (ORT reports dim_f=3072):
// model_data.json entry for UVR-MDX-NET-Voc_FT family uses n_fft 8192 → dim_f 3072.
const VOC_FT_PARAMS: (usize, usize, usize, f32) = (3072, 256, 8192, 1.035); // dim_f, dim_t, n_fft, compensate

#[test]
fn onnx_model_loads_and_matches_mdx_layout() {
    let Some(path) = model_path() else {
        eprintln!("SKIP: model file not present (clean checkout)");
        return;
    };
    let mut session = uvr_stem_inference::session::InferenceSession::load(&path)
        .expect("model should load via ONNX Runtime");

    assert_eq!(session.input_names, vec!["input"], "MDX ONNX input name");
    let (dim_f, dim_t, n_fft, _comp) = VOC_FT_PARAMS;
    let frames = dim_t; // packed spec time axis == dim_t (2^8)

    // Feed a zeros spectrogram of the exact expected shape [1, 4, dim_f, frames]
    let input = Array4::<f32>::zeros((1, 4, dim_f, frames));
    let outputs = session
        .run_f32("input", input.into_dyn())
        .expect("inference should succeed on CPU");
    assert!(!outputs.is_empty(), "model must return at least one output");
    let (name, out) = &outputs[0];
    assert_eq!(name, "output", "MDX ONNX output name");
    assert_eq!(
        out.shape(),
        &[1, 4, dim_f, frames],
        "MDX ONNX output shape [1, 4, dim_f, dim_t]"
    );
    let _ = n_fft;
}

#[test]
fn onnx_full_mdx_pipeline_produces_finite_output() {
    let Some(path) = model_path() else {
        eprintln!("SKIP: model file not present (clean checkout)");
        return;
    };
    use uvr_stem_pipeline::mdx::{MdxParams, MdxSeparator};

    let (dim_f, dim_t, n_fft, compensate) = VOC_FT_PARAMS;
    let params = MdxParams {
        dim_f,
        dim_t,
        n_fft,
        compensate,
        primary_stem: "Vocals".into(),
    };

    // 1.5-second 44.1k stereo test signal: pure sine (deterministic, realistic amplitude)
    let sr = 44100usize;
    let n = sr / 2 * 3;
    let mix = ndarray::Array2::from_shape_fn((2, n), |(ch, i)| {
        let t = i as f32 / sr as f32;
        (2.0 * std::f32::consts::PI * (440.0 + ch as f32 * 110.0) * t).sin() * 0.4
    });

    let sep = MdxSeparator::new(params, 256, 0.25);
    let mut model_session = uvr_stem_inference::session::InferenceSession::load(&path).unwrap();

    let source = sep
        .demix(
            &mix,
            &mut |spec: &Array4<f32>| {
                let out = model_session.run_f32("input", spec.clone().into_dyn())?;
                let (_, arr) = out
                    .into_iter()
                    .next()
                    .ok_or_else(|| uvr_stem_core::Error::Inference("no outputs".into()))?;
                let view = arr
                    .into_dimensionality::<ndarray::Ix4>()
                    .map_err(|e| uvr_stem_core::Error::Inference(format!("not 4D: {e}")))?;
                Ok(view.to_owned())
            },
            &mut |_| {},
        )
        .expect("full demix through real ONNX model");

    // Output must be finite and within plausible audio range (compensate factor applied)
    let max_abs = source.iter().fold(0.0f32, |a, &v| a.max(v.abs()));
    assert!(
        source.iter().all(|v| v.is_finite()),
        "output must be finite"
    );
    assert!(max_abs < 10.0, "output peak implausible: {max_abs}");
    assert!(
        max_abs > 1e-6,
        "output is all zeros — inference produced nothing"
    );
}
