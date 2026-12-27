use ndarray::Array3;
use std::path::PathBuf;
use uvr_stem_inference::{DemucsBackend, DeviceKind, InferenceBackend, ProviderPolicy};

#[test]
fn real_demucs_waveform_contract_if_fixture_is_available() {
    let Some(path) = std::env::var_os("UVR_DEMUCS_MODEL").map(PathBuf::from) else {
        return;
    };
    let backend = DemucsBackend::new();
    let mut session = backend
        .load(
            &path,
            ProviderPolicy {
                requested: DeviceKind::Cpu,
                allow_cpu_fallback: false,
            },
        )
        .expect("load Demucs fixture");
    let outputs = session
        .run_waveform(Array3::zeros((1, 2, 343_980)))
        .expect("run Demucs waveform fixture");
    assert_eq!(outputs.len(), 4);
    assert!(outputs.iter().all(|output| output.tensor.shape()[0] == 2));
    assert!(outputs
        .iter()
        .all(|output| output.tensor.shape()[1] == 343_980));
}
