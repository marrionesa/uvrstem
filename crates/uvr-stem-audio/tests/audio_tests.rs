//! Tests for the audio engine: roundtrips, resampler, decoder/encoder.

use uvr_stem_audio::decode::DecodedAudio;
use uvr_stem_audio::encode::{encode_file, ExportFormat, WavBitDepth};
use uvr_stem_audio::resample::resample_stereo;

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
fn test_mono_to_stereo() {
    let a = sine(1, 0.5, 44100, 220.0);
    let s = a.to_stereo().unwrap();
    assert_eq!(s.num_channels(), 2);
    assert_eq!(s.channels[0], s.channels[1]);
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
    assert!(peak > 10000 && peak <= 32767);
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
