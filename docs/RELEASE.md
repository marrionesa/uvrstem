# Release process

## v0.1.2 preparation

The current release workflow accepts a tag only when these versions match:

- `[workspace.package].version` in the root `Cargo.toml`;
- `version` in `src-tauri/tauri.conf.json`;
- `version` in `frontend/package.json`.

The current source version is 0.1.1. For v0.1.2, update all three values to `0.1.2` in one release-preparation PR targeting `dev`. Keep `Cargo.lock` consistent with the workspace package version (`cargo check --workspace` will update/check lockfile state as needed). Update release-facing documentation and changelog notes in the same PR. Do not create the `v0.1.2` tag until the version change has landed in `main`.

## Before merging the release preparation

Run the same core checks locally:

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
npm ci --prefix frontend
npm run build --prefix frontend
git diff --check
```

CI downloads a temporary MDX-Net model fixture and runs the full workspace tests. Local model-based integration tests may return early if that model is not present. Review the CI run before merging.

## Publish desktop bundles

After the release-preparation PR has merged to `dev`, merge the validated `dev` branch into `main` through a PR. Confirm the release commit on `main` contains version `0.1.2`, then create and push the tag:

```sh
git switch main
git pull --ff-only origin main
git tag -a v0.1.2 -m "UVR Stem v0.1.2"
git push origin v0.1.2
```

Pushing the tag runs `.github/workflows/ci-release.yml`. Its checks must pass before the release job builds Linux x64 (`.deb`, AppImage) and Windows x64 (NSIS installer). The workflow creates a **draft** GitHub Release. Inspect the attached artifacts, install and launch them on their target platforms, review the release notes, and publish the draft manually after validation. macOS bundles are not built by the current workflow.

Do not use the workflow's manual `release_tag` input for the normal release path: it attaches bundles to an already existing tag and does not replace the version/tag validation required for a release.

## v0.1.2 highlights to include in release notes

- Expanded model and inference support: MDX23C/MDXC and the supported four-stem Demucs ONNX contract, plus model compatibility inspection and improved catalog/download integrity metadata.
- Improved separation workflow: bounded job scheduling, resource estimates, streamed waveform previews, cancellation handling, secondary refinement, and Results Studio mixdown/alignment.
- New audio processing capabilities: denoise, de-reverb, time stretch, pitch shift, normalization, and backend batch conversion.
- Accessibility, diagnostics, About screen, and contributor documentation updates.
- Batch conversion now refuses collisions with input files or outputs already produced in the same batch.

State the model/platform validation limits from [Models and compatibility](MODELS.md) and [Development notes](DEVELOPMENT.md); do not imply every catalog model or platform bundle has been runtime validated.
