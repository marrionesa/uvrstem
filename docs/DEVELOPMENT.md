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

The frontend owns presentation and submits commands. Rust crates own audio, DSP, model handling, inference, and job processing. A fixed-worker scheduler owns FIFO execution and concurrency. Jobs reserve estimated memory before a worker starts, process a supported MDX-Net, MDX23C/MDXC, or Demucs ONNX model, and report independent progress and state. Progress and output events return through Tauri. Cancellation is propagated through decoding, model loading, chunk inference, and export; a currently running ONNX call may finish before subsequent chunks are skipped.

## What is implemented

- Local MDX-Net ONNX processing using curated parameter entries.
- MDX23C/MDXC ONNX inference using the documented packed-subband tensor contract.
- Demucs ONNX waveform inference for the supported four-stem output contract.
- Audio decoding/resampling and WAV, FLAC, MP3 export.
- Model catalog, import/removal, local SHA-256 metadata, expected-size-checked curated downloads, and model compatibility inspection.
- A bounded FIFO scheduler with queued, running, completed, failed, and cancelled states.
- Per-job cancellation and graceful shutdown of scheduler workers.
- Resource-aware scheduling based on model size, decoded audio, spectral tensors, inference/output buffers, and temporary buffers.
- Configurable provider requests and CPU fallback for CUDA initialization failures.
- Decoded input/output waveforms and local playback through Tauri's scoped asset protocol.
- Separation previews capped at 30 seconds, using the same model and processing options as full jobs.
- Secondary processing stages and workflow validation for compatible refinement operations.
- Weighted audio and spectral ensemble primitives in the pipeline.
- Native processing commands for denoising, de-reverb, time stretch, pitch shift, normalization, and batch audio conversion.
- CPU and memory information; CPU/CUDA provider reporting.
- A model-specific spectral-buffer memory estimate and large-segment warning.
- Copyable diagnostics with OS/provider/model metadata and redacted local paths.

The Audio Tools screen is still a status-oriented interface: it does not expose the backend batch-conversion command or all implemented effects. The workflow UI supports a constrained secondary refinement path; arbitrary user-authored model chains are not exposed. Ensemble operations exist in the pipeline but are not a general ensemble UI. VR inference and vocal splitting are not implemented. Zero overlap can expose Hann reconstruction nulls; FLAC currently uses 16-bit output. Windows bundles and CUDA runtime have not been validated.

## Checks

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
npm run build --prefix frontend
git diff --check
```

The test suite covers audio decode/encode/downmix/resampling, batch conversion collision behavior, DSP window and STFT/ISTFT behavior, output naming, MDX/MDX23C packing and reconstruction, workflow validation, resource estimation, memory-budget rejection, and cancellation state reporting. CI downloads `models/downloaded/UVR-MDX-NET-Voc_FT.onnx` temporarily for MDX runtime checks. Optional MDX23C and Demucs reference fixtures are not committed and their fixture-dependent checks return early when the files are absent. A successful build alone does not establish runtime compatibility for every model or audio quality. There is no committed reference corpus or automated SI-SDR benchmark.

The default CPU execution provider is tested by the ONNX integration tests when the optional model file is available. CUDA is only reported as available when the build includes the `cuda` feature and its runtime library is detected; GPU inference has not been validated across supported platforms. Memory figures are estimates, not measured allocations: they include model weights, decoded/resampled audio, STFT and inference tensors, output data, and temporary buffers, but they do not claim exact ONNX Runtime or allocator usage. A segment size of 256 remains the recommended default for systems with limited RAM.

The scheduler defaults to one concurrent job. Set `UVR_STEM_MAX_CONCURRENT_JOBS` to a positive integer to change concurrency. Set `UVR_STEM_MEMORY_BUDGET_BYTES` to an integer byte limit to override the default 75-percent available-memory budget. The UI reports the scheduler's configured budget, running jobs, reserved estimate, and provider fallback state.

When changing audible behavior, record what changed and how it was validated. Keep this page aligned with actual source behavior; do not describe catalog presence as per-model validation. For the release checklist and version/tag flow, see [Release process](RELEASE.md).
