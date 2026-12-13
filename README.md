<div align="center">

<img src="frontend/public/uvrstem-logo.jpg" alt="UVR Stem logo" width="180" />

# UVR Stem

### Local audio separation, with a Rust engine and a desktop workflow.

[![CI](https://github.com/marrionesa/uvrstem/actions/workflows/ci-release.yml/badge.svg)](https://github.com/marrionesa/uvrstem/actions/workflows/ci-release.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-16cbd6.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/engine-Rust-9b87f5.svg)](https://www.rust-lang.org/)
[![Desktop: Tauri](https://img.shields.io/badge/desktop-Tauri-16cbd6.svg)](https://tauri.app/)

[Features](#features) · [Screenshots](#screenshots) · [Get started](#get-started) · [Models](#models) · [Development](#development) · [Roadmap](docs/ROADMAP.md) · [Roadmap and scope](#roadmap-and-scope)

</div>

---

UVR Stem is an open-source desktop application for separating audio into vocal and instrumental stems. It combines a React and TypeScript interface with a Tauri desktop shell and a native Rust processing pipeline powered by ONNX Runtime.

The project is under active development. The capabilities below describe what is implemented today; see [Roadmap and scope](#roadmap-and-scope) for current limits.

## Screenshots

<div align="center">

**Separation workspace**

<img src="docs/images/uvr-stem-options.png" alt="UVR Stem separation workspace with audio format options" width="640" />

**Model manager**

<img src="docs/images/uvr-stem-models.png" alt="UVR Stem model manager with downloadable models" width="640" />

**Audio tools**

<img src="docs/images/uvr-stem-tools.png" alt="UVR Stem audio tools and current implementation status" width="640" />

</div>

## Features

- **Local processing:** audio stays on your machine while it is being separated.
- **MDX-Net inference:** run supported MDX-Net ONNX models with the CPU execution provider.
- **Model downloads:** browse and download the curated model catalog in the app, with file integrity checks; local ONNX models can also be imported.
- **Common audio formats:** decode supported input formats and export stems as WAV, FLAC, or MP3.
- **Audio preview:** inspect decoded input/output waveforms, play local files, and process a preview capped at 30 seconds.
- **Useful controls:** select segment size, overlap, output format, and vocal or instrumental output options.
- **Job management:** monitor processing and cancel jobs between audio chunks.
- **System visibility:** view CPU, memory, and inference-provider information.
- **Resource guidance:** see an estimated spectral-buffer memory footprint and warnings for large segments.
- **Troubleshooting:** copy a privacy-conscious diagnostic report with OS, provider, model, and recent error details.

## Get started

### Download

Visit [GitHub Releases](https://github.com/marrionesa/uvrstem/releases) for available public desktop builds. Linux and Windows are currently supported release targets; macOS builds are planned for a later release.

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

The current separation engine supports MDX-Net models through ONNX Runtime and the CPU execution provider. CUDA may be available in builds configured with the relevant feature and runtime libraries; it is not guaranteed by default.

The following are **not implemented yet**: VR, MDX23C/MDXC, Demucs, chained models, ensembles, denoising, de-reverb, vocal splitting, and standalone batch format conversion. The Audio Tools screen reports planned work separately from available features.

## Development

The workspace is organized into a desktop frontend, a Tauri integration layer, and focused Rust libraries:

| Area | Responsibility |
| --- | --- |
| `frontend/` | React, TypeScript, and Vite interface |
| `src-tauri/` | Desktop integration, commands, and application state |
| `crates/uvr-stem-audio` | Audio decoding, resampling, and export |
| `crates/uvr-stem-dsp` | STFT/ISTFT and window functions |
| `crates/uvr-stem-inference` | ONNX Runtime sessions and provider detection |
| `crates/uvr-stem-models` | Model catalog, downloads, and metadata |
| `crates/uvr-stem-pipeline` | MDX inference and processing jobs |
| `crates/uvr-stem-core`, `uvr-stem-formats` | Shared types, errors, and output naming |

Useful checks before submitting a change:

```bash
cargo check --workspace
cargo test --workspace
npm run build --prefix frontend
git diff --check
```

GitHub Actions runs CI on pushes and pull requests. Desktop releases currently target Linux and Windows; macOS builds are planned for a later release. Publishing the Rust libraries to crates.io is a separate, manual workflow. See [Contributing](CONTRIBUTING.md), [Development notes](docs/DEVELOPMENT.md), and the [roadmap](docs/ROADMAP.md).

## Documentation

- [Build instructions](docs/BUILDING.md)
- [Roadmap](docs/ROADMAP.md)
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
