//! Audio export: WAV (hound), FLAC (flacenc), and MP3 (mp3lame-encoder).

use uvr_stem_core::{Error, Result};

use crate::decode::DecodedAudio;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Wav,
    Flac,
    Mp3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WavBitDepth {
    U16,
    I24,
    F32,
}

impl ExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Wav => "wav",
            Self::Flac => "flac",
            Self::Mp3 => "mp3",
        }
    }

    pub fn from_str_ext(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "wav" => Some(Self::Wav),
            "flac" => Some(Self::Flac),
            "mp3" => Some(Self::Mp3),
            _ => None,
        }
    }
}

/// Encode planar f32 audio to a file.
pub fn encode_file(
    audio: &DecodedAudio,
    path: &std::path::Path,
    format: ExportFormat,
    wav_bit_depth: WavBitDepth,
    mp3_bitrate: u32,
) -> Result<()> {
    match format {
        ExportFormat::Wav => encode_wav(audio, path, wav_bit_depth),
        ExportFormat::Flac => encode_flac(audio, path),
        ExportFormat::Mp3 => encode_mp3(audio, path, mp3_bitrate),
    }
}

fn clamp(s: f32) -> f64 {
    s.clamp(-1.0, 1.0) as f64
}

fn encode_wav(audio: &DecodedAudio, path: &std::path::Path, depth: WavBitDepth) -> Result<()> {
    let (bits, sample_format) = match depth {
        WavBitDepth::U16 => (16u16, hound::SampleFormat::Int),
        WavBitDepth::I24 => (24u16, hound::SampleFormat::Int),
        WavBitDepth::F32 => (32u16, hound::SampleFormat::Float),
    };
    let spec = hound::WavSpec {
        channels: audio.num_channels() as u16,
        sample_rate: audio.sample_rate,
        bits_per_sample: bits,
        sample_format,
    };
    let mut w = hound::WavWriter::create(path, spec)
        .map_err(|e| Error::Encode(format!("wav create: {e}")))?;
    let frames = audio.num_frames();
    let ch = audio.num_channels();
    for i in 0..frames {
        for c in 0..ch {
            let s = audio.channels[c][i];
            let res = match depth {
                WavBitDepth::F32 => w.write_sample(s),
                WavBitDepth::U16 => w.write_sample((clamp(s) * 32767.0).round() as i16),
                WavBitDepth::I24 => w.write_sample((clamp(s) * 8388607.0).round() as i32),
            };
            res.map_err(|e| Error::Encode(format!("wav write: {e}")))?;
        }
    }
    w.finalize()
        .map_err(|e| Error::Encode(format!("wav finalize: {e}")))?;
    Ok(())
}

/// Interleaved stereo i16 buffer (used by FLAC 16-bit and MP3 paths).
fn to_interleaved_i16(audio: &DecodedAudio) -> Result<(Vec<i16>, usize)> {
    let ch = audio.num_channels();
    if ch > 2 {
        return Err(Error::Encode(format!(
            "FLAC/MP3 export supports mono/stereo, got {ch} channels"
        )));
    }
    let frames = audio.num_frames();
    let mut out = Vec::with_capacity(frames * ch);
    if ch == 1 {
        for i in 0..frames {
            out.push((clamp(audio.channels[0][i]) * 32767.0).round() as i16);
        }
        Ok((out, 1))
    } else {
        for i in 0..frames {
            for c in 0..2 {
                out.push((clamp(audio.channels[c][i]) * 32767.0).round() as i16);
            }
        }
        Ok((out, 2))
    }
}

fn encode_flac(audio: &DecodedAudio, path: &std::path::Path) -> Result<()> {
    use flacenc::component::BitRepr;
    use flacenc::error::Verify;
    use flacenc::{bitsink::ByteSink, source::MemSource};

    let (samples_i16, channels) = to_interleaved_i16(audio)?;
    let samples_i32: Vec<i32> = samples_i16.iter().map(|&s| s as i32).collect();

    let src = MemSource::from_samples(&samples_i32, channels, 16, audio.sample_rate as usize);
    let config = flacenc::config::Encoder::default();
    let verified = config
        .into_verified()
        .map_err(|(_, e)| Error::Encode(format!("flac config: {e}")))?;
    let stream = flacenc::encode_with_fixed_block_size(
        &verified,
        src,
        flacenc::constant::DEFAULT_BLOCK_SIZE,
    )
    .map_err(|e| Error::Encode(format!("flac encode: {e}")))?;

    let mut sink = ByteSink::with_capacity(stream.count_bits());
    stream
        .write(&mut sink)
        .map_err(|e| Error::Encode(format!("flac serialize: {e}")))?;
    std::fs::write(path, sink.as_slice()).map_err(|e| Error::Encode(format!("flac write: {e}")))?;
    Ok(())
}

fn bitrate_variant(b: u32) -> mp3lame_encoder::Bitrate {
    match b {
        8 => mp3lame_encoder::Bitrate::Kbps8,
        16 => mp3lame_encoder::Bitrate::Kbps16,
        24 => mp3lame_encoder::Bitrate::Kbps24,
        32 => mp3lame_encoder::Bitrate::Kbps32,
        40 => mp3lame_encoder::Bitrate::Kbps40,
        48 => mp3lame_encoder::Bitrate::Kbps48,
        64 => mp3lame_encoder::Bitrate::Kbps64,
        80 => mp3lame_encoder::Bitrate::Kbps80,
        96 => mp3lame_encoder::Bitrate::Kbps96,
        112 => mp3lame_encoder::Bitrate::Kbps112,
        128 => mp3lame_encoder::Bitrate::Kbps128,
        160 => mp3lame_encoder::Bitrate::Kbps160,
        192 => mp3lame_encoder::Bitrate::Kbps192,
        224 => mp3lame_encoder::Bitrate::Kbps224,
        256 => mp3lame_encoder::Bitrate::Kbps256,
        _ => mp3lame_encoder::Bitrate::Kbps320,
    }
}

fn encode_mp3(audio: &DecodedAudio, path: &std::path::Path, bitrate: u32) -> Result<()> {
    use mp3lame_encoder::{Builder, DualPcm, FlushNoGap, MonoPcm};

    let ch = audio.num_channels();
    if ch > 2 {
        return Err(Error::Encode(format!(
            "MP3 export supports mono/stereo, got {ch} channels"
        )));
    }
    let frames = audio.num_frames();
    let mut builder =
        Builder::new().ok_or_else(|| Error::Encode("mp3 builder init failed".to_string()))?;
    builder
        .set_num_channels(ch as u8)
        .map_err(|e| Error::Encode(format!("mp3 channels: {e}")))?;
    builder
        .set_sample_rate(audio.sample_rate)
        .map_err(|e| Error::Encode(format!("mp3 sample rate: {e}")))?;
    builder
        .set_brate(bitrate_variant(bitrate))
        .map_err(|e| Error::Encode(format!("mp3 bitrate: {e}")))?;
    builder
        .set_quality(mp3lame_encoder::Quality::Best)
        .map_err(|e| Error::Encode(format!("mp3 quality: {e}")))?;
    let mut encoder = builder
        .build()
        .map_err(|e| Error::Encode(format!("mp3 build: {e}")))?;

    let mut out: Vec<u8> = Vec::new();
    if ch == 1 {
        let mono: Vec<f32> = (0..frames)
            .map(|i| audio.channels[0][i].clamp(-1.0, 1.0))
            .collect();
        out.reserve(mp3lame_encoder::max_required_buffer_size(frames));
        let written = encoder
            .encode_to_vec(MonoPcm(&mono), &mut out)
            .map_err(|e| Error::Encode(format!("mp3 encode: {e}")))?;
        let _ = written;
        encoder
            .flush_to_vec::<FlushNoGap>(&mut out)
            .map_err(|e| Error::Encode(format!("mp3 flush: {e}")))?;
    } else {
        let left: Vec<f32> = (0..frames)
            .map(|i| audio.channels[0][i].clamp(-1.0, 1.0))
            .collect();
        let right: Vec<f32> = (0..frames)
            .map(|i| audio.channels[1][i].clamp(-1.0, 1.0))
            .collect();
        out.reserve(mp3lame_encoder::max_required_buffer_size(frames));
        encoder
            .encode_to_vec(
                DualPcm {
                    left: &left,
                    right: &right,
                },
                &mut out,
            )
            .map_err(|e| Error::Encode(format!("mp3 encode: {e}")))?;
        encoder
            .flush_to_vec::<FlushNoGap>(&mut out)
            .map_err(|e| Error::Encode(format!("mp3 flush: {e}")))?;
    }
    std::fs::write(path, out).map_err(|e| Error::Encode(format!("mp3 write: {e}")))?;
    Ok(())
}
