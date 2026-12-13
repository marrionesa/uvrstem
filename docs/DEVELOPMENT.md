# Development Notes

## Architecture

```text
React / TypeScript UI
        │ Tauri commands and events
Tauri desktop application
        │ model catalog, parameters, job state
Rust processing pipeline
        ├── decode and resample
        ├── STFT and ONNX inference
        ├── overlap-add and stem generation
        └── audio export
```

The frontend owns presentation and submits commands. Rust crates own audio, DSP, model handling, inference, and job processing. A job decodes audio, converts it to stereo at 44.1 kHz, processes chunks with one MDX-Net ONNX model, then exports the primary stem and `mix - source` as the complementary stem. Progress and output events return through Tauri; cancellation is checked between chunks.

## What is implemented

- Local MDX-Net ONNX processing using curated parameter entries.
- Audio decoding/resampling and WAV, FLAC, MP3 export.
- Model catalog, import/removal, SHA-256 metadata, and curated downloads.
- Job progress, history, and cancellation between chunks.
- Decoded input/output waveforms and local playback through Tauri's scoped asset protocol.
- Separation previews capped at 30 seconds, using the same model and processing options as full jobs.
- CPU and memory information; CPU/CUDA provider reporting.
- A model-specific spectral-buffer memory estimate and large-segment warning.
- Copyable diagnostics with OS/provider/model metadata and redacted local paths.

VR, MDX23C/MDXC, Demucs, ensembles, chained models, denoising, de-reverb, vocal splitting, and standalone batch conversion are not implemented. Zero overlap can expose Hann reconstruction nulls; FLAC currently uses 16-bit output. Windows bundles and CUDA runtime have not been validated.

## Checks

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
npm run build --prefix frontend
git diff --check
```

The test suite covers audio decode/encode/downmix/resampling, DSP window and STFT/ISTFT behavior, output naming, MDX packing, and identity-predictor reconstruction. Two ONNX integration tests use `models/downloaded/UVR-MDX-NET-Voc_FT.onnx`; if that optional file is absent, they return early. A successful build alone does not establish runtime model compatibility or audio quality. There is no committed reference corpus or automated SI-SDR benchmark.

The default CPU execution provider is tested by the ONNX integration tests when the optional model file is available. CUDA is only reported as available when the build includes the `cuda` feature and its runtime library is detected; GPU inference has not been validated across supported platforms. The UI's memory estimate covers six packed spectral tensors only, not decoded audio, model weights, or ONNX Runtime allocations. A segment size of 256 remains the recommended default for systems with limited RAM.

When changing audible behavior, record what changed and how it was validated. Keep this page aligned with actual source behavior; do not describe catalog presence as per-model validation.
