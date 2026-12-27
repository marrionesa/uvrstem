//! UVR Stem desktop app: Tauri 2 commands exposing the native pipeline.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

use uvr_stem_core::Error;
use uvr_stem_inference::session::{InferenceSession, SessionManager};
use uvr_stem_models::catalog::{ModelCatalog, ModelEntry, ModelStatus, ModelValidation};
use uvr_stem_pipeline::jobs::{JobEvent, JobQueue, JobRequest};
use uvr_stem_pipeline::mdx::MdxParams;

pub struct AppState {
    pub catalog: Mutex<ModelCatalog>,
    pub catalog_path: PathBuf,
    pub sessions: SessionManager,
    pub queue: JobQueue,
    pub data_dir: PathBuf,
}

fn app_error(e: Error) -> String {
    e.to_string()
}

fn catalog_path_for(data_dir: &std::path::Path) -> PathBuf {
    data_dir.join("model_catalog.json")
}

fn load_state(data_dir: PathBuf) -> std::result::Result<AppState, uvr_stem_core::Error> {
    std::fs::create_dir_all(&data_dir)?;
    let catalog_path = catalog_path_for(&data_dir);
    let catalog = ModelCatalog::load(&catalog_path)?;
    let max_concurrency = std::env::var("UVR_STEM_MAX_CONCURRENT_JOBS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(1);
    let mut system = sysinfo::System::new_all();
    system.refresh_memory();
    let available_memory = system
        .available_memory()
        .max(system.total_memory().saturating_sub(system.used_memory()));
    let memory_budget_bytes = std::env::var("UVR_STEM_MEMORY_BUDGET_BYTES")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(available_memory.saturating_mul(3).saturating_div(4));
    Ok(AppState {
        catalog: Mutex::new(catalog),
        catalog_path,
        sessions: SessionManager::new(),
        queue: JobQueue::with_config(uvr_stem_pipeline::jobs::SchedulerConfig {
            max_concurrency,
            memory_budget_bytes,
        }),
        data_dir,
    })
}

#[tauri::command]
fn detect_providers() -> Vec<uvr_stem_inference::ProviderInfo> {
    uvr_stem_inference::detect_providers()
}

#[tauri::command]
fn list_models(state: State<'_, AppState>) -> Vec<ModelEntry> {
    state.catalog.lock().unwrap().models.clone()
}

#[tauri::command]
fn validate_model(state: State<'_, AppState>, model_id: String) -> Result<ModelEntry, String> {
    let mut catalog = state.catalog.lock().map_err(|error| error.to_string())?;
    let model = catalog
        .find(&model_id)
        .cloned()
        .ok_or_else(|| format!("model not found: {model_id}"))?;
    let result = (|| -> Result<(), Error> {
        if model.status != ModelStatus::Ready {
            return Err(Error::Unsupported(format!(
                "model status is {:?}",
                model.status
            )));
        }
        if model.arch == uvr_stem_models::ModelArch::MdxC {
            let backend = uvr_stem_inference::MdxCBackend::new();
            let policy = uvr_stem_inference::ProviderPolicy {
                requested: uvr_stem_inference::DeviceKind::Cpu,
                allow_cpu_fallback: false,
            };
            let mut session =
                uvr_stem_inference::InferenceBackend::load(&backend, &model.file, policy)?;
            let probe = ndarray::Array4::<f32>::zeros((1, 16, 1024, 128));
            let outputs = session.run(probe)?;
            if outputs.len() != 2
                || outputs
                    .iter()
                    .any(|output| output.tensor.shape() != [16, 1024, 128])
            {
                return Err(Error::Inference(
                    "MDX23C validation inference returned unexpected target tensors".into(),
                ));
            }
            return Ok(());
        }
        if model.arch == uvr_stem_models::ModelArch::Demucs {
            let backend = uvr_stem_inference::DemucsBackend::new();
            let policy = uvr_stem_inference::ProviderPolicy {
                requested: uvr_stem_inference::DeviceKind::Cpu,
                allow_cpu_fallback: false,
            };
            let _session =
                uvr_stem_inference::InferenceBackend::load(&backend, &model.file, policy)?;
            return Ok(());
        }
        let params = mdx_params_for(&model)?;
        let mut session = InferenceSession::load(&model.file)?;
        let input = session
            .input_names
            .first()
            .cloned()
            .ok_or_else(|| Error::Inference("model exposes no input tensors".into()))?;
        if session.output_names.is_empty() {
            return Err(Error::Inference("model exposes no output tensors".into()));
        }
        let probe = ndarray::Array4::<f32>::zeros((1, 4, params.dim_f, params.dim_t));
        let outputs = session.run_f32(&input, probe)?;
        if outputs.is_empty() || outputs.iter().any(|(_, tensor)| tensor.is_empty()) {
            return Err(Error::Inference(
                "controlled validation inference returned no data".into(),
            ));
        }
        Ok(())
    })();
    let entry = catalog
        .find_mut(&model_id)
        .ok_or_else(|| format!("model not found: {model_id}"))?;
    match result {
        Ok(()) => {
            entry.validation = ModelValidation::Compatible;
            entry.validation_message =
                Some("ONNX metadata, session load and probe inference passed".into());
        }
        Err(error) => {
            entry.validation = ModelValidation::Incompatible;
            entry.validation_message = Some(error.to_string());
        }
    }
    let updated = entry.clone();
    catalog.save(&state.catalog_path).map_err(app_error)?;
    Ok(updated)
}

#[derive(serde::Serialize)]
struct ModelCompatibilityReport {
    model_id: String,
    architecture: String,
    file: String,
    status: String,
    validation: ModelValidation,
    validation_message: Option<String>,
    inputs: Vec<String>,
    outputs: Vec<String>,
    unsupported_operators: Vec<String>,
    providers: Vec<uvr_stem_inference::ProviderInfo>,
    original_preserved: bool,
}

fn detect_unsupported_operators(path: &std::path::Path) -> Vec<String> {
    // ONNX stores node op_type values as length-delimited UTF-8 strings. We
    // inspect only a fixed vocabulary and never rewrite or deserialize the
    // source file, keeping this report safe for arbitrary model files.
    const KNOWN_OPERATORS: &[&str] = &[
        "Conv",
        "Relu",
        "Sigmoid",
        "Tanh",
        "Mul",
        "Add",
        "Sub",
        "Div",
        "Reshape",
        "Transpose",
        "Gather",
        "Pad",
        "Slice",
        "Constant",
        "Unsqueeze",
        "Squeeze",
        "Concat",
        "Cast",
        "Identity",
        "Shape",
        "Expand",
        "MatMul",
        "Gemm",
        "Softmax",
        "LayerNormalization",
        "InstanceNormalization",
        "BatchNormalization",
        "Attention",
        "GridSample",
        "Resize",
        "STFT",
        "ISTFT",
        "LSTM",
        "GRU",
        "RNN",
        "ReduceMean",
    ];
    const SUPPORTED_BY_MDX_PROBE: &[&str] = &[
        "Conv",
        "Relu",
        "Sigmoid",
        "Tanh",
        "Mul",
        "Add",
        "Sub",
        "Div",
        "Reshape",
        "Transpose",
        "Gather",
        "Pad",
        "Slice",
        "Constant",
        "Unsqueeze",
        "Squeeze",
        "Concat",
        "Cast",
        "Identity",
        "Shape",
        "Expand",
    ];
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    KNOWN_OPERATORS
        .iter()
        .filter(|operator| {
            !SUPPORTED_BY_MDX_PROBE.contains(operator)
                && bytes
                    .windows(operator.len())
                    .any(|window| window == operator.as_bytes())
        })
        .map(|operator| (*operator).to_string())
        .collect()
}

#[tauri::command]
fn inspect_model_compatibility(
    state: State<'_, AppState>,
    model_id: String,
) -> Result<ModelCompatibilityReport, String> {
    let catalog = state.catalog.lock().map_err(|error| error.to_string())?;
    let model = catalog
        .find(&model_id)
        .ok_or_else(|| format!("model not found: {model_id}"))?;
    let (inputs, outputs) = if model.status == ModelStatus::Ready {
        let session = InferenceSession::load(&model.file).map_err(app_error)?;
        (session.input_names.clone(), session.output_names.clone())
    } else {
        (Vec::new(), Vec::new())
    };
    Ok(ModelCompatibilityReport {
        model_id: model.id.clone(),
        architecture: model.arch.as_str().into(),
        file: model.file.display().to_string(),
        status: format!("{:?}", model.status),
        validation: model.validation,
        validation_message: model.validation_message.clone(),
        inputs,
        outputs,
        unsupported_operators: detect_unsupported_operators(&model.file),
        providers: uvr_stem_inference::detect_providers(),
        original_preserved: true,
    })
}

#[derive(serde::Serialize)]
struct DiagnosticReport {
    app_version: &'static str,
    operating_system: String,
    os_version: Option<String>,
    architecture: &'static str,
    providers: Vec<uvr_stem_inference::ProviderInfo>,
    model_id: Option<String>,
    model_sha256: Option<String>,
    error_details: Option<String>,
}

fn token_contains_absolute_path(token: &str) -> bool {
    let token = token.trim_matches(|character| {
        matches!(character, '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';')
    });
    token.starts_with('/')
        || token.starts_with("\\\\")
        || token.as_bytes().windows(3).any(|window| {
            window[0].is_ascii_alphabetic()
                && window[1] == b':'
                && matches!(window[2], b'/' | b'\\')
        })
}

fn sanitize_diagnostic_error(details: String, sensitive_paths: &[String]) -> Option<String> {
    let mut sanitized = details;
    for path in sensitive_paths.iter().filter(|path| !path.is_empty()) {
        sanitized = sanitized.replace(path, "[redacted path]");
        if let Some(file_name) = path
            .rsplit(['/', '\\'])
            .next()
            .filter(|name| !name.is_empty())
        {
            sanitized = sanitized.replace(file_name, "[redacted file]");
        }
    }

    sanitized = sanitized
        .split_whitespace()
        .map(|token| {
            if token_contains_absolute_path(token) {
                "[redacted path]"
            } else {
                token
            }
        })
        .collect::<Vec<_>>()
        .join(" ");

    let sanitized: String = sanitized
        .chars()
        .filter(|character| !character.is_control())
        .take(500)
        .collect();
    let sanitized = sanitized.trim().to_string();
    (!sanitized.is_empty()).then_some(sanitized)
}

#[tauri::command]
fn diagnostic_report(
    state: State<'_, AppState>,
    model_id: Option<String>,
    error_details: Option<String>,
    input_path: Option<String>,
    output_dir: Option<String>,
) -> Result<DiagnosticReport, String> {
    let catalog = state.catalog.lock().map_err(|error| error.to_string())?;
    let model = model_id.as_deref().and_then(|id| catalog.find(id));
    let mut sensitive_paths = Vec::new();
    sensitive_paths.extend(input_path);
    sensitive_paths.extend(output_dir);
    if let Some(model) = model {
        sensitive_paths.push(model.file.to_string_lossy().into_owned());
    }
    let error_details =
        error_details.and_then(|details| sanitize_diagnostic_error(details, &sensitive_paths));

    Ok(DiagnosticReport {
        app_version: env!("CARGO_PKG_VERSION"),
        operating_system: sysinfo::System::name().unwrap_or_else(|| "Unknown".into()),
        os_version: sysinfo::System::os_version(),
        architecture: std::env::consts::ARCH,
        providers: uvr_stem_inference::detect_providers(),
        model_id,
        model_sha256: model.and_then(|entry| entry.sha256.clone()),
        error_details,
    })
}

#[tauri::command]
fn estimate_segment_memory(
    state: State<'_, AppState>,
    model_id: String,
    segment_size: usize,
) -> Result<u64, String> {
    let catalog = state.catalog.lock().map_err(|error| error.to_string())?;
    let model = catalog
        .find(&model_id)
        .ok_or_else(|| format!("model not found: {model_id}"))?;
    let params = mdx_params_for(model).map_err(app_error)?;
    uvr_stem_pipeline::mdx::estimate_spectral_working_set_bytes(segment_size, params.dim_f)
        .ok_or_else(|| "could not estimate spectral working memory for this segment size".into())
}

#[derive(serde::Serialize)]
struct ResourceEstimateReport {
    estimate: uvr_stem_pipeline::jobs::ResourceEstimate,
    available_memory_bytes: u64,
    memory_budget_bytes: u64,
    running_jobs: usize,
    reserved_memory_bytes: u64,
    recommendation: String,
}

#[tauri::command]
fn estimate_job_memory(
    state: State<'_, AppState>,
    model_id: String,
    segment_size: usize,
    overlap: Option<f32>,
    input_path: Option<String>,
    sample_seconds: Option<u64>,
    export_stems: ExportStemsChoice,
) -> Result<ResourceEstimateReport, String> {
    let catalog = state.catalog.lock().map_err(|error| error.to_string())?;
    let model = catalog
        .find(&model_id)
        .ok_or_else(|| format!("model not found: {model_id}"))?;
    let params = if model.arch == uvr_stem_models::ModelArch::Mdx {
        Some(mdx_params_for(model).map_err(app_error)?)
    } else {
        None
    };
    let mut resampled_frames = 44100u64 * 300;
    if let Some(input_path) = input_path {
        if let Ok(decoded) = uvr_stem_audio::decode_file(&std::path::PathBuf::from(input_path)) {
            resampled_frames = decoded
                .num_frames()
                .saturating_mul(44100)
                .checked_div(decoded.sample_rate as usize)
                .unwrap_or(0) as u64;
            if let Some(seconds) = sample_seconds {
                resampled_frames = resampled_frames.min(seconds.min(30) as u64 * 44100);
            }
        }
    }
    let estimate = if model.arch == uvr_stem_models::ModelArch::Demucs {
        uvr_stem_pipeline::jobs::estimate_demucs_resource_bytes(model.size_bytes, resampled_frames)
    } else {
        let stem_count = match export_stems {
            ExportStemsChoice::Both => 2,
            _ => 1,
        };
        uvr_stem_pipeline::jobs::estimate_resource_bytes(
            model.size_bytes,
            resampled_frames,
            44100,
            if model.arch == uvr_stem_models::ModelArch::MdxC {
                128
            } else {
                segment_size
            },
            params
                .as_ref()
                .map(|params| params.dim_f)
                .unwrap_or_else(|| {
                    if model.arch == uvr_stem_models::ModelArch::MdxC {
                        4096
                    } else {
                        2048
                    }
                }),
            stem_count,
        )
        .ok_or_else(|| "could not estimate resource requirements".to_string())?
    };
    let mut system = sysinfo::System::new_all();
    system.refresh_memory();
    let available = system.available_memory();
    let config = state.queue.config();
    let recommendation = if estimate.total_bytes() > config.memory_budget_bytes {
        "Reduce the segment size or stop running jobs; this estimate exceeds the configured memory budget."
            .to_string()
    } else if overlap.unwrap_or(0.25) >= 0.75 {
        "High overlap increases temporary memory and processing work; consider 0.25 overlap."
            .to_string()
    } else {
        "The estimated requirements fit the current resource budget.".to_string()
    };
    Ok(ResourceEstimateReport {
        estimate,
        available_memory_bytes: available,
        memory_budget_bytes: config.memory_budget_bytes,
        running_jobs: state.queue.running_count(),
        reserved_memory_bytes: state.queue.reserved_bytes(),
        recommendation,
    })
}

#[tauri::command]
fn list_downloadable_models() -> Vec<uvr_stem_models::download::DownloadableModel> {
    uvr_stem_models::download::list_downloadable()
}

#[derive(serde::Serialize)]
struct AudioWaveform {
    peaks: Vec<f32>,
    duration_seconds: f64,
    sample_rate: u32,
}

#[tauri::command]
fn audio_peaks(path: String) -> Result<AudioWaveform, String> {
    let waveform = uvr_stem_audio::waveform_peaks_from_file(&PathBuf::from(path), 800).map_err(|error| {
        format!(
            "Could not decode this audio file. Check that it is readable and try WAV, MP3, FLAC, M4A/AAC, OGG/Opus, or AIFF. Details: {error}"
        )
    })?;
    if waveform.sample_rate == 0 {
        return Err("The audio file reports an invalid sample rate.".into());
    }
    let duration_seconds = waveform.frames as f64 / waveform.sample_rate as f64;

    Ok(AudioWaveform {
        peaks: waveform.peaks,
        duration_seconds,
        sample_rate: waveform.sample_rate,
    })
}

#[tauri::command]
fn mixdown_stems(
    paths: Vec<String>,
    output_path: String,
    gains: Vec<f32>,
) -> Result<String, String> {
    let paths = paths.into_iter().map(PathBuf::from).collect::<Vec<_>>();
    uvr_stem_audio::mixdown_files(&paths, &gains, &PathBuf::from(&output_path))
        .map_err(app_error)?;
    Ok(output_path)
}

#[tauri::command]
fn mixdown_stems_aligned(
    paths: Vec<String>,
    output_path: String,
    gains: Vec<f32>,
    offsets_frames: Vec<i64>,
) -> Result<String, String> {
    let paths = paths.into_iter().map(PathBuf::from).collect::<Vec<_>>();
    uvr_stem_audio::mixdown_files_aligned(
        &paths,
        &gains,
        &offsets_frames,
        &PathBuf::from(&output_path),
    )
    .map_err(app_error)?;
    Ok(output_path)
}

#[tauri::command]
fn process_audio_tool(
    input_path: String,
    output_path: String,
    operation: String,
    intensity: f32,
) -> Result<String, String> {
    let input = uvr_stem_audio::decode_file(&PathBuf::from(&input_path)).map_err(app_error)?;
    let processed = match operation.as_str() {
        "denoise" => uvr_stem_audio::denoise(&input, intensity),
        "dereverb" => uvr_stem_audio::dereverb(&input, intensity),
        "time_stretch" => uvr_stem_audio::time_stretch(&input, intensity),
        "pitch_shift" => uvr_stem_audio::pitch_shift(&input, intensity),
        "normalize" => uvr_stem_audio::normalize_loudness(&input, intensity, 0.98),
        _ => {
            return Err(
                "unsupported audio tool; use denoise, dereverb, time_stretch, or pitch_shift"
                    .into(),
            )
        }
    }
    .map_err(app_error)?;
    let temporary = PathBuf::from(&output_path).with_extension("wav.part");
    uvr_stem_audio::encode_file(
        &processed,
        &temporary,
        uvr_stem_audio::ExportFormat::Wav,
        uvr_stem_audio::WavBitDepth::F32,
        320,
    )
    .map_err(app_error)?;
    std::fs::rename(&temporary, &output_path).map_err(|e| e.to_string())?;
    Ok(output_path)
}

#[tauri::command]
fn analyze_audio(path: String) -> Result<uvr_stem_audio::AudioMetrics, String> {
    let input = uvr_stem_audio::decode_file(&PathBuf::from(path)).map_err(app_error)?;
    uvr_stem_audio::analyze(&input).map_err(app_error)
}

#[tauri::command]
fn convert_audio_batch(
    input_paths: Vec<String>,
    output_dir: String,
    format: String,
    mp3_bitrate: u32,
) -> Result<uvr_stem_audio::BatchConversionResult, String> {
    let export_format = uvr_stem_audio::ExportFormat::from_str_ext(&format)
        .ok_or_else(|| "unsupported batch format; use wav, flac, or mp3".to_string())?;
    let paths = input_paths
        .into_iter()
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    uvr_stem_audio::convert_batch(
        &paths,
        &PathBuf::from(output_dir),
        export_format,
        mp3_bitrate,
        &std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    )
    .map_err(app_error)
}

#[tauri::command]
fn download_model(
    app: AppHandle,
    state: State<'_, AppState>,
    model_id: String,
) -> Result<ModelEntry, String> {
    let mut catalog = state.catalog.lock().map_err(|e| e.to_string())?;
    uvr_stem_models::download::download_model(
        &model_id,
        &state.data_dir.join("models"),
        &mut catalog,
        &state.catalog_path,
        |progress| {
            let _ = app.emit("model://download-progress", &progress);
        },
    )
    .map_err(app_error)
}

#[tauri::command]
fn import_model(
    state: State<'_, AppState>,
    path: String,
    display_name: Option<String>,
) -> Result<ModelEntry, String> {
    let p = PathBuf::from(&path);
    let mut catalog = state.catalog.lock().unwrap();
    let entry = {
        let e = catalog
            .add_imported(&p, display_name.as_deref())
            .map_err(app_error)?;
        e.clone()
    };
    catalog.save(&state.catalog_path).map_err(app_error)?;
    Ok(entry)
}

#[tauri::command]
fn remove_model(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let mut catalog = state.catalog.lock().unwrap();
    let downloaded_path = catalog
        .find(&id)
        .filter(|m| m.notes.starts_with("catalog_id:"))
        .map(|m| m.file.clone());
    let removed = catalog.remove(&id);
    if removed {
        catalog.save(&state.catalog_path).map_err(app_error)?;
        if let Some(path) = downloaded_path {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(removed)
}

/// Hardware monitor: real metrics from sysinfo (no simulation).
#[tauri::command]
fn hardware_info(state: State<'_, AppState>) -> serde_json::Value {
    use sysinfo::System;
    let mut sys = System::new_all();
    sys.refresh_all();
    let cpus: Vec<f32> = sys.cpus().iter().map(|c| c.cpu_usage()).collect();
    let cpu_usage = if cpus.is_empty() {
        0.0
    } else {
        cpus.iter().sum::<f32>() / cpus.len() as f32
    };
    let total_mem = sys.total_memory();
    let used_mem = sys.used_memory();
    let scheduler = state.queue.config();
    let jobs = state.queue.snapshot();
    serde_json::json!({
        "cpu": {
            "name": sys.cpus().first().map(|c| c.brand().trim().to_string()).unwrap_or_default(),
            "cores": cpus.len(),
            "usage_percent": cpu_usage,
        },
        "memory": {
            "total_bytes": total_mem,
            "used_bytes": used_mem,
            "used_percent": if total_mem > 0 { (used_mem as f64 / total_mem as f64) * 100.0 } else { 0.0 },
        },
        "providers": uvr_stem_inference::detect_providers(),
        "scheduler": {
            "max_concurrency": scheduler.max_concurrency,
            "running_jobs": state.queue.running_count(),
            "memory_budget_bytes": scheduler.memory_budget_bytes,
            "reserved_memory_bytes": state.queue.reserved_bytes(),
            "jobs": jobs,
        },
    })
}

#[derive(serde::Deserialize)]
struct SubmitJobArgs {
    input_path: String,
    output_dir: String,
    model_id: String,
    segment_size: Option<usize>,
    overlap: Option<f32>,
    export_format: Option<String>,
    mp3_bitrate: Option<u32>,
    #[serde(default)]
    use_gpu: bool,
    #[serde(default = "default_cpu_fallback")]
    cpu_fallback: bool,
    #[serde(default)]
    export_stems: ExportStemsChoice,
    sample_seconds: Option<u64>,
    #[serde(default = "default_filename_template")]
    filename_template: String,
    #[serde(default)]
    separate_job_folder: bool,
    #[serde(default)]
    workflow: Option<uvr_stem_pipeline::ProcessingWorkflow>,
}

fn default_filename_template() -> String {
    "{name}".into()
}

fn default_cpu_fallback() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportStemsChoice {
    #[default]
    Both,
    Vocals,
    Instrumental,
}

#[tauri::command]
fn submit_job(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    args: SubmitJobArgs,
) -> Result<u64, String> {
    // Resolve model from catalog
    let entry = state
        .catalog
        .lock()
        .unwrap()
        .find(&args.model_id)
        .cloned()
        .ok_or_else(|| format!("model not found: {}", args.model_id))?;

    let architecture = match entry.arch {
        uvr_stem_models::ModelArch::Demucs => uvr_stem_inference::Architecture::Demucs,
        uvr_stem_models::ModelArch::MdxC => uvr_stem_inference::Architecture::MdxC,
        uvr_stem_models::ModelArch::Vr => uvr_stem_inference::Architecture::Vr,
        uvr_stem_models::ModelArch::Mdx => uvr_stem_inference::Architecture::Mdx,
    };
    if architecture != uvr_stem_inference::Architecture::Mdx
        && architecture != uvr_stem_inference::Architecture::MdxC
        && architecture != uvr_stem_inference::Architecture::Demucs
    {
        return Err("this model architecture is not supported by the separation job yet".into());
    }
    let params = if architecture == uvr_stem_inference::Architecture::Mdx {
        Some(mdx_params_for(&entry).map_err(app_error)?)
    } else {
        None
    };
    let dim_f = params
        .as_ref()
        .map(|params| params.dim_f)
        .unwrap_or_else(|| {
            if architecture == uvr_stem_inference::Architecture::MdxC {
                4096
            } else {
                2048
            }
        });

    // Session factory: load ONNX via ONNX Runtime when ready, otherwise fail honestly
    let model_path = entry.file.clone();
    let model_status = entry.status;
    let use_gpu = args.use_gpu;
    let cpu_fallback = args.cpu_fallback;
    let session_factory: uvr_stem_pipeline::jobs::SessionFactory = Arc::new(move |_id| {
        if model_status != ModelStatus::Ready {
            return Err(Error::Unsupported(format!(
                "model status is {:?}; only Ready (converted ONNX) models can run",
                model_status
            )));
        }
        let policy = uvr_stem_inference::ProviderPolicy {
            requested: if use_gpu {
                uvr_stem_inference::DeviceKind::Cuda
            } else {
                uvr_stem_inference::DeviceKind::Cpu
            },
            allow_cpu_fallback: cpu_fallback,
        };
        let session = InferenceSession::load_with_policy(&model_path, policy)?;
        if architecture == uvr_stem_inference::Architecture::MdxC {
            uvr_stem_inference::backend::validate_mdx23c_metadata(&session)?;
        }
        let provider_status = session.provider_status.clone();
        let provider_metadata = Some((
            format!("{:?}", provider_status.requested).to_lowercase(),
            format!("{:?}", provider_status.active).to_lowercase(),
            provider_status.fallback_used,
            provider_status.detail,
        ));
        // Wrap session.run into the packed-spec predict closure.
        // MDX ONNX input: 'input' [batch, 4, dim_f, frames]; output: same layout.
        let session = Arc::new(std::sync::Mutex::new(session));
        let mdx_session = Arc::clone(&session);
        let run = move |spec: &ndarray::Array4<f32>| -> std::result::Result<ndarray::Array4<f32>, uvr_stem_core::Error> {
            let mut session = mdx_session.lock().map_err(|error| Error::Inference(error.to_string()))?;
            let input_name = session.input_names.first().cloned().ok_or_else(|| Error::Inference("model exposes no input".into()))?;
            let out = session.run_f32(&input_name, spec.clone())?;
            let (_name, arr) = out
                .into_iter()
                .next()
                .ok_or_else(|| Error::Inference("model returned no outputs".into()))?;
            let view4 = arr
                .into_dimensionality::<ndarray::Ix4>()
                .map_err(|e| Error::Inference(format!("output not 4D: {e}")))?;
            Ok(view4.to_owned())
        };
        let mdx23c_session = Arc::clone(&session);
        let mdx23c_run = if architecture == uvr_stem_inference::Architecture::MdxC {
            Some(Box::new(move |spec: &ndarray::Array4<f32>| -> std::result::Result<ndarray::ArrayD<f32>, Error> {
                let mut session = mdx23c_session.lock().map_err(|error| Error::Inference(error.to_string()))?;
                let input_name = session.input_names.first().cloned().ok_or_else(|| Error::Inference("MDX23C model exposes no input".into()))?;
                let mut outputs = session.run_f32(&input_name, spec.clone())?;
                if outputs.len() != 1 { return Err(Error::Inference(format!("MDX23C must return one packed target tensor, found {}", outputs.len()))); }
                Ok(outputs.remove(0).1)
            }) as Box<dyn FnMut(&ndarray::Array4<f32>) -> std::result::Result<ndarray::ArrayD<f32>, Error> + Send>)
        } else {
            None
        };
        let waveform_run = if architecture == uvr_stem_inference::Architecture::Demucs {
            let input_name = session
                .lock()
                .map_err(|error| Error::Inference(error.to_string()))?
                .input_names
                .first()
                .cloned()
                .ok_or_else(|| Error::Inference("Demucs model exposes no input".into()))?;
            let output_name = session
                .lock()
                .map_err(|error| Error::Inference(error.to_string()))?
                .output_names
                .first()
                .cloned()
                .ok_or_else(|| Error::Inference("Demucs model exposes no output".into()))?;
            let demucs_session = Arc::clone(&session);
            Some(Box::new(move |waveform: &ndarray::Array3<f32>| -> std::result::Result<Vec<(String, ndarray::Array2<f32>)>, Error> {
                let mut session = demucs_session.lock().map_err(|error| Error::Inference(error.to_string()))?;
                let output = session.run_f32(&input_name, waveform.clone())?.into_iter().find(|(name, _)| name == &output_name).ok_or_else(|| Error::Inference("Demucs output missing".into()))?.1;
                if output.shape().len() != 4 || output.shape()[0] != 1 || output.shape()[1] != 4 || output.shape()[2] != 2 {
                    return Err(Error::Inference(format!("expected Demucs output [1,4,2,samples], got {:?}", output.shape())));
                }
                let names = ["Vocals", "Drums", "Bass", "Other"];
                names.iter().enumerate().map(|(index, name)| {
                    let stem = output.index_axis(ndarray::Axis(1), index).index_axis(ndarray::Axis(0), 0).to_owned().into_dimensionality::<ndarray::Ix2>()
                        .map_err(|error| Error::Inference(format!("invalid Demucs stem tensor: {error}")))?;
                    Ok(((*name).to_string(), stem))
                }).collect()
            }) as Box<dyn FnMut(&ndarray::Array3<f32>) -> std::result::Result<Vec<(String, ndarray::Array2<f32>)>, Error> + Send>)
        } else {
            None
        };
        Ok(Box::new(SessionOpsImpl {
            run: Box::new(run),
            mdx23c_run,
            waveform_run,
            provider_metadata,
        }) as Box<dyn uvr_stem_pipeline::jobs::SessionOps>)
    });

    let params_provider: Arc<
        dyn Fn(&str) -> std::result::Result<MdxParams, uvr_stem_core::Error> + Send + Sync,
    > = Arc::new(move |_id| {
        params
            .clone()
            .ok_or_else(|| Error::Unsupported("MDX parameters requested for non-MDX model".into()))
    });

    let (tx, rx) = crossbeam_channel::unbounded::<JobEvent>();
    // Forward events to the frontend
    std::thread::spawn(move || {
        while let Ok(ev) = rx.recv() {
            let _ = app.emit("job://events", &ev);
        }
    });

    let req = JobRequest {
        input_path: args.input_path,
        output_dir: args.output_dir,
        model_id: args.model_id,
        architecture,
        segment_size: args.segment_size.unwrap_or(256),
        overlap: args.overlap.unwrap_or(0.25),
        export_format: match args.export_format.as_deref() {
            Some("flac") => uvr_stem_pipeline::jobs::ExportFormatChoice::Flac,
            Some("mp3") => uvr_stem_pipeline::jobs::ExportFormatChoice::Mp3,
            _ => uvr_stem_pipeline::jobs::ExportFormatChoice::Wav,
        },
        mp3_bitrate: args.mp3_bitrate.unwrap_or(320),
        use_gpu: args.use_gpu,
        export_stems: match args.export_stems {
            ExportStemsChoice::Both => uvr_stem_pipeline::jobs::ExportStems::Both,
            ExportStemsChoice::Vocals => uvr_stem_pipeline::jobs::ExportStems::Vocals,
            ExportStemsChoice::Instrumental => uvr_stem_pipeline::jobs::ExportStems::Instrumental,
        },
        sample_seconds: args.sample_seconds,
        filename_template: args.filename_template,
        separate_job_folder: args.separate_job_folder,
        workflow: args.workflow,
    };
    let mut resampled_frames = 44100u64 * 300;
    if let Ok(decoded) = uvr_stem_audio::decode_file(&std::path::PathBuf::from(&req.input_path)) {
        resampled_frames = decoded
            .num_frames()
            .saturating_mul(44100)
            .checked_div(decoded.sample_rate as usize)
            .unwrap_or(0) as u64;
        if let Some(seconds) = req.sample_seconds {
            resampled_frames = resampled_frames.min(seconds.min(30) as u64 * 44100);
        }
    }
    let stem_count = match req.export_stems {
        uvr_stem_pipeline::jobs::ExportStems::Both => 2,
        _ => 1,
    };
    let estimate = if architecture == uvr_stem_inference::Architecture::Demucs {
        uvr_stem_pipeline::jobs::estimate_demucs_resource_bytes(entry.size_bytes, resampled_frames)
    } else {
        uvr_stem_pipeline::jobs::estimate_resource_bytes(
            entry.size_bytes,
            resampled_frames,
            44100,
            if architecture == uvr_stem_inference::Architecture::MdxC {
                128
            } else {
                req.segment_size
            },
            dim_f,
            stem_count,
        )
        .ok_or_else(|| "could not estimate resource requirements".to_string())?
    };

    state
        .queue
        .submit(
            req,
            session_factory,
            params_provider,
            tx,
            estimate.total_bytes(),
        )
        .map_err(|error| error)
}

#[tauri::command]
fn cancel_job(state: State<'_, AppState>, job_id: u64) -> bool {
    state.queue.cancel(job_id)
}

#[tauri::command]
fn list_jobs(state: State<'_, AppState>) -> Vec<uvr_stem_pipeline::jobs::JobSnapshot> {
    state.queue.snapshot()
}

/// Closure bundle passed to the job queue.
type PredictFn = Box<
    dyn FnMut(
            &ndarray::Array4<f32>,
        ) -> std::result::Result<ndarray::Array4<f32>, uvr_stem_core::Error>
        + Send,
>;

struct SessionOpsImpl {
    run: PredictFn,
    mdx23c_run: Option<
        Box<
            dyn FnMut(&ndarray::Array4<f32>) -> std::result::Result<ndarray::ArrayD<f32>, Error>
                + Send,
        >,
    >,
    waveform_run: Option<
        Box<
            dyn FnMut(
                    &ndarray::Array3<f32>,
                )
                    -> std::result::Result<Vec<(String, ndarray::Array2<f32>)>, Error>
                + Send,
        >,
    >,
    provider_metadata: Option<(String, String, bool, String)>,
}

impl uvr_stem_pipeline::jobs::SessionOps for SessionOpsImpl {
    fn run(
        &mut self,
        spec: &ndarray::Array4<f32>,
    ) -> std::result::Result<ndarray::Array4<f32>, uvr_stem_core::Error> {
        (self.run)(spec)
    }

    fn run_mdx23c(
        &mut self,
        spec: &ndarray::Array4<f32>,
    ) -> std::result::Result<ndarray::ArrayD<f32>, Error> {
        self.mdx23c_run.as_mut().ok_or_else(|| {
            Error::Unsupported("MDX23C inference is not configured for this model".into())
        })?(spec)
    }

    fn run_waveform(
        &mut self,
        waveform: &ndarray::Array3<f32>,
    ) -> std::result::Result<Vec<(String, ndarray::Array2<f32>)>, Error> {
        self.waveform_run.as_mut().ok_or_else(|| {
            Error::Unsupported("waveform inference is not configured for this model".into())
        })?(waveform)
    }

    fn provider_metadata(&self) -> Option<(String, String, bool, String)> {
        self.provider_metadata.clone()
    }
}

/// Look up the curated MDX model parameters.
fn mdx_params_for(entry: &ModelEntry) -> std::result::Result<MdxParams, uvr_stem_core::Error> {
    // Unknown models require explicit parameter metadata.
    crate::model_params::lookup(
        &entry.sha256.clone().unwrap_or_default(),
        &entry.display_name,
    )
    .ok_or_else(|| {
        Error::Model(format!(
            "no parameter table entry for model '{}' — import its params or extend the registry",
            entry.display_name
        ))
    })
}

mod model_params;

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("uvr-stem"));
            let state = load_state(data_dir).map_err(|e| format!("failed to load state: {e}"))?;
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            detect_providers,
            list_models,
            validate_model,
            inspect_model_compatibility,
            audio_peaks,
            mixdown_stems,
            mixdown_stems_aligned,
            process_audio_tool,
            analyze_audio,
            convert_audio_batch,
            diagnostic_report,
            estimate_segment_memory,
            estimate_job_memory,
            list_downloadable_models,
            download_model,
            import_model,
            remove_model,
            hardware_info,
            submit_job,
            cancel_job,
            list_jobs
        ])
        .build(tauri::generate_context!())
        .expect("error while building UVR Stem");
    app.run(|app_handle, event| match event {
        tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit => {
            if let Some(state) = app_handle.try_state::<AppState>() {
                state.queue.shutdown();
                state.queue.join();
            }
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_errors_redact_audio_and_model_paths() {
        let paths = vec![
            "/home/alice/private/song.wav".to_string(),
            "/models/local model.onnx".to_string(),
        ];
        let sanitized = sanitize_diagnostic_error(
            "decode /home/alice/private/song.wav failed; model /models/local model.onnx".into(),
            &paths,
        )
        .unwrap();

        assert!(!sanitized.contains("alice"));
        assert!(!sanitized.contains("song.wav"));
        assert!(!sanitized.contains("local model.onnx"));
        assert!(sanitized.contains("[redacted"));
    }

    #[test]
    fn diagnostic_errors_redact_unrecognized_absolute_paths() {
        let sanitized = sanitize_diagnostic_error(
            "runtime error at C:\\Users\\Alice\\models\\model.onnx".into(),
            &[],
        )
        .unwrap();

        assert!(!sanitized.contains("Alice"));
        assert!(sanitized.contains("[redacted path]"));
    }
}
