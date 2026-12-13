//! Job queue with progress events and cancellation (frontend never blocks).

use crossbeam_channel::Sender;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use ndarray::Array2;
use uvr_stem_audio::{decode_file, encode_file, ExportFormat, WavBitDepth};
use uvr_stem_core::{Error, Result};

use crate::mdx::{MdxParams, MdxSeparator};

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
}

#[derive(Default)]
pub struct JobQueue {
    counter: AtomicU64,
    handles: Mutex<Vec<Arc<JobHandle>>>,
}

impl JobQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn submit(
        &self,
        request: JobRequest,
        session_factory: SessionFactory,
        params_provider: Arc<dyn Fn(&str) -> Result<MdxParams> + Send + Sync>,
        event_tx: Sender<JobEvent>,
    ) -> u64 {
        let id = self.counter.fetch_add(1, Ordering::SeqCst) + 1;
        let handle = Arc::new(JobHandle {
            id,
            status: Mutex::new(JobStatus::Queued),
            cancel: Arc::new(AtomicBool::new(false)),
        });
        self.handles.lock().unwrap().push(handle.clone());

        let h = handle.clone();
        thread::spawn(move || {
            *h.status.lock().unwrap() = JobStatus::Running;
            let _ = event_tx.send(JobEvent::Started { job_id: id });
            let result = run_job(
                &request,
                &session_factory,
                &params_provider,
                id,
                &h.cancel,
                &event_tx,
            );
            match result {
                Ok(()) => {
                    *h.status.lock().unwrap() = JobStatus::Completed;
                    let _ = event_tx.send(JobEvent::Completed { job_id: id });
                }
                Err(Error::Cancelled) => {
                    *h.status.lock().unwrap() = JobStatus::Cancelled;
                    let _ = event_tx.send(JobEvent::Failed {
                        job_id: id,
                        error: "cancelled".into(),
                    });
                }
                Err(e) => {
                    *h.status.lock().unwrap() = JobStatus::Failed;
                    let _ = event_tx.send(JobEvent::Failed {
                        job_id: id,
                        error: e.to_string(),
                    });
                }
            }
        });
        id
    }

    pub fn cancel(&self, id: u64) -> bool {
        let handles = self.handles.lock().unwrap();
        for h in handles.iter() {
            if h.id == id {
                h.cancel.store(true, Ordering::SeqCst);
                return true;
            }
        }
        false
    }

    pub fn list(&self) -> Vec<(u64, JobStatus)> {
        self.handles
            .lock()
            .unwrap()
            .iter()
            .map(|h| (h.id, *h.status.lock().unwrap()))
            .collect()
    }
}

/// Operations a loaded model session must provide to the pipeline.
/// Operates at packed-spectrogram level: [1, 4, dim_f, frames] → prediction.
pub trait SessionOps: Send {
    fn run(&mut self, spec: &ndarray::Array4<f32>) -> Result<ndarray::Array4<f32>>;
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
) -> Result<()> {
    // 1. Validate + decode
    check_cancel(cancel)?;
    let input = PathBuf::from(&request.input_path);
    if !input.exists() {
        return Err(Error::Other(format!(
            "input not found: {}",
            input.display()
        )));
    }
    let _ = event_tx.send(JobEvent::Progress {
        job_id,
        stage: "decode".into(),
        fraction: 0.0,
    });
    let decoded = decode_file(&input).map_err(|error| {
        Error::Decode(format!(
            "Could not decode this audio input. Verify that it is a supported audio file (WAV, FLAC, MP3, AAC/M4A, OGG/Opus, or AIFF). Details: {error}"
        ))
    })?;
    let stereo = decoded.to_stereo()?;

    // 2. Resample to the MDX working rate (44.1 kHz).
    let _ = event_tx.send(JobEvent::Progress {
        job_id,
        stage: "resample".into(),
        fraction: 0.05,
    });
    let mix = if stereo.sample_rate == 44100 {
        Array2::from_shape_vec((2, stereo.num_frames()), stereo.to_interleaved())
            .map_err(|e| Error::Pipeline(format!("mix shape: {e}")))?
    } else {
        let res = uvr_stem_audio::resample_stereo(&stereo, 44100)?;
        Array2::from_shape_vec((2, res.num_frames()), res.to_interleaved())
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

    // 3. Model params + session
    check_cancel(cancel)?;
    let _ = event_tx.send(JobEvent::Progress {
        job_id,
        stage: "load_model".into(),
        fraction: 0.10,
    });
    let params = params_provider(&request.model_id)?;
    let mut wrapper = session_factory(&request.model_id)?;

    // 4. Inference with chunked progress
    let sep = MdxSeparator::new(params, request.segment_size, request.overlap);
    let mut frac = 0.10f32;
    let source = {
        let event_tx = event_tx.clone();
        let mut predict = |spec: &ndarray::Array4<f32>| -> Result<ndarray::Array4<f32>> {
            check_cancel(cancel)?;
            wrapper.run(spec)
        };
        sep.demix(&mix, &mut predict, &mut |p| {
            let f = 0.10 + 0.75 * p;
            if (f - frac).abs() > 0.02 {
                frac = f;
                let _ = event_tx.send(JobEvent::Progress {
                    job_id,
                    stage: "inference".into(),
                    fraction: f,
                });
            }
        })?
    };

    // 5. Export primary + secondary (mix - source) stems
    check_cancel(cancel)?;
    let _ = event_tx.send(JobEvent::Progress {
        job_id,
        stage: "export".into(),
        fraction: 0.90,
    });
    let out_dir = PathBuf::from(&request.output_dir);
    std::fs::create_dir_all(&out_dir)?;
    let base = output_base_name(&input, request.sample_seconds.is_some());

    let source_vec = source
        .as_slice()
        .ok_or_else(|| Error::Pipeline("source not contiguous".into()))?
        .to_vec();
    let secondary = mix.to_owned() - source;
    let secondary_vec = secondary
        .as_slice()
        .ok_or_else(|| Error::Pipeline("secondary not contiguous".into()))?
        .to_vec();

    let fmt = match request.export_format {
        ExportFormatChoice::Wav => ExportFormat::Wav,
        ExportFormatChoice::Flac => ExportFormat::Flac,
        ExportFormatChoice::Mp3 => ExportFormat::Mp3,
    };

    let selected: Vec<(&str, Vec<f32>)> = match request.export_stems {
        ExportStems::Both => vec![("Vocals", source_vec), ("Instrumental", secondary_vec)],
        ExportStems::Vocals => vec![("Vocals", source_vec)],
        ExportStems::Instrumental => vec![("Instrumental", secondary_vec)],
    };

    for (stem_name, data) in selected {
        let wav_path = out_dir.join(format!("{base}_({stem_name}).wav"));
        let audio = uvr_stem_audio::decode::DecodedAudio {
            sample_rate: 44100,
            channels: vec![
                data[0..data.len() / 2].to_vec(),
                data[data.len() / 2..].to_vec(),
            ],
        };
        // Write the working WAV before encoding the selected export format.
        encode_file(&audio, &wav_path, ExportFormat::Wav, WavBitDepth::F32, 320)?;
        match fmt {
            ExportFormat::Wav => {
                let _ = event_tx.send(JobEvent::StemDone {
                    job_id,
                    stem: stem_name.into(),
                    path: wav_path.display().to_string(),
                });
            }
            other => {
                let final_path = match other {
                    ExportFormat::Flac => out_dir.join(format!("{base}_({stem_name}).flac")),
                    ExportFormat::Mp3 => out_dir.join(format!("{base}_({stem_name}).mp3")),
                    ExportFormat::Wav => unreachable!(),
                };
                encode_file(
                    &audio,
                    &final_path,
                    other,
                    WavBitDepth::F32,
                    request.mp3_bitrate,
                )?;
                std::fs::remove_file(&wav_path).ok();
                let _ = event_tx.send(JobEvent::StemDone {
                    job_id,
                    stem: stem_name.into(),
                    path: final_path.display().to_string(),
                });
            }
        }
    }

    let _ = event_tx.send(JobEvent::Progress {
        job_id,
        stage: "done".into(),
        fraction: 1.0,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
