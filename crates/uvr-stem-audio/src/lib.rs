//! Native audio engine: decoding, encoding, resampling, buffer types.

pub mod analysis;
pub mod batch;
pub mod decode;
pub mod effects;
pub mod encode;
pub mod resample;

pub use analysis::{analyze, normalize_loudness, AudioMetrics};
pub use batch::{convert_batch, BatchConversionResult, BatchItemResult};
pub use decode::{decode_file, waveform_peaks_from_file, DecodedAudio, StreamedWaveform};
pub use effects::{denoise, dereverb};
pub use encode::{encode_file, ExportFormat, WavBitDepth};
pub use resample::{pitch_shift, resample_stereo, time_stretch};

/// Mix aligned stem files without modifying the originals.
pub fn mixdown_files(
    paths: &[std::path::PathBuf],
    gains: &[f32],
    output: &std::path::Path,
) -> uvr_stem_core::Result<()> {
    use crate::encode::{encode_file, ExportFormat, WavBitDepth};
    if paths.is_empty() || paths.len() != gains.len() {
        return Err(uvr_stem_core::Error::Decode(
            "mixdown requires one gain per stem".into(),
        ));
    }
    let decoded: Vec<_> = paths
        .iter()
        .map(|path| decode_file(path))
        .collect::<uvr_stem_core::Result<_>>()?;
    let first = &decoded[0];
    if first.num_channels() == 0 || first.num_frames() == 0 {
        return Err(uvr_stem_core::Error::Decode("mixdown stem is empty".into()));
    }
    if decoded.iter().any(|audio| {
        audio.sample_rate != first.sample_rate
            || audio.num_channels() != first.num_channels()
            || audio.num_frames() != first.num_frames()
    }) {
        return Err(uvr_stem_core::Error::Decode(
            "stems must have matching sample rate, channels, and duration".into(),
        ));
    }
    let mut channels = vec![vec![0.0f32; first.num_frames()]; first.num_channels()];
    for (audio, gain) in decoded.iter().zip(gains) {
        for (channel, samples) in audio.channels.iter().enumerate() {
            for (frame, sample) in samples.iter().enumerate() {
                channels[channel][frame] += sample * gain;
            }
        }
    }
    let mixed = DecodedAudio {
        sample_rate: first.sample_rate,
        channels,
    };
    let temporary = output.with_extension("wav.part");
    encode_file(&mixed, &temporary, ExportFormat::Wav, WavBitDepth::F32, 320)?;
    std::fs::rename(&temporary, output)
        .map_err(|e| uvr_stem_core::Error::Encode(format!("mixdown install: {e}")))
}

/// Mix stems that share a format but may have different durations or start
/// offsets. Positive offsets delay a stem; negative offsets trim its beginning.
/// The originals are never modified and the output is written atomically.
pub fn mixdown_files_aligned(
    paths: &[std::path::PathBuf],
    gains: &[f32],
    offsets_frames: &[i64],
    output: &std::path::Path,
) -> uvr_stem_core::Result<()> {
    use crate::encode::{encode_file, ExportFormat, WavBitDepth};
    if paths.is_empty() || paths.len() != gains.len() || paths.len() != offsets_frames.len() {
        return Err(uvr_stem_core::Error::Decode(
            "aligned mixdown requires one gain and offset per stem".into(),
        ));
    }
    let decoded: Vec<_> = paths
        .iter()
        .map(|path| decode_file(path))
        .collect::<uvr_stem_core::Result<_>>()?;
    let first = &decoded[0];
    if first.num_channels() == 0 || first.num_frames() == 0 || first.sample_rate == 0 {
        return Err(uvr_stem_core::Error::Decode(
            "aligned mixdown stem is empty".into(),
        ));
    }
    if decoded.iter().any(|audio| {
        audio.sample_rate != first.sample_rate || audio.num_channels() != first.num_channels()
    }) {
        return Err(uvr_stem_core::Error::Decode(
            "aligned stems must have matching sample rate and channels".into(),
        ));
    }
    let output_frames = decoded
        .iter()
        .zip(offsets_frames)
        .map(|(audio, offset)| (*offset).max(0) as usize + audio.num_frames())
        .max()
        .unwrap_or(0);
    let mut channels = vec![vec![0.0f32; output_frames]; first.num_channels()];
    for ((audio, gain), offset) in decoded.iter().zip(gains).zip(offsets_frames) {
        let source_start = (*offset).min(0).unsigned_abs() as usize;
        let destination_start = (*offset).max(0) as usize;
        for (channel, samples) in audio.channels.iter().enumerate() {
            for (source_frame, sample) in samples.iter().enumerate().skip(source_start) {
                let destination = destination_start + source_frame - source_start;
                if destination < output_frames {
                    channels[channel][destination] += sample * gain;
                }
            }
        }
    }
    let mixed = DecodedAudio {
        sample_rate: first.sample_rate,
        channels,
    };
    let temporary = output.with_extension("wav.part");
    encode_file(&mixed, &temporary, ExportFormat::Wav, WavBitDepth::F32, 320)?;
    std::fs::rename(&temporary, output)
        .map_err(|e| uvr_stem_core::Error::Encode(format!("aligned mixdown install: {e}")))
}
