# Models

## Download catalog

The model manager downloads 11 curated MDX-Net ONNX files:

- `UVR-MDX-NET-Voc_FT`
- `UVR-MDX-NET-Inst_HQ_1`, `UVR-MDX-NET-Inst_HQ_2`, `UVR-MDX-NET-Inst_HQ_3`
- `UVR-MDX-NET-Inst_1`, `UVR-MDX-NET-Inst_2`, `UVR-MDX-NET-Inst_3`
- `UVR_MDXNET_Main`, `UVR_MDXNET_1_9703`, `UVR_MDXNET_2_9682`, `UVR_MDXNET_KARA`

Downloads need internet access to the configured HTTPS host. The model manager displays download progress and stores model files in the Tauri application data directory. It records a SHA-256 digest, but does not compare the downloaded file with a pinned publisher checksum. A recorded hash identifies bytes; it does not prove a model is safe or compatible.

Review each model publisher's terms before use or redistribution. Model weights are not part of this repository's MIT source license.

## Compatibility

| File/family | Current support |
|---|---|
| Curated MDX-Net ONNX | Intended for the MDX pipeline when model graph and parameter metadata match. Validate each model individually. |
| Other MDX-Net ONNX | Import is available; it runs only if a matching parameter entry exists in `src-tauri/src/model_params.rs`. |
| `.pth`, MDX23C/MDXC, VR, Demucs | Can be cataloged in some cases, but conversion/inference is not implemented. |

Catalog status `ready` means the app permits selection; it does not certify graph compatibility or separation quality. Unknown parameter entries fail with an explicit error. The default build uses CPU; CUDA is optional and has not been validated here.

## Local model data

Model files and the model catalog live outside the repository in the operating system's Tauri application data directory. The Tauri application identifier changed with the product rebrand; older catalog data is not migrated automatically. Earlier files remain in their previous data folder, and models can be downloaded again in the app.
