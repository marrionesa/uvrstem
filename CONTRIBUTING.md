# Contributing to UVR Stem

## Before changing behavior

- Check [Development notes](docs/DEVELOPMENT.md) so the change matches the current engine capabilities and limitations.
- Keep DSP and inference code in the Rust crates. The React frontend should use the typed service layer and Tauri commands/events for native operations.
- Preserve honest UI status: do not present planned or placeholder behavior as available functionality.
- For audible algorithm changes, describe the change and the validation method in [Development notes](docs/DEVELOPMENT.md).

## Workspace structure

- `crates/uvr-stem-core`, `uvr-stem-audio`, `uvr-stem-dsp`, `uvr-stem-formats`, `uvr-stem-models`, `uvr-stem-inference`, and `uvr-stem-pipeline` contain native application logic.
- `src-tauri/` owns desktop integration, commands, model parameter lookup, and application state.
- `frontend/` contains the user interface.
- `website-uvrstem/` contains the download landing page. Its online preview embeds the shared `frontend/` build rather than copying the app UI.

Engine crates should not depend on Tauri. Add dependencies to the workspace manifest when they are shared across crates, and keep the relevant `Cargo.lock`, `frontend/package-lock.json`, and `website-uvrstem/package-lock.json` in sync with dependency changes.

## Verify changes

Run checks appropriate to the change. The project-wide commands are:

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
npm run build --prefix frontend
npm run build --prefix website-uvrstem
git diff --check
```

The ONNX integration checks require the optional local model asset; see [Development notes](docs/DEVELOPMENT.md). Record the commands actually run and their outcomes in the change description. Update the implementation and verification notes when project status changes.

## Models and generated files

Do not commit model weights, user audio, local environment files, or build outputs. Downloaded model files are stored outside the repository in the application data directory. Model catalog entries need accurate architecture parameters and a compatible runtime path before they can be described as runnable.

## Publishing Rust crates

The seven library crates have distinct `uvr-stem-*` package names, crates.io metadata, and versioned dependencies between workspace crates. Publish them individually, in dependency order: `uvr-stem-core` first; then `uvr-stem-audio`, `uvr-stem-dsp`, `uvr-stem-inference`, `uvr-stem-models`, and `uvr-stem-formats`; publish `uvr-stem-pipeline` after those dependencies. The Tauri executable is marked `publish = false`.

Publishing is handled by the manual GitHub Actions workflow `ci-crates`. Create and push a version tag matching the versions in the root workspace, `src-tauri/tauri.conf.json`, and `frontend/package.json` (for example, `v0.1.0`), then run **Actions → ci-crates → Run workflow** and select that tag. The workflow checks the tag and all package versions, verifies the Rust workspace and frontend, packages the crates, then publishes them in dependency order. If a run stops partway through, wait until any retry time reported by crates.io, then rerun the workflow; it skips package versions already present in the crates.io index and stops safely if it cannot verify their status.

Configure the repository secret `CARGO_REGISTRY_TOKEN` with a crates.io API token that has permission to publish these packages. The desktop executable remains `publish = false`. Crates.io names are first-come, first-served; a search result showing no match does not reserve a name, so verify availability immediately before the first publication.

## Releases and repository operations

GitHub Actions runs CI for pushes and pull requests. Public desktop release bundles currently target Linux and Windows; macOS is not included. A matching `v*` tag push runs the release workflow and creates a draft GitHub Release after checks pass. Keep the tag, `src-tauri/tauri.conf.json`, root workspace version, and frontend package version aligned. See the [release process](docs/RELEASE.md), review [Third-party notices](docs/THIRD_PARTY_NOTICES.md), and check model publisher terms before publishing a release.
