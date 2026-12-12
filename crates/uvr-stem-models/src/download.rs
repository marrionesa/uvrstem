//! Downloads a small, curated set of MDX models supported by the native pipeline.

use crate::catalog::{ModelArch, ModelCatalog, ModelEntry, ModelStatus};
use serde::Serialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use uvr_stem_core::{Error, Result};

#[derive(Debug, Clone, Serialize)]
pub struct DownloadableModel {
    pub id: &'static str,
    pub display_name: &'static str,
    pub arch: ModelArch,
    pub expected_size_bytes: u64,
    pub primary_stem: &'static str,
    pub intended_use: &'static str,
    pub source_url: &'static str,
    pub license: &'static str,
    pub usage_notes: &'static str,
    pub trusted_sha256: Option<&'static str>,
    pub parameter_compatible: bool,
    pub runtime_tested: bool,
    pub quality_evaluated: bool,
    pub dim_f: usize,
    pub dim_t: usize,
    pub n_fft: usize,
    pub compensate: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelDownloadProgress {
    pub model_id: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
}

const UPSTREAM_RELEASE: &str =
    "https://github.com/TRvlvr/model_repo/releases/tag/all_public_uvr_models";
const UPSTREAM_LICENSE: &str = "No license declared by the upstream repository.";
const UPSTREAM_USAGE_NOTES: &str =
    "Review the model creator's terms before use or redistribution; no rights are implied.";

fn verify_expected_size(expected: u64, actual: u64, source: &str) -> Result<()> {
    if expected != actual {
        return Err(Error::Model(format!(
            "{source} model size mismatch: expected {expected} bytes, received {actual}"
        )));
    }
    Ok(())
}

fn verify_trusted_sha256(expected: Option<&str>, actual: &str) -> Result<()> {
    if let Some(expected) = expected {
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(Error::Model("publisher SHA-256 mismatch".into()));
        }
    }
    Ok(())
}

const fn curated_model(
    id: &'static str,
    display_name: &'static str,
    expected_size_bytes: u64,
    primary_stem: &'static str,
    intended_use: &'static str,
    dim_f: usize,
    dim_t: usize,
    n_fft: usize,
    runtime_tested: bool,
) -> DownloadableModel {
    DownloadableModel {
        id,
        display_name,
        arch: ModelArch::Mdx,
        expected_size_bytes,
        primary_stem,
        intended_use,
        source_url: UPSTREAM_RELEASE,
        license: UPSTREAM_LICENSE,
        usage_notes: UPSTREAM_USAGE_NOTES,
        trusted_sha256: None,
        parameter_compatible: true,
        runtime_tested,
        quality_evaluated: false,
        dim_f,
        dim_t,
        n_fft,
        compensate: 1.035,
    }
}

const CATALOG: [DownloadableModel; 11] = [
    curated_model(
        "uvr-mdx-voc-ft",
        "UVR-MDX-NET-Voc_FT",
        66_762_490,
        "Vocals",
        "Vocal separation.",
        3072,
        256,
        8192,
        true,
    ),
    curated_model(
        "uvr-mdx-inst-hq-3",
        "UVR-MDX-NET-Inst_HQ_3",
        66_759_214,
        "Instrumental",
        "Instrumental separation.",
        2048,
        256,
        8192,
        false,
    ),
    curated_model(
        "mdx-inst-hq-1",
        "UVR-MDX-NET-Inst_HQ_1",
        66_759_214,
        "Instrumental",
        "High-quality instrumental separation.",
        3072,
        256,
        6144,
        false,
    ),
    curated_model(
        "mdx-inst-hq-2",
        "UVR-MDX-NET-Inst_HQ_2",
        66_759_214,
        "Instrumental",
        "High-quality instrumental separation.",
        3072,
        256,
        6144,
        false,
    ),
    curated_model(
        "mdx-inst-1",
        "UVR-MDX-NET-Inst_1",
        66_759_214,
        "Instrumental",
        "Instrumental separation.",
        3072,
        256,
        7680,
        false,
    ),
    curated_model(
        "mdx-inst-2",
        "UVR-MDX-NET-Inst_2",
        66_759_214,
        "Instrumental",
        "Instrumental separation.",
        3072,
        256,
        7680,
        false,
    ),
    curated_model(
        "mdx-inst-3",
        "UVR-MDX-NET-Inst_3",
        66_759_214,
        "Instrumental",
        "Instrumental separation.",
        3072,
        256,
        7680,
        false,
    ),
    curated_model(
        "mdx-main",
        "UVR_MDXNET_Main",
        66_759_214,
        "Vocals",
        "General vocal separation.",
        2048,
        256,
        6144,
        false,
    ),
    curated_model(
        "mdx-net-1",
        "UVR_MDXNET_1_9703",
        29_704_436,
        "Vocals",
        "Vocal separation.",
        2048,
        256,
        6144,
        false,
    ),
    curated_model(
        "mdx-net-2",
        "UVR_MDXNET_2_9682",
        29_704_436,
        "Vocals",
        "Vocal separation.",
        2048,
        256,
        6144,
        false,
    ),
    curated_model(
        "mdx-karaoke",
        "UVR_MDXNET_KARA",
        29_704_436,
        "Instrumental",
        "Karaoke-style instrumental isolation.",
        2048,
        256,
        6144,
        false,
    ),
];

fn url_for(id: &str) -> Option<&'static str> {
    match id {
        "uvr-mdx-voc-ft" => Some("https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/UVR-MDX-NET-Voc_FT.onnx"),
        "uvr-mdx-inst-hq-3" => Some("https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/UVR-MDX-NET-Inst_HQ_3.onnx"),
        "mdx-inst-hq-1" => Some("https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/UVR-MDX-NET-Inst_HQ_1.onnx"),
        "mdx-inst-hq-2" => Some("https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/UVR-MDX-NET-Inst_HQ_2.onnx"),
        "mdx-inst-1" => Some("https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/UVR-MDX-NET-Inst_1.onnx"),
        "mdx-inst-2" => Some("https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/UVR-MDX-NET-Inst_2.onnx"),
        "mdx-inst-3" => Some("https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/UVR-MDX-NET-Inst_3.onnx"),
        "mdx-main" => Some("https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/UVR_MDXNET_Main.onnx"),
        "mdx-net-1" => Some("https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/UVR_MDXNET_1_9703.onnx"),
        "mdx-net-2" => Some("https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/UVR_MDXNET_2_9682.onnx"),
        "mdx-karaoke" => Some("https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/UVR_MDXNET_KARA.onnx"),
        _ => None,
    }
}

pub fn list_downloadable() -> Vec<DownloadableModel> {
    CATALOG.to_vec()
}

pub fn download_model(
    model_id: &str,
    models_dir: &Path,
    catalog: &mut ModelCatalog,
    catalog_path: &Path,
    progress: impl Fn(ModelDownloadProgress),
) -> Result<ModelEntry> {
    let model = CATALOG
        .iter()
        .find(|m| m.id == model_id)
        .ok_or_else(|| Error::Model(format!("unknown downloadable model: {model_id}")))?;
    if let Some(existing) = catalog
        .models
        .iter()
        .find(|m| m.notes == format!("catalog_id:{model_id}") && m.file.exists())
    {
        let actual_size = std::fs::metadata(&existing.file)?.len();
        if let Err(error) =
            verify_expected_size(model.expected_size_bytes, actual_size, "installed")
        {
            return Err(Error::Model(format!(
                "{error}; remove it and download again"
            )));
        }
        if let Some(expected) = model.trusted_sha256 {
            let actual = crate::manifest::hash_file(&existing.file)?;
            verify_trusted_sha256(Some(expected), &actual)?;
        }
        return Ok(existing.clone());
    }
    std::fs::create_dir_all(models_dir)?;
    let target = models_dir.join(format!("{}.onnx", model.display_name));
    let partial = models_dir.join(format!("{}.onnx.part", model.display_name));
    let url = url_for(model_id).ok_or_else(|| Error::Model("download URL missing".into()))?;
    // Let the UI show that the request has started while the server is still
    // connecting or resolving the response headers.
    progress(ModelDownloadProgress {
        model_id: model_id.into(),
        downloaded_bytes: 0,
        total_bytes: None,
    });
    let response = ureq::get(url)
        .call()
        .map_err(|e| Error::Model(format!("download request failed: {e}")))?;
    let total = response
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok());
    if let Some(size) = total {
        if let Err(error) = verify_expected_size(model.expected_size_bytes, size, "upstream") {
            let _ = std::fs::remove_file(&partial);
            return Err(error);
        }
    }
    progress(ModelDownloadProgress {
        model_id: model_id.into(),
        downloaded_bytes: 0,
        total_bytes: total,
    });
    let download_result = (|| -> Result<u64> {
        let mut reader = response.into_reader();
        let mut file = std::fs::File::create(&partial)?;
        let mut buf = [0u8; 256 * 1024];
        let mut downloaded = 0u64;
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| Error::Model(format!("download read failed: {e}")))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
            downloaded += n as u64;
            progress(ModelDownloadProgress {
                model_id: model_id.into(),
                downloaded_bytes: downloaded,
                total_bytes: total,
            });
        }
        file.sync_all()?;
        Ok(downloaded)
    })();
    let downloaded = match download_result {
        Ok(bytes) => bytes,
        Err(error) => {
            let _ = std::fs::remove_file(&partial);
            return Err(error);
        }
    };
    if let Err(error) = verify_expected_size(model.expected_size_bytes, downloaded, "downloaded") {
        let _ = std::fs::remove_file(&partial);
        return Err(error);
    }
    if downloaded < 1024 * 1024 {
        let _ = std::fs::remove_file(&partial);
        return Err(Error::Model(
            "downloaded file is too small to be a valid ONNX model".into(),
        ));
    }
    let sha256 = match crate::manifest::hash_file(&partial) {
        Ok(hash) => hash,
        Err(error) => {
            let _ = std::fs::remove_file(&partial);
            return Err(error);
        }
    };
    if let Err(error) = verify_trusted_sha256(model.trusted_sha256, &sha256) {
        let _ = std::fs::remove_file(&partial);
        return Err(error);
    }
    if let Err(error) = std::fs::rename(&partial, &target) {
        let _ = std::fs::remove_file(&partial);
        return Err(error.into());
    }
    let entry = ModelEntry {
        id: sha256[..16].to_string(),
        display_name: model.display_name.into(),
        arch: model.arch,
        file: PathBuf::from(&target),
        sha256: Some(sha256),
        size_bytes: downloaded,
        primary_stem: model.primary_stem.into(),
        compatible_cpu: true,
        compatible_gpu: true,
        status: ModelStatus::Ready,
        notes: format!("catalog_id:{model_id}"),
    };
    if let Some(index) = catalog
        .models
        .iter()
        .position(|m| m.notes == format!("catalog_id:{model_id}"))
    {
        catalog.models[index] = entry.clone();
    } else {
        catalog.models.push(entry.clone());
    }
    if let Err(e) = catalog.save(catalog_path) {
        let _ = std::fs::remove_file(&target);
        return Err(e);
    }
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn curated_models_have_unique_ids_and_traceable_download_metadata() {
        let models = list_downloadable();
        assert_eq!(models.len(), CATALOG.len());
        let mut ids = HashSet::new();

        for model in models {
            assert!(ids.insert(model.id), "duplicate model id: {}", model.id);
            assert!(
                model.expected_size_bytes > 0,
                "missing expected size for {}",
                model.id
            );
            assert!(model.source_url.starts_with("https://"));
            assert!(url_for(model.id).is_some(), "missing URL for {}", model.id);
            assert!(!model.license.is_empty());
            assert!(!model.usage_notes.is_empty());
            assert!(!model.intended_use.is_empty());
            if let Some(checksum) = model.trusted_sha256 {
                assert_eq!(checksum.len(), 64, "invalid SHA-256 for {}", model.id);
                assert!(checksum.bytes().all(|byte| byte.is_ascii_hexdigit()));
            }
        }
    }

    #[test]
    fn expected_download_sizes_are_enforced() {
        assert!(verify_expected_size(100, 100, "downloaded").is_ok());
        assert!(verify_expected_size(100, 99, "downloaded").is_err());
    }

    #[test]
    fn publisher_checksum_is_optional_but_enforced_when_present() {
        assert!(verify_trusted_sha256(None, "local-digest").is_ok());
        assert!(verify_trusted_sha256(Some("trusted"), "trusted").is_ok());
        assert!(verify_trusted_sha256(Some("trusted"), "different").is_err());
    }
}
