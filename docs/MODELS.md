# Models

## Download catalog

The model manager downloads 11 curated MDX-Net ONNX files:

- `UVR-MDX-NET-Voc_FT`
- `UVR-MDX-NET-Inst_HQ_1`, `UVR-MDX-NET-Inst_HQ_2`, `UVR-MDX-NET-Inst_HQ_3`
- `UVR-MDX-NET-Inst_1`, `UVR-MDX-NET-Inst_2`, `UVR-MDX-NET-Inst_3`
- `UVR_MDXNET_Main`, `UVR_MDXNET_1_9703`, `UVR_MDXNET_2_9682`, `UVR_MDXNET_KARA`

Downloads need internet access to the configured HTTPS host. The model manager displays download progress and stores model files in the Tauri application data directory. It records a SHA-256 digest, but does not compare the downloaded file with a pinned publisher checksum. A recorded hash identifies bytes; it does not prove a model is safe or compatible.

The catalog records the upstream release, intended use, expected asset size, license information and usage notes for each model. Expected sizes come from the upstream GitHub release asset metadata and are checked against both the response length (when provided) and the completed download:

| Model | Intended use | Expected size |
|---|---|---:|
| `UVR-MDX-NET-Voc_FT` | Vocal separation | 66,762,490 bytes |
| `UVR-MDX-NET-Inst_HQ_3` | Instrumental separation | 66,759,214 bytes |
| `UVR-MDX-NET-Inst_HQ_1`, `UVR-MDX-NET-Inst_HQ_2` | High-quality instrumental separation | 66,759,214 bytes each |
| `UVR-MDX-NET-Inst_1`, `UVR-MDX-NET-Inst_2`, `UVR-MDX-NET-Inst_3` | Instrumental separation | 66,759,214 bytes each |
| `UVR_MDXNET_Main` | General vocal separation | 66,759,214 bytes |
| `UVR_MDXNET_1_9703`, `UVR_MDXNET_2_9682`, `UVR_MDXNET_KARA` | Vocal separation (first two); karaoke-style instrumental isolation (last) | 29,704,436 bytes each |

The upstream repository does not declare a license, and its release metadata does not publish trusted SHA-256 checksums for these assets. The app therefore identifies each local file with its computed SHA-256 and does not present that hash as publisher verification. Review the model creator's terms before use or redistribution; no rights are implied. Model weights are not part of this repository's MIT source license.

## Validation status

The model manager distinguishes these checks rather than treating `ready` as a quality claim:

- **Downloaded** means the model file is installed locally.
- **Parameter-compatible** means the catalog provides MDX parameters and the CI test confirms those parameters resolve for every downloadable model. This does not validate each ONNX graph.
- **Runtime-tested** is currently true only for `UVR-MDX-NET-Voc_FT`; CI downloads that upstream asset temporarily and runs the ONNX inference tests. Other models are not claimed to have passed runtime inference.
- **Quality-evaluated** is currently false for every catalog model; no separation-quality benchmark is claimed.

## Compatibility

| File/family | Current support |
|---|---|
| Curated MDX-Net ONNX | Intended for the MDX pipeline when model graph and parameter metadata match. Validate each model individually. |
| Other MDX-Net ONNX | Import is available; it runs only if a matching parameter entry exists in `src-tauri/src/model_params.rs`. |
| `.pth`, MDX23C/MDXC, VR, Demucs | Can be cataloged in some cases, but conversion/inference is not implemented. |

Catalog status `ready` means the app permits selection; it does not certify graph compatibility or separation quality. Unknown parameter entries fail with an explicit error. The default build uses CPU; CUDA is optional and has not been validated here.

## Local model data

Model files and the model catalog live outside the repository in the operating system's Tauri application data directory. The Tauri application identifier changed with the product rebrand; older catalog data is not migrated automatically. Earlier files remain in their previous data folder, and models can be downloaded again in the app.
