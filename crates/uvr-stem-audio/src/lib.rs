//! Native audio engine: decoding, encoding, resampling, buffer types.

pub mod decode;
pub mod encode;
pub mod resample;

pub use decode::{decode_file, waveform_peaks_from_file, DecodedAudio, StreamedWaveform};
pub use encode::{encode_file, ExportFormat, WavBitDepth};
pub use resample::resample_stereo;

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
