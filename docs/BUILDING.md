# Building UVR Stem

## Prerequisites

- Rust stable and Cargo.
- Node.js 20+ and npm.
- Tauri CLI: `cargo install tauri-cli --locked`.

### Linux

Install GTK 3, WebKitGTK 4.1, ALSA development packages, and the Tauri build tools. On Ubuntu/Debian-family distributions:

```sh
sudo apt install build-essential curl file libasound2-dev \
  libayatana-appindicator3-dev libfuse2 libgtk-3-dev librsvg2-dev \
  libssl-dev libwebkit2gtk-4.1-dev libxdo-dev patchelf pkg-config wget
```

### Windows

Use Windows 10/11 x64, the Rust MSVC toolchain, Visual Studio Build Tools with the C++ workload, and the Microsoft Edge WebView2 Runtime. Check the [Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/#windows) if a native dependency is missing. This path has not yet been validated on Windows in this workspace.

## Develop

From the repository root:

```sh
npm install --prefix frontend
cargo tauri dev
```

`cargo tauri dev` starts the configured Vite server and desktop app. A graphical session is required.

## Build and validate

```sh
npm run build --prefix frontend
cargo build -p uvr-stem-desktop
cargo check --workspace
cargo test --workspace
```

The ONNX integration checks require `models/downloaded/UVR-MDX-NET-Voc_FT.onnx`; without it, local runs skip those checks. CI downloads this upstream model temporarily, verifies its expected size, and runs the ONNX compatibility tests. Model weights are not added to the repository or release artifacts. See [Models and compatibility](MODELS.md) and [Development](DEVELOPMENT.md) for the catalog status and test coverage.

The Tauri config lists Linux deb/AppImage, Windows NSIS, and macOS DMG bundle targets. The current desktop release workflow builds Linux and Windows; macOS is planned for a later release. Create a local bundle with:

```sh
cargo tauri build
```

Build and installation of bundles must be validated on the target platform before treating them as supported. AppImage creation may need distribution-specific FUSE tooling. No build result is implied by these instructions.

## GitHub CI and release builds

`.github/workflows/ci-release.yml` runs formatting, Rust checks/tests, and a frontend build on pushes and pull requests. To build native release bundles for Linux and Windows, run **CI and desktop releases** manually from a version tag such as `v0.1.1`; when dispatching from a branch, enter the existing version tag in `release_tag`. The workflow creates or updates a public GitHub release containing the bundles. macOS builds are planned for a later release. The tag must match the versions in `src-tauri/tauri.conf.json`, the root Cargo workspace, and `frontend/package.json`.

Linux CI and release bundles use Ubuntu 24.04 because the prebuilt ONNX Runtime archive needs a newer C++ runtime than Ubuntu 22.04 provides. This may limit compatibility with older Linux distributions.
