//! UVR Stem desktop app: Tauri 2 commands exposing the native pipeline.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

use uvr_stem_core::Error;
use uvr_stem_inference::session::{InferenceSession, SessionManager};
use uvr_stem_models::catalog::{ModelCatalog, ModelEntry, ModelStatus};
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
    Ok(AppState {
        catalog: Mutex::new(catalog),
        catalog_path,
        sessions: SessionManager::new(),
        queue: JobQueue::new(),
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
fn list_downloadable_models() -> Vec<uvr_stem_models::download::DownloadableModel> {
    uvr_stem_models::download::list_downloadable()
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
fn hardware_info() -> serde_json::Value {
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
    #[serde(default)]
    export_stems: ExportStemsChoice,
    sample_seconds: Option<u64>,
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

    // Build parameters from the curated model registry.
    let params = mdx_params_for(&entry).map_err(app_error)?;

    // Session factory: load ONNX via ONNX Runtime when ready, otherwise fail honestly
    let model_path = entry.file.clone();
    let model_status = entry.status;
    let use_gpu = args.use_gpu;
    let session_factory: uvr_stem_pipeline::jobs::SessionFactory = Arc::new(move |_id| {
        if model_status != ModelStatus::Ready {
            return Err(Error::Unsupported(format!(
                "model status is {:?}; only Ready (converted ONNX) models can run",
                model_status
            )));
        }
        let mut session = InferenceSession::load_on_device(&model_path, use_gpu)?;
        // Wrap session.run into the packed-spec predict closure.
        // MDX ONNX input: 'input' [batch, 4, dim_f, frames]; output: same layout.
        let run = move |spec: &ndarray::Array4<f32>| -> std::result::Result<ndarray::Array4<f32>, uvr_stem_core::Error> {
            let out = session
                .run_f32("input", spec.clone().into_dyn())?;
            let (_name, arr) = out
                .into_iter()
                .next()
                .ok_or_else(|| Error::Inference("model returned no outputs".into()))?;
            let view4 = arr
                .into_dimensionality::<ndarray::Ix4>()
                .map_err(|e| Error::Inference(format!("output not 4D: {e}")))?;
            Ok(view4.to_owned())
        };
        Ok(Box::new(SessionOpsImpl { run: Box::new(run) })
            as Box<dyn uvr_stem_pipeline::jobs::SessionOps>)
    });

    let params_provider: Arc<
        dyn Fn(&str) -> std::result::Result<MdxParams, uvr_stem_core::Error> + Send + Sync,
    > = Arc::new(move |_id| Ok(params.clone()));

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
    };
    Ok(state
        .queue
        .submit(req, session_factory, params_provider, tx))
}

#[tauri::command]
fn cancel_job(state: State<'_, AppState>, job_id: u64) -> bool {
    state.queue.cancel(job_id)
}

#[tauri::command]
fn list_jobs(state: State<'_, AppState>) -> Vec<(u64, uvr_stem_pipeline::jobs::JobStatus)> {
    state.queue.list()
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
}

impl uvr_stem_pipeline::jobs::SessionOps for SessionOpsImpl {
    fn run(
        &mut self,
        spec: &ndarray::Array4<f32>,
    ) -> std::result::Result<ndarray::Array4<f32>, uvr_stem_core::Error> {
        (self.run)(spec)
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

    tauri::Builder::default()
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
            list_downloadable_models,
            download_model,
            import_model,
            remove_model,
            hardware_info,
            submit_job,
            cancel_job,
            list_jobs
        ])
        .run(tauri::generate_context!())
        .expect("error while running UVR Stem");
}
