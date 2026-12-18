use ndarray::{Array2, Axis};
use std::path::PathBuf;
use uvr_stem_inference::{Architecture, BackendRegistry, DeviceKind, ProviderPolicy};

#[test]
fn mdx23c_processes_waveform_with_both_targets_when_fixture_is_available() {
    let Ok(model_path) = std::env::var("UVR_MDX23C_MODEL") else {
        eprintln!(
            "skipping real MDX23C pipeline test; set UVR_MDX23C_MODEL to the exported ONNX model"
        );
        return;
    };
    let registry = BackendRegistry::with_defaults();
    let backend = registry.get(Architecture::MdxC).unwrap();
    let policy = ProviderPolicy {
        requested: DeviceKind::Cpu,
        allow_cpu_fallback: false,
    };
    let mut session = backend.load(&PathBuf::from(model_path), policy).unwrap();
    let samples = 16_000;
    let mix = Array2::from_shape_fn((2, samples), |(channel, frame)| {
        (2.0 * std::f32::consts::PI * (440.0 + channel as f32 * 110.0) * frame as f32 / 44_100.0)
            .sin()
            * 0.1
    });
    let (vocals, instrumental) = uvr_stem_pipeline::mdx23c::demix(
        &mix,
        &mut |input| {
            let targets = session.run(input.clone())?;
            if targets.len() != 2 {
                return Err(uvr_stem_core::Error::Inference(
                    "expected two MDX23C targets".into(),
                ));
            }
            ndarray::stack(
                Axis(1),
                &[targets[0].tensor.view(), targets[1].tensor.view()],
            )
            .map_err(|error| uvr_stem_core::Error::Inference(error.to_string()))
        },
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(vocals.shape(), &[2, samples]);
    assert_eq!(instrumental.shape(), &[2, samples]);
    assert!(vocals
        .iter()
        .chain(instrumental.iter())
        .all(|sample| sample.is_finite()));
    assert!(vocals.iter().any(|sample| sample.abs() > 1e-6));
    assert!(instrumental.iter().any(|sample| sample.abs() > 1e-6));

    // Values from the upstream PyTorch `TFC_TDF_net.forward` path with the
    // same zero-padded 260096-sample chunk and input waveform.
    let references = [
        (0, 0, 0, 0.0013357270509004593_f32),
        (0, 1, 16, 0.0021996975410729647),
        (0, 1, 1000, 0.0009118622401729226),
        (0, 1, 15999, -0.0003124774666503072),
        (1, 1, 0, 0.0009027921478264034),
        (1, 1, 16, 0.09291934967041016),
        (1, 1, 100, 0.09750420600175858),
        (1, 1, 8000, -0.10129662603139877),
        (1, 1, 15999, -0.01630379632115364),
    ];
    for (target, channel, frame, expected) in references {
        let actual = if target == 0 {
            vocals[[channel, frame]]
        } else {
            instrumental[[channel, frame]]
        };
        assert!(
            (actual - expected).abs() < 0.003,
            "target={target}, channel={channel}, frame={frame}: {actual} != {expected}"
        );
    }
}
