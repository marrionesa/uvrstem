# Third-Party Notices — UVR Stem

This is a high-level package inventory, not a generated complete license report. Package versions are resolved in `Cargo.lock`, `frontend/package-lock.json`, and `website-uvrstem/package-lock.json`; verify each package's current license and include required notices before distributing a binary.

## Rust components

| Component | Use |
|---|---|
| Tauri, tauri-build, tauri-plugin-dialog, tauri-plugin-opener | Desktop shell, native dialogs, and opening URLs |
| Symphonia | Audio decoding |
| Rubato | Resampling |
| ndarray, rustfft, realfft | Tensor data and transforms |
| hound, flacenc, mp3lame-encoder | WAV, FLAC, and MP3 output |
| ort / ONNX Runtime | Model inference |
| ureq, sha2, hex | Model download and digest metadata |
| sysinfo | CPU and memory information |
| serde, serde_json, thiserror, anyhow, crossbeam-channel, tracing | Application data, errors, jobs, and logs |

MP3 encoding includes LAME components. Review the applicable license and distribution requirements for the exact locked versions and packaging method.

## Frontend components

The desktop frontend uses React, React DOM, Zustand, Vite, TypeScript, Tailwind CSS, and Tauri JavaScript packages. The landing page also uses React, Vite, TypeScript, and Lucide React icons. Check their licenses from the resolved lockfiles before release.

## Model files

Model weights are separate assets and are not covered by the application source license. Review the terms supplied by each publisher before using or redistributing a model or bundle containing one.
