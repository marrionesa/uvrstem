//! Audio decoding via Symphonia into floating-point samples.

use uvr_stem_core::{Error, Result};

/// Decoded audio in planar f32 format: `channels[channel][sample]`, normalized to [-1.0, 1.0].
#[derive(Debug, Clone)]
pub struct DecodedAudio {
    pub sample_rate: u32,
    /// Planar storage: one contiguous buffer per channel.
    pub channels: Vec<Vec<f32>>,
}

impl DecodedAudio {
    pub fn num_channels(&self) -> usize {
        self.channels.len()
    }

    pub fn num_frames(&self) -> usize {
        self.channels.first().map_or(0, |c| c.len())
    }

    /// Interleave into [L R L R ...] layout (what most inference paths want).
    pub fn to_interleaved(&self) -> Vec<f32> {
        let frames = self.num_frames();
        let ch = self.num_channels();
        let mut out = Vec::with_capacity(frames * ch);
        for i in 0..frames {
            for c in 0..ch {
                out.push(self.channels[c][i]);
            }
        }
        out
    }

    /// Build from interleaved data (e.g. model output) with explicit channel count.
    pub fn from_interleaved(data: &[f32], channels: usize, sample_rate: u32) -> Result<Self> {
        if channels == 0 || data.len() % channels != 0 {
            return Err(Error::Decode(
                "interleaved data not divisible by channels".into(),
            ));
        }
        let frames = data.len() / channels;
        let mut out = vec![Vec::with_capacity(frames); channels];
        for (i, sample) in data.iter().enumerate() {
            out[i % channels].push(*sample);
        }
        Ok(Self {
            sample_rate,
            channels: out,
        })
    }

    /// Convert N channels to stereo using this pipeline's channel policy:
    /// mono duplicates to both ears; N>2 averages the extra channels into a stereo pair
    /// mono input is duplicated to both channels; multichannel audio is downmixed.
    pub fn to_stereo(&self) -> Result<Self> {
        match self.num_channels() {
            2 => Ok(self.clone()),
            1 => Ok(Self {
                sample_rate: self.sample_rate,
                channels: vec![self.channels[0].clone(), self.channels[0].clone()],
            }),
            n => {
                // Average all channels into mono, duplicate to stereo.
                let mut mono = vec![0.0f32; self.num_frames()];
                for ch in &self.channels {
                    for (i, s) in ch.iter().enumerate() {
                        mono[i] += s;
                    }
                }
                for s in mono.iter_mut() {
                    *s /= n as f32;
                }
                Ok(Self {
                    sample_rate: self.sample_rate,
                    channels: vec![mono.clone(), mono],
                })
            }
        }
    }
}

/// Decode any Symphonia-supported container/codec into planar f32.
pub fn decode_file(path: &std::path::Path) -> Result<DecodedAudio> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::DecoderOptions;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    let src = std::fs::File::open(path)
        .map_err(|e| Error::Decode(format!("cannot open {}: {e}", path.display())))?;
    let mss = MediaSourceStream::new(Box::new(src), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| Error::Decode(format!("probe failed: {e}")))?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != symphonia::core::codecs::CODEC_TYPE_NULL)
        .ok_or_else(|| Error::Decode("no audio track".into()))?
        .clone();

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| Error::Decode(format!("decoder init: {e}")))?;

    let sample_rate = track
        .codec_params
        .sample_rate
        .ok_or_else(|| Error::Decode("unknown sample rate".into()))?;

    let mut channels: Vec<Vec<f32>> = Vec::new();
    let mut ch_count: usize = 0;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(symphonia::core::errors::Error::IoError(ref e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break
            }
            Err(symphonia::core::errors::Error::ResetRequired) => {
                return Err(Error::Decode("stream reset required".into()))
            }
            Err(e) => return Err(Error::Decode(format!("packet error: {e}"))),
        };
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = *decoded.spec();
                let n_ch = spec.channels.count();
                let mut sbuf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
                sbuf.copy_interleaved_ref(decoded);
                let samples = sbuf.samples();
                if channels.is_empty() {
                    ch_count = n_ch;
                    channels = vec![Vec::new(); n_ch];
                }
                // De-interleave this packet.
                for (i, s) in samples.iter().enumerate() {
                    channels[i % ch_count].push(*s);
                }
            }
            Err(symphonia::core::errors::Error::DecodeError(_)) => continue, // skip bad packets
            Err(e) => return Err(Error::Decode(format!("decode error: {e}"))),
        }
    }

    if channels.is_empty() || channels[0].is_empty() {
        return Err(Error::Decode("no audio decoded".into()));
    }

    // All channels must have equal length (they do by construction).
    Ok(DecodedAudio {
        sample_rate,
        channels,
    })
}

/// Reduce decoded samples to peak amplitudes suitable for a waveform display.
pub fn waveform_peaks(audio: &DecodedAudio, bucket_count: usize) -> Result<Vec<f32>> {
    let frames = audio.num_frames();
    if bucket_count == 0 || frames == 0 || audio.channels.is_empty() {
        return Err(Error::Decode(
            "waveform requires audio samples and at least one bucket".into(),
        ));
    }
    if audio.channels.iter().any(|channel| channel.len() != frames) {
        return Err(Error::Decode(
            "audio channels have different frame counts".into(),
        ));
    }

    let count = bucket_count.min(frames).min(4096);
    let mut peaks = vec![0.0f32; count];
    for (bucket, peak) in peaks.iter_mut().enumerate() {
        let start = (bucket as u128 * frames as u128 / count as u128) as usize;
        let end = ((bucket + 1) as u128 * frames as u128 / count as u128) as usize;
        for channel in &audio.channels {
            for sample in &channel[start..end] {
                *peak = peak.max(sample.abs());
            }
        }
    }
    Ok(peaks)
}

#[derive(Debug, Clone)]
pub struct StreamedWaveform {
    pub sample_rate: u32,
    pub frames: u64,
    pub peaks: Vec<f32>,
}

/// Decode packets while retaining only bounded peak buckets.
pub fn waveform_peaks_from_file(
    path: &std::path::Path,
    bucket_count: usize,
) -> Result<StreamedWaveform> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::DecoderOptions;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    if bucket_count == 0 {
        return Err(Error::Decode(
            "waveform requires at least one bucket".into(),
        ));
    }
    let src = std::fs::File::open(path)
        .map_err(|e| Error::Decode(format!("cannot open {}: {e}", path.display())))?;
    let mss = MediaSourceStream::new(Box::new(src), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| Error::Decode(format!("probe failed: {e}")))?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|track| track.codec_params.codec != symphonia::core::codecs::CODEC_TYPE_NULL)
        .ok_or_else(|| Error::Decode("no audio track".into()))?
        .clone();
    let sample_rate = track
        .codec_params
        .sample_rate
        .ok_or_else(|| Error::Decode("unsupported audio: unknown sample rate".into()))?;
    let total_frames = track.codec_params.n_frames.ok_or_else(|| {
        Error::Decode(
            "unsupported audio: duration is unavailable for bounded waveform generation".into(),
        )
    })?;
    if total_frames == 0 {
        return Err(Error::Decode("audio track contains no frames".into()));
    }
    let count = (bucket_count as u64).min(total_frames).min(4096) as usize;
    let mut peaks = vec![0.0f32; count];
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| Error::Decode(format!("decoder init: {e}")))?;
    let mut frame_offset = 0u64;
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(symphonia::core::errors::Error::IoError(ref e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break
            }
            Err(symphonia::core::errors::Error::ResetRequired) => {
                return Err(Error::Decode("stream reset required".into()))
            }
            Err(e) => return Err(Error::Decode(format!("packet error: {e}"))),
        };
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = *decoded.spec();
                let channels = spec.channels.count();
                let mut samples = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
                samples.copy_interleaved_ref(decoded);
                for (index, sample) in samples.samples().iter().enumerate() {
                    let frame = frame_offset + (index / channels) as u64;
                    let bucket =
                        ((frame * count as u64) / total_frames).min(count as u64 - 1) as usize;
                    peaks[bucket] = peaks[bucket].max(sample.abs());
                }
                frame_offset += (samples.samples().len() / channels) as u64;
            }
            Err(symphonia::core::errors::Error::DecodeError(_)) => continue,
            Err(e) => return Err(Error::Decode(format!("decode error: {e}"))),
        }
    }
    Ok(StreamedWaveform {
        sample_rate,
        frames: frame_offset.min(total_frames),
        peaks,
    })
}
