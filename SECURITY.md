# Security Policy — UVR Stem

## Reporting a vulnerability

Please do not publish exploitable details in a public issue. Contact the maintainer, Mario R (`@marrionesa`), through the contact information on the [project repository](https://github.com/marrionesa/uvrstem). If the repository is not yet available, use a private contact channel already known to the maintainer.

## Application behavior and data

- Audio processing runs locally. The app does not upload selected audio or generated stems and does not include telemetry or automatic updates.
- The model manager makes network requests to download its curated model catalog. These downloads are stored locally; model publisher terms and source availability apply.
- The footer can open the project repository in the operating system's default browser.
- The app invokes ONNX Runtime on model files. Only use model files from sources you trust. Imported files are hashed for catalog metadata; a hash is an integrity identifier, not proof that a model is safe.
- File selection is handled by native dialogs. Model files and audio are not included in the repository by default.

## Supported configurations

The documented desktop targets are Linux and Windows. Linux is the currently exercised development environment; Windows build instructions are available but the Windows path has not been validated in this workspace. See [Build instructions](docs/BUILDING.md) and [Development notes](docs/DEVELOPMENT.md).

## Dependencies

Rust and npm dependencies are pinned by the committed lockfiles. Review dependency updates and regenerate third-party license and vulnerability reports before distributing binaries. See [Third-party notices](docs/THIRD_PARTY_NOTICES.md).
