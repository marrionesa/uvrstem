//! Provider (device) detection for ONNX Runtime.

use ndarray::{Array3, Array4, ArrayD, Axis};
use ort::value::{TensorElementType, ValueType};
use serde::{Deserialize, Serialize};
use std::path::Path;
use uvr_stem_core::{Error, Result, StemKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceKind {
    Cpu,
    Cuda,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderInfo {
    pub kind: DeviceKind,
    pub name: String,
    pub available: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderSelectionStatus {
    Selected,
    Fallback,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderStatus {
    pub requested: DeviceKind,
    pub active: DeviceKind,
    pub fallback_enabled: bool,
    pub fallback_used: bool,
    pub status: ProviderSelectionStatus,
    pub detail: String,
}

#[derive(Debug, Clone, Copy)]
pub struct ProviderPolicy {
    pub requested: DeviceKind,
    pub allow_cpu_fallback: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Architecture {
    Mdx,
    MdxC,
    Vr,
    Demucs,
}

impl Default for Architecture {
    fn default() -> Self {
        Self::Mdx
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackendCapabilities {
    pub architecture: Architecture,
    pub min_stems: usize,
    pub max_stems: usize,
    pub supports_progress: bool,
    pub supports_cancellation: bool,
    pub providers: Vec<DeviceKind>,
}

#[derive(Debug)]
pub struct BackendOutput {
    pub stem: StemKind,
    pub tensor: ArrayD<f32>,
}

pub trait BackendSession: Send {
    fn capabilities(&self) -> &BackendCapabilities;
    fn run(&mut self, input: Array4<f32>) -> Result<Vec<BackendOutput>>;

    fn run_waveform(&mut self, _input: Array3<f32>) -> Result<Vec<BackendOutput>> {
        Err(Error::Unsupported(
            "backend does not accept waveform input".into(),
        ))
    }
}

pub trait InferenceBackend: Send + Sync {
    fn architecture(&self) -> Architecture;
    fn capabilities(&self) -> &BackendCapabilities;
    fn load(&self, path: &Path, policy: ProviderPolicy) -> Result<Box<dyn BackendSession>>;
}

pub struct BackendRegistry {
    backends: Vec<Box<dyn InferenceBackend>>,
}

impl BackendRegistry {
    pub fn new() -> Self {
        Self {
            backends: Vec::new(),
        }
    }

    pub fn with_defaults() -> Self {
        let mut registry = Self::new();
        registry.register(Box::new(MdxBackend::new()));
        registry.register(Box::new(MdxCBackend::new()));
        registry.register(Box::new(DemucsBackend::new()));
        registry
    }

    pub fn register(&mut self, backend: Box<dyn InferenceBackend>) {
        self.backends
            .retain(|existing| existing.architecture() != backend.architecture());
        self.backends.push(backend);
    }

    pub fn get(&self, architecture: Architecture) -> Option<&dyn InferenceBackend> {
        self.backends
            .iter()
            .find(|backend| backend.architecture() == architecture)
            .map(|backend| backend.as_ref())
    }

    pub fn capabilities(&self) -> Vec<BackendCapabilities> {
        self.backends
            .iter()
            .map(|backend| backend.capabilities().clone())
            .collect()
    }
}

impl Default for BackendRegistry {
    fn default() -> Self {
        Self::new()
    }
}

struct MdxBackendSession {
    session: crate::session::InferenceSession,
    capabilities: BackendCapabilities,
}

impl BackendSession for MdxBackendSession {
    fn capabilities(&self) -> &BackendCapabilities {
        &self.capabilities
    }

    fn run(&mut self, input: Array4<f32>) -> Result<Vec<BackendOutput>> {
        let input_name = self
            .session
            .input_names
            .first()
            .cloned()
            .ok_or_else(|| Error::Inference("MDX backend exposes no input tensor".into()))?;
        let names = [StemKind::VOCALS, StemKind::INSTRUMENTAL];
        Ok(self
            .session
            .run_f32(&input_name, input)?
            .into_iter()
            .enumerate()
            .map(|(index, (_, tensor))| BackendOutput {
                stem: StemKind::new(names.get(index).copied().unwrap_or(StemKind::OTHER)),
                tensor,
            })
            .collect())
    }
}

struct DemucsBackendSession {
    session: crate::session::InferenceSession,
    capabilities: BackendCapabilities,
}

impl BackendSession for DemucsBackendSession {
    fn capabilities(&self) -> &BackendCapabilities {
        &self.capabilities
    }

    fn run(&mut self, input: Array4<f32>) -> Result<Vec<BackendOutput>> {
        let input_name = self
            .session
            .input_names
            .first()
            .cloned()
            .ok_or_else(|| Error::Inference("Demucs backend exposes no input tensor".into()))?;
        let outputs = self.session.run_f32(&input_name, input)?;
        if outputs.len() != 4 {
            return Err(Error::Unsupported(format!(
                "Demucs model must expose exactly four outputs, found {}",
                outputs.len()
            )));
        }
        let names = [
            StemKind::VOCALS,
            StemKind::DRUMS,
            StemKind::BASS,
            StemKind::OTHER,
        ];
        Ok(outputs
            .into_iter()
            .enumerate()
            .map(|(index, (_, tensor))| BackendOutput {
                stem: StemKind::new(names[index]),
                tensor,
            })
            .collect())
    }

    fn run_waveform(&mut self, input: Array3<f32>) -> Result<Vec<BackendOutput>> {
        if input.shape()[0] != 1 || input.shape()[1] != 2 {
            return Err(Error::Inference(
                "Demucs waveform input must have shape [1, 2, samples]".into(),
            ));
        }
        let input_name = self
            .session
            .input_names
            .first()
            .cloned()
            .ok_or_else(|| Error::Inference("Demucs backend exposes no input tensor".into()))?;
        let outputs = self.session.run_f32(&input_name, input)?;
        if outputs.len() != 1 {
            return Err(Error::Unsupported(format!(
                "Demucs waveform graph must expose one packed output; found {}",
                outputs.len()
            )));
        }
        let tensor = &outputs[0].1;
        if tensor.ndim() != 4
            || tensor.shape()[0] != 1
            || tensor.shape()[1] != 4
            || tensor.shape()[2] != 2
        {
            return Err(Error::Inference(format!(
                "Demucs waveform output must have shape [1, 4, 2, samples], got {:?}",
                tensor.shape()
            )));
        }
        let names = [
            StemKind::VOCALS,
            StemKind::DRUMS,
            StemKind::BASS,
            StemKind::OTHER,
        ];
        Ok((0..4)
            .map(|stem_index| BackendOutput {
                stem: StemKind::new(names[stem_index]),
                tensor: tensor
                    .index_axis(Axis(1), stem_index)
                    .index_axis(Axis(0), 0)
                    .to_owned()
                    .into_dyn(),
            })
            .collect())
    }
}

pub struct DemucsBackend {
    capabilities: BackendCapabilities,
}

impl DemucsBackend {
    pub fn new() -> Self {
        Self {
            capabilities: BackendCapabilities {
                architecture: Architecture::Demucs,
                min_stems: 4,
                max_stems: 4,
                supports_progress: true,
                supports_cancellation: true,
                providers: vec![DeviceKind::Cpu, DeviceKind::Cuda],
            },
        }
    }
}

impl Default for DemucsBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl InferenceBackend for DemucsBackend {
    fn architecture(&self) -> Architecture {
        Architecture::Demucs
    }
    fn capabilities(&self) -> &BackendCapabilities {
        &self.capabilities
    }
    fn load(&self, path: &Path, policy: ProviderPolicy) -> Result<Box<dyn BackendSession>> {
        let session = crate::session::InferenceSession::load_with_policy(path, policy)?;
        if session.output_names.len() != 1 && session.output_names.len() != 4 {
            return Err(Error::Unsupported(format!(
                "Demucs requires a packed four-stem or four-output ONNX graph; found {} outputs",
                session.output_names.len()
            )));
        }
        Ok(Box::new(DemucsBackendSession {
            session,
            capabilities: self.capabilities.clone(),
        }))
    }
}

pub fn validate_mdx23c_metadata(session: &crate::session::InferenceSession) -> Result<()> {
    let input = session
        .input_types()
        .first()
        .ok_or_else(|| Error::Inference("MDX23C ONNX graph exposes no inputs".into()))?;
    let output = session
        .output_types()
        .first()
        .ok_or_else(|| Error::Inference("MDX23C ONNX graph exposes no outputs".into()))?;
    if session.input_names.len() != 1 || session.output_names.len() != 1 {
        return Err(Error::Unsupported(format!("MDX23C graph must have one input and one packed output; found {} inputs and {} outputs", session.input_names.len(), session.output_names.len())));
    }
    let expected_input = [1, 16, 1024, 128];
    let expected_output = [1, 2, 16, 1024, 128];
    for (label, metadata, expected) in [
        ("input", input, &expected_input[..]),
        ("output", output, &expected_output[..]),
    ] {
        match metadata {
            ValueType::Tensor {
                ty: TensorElementType::Float32,
                shape,
                ..
            } if &**shape == expected => {}
            other => {
                return Err(Error::Unsupported(format!(
                    "MDX23C ONNX {label} metadata must be float32 {expected:?}; got {other}"
                )))
            }
        }
    }
    Ok(())
}

struct Mdx23cBackendSession {
    session: crate::session::InferenceSession,
    capabilities: BackendCapabilities,
}

impl BackendSession for Mdx23cBackendSession {
    fn capabilities(&self) -> &BackendCapabilities {
        &self.capabilities
    }

    fn run(&mut self, input: Array4<f32>) -> Result<Vec<BackendOutput>> {
        if input.shape() != [1, 16, 1024, 128] {
            return Err(Error::Inference(format!(
                "MDX23C packed input must be [1,16,1024,128], got {:?}",
                input.shape()
            )));
        }
        let input_name = self.session.input_names[0].clone();
        let output = self
            .session
            .run_f32(&input_name, input)?
            .into_iter()
            .next()
            .ok_or_else(|| Error::Inference("MDX23C graph returned no output".into()))?
            .1;
        if output.shape() != [1, 2, 16, 1024, 128] {
            return Err(Error::Inference(format!(
                "MDX23C output must be [1,2,16,1024,128], got {:?}",
                output.shape()
            )));
        }
        Ok([StemKind::VOCALS, StemKind::INSTRUMENTAL]
            .into_iter()
            .enumerate()
            .map(|(index, stem)| BackendOutput {
                stem: StemKind::new(stem),
                tensor: output.index_axis(Axis(1), index).to_owned(),
            })
            .collect())
    }
}

pub struct MdxBackend {
    capabilities: BackendCapabilities,
}

/// MDX23C/MDXC keeps the two-stem tensor contract but has a distinct
/// capability identity for explicit model selection and validation.
pub struct MdxCBackend {
    capabilities: BackendCapabilities,
}

impl MdxCBackend {
    pub fn new() -> Self {
        Self {
            capabilities: BackendCapabilities {
                architecture: Architecture::MdxC,
                min_stems: 2,
                max_stems: 2,
                supports_progress: true,
                supports_cancellation: true,
                providers: vec![DeviceKind::Cpu, DeviceKind::Cuda],
            },
        }
    }
}

impl Default for MdxCBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl InferenceBackend for MdxCBackend {
    fn architecture(&self) -> Architecture {
        Architecture::MdxC
    }
    fn capabilities(&self) -> &BackendCapabilities {
        &self.capabilities
    }
    fn load(&self, path: &Path, policy: ProviderPolicy) -> Result<Box<dyn BackendSession>> {
        let session = crate::session::InferenceSession::load_with_policy(path, policy)?;
        validate_mdx23c_metadata(&session)?;
        Ok(Box::new(Mdx23cBackendSession {
            session,
            capabilities: self.capabilities.clone(),
        }))
    }
}

impl MdxBackend {
    pub fn new() -> Self {
        Self {
            capabilities: BackendCapabilities {
                architecture: Architecture::Mdx,
                min_stems: 2,
                max_stems: 2,
                supports_progress: true,
                supports_cancellation: true,
                providers: vec![DeviceKind::Cpu, DeviceKind::Cuda],
            },
        }
    }
}

impl Default for MdxBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl InferenceBackend for MdxBackend {
    fn architecture(&self) -> Architecture {
        Architecture::Mdx
    }
    fn capabilities(&self) -> &BackendCapabilities {
        &self.capabilities
    }
    fn load(&self, path: &Path, policy: ProviderPolicy) -> Result<Box<dyn BackendSession>> {
        let session = crate::session::InferenceSession::load_with_policy(path, policy)?;
        Ok(Box::new(MdxBackendSession {
            session,
            capabilities: self.capabilities.clone(),
        }))
    }
}

impl ProviderPolicy {
    pub fn resolve(self) -> std::result::Result<ProviderStatus, String> {
        match self.requested {
            DeviceKind::Cpu => Ok(ProviderStatus {
                requested: DeviceKind::Cpu,
                active: DeviceKind::Cpu,
                fallback_enabled: self.allow_cpu_fallback,
                fallback_used: false,
                status: ProviderSelectionStatus::Selected,
                detail: "CPUExecutionProvider selected explicitly".into(),
            }),
            DeviceKind::Cuda => {
                let provider = detect_providers()
                    .into_iter()
                    .find(|provider| provider.kind == DeviceKind::Cuda);
                if let Some(provider) = provider {
                    if provider.available {
                        return Ok(ProviderStatus {
                            requested: DeviceKind::Cuda,
                            active: DeviceKind::Cuda,
                            fallback_enabled: self.allow_cpu_fallback,
                            fallback_used: false,
                            status: ProviderSelectionStatus::Selected,
                            detail: provider.detail,
                        });
                    }
                    if self.allow_cpu_fallback {
                        return Ok(ProviderStatus {
                            requested: DeviceKind::Cuda,
                            active: DeviceKind::Cpu,
                            fallback_enabled: true,
                            fallback_used: true,
                            status: ProviderSelectionStatus::Fallback,
                            detail: format!(
                                "CUDA unavailable ({}); using CPU fallback",
                                provider.detail
                            ),
                        });
                    }
                    return Err(format!(
                        "CUDA requested but unavailable: {}",
                        provider.detail
                    ));
                }
                if self.allow_cpu_fallback {
                    Ok(ProviderStatus {
                        requested: DeviceKind::Cuda,
                        active: DeviceKind::Cpu,
                        fallback_enabled: true,
                        fallback_used: true,
                        status: ProviderSelectionStatus::Fallback,
                        detail: "CUDA provider not present; using CPU fallback".into(),
                    })
                } else {
                    Err("CUDA requested but no CUDA provider is available".into())
                }
            }
        }
    }
}

/// Probe which execution providers this build can actually register.
/// This is a compile-time + runtime capability report, not a simulation:
/// CUDA provider availability depends on the ort build features and on
/// CUDA/cuDNN libraries being present at runtime.
pub fn detect_providers() -> Vec<ProviderInfo> {
    let mut out = Vec::new();

    // CPU is always available in the default ort build.
    out.push(ProviderInfo {
        kind: DeviceKind::Cpu,
        name: "CPUExecutionProvider".into(),
        available: true,
        detail: format!(
            "{} threads",
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1)
        ),
    });

    // CUDA: only if compiled with the cuda feature AND runtime libs load.
    #[cfg(feature = "cuda")]
    {
        let cuda_ok = check_cuda_runtime();
        out.push(ProviderInfo {
            kind: DeviceKind::Cuda,
            name: "CUDAExecutionProvider".into(),
            available: cuda_ok,
            detail: if cuda_ok {
                "CUDA EP compiled and runtime libraries detected".into()
            } else {
                "CUDA EP compiled but runtime libraries missing/failed to load".into()
            },
        });
    }
    #[cfg(not(feature = "cuda"))]
    {
        out.push(ProviderInfo {
            kind: DeviceKind::Cuda,
            name: "CUDAExecutionProvider".into(),
            available: false,
            detail: "built without cuda feature (CPU-only binary)".into(),
        });
    }

    out
}

#[cfg(feature = "cuda")]
fn check_cuda_runtime() -> bool {
    // Try loading the CUDA driver library; if absent, CUDA EP cannot work.
    // (cudart/cublas/cudnn are checked by ORT itself when the EP registers;
    //  here we do a cheap pre-check so the UI can report honestly.)
    unsafe {
        let lib = libloading::Library::new("libcudart.so.12");
        lib.is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_provider_is_always_available_as_fallback() {
        let providers = detect_providers();
        let cpu = providers
            .iter()
            .find(|provider| provider.kind == DeviceKind::Cpu)
            .expect("CPU provider should always be reported");

        assert!(cpu.available);
        assert_eq!(cpu.name, "CPUExecutionProvider");
    }

    #[test]
    fn cpu_policy_is_explicit_and_never_claims_fallback() {
        let status = ProviderPolicy {
            requested: DeviceKind::Cpu,
            allow_cpu_fallback: true,
        }
        .resolve()
        .expect("CPU policy should resolve");

        assert_eq!(status.active, DeviceKind::Cpu);
        assert!(!status.fallback_used);
        assert_eq!(status.status, ProviderSelectionStatus::Selected);
    }

    #[test]
    fn cuda_policy_respects_disabled_fallback() {
        let provider = detect_providers()
            .into_iter()
            .find(|provider| provider.kind == DeviceKind::Cuda);
        if provider.is_some_and(|provider| !provider.available) {
            let resolved = ProviderPolicy {
                requested: DeviceKind::Cuda,
                allow_cpu_fallback: false,
            }
            .resolve();
            assert!(resolved.is_err());
        }
    }

    #[test]
    fn registry_exposes_mdx_capabilities_through_the_common_contract() {
        let mut registry = BackendRegistry::new();
        registry.register(Box::new(MdxBackend::new()));
        let capabilities = registry.get(Architecture::Mdx).unwrap().capabilities();
        assert_eq!(capabilities.min_stems, 2);
        assert_eq!(capabilities.max_stems, 2);
        assert!(capabilities.supports_progress);
        assert!(capabilities.supports_cancellation);
    }

    #[test]
    fn default_registry_exposes_strict_four_stem_demucs_capabilities() {
        let registry = BackendRegistry::with_defaults();
        let capabilities = registry.get(Architecture::Demucs).unwrap().capabilities();
        assert_eq!((capabilities.min_stems, capabilities.max_stems), (4, 4));
    }

    #[test]
    fn default_registry_exposes_explicit_mdx23c_capabilities() {
        let registry = BackendRegistry::with_defaults();
        let capabilities = registry
            .get(Architecture::MdxC)
            .expect("MDX23C backend should be registered")
            .capabilities();
        assert_eq!((capabilities.min_stems, capabilities.max_stems), (2, 2));
    }
}
