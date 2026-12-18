//! Job queue with progress events and cancellation (frontend never blocks).

use crossbeam_channel::Sender;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

use ndarray::Array2;
use uvr_stem_audio::{decode_file, encode_file, ExportFormat, WavBitDepth};
use uvr_stem_core::{Error, Result};

use crate::mdx::{MdxParams, MdxSeparator};
use crate::workflow::ProcessingWorkflow;

pub const MAX_PREVIEW_SECONDS: u64 = 30;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JobEvent {
    Started {
        job_id: u64,
    },
    Progress {
        job_id: u64,
        stage: String,
        fraction: f32,
    },
    StemDone {
        job_id: u64,
        stem: String,
        path: String,
    },
    ProviderSelected {
        job_id: u64,
        requested: String,
        active: String,
        fallback_used: bool,
        detail: String,
    },
    Completed {
        job_id: u64,
    },
    Failed {
        job_id: u64,
        error: String,
    },
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct JobRequest {
    pub input_path: String,
    pub output_dir: String,
    pub model_id: String,
    #[serde(default)]
    pub architecture: uvr_stem_inference::Architecture,
    pub segment_size: usize,
    pub overlap: f32,
    pub export_format: ExportFormatChoice,
    pub mp3_bitrate: u32,
    /// Run inference on the CUDA execution provider instead of the CPU.
    pub use_gpu: bool,
    /// Which of the two stems are written to disk.
    pub export_stems: ExportStems,
    /// When set, only the first N seconds of the input are processed.
    pub sample_seconds: Option<u64>,
    #[serde(default = "default_filename_template")]
    pub filename_template: String,
    #[serde(default)]
    pub separate_job_folder: bool,
    #[serde(default)]
    pub workflow: Option<ProcessingWorkflow>,
}

fn default_filename_template() -> String {
    "{name}".into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ExportFormatChoice {
    Wav,
    Flac,
    Mp3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ExportStems {
    Both,
    Vocals,
    Instrumental,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum JobStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

pub struct JobHandle {
    pub id: u64,
    pub status: Mutex<JobStatus>,
    pub cancel: Arc<AtomicBool>,
    pub estimated_bytes: u64,
    pub stage: Mutex<String>,
    pub fraction: Mutex<f32>,
    event_tx: Mutex<Option<Sender<JobEvent>>>,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct ResourceEstimate {
    pub model_weights_bytes: u64,
    pub decoded_audio_bytes: u64,
    pub stft_bytes: u64,
    pub inference_bytes: u64,
    pub output_bytes: u64,
    pub temporary_bytes: u64,
}

impl ResourceEstimate {
    pub fn total_bytes(&self) -> u64 {
        self.model_weights_bytes
            .saturating_add(self.decoded_audio_bytes)
            .saturating_add(self.stft_bytes)
            .saturating_add(self.inference_bytes)
            .saturating_add(self.output_bytes)
            .saturating_add(self.temporary_bytes)
    }
}

pub fn estimate_resource_bytes(
    model_weights_bytes: u64,
    audio_frames: u64,
    sample_rate: u32,
    segment_size: usize,
    dim_f: usize,
    stem_count: usize,
) -> Option<ResourceEstimate> {
    let spectral = crate::mdx::estimate_spectral_working_set_bytes(segment_size, dim_f)?;
    let decoded_audio_bytes = if sample_rate == 0 {
        0
    } else {
        audio_frames
            .saturating_mul(44100)
            .checked_div(sample_rate as u64)
            .unwrap_or(0)
    }
    .saturating_mul(2)
    .saturating_mul(std::mem::size_of::<f32>() as u64);
    let inference_bytes = spectral.saturating_mul(4);
    let output_bytes = audio_frames
        .saturating_mul(stem_count as u64)
        .saturating_mul(2)
        .saturating_mul(std::mem::size_of::<f32>() as u64);
    Some(ResourceEstimate {
        model_weights_bytes,
        decoded_audio_bytes,
        stft_bytes: spectral,
        inference_bytes,
        output_bytes,
        temporary_bytes: spectral.saturating_add(output_bytes),
    })
}

/// Estimate the bounded working set and four-stem output buffers for waveform Demucs.
pub fn estimate_demucs_resource_bytes(
    model_weights_bytes: u64,
    audio_frames: u64,
) -> ResourceEstimate {
    const CHUNK_FRAMES: u64 = 343_980;
    let bytes_per_sample = std::mem::size_of::<f32>() as u64;
    let decoded_audio_bytes = audio_frames
        .saturating_mul(2)
        .saturating_mul(bytes_per_sample);
    let inference_bytes = CHUNK_FRAMES
        .saturating_mul(2)
        .saturating_mul(bytes_per_sample)
        .saturating_mul(6);
    let output_bytes = audio_frames
        .saturating_mul(4)
        .saturating_mul(2)
        .saturating_mul(bytes_per_sample);
    ResourceEstimate {
        model_weights_bytes,
        decoded_audio_bytes,
        stft_bytes: 0,
        inference_bytes,
        output_bytes,
        temporary_bytes: output_bytes,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SchedulerConfig {
    pub max_concurrency: usize,
    pub memory_budget_bytes: u64,
}

impl Default for SchedulerConfig {
    fn default() -> Self {
        Self {
            max_concurrency: 1,
            memory_budget_bytes: u64::MAX,
        }
    }
}

struct JobEntry {
    request: JobRequest,
    session_factory: SessionFactory,
    params_provider: Arc<dyn Fn(&str) -> Result<MdxParams> + Send + Sync>,
    event_tx: Sender<JobEvent>,
    handle: Arc<JobHandle>,
}

struct SchedulerState {
    handles: Vec<Arc<JobHandle>>,
    pending: VecDeque<JobEntry>,
    running: usize,
    reserved_bytes: u64,
    shutting_down: bool,
}

pub struct JobQueue {
    counter: AtomicU64,
    state: Arc<(Mutex<SchedulerState>, Condvar)>,
    workers: Mutex<Vec<JoinHandle<()>>>,
    config: SchedulerConfig,
}

impl JobQueue {
    pub fn new() -> Self {
        Self::with_config(SchedulerConfig::default())
    }

    pub fn with_config(config: SchedulerConfig) -> Self {
        let max_concurrency = config.max_concurrency.max(1);
        let config = SchedulerConfig {
            max_concurrency,
            ..config
        };
        let state = Arc::new((
            Mutex::new(SchedulerState {
                handles: Vec::new(),
                pending: VecDeque::new(),
                running: 0,
                reserved_bytes: 0,
                shutting_down: false,
            }),
            Condvar::new(),
        ));
        let mut workers = Vec::new();
        for _ in 0..max_concurrency {
            let state = state.clone();
            let memory_budget = config.memory_budget_bytes;
            let worker = thread::spawn(move || loop {
                let entry = {
                    let (lock, wake) = &*state;
                    let mut guard = lock.lock().unwrap();
                    loop {
                        if guard.shutting_down {
                            return;
                        }
                        if guard.running >= max_concurrency {
                            guard = wake.wait(guard).unwrap();
                            continue;
                        }
                        let position = guard.pending.iter().position(|entry| {
                            *entry.handle.status.lock().unwrap() == JobStatus::Queued
                                && guard
                                    .reserved_bytes
                                    .saturating_add(entry.handle.estimated_bytes)
                                    <= memory_budget
                        });
                        if let Some(position) = position {
                            let entry = guard.pending.remove(position).unwrap();
                            guard.running += 1;
                            guard.reserved_bytes = guard
                                .reserved_bytes
                                .saturating_add(entry.handle.estimated_bytes);
                            break entry;
                        }
                        guard = wake.wait(guard).unwrap();
                    }
                };

                let id = entry.handle.id;
                {
                    *entry.handle.status.lock().unwrap() = JobStatus::Running;
                    *entry.handle.stage.lock().unwrap() = "starting".into();
                }
                let _ = entry.event_tx.send(JobEvent::Started { job_id: id });
                let result = run_job(
                    &entry.request,
                    &entry.session_factory,
                    &entry.params_provider,
                    id,
                    &entry.handle.cancel,
                    &entry.event_tx,
                    &entry.handle,
                );
                {
                    let (lock, wake) = &*state;
                    let mut guard = lock.lock().unwrap();
                    guard.running = guard.running.saturating_sub(1);
                    guard.reserved_bytes = guard
                        .reserved_bytes
                        .saturating_sub(entry.handle.estimated_bytes);
                    match result {
                        Ok(()) if entry.handle.cancel.load(Ordering::SeqCst) => {
                            *entry.handle.status.lock().unwrap() = JobStatus::Cancelled;
                            let _ = entry.event_tx.send(JobEvent::Failed {
                                job_id: id,
                                error: "cancelled".into(),
                            });
                        }
                        Ok(()) => {
                            *entry.handle.status.lock().unwrap() = JobStatus::Completed;
                            let _ = entry.event_tx.send(JobEvent::Completed { job_id: id });
                        }
                        Err(Error::Cancelled) => {
                            *entry.handle.status.lock().unwrap() = JobStatus::Cancelled;
                            let _ = entry.event_tx.send(JobEvent::Failed {
                                job_id: id,
                                error: "cancelled".into(),
                            });
                        }
                        Err(e)
                            if entry.handle.cancel.load(Ordering::SeqCst)
                                || e.to_string().eq_ignore_ascii_case("cancelled") =>
                        {
                            *entry.handle.status.lock().unwrap() = JobStatus::Cancelled;
                            let _ = entry.event_tx.send(JobEvent::Failed {
                                job_id: id,
                                error: "cancelled".into(),
                            });
                        }
                        Err(e) => {
                            *entry.handle.status.lock().unwrap() = JobStatus::Failed;
                            let _ = entry.event_tx.send(JobEvent::Failed {
                                job_id: id,
                                error: e.to_string(),
                            });
                        }
                    }
                    wake.notify_all();
                }
            });
            workers.push(worker);
        }
        Self {
            counter: AtomicU64::new(0),
            state,
            workers: Mutex::new(workers),
            config,
        }
    }

    pub fn submit(
        &self,
        request: JobRequest,
        session_factory: SessionFactory,
        params_provider: Arc<dyn Fn(&str) -> Result<MdxParams> + Send + Sync>,
        event_tx: Sender<JobEvent>,
        estimated_bytes: u64,
    ) -> std::result::Result<u64, String> {
        if let Some(workflow) = &request.workflow {
            workflow.validate().map_err(|error| error.to_string())?;
        }
        let id = self.counter.fetch_add(1, Ordering::SeqCst) + 1;
        let handle = Arc::new(JobHandle {
            id,
            status: Mutex::new(JobStatus::Queued),
            cancel: Arc::new(AtomicBool::new(false)),
            estimated_bytes,
            stage: Mutex::new("queued".into()),
            fraction: Mutex::new(0.0),
            event_tx: Mutex::new(Some(event_tx.clone())),
        });
        let (lock, wake) = &*self.state;
        let mut guard = lock.lock().unwrap();
        if guard.shutting_down {
            return Err("job scheduler is shutting down".into());
        }
        if estimated_bytes > self.config.memory_budget_bytes {
            return Err(format!(
                "estimated memory ({estimated_bytes} bytes) exceeds the configured memory budget ({} bytes); reduce the segment size or stop other jobs",
                self.config.memory_budget_bytes
            ));
        }
        guard.handles.push(handle.clone());
        guard.pending.push_back(JobEntry {
            request,
            session_factory,
            params_provider,
            event_tx,
            handle,
        });
        wake.notify_all();
        Ok(id)
    }

    pub fn cancel(&self, id: u64) -> bool {
        let (lock, wake) = &*self.state;
        let mut guard = lock.lock().unwrap();
        for h in guard.handles.iter() {
            if h.id == id {
                h.cancel.store(true, Ordering::SeqCst);
                if *h.status.lock().unwrap() == JobStatus::Queued {
                    *h.status.lock().unwrap() = JobStatus::Cancelled;
                    if let Some(tx) = h.event_tx.lock().unwrap().as_ref() {
                        let _ = tx.send(JobEvent::Failed {
                            job_id: id,
                            error: "cancelled".into(),
                        });
                    }
                    for position in 0..guard.pending.len() {
                        if guard.pending[position].handle.id == id {
                            guard.pending.remove(position);
                            break;
                        }
                    }
                }
                wake.notify_all();
                return true;
            }
        }
        false
    }

    pub fn list(&self) -> Vec<(u64, JobStatus)> {
        let (lock, _) = &*self.state;
        let guard = lock.lock().unwrap();
        guard
            .handles
            .iter()
            .map(|h| (h.id, *h.status.lock().unwrap()))
            .collect()
    }

    pub fn snapshot(&self) -> Vec<JobSnapshot> {
        let (lock, _) = &*self.state;
        let guard = lock.lock().unwrap();
        guard
            .handles
            .iter()
            .map(|handle| JobSnapshot {
                id: handle.id,
                status: *handle.status.lock().unwrap(),
                stage: handle.stage.lock().unwrap().clone(),
                fraction: *handle.fraction.lock().unwrap(),
            })
            .collect()
    }

    pub fn shutdown(&self) {
        let (lock, wake) = &*self.state;
        let mut guard = lock.lock().unwrap();
        guard.shutting_down = true;
        for handle in guard.pending.iter().map(|entry| entry.handle.clone()) {
            handle.cancel.store(true, Ordering::SeqCst);
            *handle.status.lock().unwrap() = JobStatus::Cancelled;
            if let Some(tx) = handle.event_tx.lock().unwrap().as_ref() {
                let _ = tx.send(JobEvent::Failed {
                    job_id: handle.id,
                    error: "cancelled".into(),
                });
            }
        }
        guard.pending.clear();
        wake.notify_all();
    }

    pub fn join(&self) {
        let mut workers = self.workers.lock().unwrap();
        for worker in workers.drain(..) {
            let _ = worker.join();
        }
    }

    pub fn running_count(&self) -> usize {
        let (lock, _) = &*self.state;
        lock.lock().unwrap().running
    }

    pub fn reserved_bytes(&self) -> u64 {
        let (lock, _) = &*self.state;
        lock.lock().unwrap().reserved_bytes
    }

    pub fn config(&self) -> SchedulerConfig {
        self.config
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct JobSnapshot {
    pub id: u64,
    pub status: JobStatus,
    pub stage: String,
    pub fraction: f32,
}

/// Operations a loaded model session must provide to the pipeline.
/// Operates at packed-spectrogram level: [1, 4, dim_f, frames] → prediction.
pub trait SessionOps: Send {
    fn run(&mut self, spec: &ndarray::Array4<f32>) -> Result<ndarray::Array4<f32>>;
    fn run_mdx23c(&mut self, _spec: &ndarray::Array4<f32>) -> Result<ndarray::ArrayD<f32>> {
        Err(Error::Unsupported(
            "MDX23C inference is not configured for this model".into(),
        ))
    }
    fn run_waveform(
        &mut self,
        _waveform: &ndarray::Array3<f32>,
    ) -> Result<Vec<(String, ndarray::Array2<f32>)>> {
        Err(Error::Unsupported(
            "selected backend does not support waveform input".into(),
        ))
    }
    fn provider_metadata(&self) -> Option<(String, String, bool, String)> {
        None
    }
}

pub type SessionFactory = Arc<dyn Fn(&str) -> Result<Box<dyn SessionOps>> + Send + Sync>;

fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::SeqCst) {
        return Err(Error::Cancelled);
    }
    Ok(())
}

fn preview_frame_count(
    requested_seconds: u64,
    sample_rate: usize,
    available_frames: usize,
) -> usize {
    (requested_seconds.min(MAX_PREVIEW_SECONDS) as usize)
        .saturating_mul(sample_rate)
        .min(available_frames)
}

#[cfg(test)]
fn output_base_name(input: &std::path::Path, is_preview: bool) -> String {
    let base = input
        .file_stem()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "output".into());
    if is_preview {
        format!("{base}_preview")
    } else {
        base
    }
}

fn run_job(
    request: &JobRequest,
    session_factory: &SessionFactory,
    params_provider: &Arc<dyn Fn(&str) -> Result<MdxParams> + Send + Sync>,
    job_id: u64,
    cancel: &AtomicBool,
    event_tx: &Sender<JobEvent>,
    handle: &Arc<JobHandle>,
) -> Result<()> {
    let set_progress = |stage: &str, fraction: f32| {
        *handle.stage.lock().unwrap() = stage.into();
        *handle.fraction.lock().unwrap() = fraction;
        let _ = event_tx.send(JobEvent::Progress {
            job_id,
            stage: stage.into(),
            fraction,
        });
    };

    // 1. Validate + decode
    check_cancel(cancel)?;
    let input = PathBuf::from(&request.input_path);
    if !input.exists() {
        return Err(Error::Other(format!(
            "input not found: {}",
            input.display()
        )));
    }
    set_progress("decode", 0.0);
    let decoded = decode_file(&input).map_err(|error| {
        Error::Decode(format!(
            "Could not decode this audio input. Verify that it is a supported audio file (WAV, FLAC, MP3, AAC/M4A, OGG/Opus, or AIFF). Details: {error}"
        ))
    })?;
    let stereo = decoded.to_stereo()?;

    // 2. Resample to the backend working rate (44.1 kHz for both current paths).
    set_progress("resample", 0.05);
    let mix = if stereo.sample_rate == 44100 {
        Array2::from_shape_vec(
            (2, stereo.num_frames()),
            stereo.channels[0]
                .iter()
                .chain(stereo.channels[1].iter())
                .copied()
                .collect(),
        )
        .map_err(|e| Error::Pipeline(format!("mix shape: {e}")))?
    } else {
        let res = uvr_stem_audio::resample_stereo(&stereo, 44100)?;
        Array2::from_shape_vec(
            (2, res.num_frames()),
            res.channels[0]
                .iter()
                .chain(res.channels[1].iter())
                .copied()
                .collect(),
        )
        .map_err(|e| Error::Pipeline(format!("mix shape: {e}")))?
    };
    // Sample mode: keep only the leading seconds of the mix.
    let mix = match request.sample_seconds {
        Some(seconds) => mix
            .slice(ndarray::s![
                ..,
                ..preview_frame_count(seconds, 44100, mix.ncols())
            ])
            .to_owned(),
        None => mix,
    };

    // 3. Load model session
    check_cancel(cancel)?;
    set_progress("load_model", 0.10);
    let params = if request.architecture == uvr_stem_inference::Architecture::Mdx {
        Some(params_provider(&request.model_id)?)
    } else {
        None
    };
    let mut wrapper = session_factory(&request.model_id)?;
    if let Some((requested, active, fallback_used, detail)) = wrapper.provider_metadata() {
        let _ = event_tx.send(JobEvent::ProviderSelected {
            job_id,
            requested,
            active,
            fallback_used,
            detail,
        });
    }

    // 4. Run the architecture-specific inference path.
    let output_stems: Vec<(String, Vec<f32>)> =
        if request.architecture == uvr_stem_inference::Architecture::MdxC {
            let mut frac = 0.10f32;
            let (vocals, instrumental) = crate::mdx23c::demix(
                &mix,
                &mut |spec| {
                    check_cancel(cancel)?;
                    wrapper.run_mdx23c(spec)
                },
                &mut |fraction| {
                    let value = 0.10 + 0.75 * fraction;
                    if (value - frac).abs() > 0.02 {
                        frac = value;
                        set_progress("inference", value);
                    }
                },
            )?;
            vec![
                ("Vocals".into(), vocals.into_raw_vec_and_offset().0),
                (
                    "Instrumental".into(),
                    instrumental.into_raw_vec_and_offset().0,
                ),
            ]
        } else if request.architecture == uvr_stem_inference::Architecture::Demucs {
            check_cancel(cancel)?;
            const DEMUCS_CHUNK: usize = 343_980;
            let mut accumulated: HashMap<String, Array2<f32>> = HashMap::new();
            let chunks = mix.ncols().div_ceil(DEMUCS_CHUNK);
            for chunk_index in 0..chunks {
                check_cancel(cancel)?;
                let begin = chunk_index * DEMUCS_CHUNK;
                let end = (begin + DEMUCS_CHUNK).min(mix.ncols());
                let mut block = Array2::<f32>::zeros((2, DEMUCS_CHUNK));
                block
                    .slice_mut(ndarray::s![.., ..end - begin])
                    .assign(&mix.slice(ndarray::s![.., begin..end]));
                let waveform = block.insert_axis(ndarray::Axis(0));
                let separated = wrapper.run_waveform(&waveform)?;
                for (name, audio) in separated {
                    if audio.nrows() != 2 || audio.ncols() != DEMUCS_CHUNK {
                        return Err(Error::Inference(format!(
                            "Demucs stem {name} has unexpected shape {:?}",
                            audio.shape()
                        )));
                    }
                    let target = accumulated
                        .entry(name)
                        .or_insert_with(|| Array2::zeros((2, mix.ncols())));
                    target
                        .slice_mut(ndarray::s![.., begin..end])
                        .assign(&audio.slice(ndarray::s![.., ..end - begin]));
                }
                set_progress(
                    "inference",
                    0.20 + 0.65 * (chunk_index + 1) as f32 / chunks as f32,
                );
            }
            accumulated
                .into_iter()
                .map(|(name, audio)| (name, audio.into_raw_vec_and_offset().0))
                .collect()
        } else {
            let sep = MdxSeparator::new(
                params.ok_or_else(|| Error::Pipeline("MDX parameters missing".into()))?,
                request.segment_size,
                request.overlap,
            );
            let mut frac = 0.10f32;
            let source = {
                let mut predict = |spec: &ndarray::Array4<f32>| -> Result<ndarray::Array4<f32>> {
                    check_cancel(cancel)?;
                    wrapper.run(spec)
                };
                sep.demix(&mix, &mut predict, &mut |p| {
                    let f = 0.10 + 0.75 * p;
                    if (f - frac).abs() > 0.02 {
                        frac = f;
                        set_progress("inference", f);
                    }
                })?
            };
            let secondary = mix.to_owned() - source.to_owned();
            vec![
                ("Vocals".into(), source.into_raw_vec_and_offset().0),
                ("Instrumental".into(), secondary.into_raw_vec_and_offset().0),
            ]
        };

    // 5. Export primary + secondary (mix - source) stems
    check_cancel(cancel)?;
    set_progress("export", 0.90);
    let mut out_dir = PathBuf::from(&request.output_dir);
    if request.separate_job_folder {
        let job_folder = format!(
            "{}_job_{}",
            input
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("output"),
            job_id
        );
        out_dir = out_dir.join(job_folder);
    }
    std::fs::create_dir_all(&out_dir)?;
    let base = uvr_stem_formats::naming::expand_filename_template(
        if request.filename_template.trim().is_empty() {
            "{name}"
        } else {
            &request.filename_template
        },
        input
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("output"),
        request.sample_seconds.is_some(),
    )
    .map_err(Error::Pipeline)?;

    // Execute optional secondary stages after the primary separation. Each
    // stage receives only the requested stem and its original outputs remain
    // available for later stages and final export.
    let mut workflow_stems: HashMap<String, Array2<f32>> = HashMap::new();
    for (name, data) in &output_stems {
        if data.len() == mix.ncols() * 2 {
            workflow_stems.insert(
                name.clone(),
                Array2::from_shape_vec((2, mix.ncols()), data.clone())
                    .map_err(|error| Error::Pipeline(format!("workflow stem shape: {error}")))?,
            );
        }
    }
    let mut workflow_outputs: Vec<(String, Vec<f32>)> = Vec::new();
    if let Some(workflow) = &request.workflow {
        set_progress("workflow", 0.76);
        for (index, stage) in workflow.stages.iter().enumerate() {
            check_cancel(cancel)?;
            let input_name = stage
                .input_stems
                .first()
                .map(|stem| stem.name())
                .ok_or_else(|| {
                    Error::Pipeline(format!("stage '{}' has no input stem", stage.id))
                })?;
            let stage_mix = workflow_stems.get(input_name).cloned().ok_or_else(|| {
                Error::Pipeline(format!(
                    "stage '{}' input stem '{}' is unavailable",
                    stage.id, input_name
                ))
            })?;
            let stage_params = params_provider(&stage.model_id)?;
            let mut stage_wrapper = session_factory(&stage.model_id)?;
            let stage_separator =
                MdxSeparator::new(stage_params, request.segment_size, request.overlap);
            let refined = {
                let mut predict = |spec: &ndarray::Array4<f32>| -> Result<ndarray::Array4<f32>> {
                    check_cancel(cancel)?;
                    stage_wrapper.run(spec)
                };
                stage_separator.demix(&stage_mix, &mut predict, &mut |progress| {
                    set_progress(
                        &format!("workflow:{}", stage.id),
                        0.76 + ((index as f32 + progress) / workflow.stages.len() as f32) * 0.14,
                    );
                })?
            };
            let refined_name = stage
                .output_stems
                .first()
                .map(|stem| stem.name())
                .ok_or_else(|| Error::Pipeline(format!("stage '{}' has no output stem", stage.id)))?
                .to_string();
            workflow_stems.insert(refined_name.clone(), refined.to_owned());
            workflow_outputs.push((
                refined_name,
                refined
                    .as_slice()
                    .ok_or_else(|| Error::Pipeline("workflow output not contiguous".into()))?
                    .to_vec(),
            ));
        }
    }

    let fmt = match request.export_format {
        ExportFormatChoice::Wav => ExportFormat::Wav,
        ExportFormatChoice::Flac => ExportFormat::Flac,
        ExportFormatChoice::Mp3 => ExportFormat::Mp3,
    };

    let mut selected: Vec<(String, Vec<f32>)> =
        if request.architecture == uvr_stem_inference::Architecture::Demucs {
            output_stems
        } else {
            output_stems
                .into_iter()
                .filter(|(name, _)| match request.export_stems {
                    ExportStems::Both => true,
                    ExportStems::Vocals => name == "Vocals",
                    ExportStems::Instrumental => name == "Instrumental",
                })
                .collect()
        };
    for (name, data) in workflow_outputs {
        selected.push((name, data));
    }

    let mut created_paths: Vec<PathBuf> = Vec::new();
    let mut temporary_paths: Vec<PathBuf> = Vec::new();
    for (stem_name, data) in selected {
        check_cancel(cancel).map_err(|error| {
            for path in created_paths.iter().chain(temporary_paths.iter()) {
                let _ = std::fs::remove_file(path);
            }
            error
        })?;
        let wav_path = out_dir.join(format!("{base}_({stem_name}).wav"));
        let wav_temp = out_dir.join(format!("{base}_({stem_name}).wav.part"));
        if data.len() % 2 != 0 {
            return Err(Error::Pipeline(format!(
                "stem {stem_name} has an invalid interleaved buffer length"
            )));
        }
        let channel_frames = data.len() / 2;
        let audio = uvr_stem_audio::decode::DecodedAudio {
            sample_rate: 44100,
            channels: vec![
                data[0..channel_frames].to_vec(),
                data[channel_frames..].to_vec(),
            ],
        };
        // Write temporary files and atomically promote them only after encoding succeeds.
        encode_file(&audio, &wav_temp, ExportFormat::Wav, WavBitDepth::F32, 320).map_err(
            |error| {
                let _ = std::fs::remove_file(&wav_temp);
                for path in created_paths.iter() {
                    let _ = std::fs::remove_file(path);
                }
                error
            },
        )?;
        temporary_paths.push(wav_temp.clone());
        check_cancel(cancel).map_err(|error| {
            for path in created_paths.iter().chain(temporary_paths.iter()) {
                let _ = std::fs::remove_file(path);
            }
            error
        })?;
        match fmt {
            ExportFormat::Wav => {
                std::fs::rename(&wav_temp, &wav_path).map_err(|error| {
                    let _ = std::fs::remove_file(&wav_temp);
                    for path in created_paths.iter() {
                        let _ = std::fs::remove_file(path);
                    }
                    Error::Io(error)
                })?;
                temporary_paths.retain(|path| path != &wav_temp);
                created_paths.push(wav_path.clone());
                let _ = event_tx.send(JobEvent::StemDone {
                    job_id,
                    stem: stem_name.clone(),
                    path: wav_path.display().to_string(),
                });
            }
            other => {
                let final_path = match other {
                    ExportFormat::Flac => out_dir.join(format!("{base}_({stem_name}).flac")),
                    ExportFormat::Mp3 => out_dir.join(format!("{base}_({stem_name}).mp3")),
                    ExportFormat::Wav => unreachable!(),
                };
                let final_temp = out_dir.join(format!(
                    "{}.part",
                    final_path.file_name().unwrap_or_default().to_string_lossy()
                ));
                encode_file(
                    &audio,
                    &final_temp,
                    other,
                    WavBitDepth::F32,
                    request.mp3_bitrate,
                )
                .map_err(|error| {
                    let _ = std::fs::remove_file(&wav_temp);
                    let _ = std::fs::remove_file(&final_temp);
                    for path in created_paths.iter() {
                        let _ = std::fs::remove_file(path);
                    }
                    error
                })?;
                temporary_paths.push(final_temp.clone());
                check_cancel(cancel).map_err(|error| {
                    for path in created_paths.iter().chain(temporary_paths.iter()) {
                        let _ = std::fs::remove_file(path);
                    }
                    error
                })?;
                std::fs::rename(&final_temp, &final_path).map_err(|error| {
                    let _ = std::fs::remove_file(&wav_temp);
                    let _ = std::fs::remove_file(&final_temp);
                    for path in created_paths.iter() {
                        let _ = std::fs::remove_file(path);
                    }
                    Error::Io(error)
                })?;
                temporary_paths.retain(|path| path != &wav_temp && path != &final_temp);
                let _ = std::fs::remove_file(&wav_temp);
                let _ = std::fs::remove_file(&wav_path);
                created_paths.push(final_path.clone());
                let _ = event_tx.send(JobEvent::StemDone {
                    job_id,
                    stem: stem_name.clone(),
                    path: final_path.display().to_string(),
                });
            }
        }
    }

    set_progress("done", 1.0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct RealDemucsOps {
        session: uvr_stem_inference::session::InferenceSession,
        input_name: String,
        output_name: String,
    }

    impl SessionOps for RealDemucsOps {
        fn run(&mut self, _spec: &ndarray::Array4<f32>) -> Result<ndarray::Array4<f32>> {
            Err(Error::Unsupported(
                "MDX inference is not used by Demucs".into(),
            ))
        }

        fn run_waveform(
            &mut self,
            waveform: &ndarray::Array3<f32>,
        ) -> Result<Vec<(String, ndarray::Array2<f32>)>> {
            let output = self
                .session
                .run_f32(&self.input_name, waveform.clone())?
                .into_iter()
                .find(|(name, _)| name == &self.output_name)
                .ok_or_else(|| Error::Inference("Demucs output missing".into()))?
                .1
                .into_dimensionality::<ndarray::Ix4>()
                .map_err(|error| Error::Inference(format!("Demucs output is not 4D: {error}")))?;
            let names = ["Vocals", "Drums", "Bass", "Other"];
            names
                .iter()
                .enumerate()
                .map(|(index, name)| {
                    let channels = output
                        .index_axis(ndarray::Axis(1), index)
                        .index_axis(ndarray::Axis(0), 0)
                        .to_owned();
                    Ok(((*name).to_string(), channels))
                })
                .collect()
        }
    }

    #[test]
    fn real_demucs_job_exports_all_four_stereo_stems_when_fixture_is_available() {
        let Some(model_path) = std::env::var_os("UVR_DEMUCS_MODEL").map(PathBuf::from) else {
            eprintln!("SKIP: set UVR_DEMUCS_MODEL to run the real Demucs job test");
            return;
        };
        let temp = tempfile::tempdir().unwrap();
        let input_path = temp.path().join("fixture.wav");
        let output_dir = temp.path().join("out");
        let frames = 343_980;
        let audio = uvr_stem_audio::decode::DecodedAudio {
            sample_rate: 44100,
            channels: vec![vec![0.01; frames], vec![-0.01; frames]],
        };
        encode_file(
            &audio,
            &input_path,
            ExportFormat::Wav,
            WavBitDepth::F32,
            320,
        )
        .unwrap();

        let factory: SessionFactory = Arc::new(move |_| {
            let session = uvr_stem_inference::session::InferenceSession::load_with_policy(
                &model_path,
                uvr_stem_inference::ProviderPolicy {
                    requested: uvr_stem_inference::DeviceKind::Cpu,
                    allow_cpu_fallback: false,
                },
            )?;
            let input_name = session.input_names[0].clone();
            let output_name = session.output_names[0].clone();
            Ok(Box::new(RealDemucsOps {
                session,
                input_name,
                output_name,
            }) as Box<dyn SessionOps>)
        });
        let params_provider: Arc<dyn Fn(&str) -> Result<MdxParams> + Send + Sync> =
            Arc::new(|_| Err(Error::Unsupported("Demucs does not use MDX params".into())));
        let request = JobRequest {
            input_path: input_path.display().to_string(),
            output_dir: output_dir.display().to_string(),
            model_id: "htdemucs".into(),
            architecture: uvr_stem_inference::Architecture::Demucs,
            segment_size: 256,
            overlap: 0.25,
            export_format: ExportFormatChoice::Wav,
            mp3_bitrate: 320,
            use_gpu: false,
            export_stems: ExportStems::Vocals,
            sample_seconds: None,
            filename_template: "{name}".into(),
            separate_job_folder: false,
            workflow: None,
        };
        let cancel = AtomicBool::new(false);
        let (event_tx, event_rx) = crossbeam_channel::unbounded();
        let handle = Arc::new(JobHandle {
            id: 1,
            status: Mutex::new(JobStatus::Running),
            cancel: Arc::new(AtomicBool::new(false)),
            estimated_bytes: 0,
            stage: Mutex::new("queued".into()),
            fraction: Mutex::new(0.0),
            event_tx: Mutex::new(None),
        });

        run_job(
            &request,
            &factory,
            &params_provider,
            1,
            &cancel,
            &event_tx,
            &handle,
        )
        .unwrap();

        let stems: Vec<String> = event_rx
            .try_iter()
            .filter_map(|event| match event {
                JobEvent::StemDone { stem, .. } => Some(stem),
                _ => None,
            })
            .collect();
        assert_eq!(stems.len(), 4);
        for stem in ["Vocals", "Drums", "Bass", "Other"] {
            let path = output_dir.join(format!("fixture_({stem}).wav"));
            assert!(path.exists(), "missing exported stem {stem}");
            let decoded = decode_file(&path).unwrap();
            assert_eq!(decoded.num_channels(), 2);
            assert_eq!(decoded.num_frames(), frames);
        }
    }
    use std::sync::Arc;

    #[test]
    fn preview_duration_never_exceeds_thirty_seconds() {
        assert_eq!(
            preview_frame_count(90, 44100, 90 * 44100),
            MAX_PREVIEW_SECONDS as usize * 44100
        );
    }

    #[test]
    fn preview_duration_respects_shorter_requests_and_inputs() {
        assert_eq!(preview_frame_count(10, 44100, 90 * 44100), 10 * 44100);
        assert_eq!(preview_frame_count(30, 44100, 12_345), 12_345);
    }

    #[test]
    fn preview_outputs_have_distinct_names_from_full_results() {
        let input = std::path::Path::new("/music/song.wav");

        assert_eq!(output_base_name(input, false), "song");
        assert_eq!(output_base_name(input, true), "song_preview");
    }

    fn test_request() -> JobRequest {
        JobRequest {
            input_path: "/definitely/missing/input.wav".into(),
            output_dir: "/tmp".into(),
            model_id: "test".into(),
            architecture: uvr_stem_inference::Architecture::Mdx,
            segment_size: 256,
            overlap: 0.25,
            export_format: ExportFormatChoice::Wav,
            mp3_bitrate: 320,
            use_gpu: false,
            export_stems: ExportStems::Both,
            sample_seconds: None,
            filename_template: "{name}".into(),
            separate_job_folder: false,
            workflow: None,
        }
    }

    fn test_factories() -> (
        SessionFactory,
        Arc<dyn Fn(&str) -> Result<MdxParams> + Send + Sync>,
    ) {
        let session_factory: SessionFactory =
            Arc::new(|_| Err(Error::Unsupported("test session".into())));
        let params_provider: Arc<dyn Fn(&str) -> Result<MdxParams> + Send + Sync> =
            Arc::new(|_| {
                Ok(MdxParams {
                    dim_t: 256,
                    dim_f: 3072,
                    n_fft: 6144,
                    compensate: 1.0,
                    primary_stem: "Vocals".into(),
                })
            });
        (session_factory, params_provider)
    }

    #[test]
    fn resource_estimate_includes_all_major_consumers() {
        let estimate = estimate_resource_bytes(100_000_000, 44100 * 60, 44100, 256, 3072, 2)
            .expect("estimate should be available");

        assert!(estimate.model_weights_bytes > 0);
        assert!(estimate.decoded_audio_bytes > 0);
        assert!(estimate.stft_bytes > 0);
        assert!(estimate.inference_bytes >= estimate.stft_bytes);
        assert!(estimate.output_bytes > 0);
        assert!(estimate.temporary_bytes > 0);
    }

    #[test]
    fn scheduler_rejects_jobs_over_memory_budget() {
        let queue = JobQueue::with_config(SchedulerConfig {
            max_concurrency: 1,
            memory_budget_bytes: 1024,
        });
        let (session_factory, params_provider) = test_factories();
        let (tx, _rx) = crossbeam_channel::unbounded();

        let result = queue.submit(test_request(), session_factory, params_provider, tx, 2048);

        assert!(result.is_err());
        assert!(result.unwrap_err().contains("memory budget"));
        queue.shutdown();
        queue.join();
    }

    #[test]
    fn cancellation_is_reported_for_running_and_pending_jobs() {
        let queue = JobQueue::with_config(SchedulerConfig {
            max_concurrency: 1,
            memory_budget_bytes: u64::MAX,
        });
        let (session_factory, params_provider) = test_factories();
        let (tx, rx) = crossbeam_channel::unbounded();
        let id = queue
            .submit(test_request(), session_factory, params_provider, tx, 1024)
            .expect("job should submit");

        assert!(queue.cancel(id));
        let mut final_status = JobStatus::Queued;
        for _ in 0..100 {
            final_status = queue
                .snapshot()
                .into_iter()
                .find(|job| job.id == id)
                .map(|job| job.status)
                .unwrap();
            if final_status == JobStatus::Cancelled {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(final_status, JobStatus::Cancelled);
        let saw_cancelled = rx
            .try_iter()
            .any(|event| matches!(event, JobEvent::Failed { error, .. } if error == "cancelled"));
        assert!(saw_cancelled);
        queue.shutdown();
        queue.join();
    }
}
