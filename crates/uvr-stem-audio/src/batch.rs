//! Standalone batch conversion, independent from separation jobs.

use crate::{decode_file, encode_file, ExportFormat, WavBitDepth};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use uvr_stem_core::{Error, Result};

#[derive(Debug, Clone, serde::Serialize)]
pub struct BatchItemResult {
    pub input: PathBuf,
    pub output: Option<PathBuf>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct BatchConversionResult {
    pub items: Vec<BatchItemResult>,
    pub cancelled: bool,
}

/// Convert each file independently. One bad input does not discard successful
/// outputs; cancellation is checked between files and during the batch loop.
/// An item fails if its output would replace one of the inputs, or an output
/// already written by this batch. Other existing files are replaced.
pub fn convert_batch(
    inputs: &[PathBuf],
    output_dir: &Path,
    format: ExportFormat,
    mp3_bitrate: u32,
    cancelled: &Arc<AtomicBool>,
) -> Result<BatchConversionResult> {
    if inputs.is_empty() {
        return Err(Error::Decode(
            "batch conversion requires at least one input".into(),
        ));
    }
    std::fs::create_dir_all(output_dir)
        .map_err(|e| Error::Encode(format!("create batch output directory: {e}")))?;
    // Canonical paths also match other spellings of the same file.
    let sources: HashSet<PathBuf> = inputs
        .iter()
        .filter_map(|input| input.canonicalize().ok())
        .collect();
    let mut written = HashSet::new();
    let mut items = Vec::with_capacity(inputs.len());
    for input in inputs {
        if cancelled.load(Ordering::Relaxed) {
            return Ok(BatchConversionResult {
                items,
                cancelled: true,
            });
        }
        let result = (|| {
            let stem = input
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or_else(|| Error::Decode("input has no valid filename".into()))?;
            let output = output_dir.join(format!("{stem}.{}", format.extension()));
            if let Ok(existing) = output.canonicalize() {
                if sources.contains(&existing) {
                    return Err(Error::Encode(format!(
                        "output would overwrite an input file: {}",
                        output.display()
                    )));
                }
                if written.contains(&existing) {
                    return Err(Error::Encode(format!(
                        "this batch already wrote {}",
                        output.display()
                    )));
                }
            }
            let audio = decode_file(input)?;
            let temporary = output.with_extension(format!("{}.part", format.extension()));
            encode_file(&audio, &temporary, format, WavBitDepth::F32, mp3_bitrate)?;
            std::fs::rename(&temporary, &output)
                .map_err(|e| Error::Encode(format!("install batch output: {e}")))?;
            if let Ok(saved) = output.canonicalize() {
                written.insert(saved);
            }
            Ok::<_, uvr_stem_core::Error>(output)
        })();
        match result {
            Ok(output) => items.push(BatchItemResult {
                input: input.clone(),
                output: Some(output),
                error: None,
            }),
            Err(error) => items.push(BatchItemResult {
                input: input.clone(),
                output: None,
                error: Some(error.to_string()),
            }),
        }
    }
    Ok(BatchConversionResult {
        items,
        cancelled: false,
    })
}
