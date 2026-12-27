<div align="center">

<img src="frontend/public/uvrstem-logo.jpg" alt="UVR Stem logo" width="180" />

# UVR Stem

### Local audio separation, with a Rust engine and a desktop workflow.

[![CI](https://github.com/marrionesa/uvrstem/actions/workflows/ci-release.yml/badge.svg)](https://github.com/marrionesa/uvrstem/actions/workflows/ci-release.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-16cbd6.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/engine-Rust-9b87f5.svg)](https://www.rust-lang.org/)
[![Desktop: Tauri](https://img.shields.io/badge/desktop-Tauri-16cbd6.svg)](https://tauri.app/)

[Features](#features) · [Screenshots](#screenshots) · [Get started](#get-started) · [Models](#models) · [Development](#development) · [Current scope](#roadmap-and-scope)

</div>

---

UVR Stem is an open-source desktop application for separating audio into vocal and instrumental stems. It combines a React and TypeScript interface with a Tauri desktop shell and a native Rust processing pipeline powered by ONNX Runtime.

The project is under active development. The capabilities below describe what is implemented today; see [Roadmap and scope](#roadmap-and-scope) for current limits.

## Screenshots

<div align="center">

**Separation workspace**

<img src="docs/images/uvr-stem-separation-current.png" alt="Current UVR Stem separation workspace with model, workflow, and output controls" width="640" />

**Model manager**

<img src="docs/images/uvr-stem-model-manager-current.png" alt="Current UVR Stem model manager with compatibility and validation details" width="640" />

**Settings and diagnostics**

<img src="docs/images/uvr-stem-settings-current.png" alt="Current UVR Stem settings, provider status, and diagnostic report" width="640" />

**About and documentation**

<img src="docs/images/uvr-stem-about-current.png" alt="Current UVR Stem About screen and documentation links" width="640" />

</div>

## Features

- **Local processing:** audio stays on your machine while it is being separated.
- **Multiple inference backends:** run supported MDX-Net, MDX23C/MDXC, and Demucs ONNX models with the CPU execution provider. Model-family support is subject to the documented tensor and parameter requirements.
- **Model downloads:** browse and download the curated model catalog, with expected-size checks and local SHA-256 identification. Local ONNX models and checkpoints can be imported; checkpoints need conversion before inference.
- **Common audio formats:** decode supported input formats and export stems as WAV, FLAC, or MP3.
- **Audio preview:** inspect decoded input/output waveforms, play local files, and process a preview capped at 30 seconds.
- **Useful controls:** select segment size, overlap, output format, and vocal or instrumental output options.
- **Processing workflows:** run supported secondary refinement stages. The Rust pipeline also provides weighted audio and spectral ensemble primitives; the desktop app does not yet expose a general ensemble interface.
- **Audio tools:** the Rust/Tauri backend implements denoising, de-reverb, time stretch, pitch shift, normalization, and batch format conversion. The current Audio Tools screen does not expose these operations, and batch conversion has no dedicated screen.
- **Job management:** FIFO, bounded-concurrency processing with pending, running, completed, failed, and cancelled states.
- **System visibility:** view CPU, memory, and inference-provider information.
- **Resource guidance:** see model/audio/STFT/inference/output estimates and warnings for constrained memory budgets.
- **Troubleshooting:** copy a privacy-conscious diagnostic report with OS, provider, model, and recent error details.

## Get started

### Download

Visit [GitHub Releases](https://github.com/marrionesa/uvrstem/releases) for available public desktop builds. The current release workflow builds Linux and Windows bundles; it does not build macOS bundles.

### Run from source

#### Requirements

- Rust stable and Cargo
- Node.js 20 or newer with npm
- Tauri CLI: `cargo install tauri-cli --locked`
- Platform-specific Tauri build dependencies (see [Build instructions](docs/BUILDING.md))

On Linux, the desktop build needs GTK 3, WebKitGTK 4.1, ALSA development libraries, `pkg-config`, and a C/C++ toolchain. Windows also needs the MSVC C++ toolchain and WebView2.

#### Development mode

```bash
git clone https://github.com/marrionesa/uvrstem.git
cd uvrstem
npm ci --prefix frontend
cargo tauri dev
```

#### Build

```bash
npm run build --prefix frontend
cargo tauri build
```

Platform bundles must be built and checked on their target platforms. See [Build instructions](docs/BUILDING.md) for details.

## Models

The model manager downloads the curated MDX-Net ONNX catalog directly into the application data directory. Model weights are not stored in this repository. Imported ONNX files can be selected locally, but are runnable only when UVR Stem has a matching model parameter entry.

Review model publisher terms before using or redistributing model files. See [Models and compatibility](docs/MODELS.md) for the current catalog and runtime requirements.

## Roadmap and scope

The separation engine supports MDX-Net, MDX23C/MDXC, and Demucs ONNX paths through ONNX Runtime and the CPU execution provider. This does not mean every model file in those families is compatible: check model metadata and validation status in [Models and compatibility](docs/MODELS.md). CUDA may be available in builds configured with the relevant feature and runtime libraries; it is not guaranteed by default.

Audio processing includes secondary refinement workflows, weighted audio/spectral ensemble primitives, denoising, de-reverb, time stretch, pitch shift, normalization, and backend batch conversion. The Audio Tools screen does not yet expose all of these operations, and batch conversion has no dedicated UI. VR inference, vocal splitting, arbitrary model chaining, broad per-model quality guarantees, and macOS release bundles are not currently supported. See [Development notes](docs/DEVELOPMENT.md) for implementation and validation limits.

## Development

The workspace is organized into a desktop frontend, a Tauri integration layer, and focused Rust libraries:

| Area | Responsibility |
| --- | --- |
| `frontend/` | React, TypeScript, and Vite interface |
| `src-tauri/` | Desktop integration, commands, and application state |
| `crates/uvr-stem-audio` | Audio decoding, resampling, and export |
| `crates/uvr-stem-dsp` | STFT/ISTFT and window functions |
| `crates/uvr-stem-inference` | MDX, MDX23C/MDXC, and Demucs ONNX sessions and provider detection |
| `crates/uvr-stem-models` | Model catalog, downloads, and metadata |
| `crates/uvr-stem-pipeline` | MDX inference and processing jobs |
| `crates/uvr-stem-core`, `uvr-stem-formats` | Shared types, errors, and output naming |
| `website-uvrstem/` | Download landing page and embedded shared frontend preview |

Useful checks before submitting a change:

```bash
cargo check --workspace
cargo test --workspace
npm run build --prefix frontend
git diff --check
```

GitHub Actions runs CI on pushes and pull requests. Desktop releases currently target Linux and Windows; macOS bundles are not included. Publishing the Rust libraries to crates.io is a separate, manual workflow. See [Contributing](CONTRIBUTING.md) and [Development notes](docs/DEVELOPMENT.md).

## Documentation

- [Build instructions](docs/BUILDING.md)
- [Release process](docs/RELEASE.md)
- [MDX23C / MDXC support](docs/MDX23C.md)
- [Model catalog and compatibility](docs/MODELS.md)
- [Development notes and known limits](docs/DEVELOPMENT.md)
- [Third-party notices](docs/THIRD_PARTY_NOTICES.md)
- [Security policy](SECURITY.md)

## Contributing

Bug reports, ideas, and pull requests are welcome. Please include clear steps to reproduce bugs and describe the audio format, model, and platform involved when relevant. Read [Contributing](CONTRIBUTING.md) before opening a pull request.

## License

UVR Stem source code is licensed under the [MIT License](LICENSE). Third-party dependencies and model files may have separate terms; see [Third-party notices](docs/THIRD_PARTY_NOTICES.md).

<div align="center">

Made by [Mario R · @marrionesa](https://github.com/marrionesa)

</div>
