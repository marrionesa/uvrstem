//! Session management over ONNX Runtime models (ort 2.0 rc).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use ndarray::ArrayD;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::Value;

use crate::backend::{DeviceKind, ProviderPolicy, ProviderSelectionStatus, ProviderStatus};
use uvr_stem_core::{Error, Result};

static ENV: OnceLock<ort::environment::Environment> = OnceLock::new();

fn inference_error(context: &str, error: impl std::fmt::Display, use_gpu: bool) -> Error {
    let message = error.to_string();
    let normalized = message.to_ascii_lowercase();
    let guidance = if normalized.contains("memory")
        || normalized.contains("alloc")
        || normalized.contains("out of memory")
    {
        "Reduce the segment size (256 or lower is recommended on systems with limited RAM) and retry."
    } else if use_gpu || normalized.contains("cuda") || normalized.contains("execution provider") {
        "Disable GPU inference and retry with the built-in CPU provider."
    } else if context.contains("load") {
        "Verify that the file is a supported MDX-Net ONNX model and that its model parameters are available."
    } else {
        "Check that the selected model is compatible with the current inference pipeline."
    };
    Error::Inference(format!("{context}: {message}. {guidance}"))
}

fn environment() -> Result<&'static ort::environment::Environment> {
    if let Some(env) = ENV.get() {
        return Ok(env);
    }
    let env = ort::init()
        .build()
        .map_err(|e| inference_error("ONNX Runtime initialization failed", e, false))?;
    let _ = ENV.set(env);
    Ok(ENV.get().unwrap())
}

/// An ONNX model loaded and ready to run.
pub struct InferenceSession {
    session: Session,
    pub model_path: PathBuf,
    pub input_names: Vec<String>,
    pub output_names: Vec<String>,
    input_types: Vec<ort::value::ValueType>,
    output_types: Vec<ort::value::ValueType>,
    use_gpu: bool,
    pub provider_status: ProviderStatus,
}

// ORT sessions are internally thread-safe (they carry an Arc'd inner).
unsafe impl Send for InferenceSession {}
unsafe impl Sync for InferenceSession {}

impl InferenceSession {
    /// Load a model on the CPU execution provider.
    pub fn load(path: &Path) -> Result<Self> {
        Self::load_on_device(path, false)
    }

    pub fn load_with_policy(path: &Path, policy: ProviderPolicy) -> Result<Self> {
        let resolved = policy.resolve().map_err(Error::Unsupported)?;
        match resolved.active {
            DeviceKind::Cpu => {
                let mut session = Self::load_on_device(path, false)?;
                session.provider_status = resolved;
                Ok(session)
            }
            DeviceKind::Cuda => match Self::load_on_device(path, true) {
                Ok(mut session) => {
                    session.provider_status = resolved;
                    Ok(session)
                }
                Err(error) if policy.allow_cpu_fallback => {
                    let mut session = Self::load_on_device(path, false).map_err(|cpu_error| {
                        Error::Inference(format!(
                            "CUDA initialization failed: {error}; CPU fallback also failed: {cpu_error}"
                        ))
                    })?;
                    session.provider_status = ProviderStatus {
                        requested: DeviceKind::Cuda,
                        active: DeviceKind::Cpu,
                        fallback_enabled: true,
                        fallback_used: true,
                        status: ProviderSelectionStatus::Fallback,
                        detail: format!("CUDA initialization failed ({error}); using CPU fallback"),
                    };
                    Ok(session)
                }
                Err(error) => Err(error),
            },
        }
    }

    /// Load a model, requesting the CUDA execution provider when `use_gpu` is set.
    /// A GPU request fails loudly (instead of silently falling back to the CPU)
    /// when this build or machine cannot provide CUDA.
    pub fn load_on_device(path: &Path, use_gpu: bool) -> Result<Self> {
        let env = environment()?;
        let mut builder = Session::builder(env)
            .map_err(|e| inference_error("Session setup failed", e, use_gpu))?;
        builder = builder
            .with_optimization_level(GraphOptimizationLevel::All)
            .map_err(|e| inference_error("Session optimization setup failed", e, use_gpu))?;
        builder = builder
            .with_intra_threads(
                std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(4),
            )
            .map_err(|e| inference_error("Inference thread setup failed", e, use_gpu))?;

        if use_gpu {
            #[cfg(feature = "cuda")]
            {
                let cuda = ort::ep::CUDA::default().build().error_on_failure();
                builder = builder
                    .with_execution_providers([cuda])
                    .map_err(|e| inference_error("CUDA provider setup failed", e, true))?;
            }
            #[cfg(not(feature = "cuda"))]
            {
                return Err(Error::Unsupported(
                    "GPU inference is unavailable in this CPU-only build. Disable GPU inference to use the built-in CPU provider.".into(),
                ));
            }
        }

        let session = builder
            .commit_from_file(path)
            .map_err(|e| inference_error("Model load failed", e, use_gpu))?;

        let input_names: Vec<String> = session
            .inputs()
            .iter()
            .map(|i| i.name().to_string())
            .collect();
        let output_names: Vec<String> = session
            .outputs()
            .iter()
            .map(|o| o.name().to_string())
            .collect();
        let input_types = session
            .inputs()
            .iter()
            .map(|outlet| outlet.dtype().clone())
            .collect();
        let output_types = session
            .outputs()
            .iter()
            .map(|outlet| outlet.dtype().clone())
            .collect();

        Ok(Self {
            session,
            model_path: path.to_path_buf(),
            input_names,
            output_names,
            input_types,
            output_types,
            use_gpu,
            provider_status: ProviderStatus {
                requested: if use_gpu {
                    DeviceKind::Cuda
                } else {
                    DeviceKind::Cpu
                },
                active: if use_gpu {
                    DeviceKind::Cuda
                } else {
                    DeviceKind::Cpu
                },
                fallback_enabled: false,
                fallback_used: false,
                status: ProviderSelectionStatus::Selected,
                detail: if use_gpu {
                    "CUDAExecutionProvider initialized".into()
                } else {
                    "CPUExecutionProvider selected explicitly".into()
                },
            },
        })
    }

    /// Run inference with one f32 input tensor (dynamic shape) and return all outputs.
    /// Input must be a statically-sized ndarray (e.g. Array4); outputs come back as dyn arrays.
    pub fn run_f32<D: ndarray::Dimension + 'static>(
        &mut self,
        input_name: &str,
        data: ndarray::Array<f32, D>,
    ) -> Result<Vec<(String, ArrayD<f32>)>> {
        if !self.input_names.iter().any(|n| n == input_name) {
            return Err(Error::Inference(format!(
                "input '{input_name}' not found; model inputs: {:?}",
                self.input_names
            )));
        }
        let value = Value::from_array(data)
            .map_err(|e| inference_error("Inference tensor allocation failed", e, self.use_gpu))?;
        let outputs = self
            .session
            .run(vec![(input_name.to_string(), value)])
            .map_err(|e| inference_error("Inference failed", e, self.use_gpu))?;

        let mut out = Vec::new();
        for name in &self.output_names {
            let val = outputs
                .get(name.as_str())
                .ok_or_else(|| Error::Inference(format!("missing output '{name}'")))?;
            let view = val.try_extract_array::<f32>().map_err(|e| {
                inference_error("Inference output extraction failed", e, self.use_gpu)
            })?;
            out.push((name.clone(), view.to_owned()));
        }
        Ok(out)
    }

    pub fn input_types(&self) -> &[ort::value::ValueType] {
        &self.input_types
    }

    pub fn output_types(&self) -> &[ort::value::ValueType] {
        &self.output_types
    }

    pub fn input_count(&self) -> usize {
        self.input_names.len()
    }
}

/// Registry of loaded sessions keyed by model id, with unload support.
#[derive(Default)]
pub struct SessionManager {
    sessions: Mutex<std::collections::HashMap<String, std::sync::Arc<Mutex<InferenceSession>>>>,
}

impl SessionManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Load (or return already-loaded) session for a model id.
    pub fn get_or_load(
        &self,
        model_id: &str,
        path: &Path,
    ) -> Result<std::sync::Arc<Mutex<InferenceSession>>> {
        let mut guard = self.sessions.lock().unwrap();
        if let Some(s) = guard.get(model_id) {
            return Ok(s.clone());
        }
        let session = std::sync::Arc::new(Mutex::new(InferenceSession::load(path)?));
        guard.insert(model_id.to_string(), session.clone());
        Ok(session)
    }

    /// Unload a model session (frees GPU/CPU memory held by ORT).
    pub fn unload(&self, model_id: &str) -> bool {
        let mut guard = self.sessions.lock().unwrap();
        guard.remove(model_id).is_some()
    }

    pub fn loaded_models(&self) -> Vec<String> {
        self.sessions.lock().unwrap().keys().cloned().collect()
    }
}
