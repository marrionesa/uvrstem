//! Provider (device) detection for ONNX Runtime.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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
}
