//! Tests for the audio engine: roundtrips, resampler, decoder/encoder.

use std::path::{Path, PathBuf};
use std::sync::{atomic::AtomicBool, Arc};

use uvr_stem_audio::decode::{decode_file, DecodedAudio};
use uvr_stem_audio::encode::{encode_file, ExportFormat, WavBitDepth};
use uvr_stem_audio::resample::resample_stereo;
use uvr_stem_audio::{convert_batch, BatchItemResult};

fn sine(channels: usize, seconds: f32, sr: u32, freq: f32) -> DecodedAudio {
    let n = (seconds * sr as f32) as usize;
    let channels_vec: Vec<Vec<f32>> = (0..channels)
        .map(|c| {
            (0..n)
                .map(|i| {
                    let t = i as f32 / sr as f32;
                    (2.0 * std::f32::consts::PI * freq * t + c as f32 * 0.1).sin() * 0.5
                })
                .collect()
        })
        .collect();
    DecodedAudio {
        sample_rate: sr,
        channels: channels_vec,
    }
}

#[test]
fn test_stereo_from_interleaved_roundtrip() {
    let a = sine(2, 1.0, 44100, 440.0);
    let inter = a.to_interleaved();
    let b = DecodedAudio::from_interleaved(&inter, 2, 44100).unwrap();
    assert_eq!(b.num_frames(), a.num_frames());
    assert_eq!(b.num_channels(), 2);
    for i in 0..a.num_frames() {
        assert!((a.channels[0][i] - b.channels[0][i]).abs() < 1e-6);
        assert!((a.channels[1][i] - b.channels[1][i]).abs() < 1e-6);
    }
}

#[test]
fn test_from_interleaved_rejects_zero_channels() {
    assert!(DecodedAudio::from_interleaved(&[0.1, 0.2], 0, 44100).is_err());
}

#[test]
fn test_from_interleaved_rejects_non_divisible_buffer() {
    assert!(DecodedAudio::from_interleaved(&[0.1, 0.2, 0.3], 2, 44100).is_err());
}

#[test]
fn test_from_interleaved_accepts_empty_buffer() {
    let audio = DecodedAudio::from_interleaved(&[], 2, 44100).unwrap();
    assert_eq!(audio.num_channels(), 2);
    assert_eq!(audio.num_frames(), 0);
}

#[test]
fn test_mono_to_stereo() {
    let a = sine(1, 0.5, 44100, 220.0);
    let s = a.to_stereo().unwrap();
    assert_eq!(s.num_channels(), 2);
    assert_eq!(s.channels[0], s.channels[1]);
}

#[test]
fn waveform_peaks_represent_decoded_samples_across_channels() {
    let audio = DecodedAudio {
        sample_rate: 4,
        channels: vec![vec![0.1, 0.2, 0.3, 0.4], vec![0.8, 0.1, 0.2, 0.9]],
    };

    let peaks = uvr_stem_audio::decode::waveform_peaks(&audio, 2).unwrap();

    assert_eq!(peaks, vec![0.8, 0.9]);
}

#[test]
fn waveform_peaks_reject_empty_requests() {
    let audio = sine(1, 0.1, 44100, 220.0);
    assert!(uvr_stem_audio::decode::waveform_peaks(&audio, 0).is_err());
}

#[test]
fn waveform_peaks_can_be_generated_from_a_decoded_audio_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("waveform.wav");
    let input = sine(2, 0.2, 44100, 440.0);
    encode_file(&input, &path, ExportFormat::Wav, WavBitDepth::F32, 320).unwrap();

    let decoded = uvr_stem_audio::decode_file(&path).unwrap();
    let peaks = uvr_stem_audio::decode::waveform_peaks(&decoded, 32).unwrap();

    assert_eq!(peaks.len(), 32);
    assert!(peaks.iter().all(|peak| peak.is_finite()));
    assert!(peaks.iter().copied().fold(0.0f32, f32::max) > 0.45);
}

#[test]
fn streamed_waveform_keeps_peak_count_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("streamed.wav");
    let input = sine(2, 1.0, 44100, 440.0);
    encode_file(&input, &path, ExportFormat::Wav, WavBitDepth::F32, 320).unwrap();

    let waveform = uvr_stem_audio::waveform_peaks_from_file(&path, 10_000).unwrap();
    assert!(waveform.peaks.len() <= 4096);
    assert_eq!(waveform.sample_rate, 44100);
    assert_eq!(waveform.frames, 44100);
    assert!(waveform.peaks.iter().all(|peak| peak.is_finite()));
}

#[test]
fn test_wav_roundtrip_16bit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t16.wav");
    let a = sine(2, 0.3, 44100, 440.0);
    encode_file(&a, &path, ExportFormat::Wav, WavBitDepth::U16, 320).unwrap();

    let mut reader = hound::WavReader::open(&path).unwrap();
    let spec = reader.spec();
    assert_eq!(spec.channels, 2);
    assert_eq!(spec.sample_rate, 44100);
    assert_eq!(spec.bits_per_sample, 16);
    let samples: Vec<i16> = reader.samples::<i16>().map(|s| s.unwrap()).collect();
    assert_eq!(samples.len(), a.num_frames() * 2);
    // Peak sanity: signal was 0.5 amplitude → ~16384
    let peak = samples.iter().map(|s| s.abs()).max().unwrap();
    assert!(peak > 10000);
}

#[test]
fn test_wav_roundtrip_f32() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t32.wav");
    let a = sine(2, 0.3, 44100, 440.0);
    encode_file(&a, &path, ExportFormat::Wav, WavBitDepth::F32, 320).unwrap();

    let mut reader = hound::WavReader::open(&path).unwrap();
    let spec = reader.spec();
    assert_eq!(spec.sample_format, hound::SampleFormat::Float);
    let samples: Vec<f32> = reader.samples::<f32>().map(|s| s.unwrap()).collect();
    // Compare first 1000 samples
    for i in 0..1000.min(samples.len() / 2) {
        assert!((a.channels[0][i] - samples[i * 2]).abs() < 1e-6);
    }
}

#[test]
fn test_resample_identity_when_same_rate() {
    let a = sine(2, 0.2, 44100, 440.0);
    let b = resample_stereo(&a, 44100).unwrap();
    assert_eq!(b.sample_rate, 44100);
    assert_eq!(b.num_frames(), a.num_frames());
}

#[test]
fn test_resample_44100_to_48000() {
    let a = sine(2, 1.0, 44100, 440.0);
    let b = resample_stereo(&a, 48000).unwrap();
    assert_eq!(b.sample_rate, 48000);
    let expected = ((a.num_frames() as u64) * 48000 + 44099) / 44100;
    assert_eq!(b.num_frames() as u64, expected);
    // 440 Hz stays 440 Hz: count zero crossings over 0.5s
    let ch = &b.channels[0];
    let half = ch.len() / 2;
    let crossings: i32 = ch[..half]
        .windows(2)
        .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
        .count() as i32;
    // 0.5s at 440Hz → ~220 crossings; allow tolerance
    assert!((crossings - 220).abs() <= 4, "crossings={crossings}");
}

fn convert_to_wav(inputs: &[PathBuf], output_dir: &Path) -> Vec<BatchItemResult> {
    let cancelled = Arc::new(AtomicBool::new(false));
    convert_batch(inputs, output_dir, ExportFormat::Wav, 320, &cancelled)
        .unwrap()
        .items
}

fn write_wav(path: &Path, seconds: f32) {
    let audio = sine(1, seconds, 44100, 440.0);
    encode_file(&audio, path, ExportFormat::Wav, WavBitDepth::U16, 320).unwrap();
}

#[test]
fn test_batch_conversion_does_not_overwrite_its_input() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("song.wav");
    write_wav(&input, 0.1);
    let original = std::fs::read(&input).unwrap();

    let items = convert_to_wav(std::slice::from_ref(&input), dir.path());

    assert!(items[0].error.is_some());
    assert!(items[0].output.is_none());
    assert_eq!(std::fs::read(&input).unwrap(), original);
}

#[test]
fn test_batch_conversion_does_not_overwrite_a_later_input() {
    let dir = tempfile::tempdir().unwrap();
    let mp3 = dir.path().join("song.mp3");
    let wav = dir.path().join("song.wav");
    let audio = sine(1, 0.2, 44100, 440.0);
    encode_file(&audio, &mp3, ExportFormat::Mp3, WavBitDepth::U16, 320).unwrap();
    write_wav(&wav, 0.1);
    let original = std::fs::read(&wav).unwrap();

    let items = convert_to_wav(&[mp3, wav.clone()], dir.path());

    assert!(items.iter().all(|item| item.error.is_some()));
    assert_eq!(std::fs::read(&wav).unwrap(), original);
}

#[test]
fn test_batch_conversion_keeps_the_first_of_two_inputs_with_the_same_name() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("a").join("song.wav");
    let second = dir.path().join("b").join("song.wav");
    for (path, seconds) in [(&first, 0.1), (&second, 0.2)] {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        write_wav(path, seconds);
    }

    let items = convert_to_wav(&[first, second], &dir.path().join("out"));

    let output = items[0].output.as_ref().unwrap();
    assert_eq!(decode_file(output).unwrap().num_frames(), 4410);
    assert!(items[1].error.is_some());
}

#[test]
fn test_batch_conversion_can_be_run_again() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("song.wav");
    write_wav(&input, 0.1);
    let output_dir = dir.path().join("out");

    for _ in 0..2 {
        let items = convert_to_wav(std::slice::from_ref(&input), &output_dir);
        assert_eq!(items[0].output, Some(output_dir.join("song.wav")));
    }
}
