//! Downloads a small, curated set of MDX models supported by the native pipeline.

use crate::catalog::{ModelArch, ModelCatalog, ModelEntry, ModelStatus};
use serde::Serialize;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use uvr_stem_core::{Error, Result};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelArtifactKind {
    SingleFile,
    ExternalData,
    Checkpoint,
}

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
    pub provenance: &'static str,
    pub parameter_compatible: bool,
    pub runtime_tested: bool,
    pub quality_evaluated: bool,
    pub artifact_kind: ModelArtifactKind,
    pub required_files: &'static [&'static str],
    pub requires_conversion: bool,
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
        provenance: UPSTREAM_RELEASE,
        parameter_compatible: true,
        runtime_tested,
        quality_evaluated: false,
        artifact_kind: ModelArtifactKind::SingleFile,
        required_files: &[],
        requires_conversion: false,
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

const MAX_DOWNLOAD_ATTEMPTS: usize = 3;

fn download_to_partial(
    url: &str,
    partial: &Path,
    expected_size: u64,
    model_id: &str,
    progress: &impl Fn(ModelDownloadProgress),
) -> Result<u64> {
    let mut downloaded = std::fs::metadata(partial)
        .map(|meta| meta.len())
        .unwrap_or(0);

    for attempt in 1..=MAX_DOWNLOAD_ATTEMPTS {
        let mut request = ureq::get(url);
        if downloaded > 0 {
            request = request.set("Range", &format!("bytes={downloaded}-"));
        }
        let response = match request.call() {
            Ok(response) => response,
            Err(_error) if attempt < MAX_DOWNLOAD_ATTEMPTS => continue,
            Err(error) => {
                return Err(Error::Model(format!(
                    "download request failed after {MAX_DOWNLOAD_ATTEMPTS} attempts: {error}"
                )))
            }
        };

        let resumed = downloaded > 0 && response.status() == 206;
        if downloaded > 0 && !resumed {
            downloaded = 0;
        }
        let total = response
            .header("Content-Range")
            .and_then(|value| value.rsplit('/').next())
            .and_then(|value| value.parse::<u64>().ok())
            .or_else(|| {
                response
                    .header("Content-Length")
                    .and_then(|value| value.parse::<u64>().ok())
                    .map(|value| value + downloaded)
            });
        if let Some(size) = total {
            verify_expected_size(expected_size, size, "upstream")?;
        }
        let mut file = if resumed {
            let mut file = std::fs::OpenOptions::new().append(true).open(partial)?;
            file.seek(SeekFrom::End(0))?;
            file
        } else {
            std::fs::File::create(partial)?
        };
        progress(ModelDownloadProgress {
            model_id: model_id.into(),
            downloaded_bytes: downloaded,
            total_bytes: total,
        });
        let mut reader = response.into_reader();
        let mut buf = [0u8; 256 * 1024];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    file.write_all(&buf[..n])?;
                    downloaded += n as u64;
                    progress(ModelDownloadProgress {
                        model_id: model_id.into(),
                        downloaded_bytes: downloaded,
                        total_bytes: total,
                    });
                }
                Err(_error) if attempt < MAX_DOWNLOAD_ATTEMPTS => {
                    file.sync_all()?;
                    break;
                }
                Err(error) => {
                    return Err(Error::Model(format!(
                        "download read failed after {MAX_DOWNLOAD_ATTEMPTS} attempts: {error}"
                    )))
                }
            }
        }
        file.sync_all()?;
        if downloaded == expected_size {
            return Ok(downloaded);
        }
    }
    Err(Error::Model(format!(
        "download incomplete: expected {expected_size} bytes, received {downloaded}"
    )))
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
    let downloaded = download_to_partial(
        url,
        &partial,
        model.expected_size_bytes,
        model_id,
        &progress,
    )?;
    if let Err(error) = verify_expected_size(model.expected_size_bytes, downloaded, "downloaded") {
        return Err(error);
    }
    if downloaded < 1024 * 1024 {
        return Err(Error::Model(
            "downloaded file is too small to be a valid ONNX model".into(),
        ));
    }
    let sha256 = match crate::manifest::hash_file(&partial) {
        Ok(hash) => hash,
        Err(error) => {
            return Err(error);
        }
    };
    if let Err(error) = verify_trusted_sha256(model.trusted_sha256, &sha256) {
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
        sha256: Some(sha256.clone()),
        trusted_sha256: model.trusted_sha256.map(str::to_owned),
        size_bytes: downloaded,
        primary_stem: model.primary_stem.into(),
        compatible_cpu: true,
        compatible_gpu: true,
        status: ModelStatus::Ready,
        integrity: crate::manifest::IntegrityStatus::Unverified,
        catalog_version: Some(1),
        validation: crate::catalog::ModelValidation::NotValidated,
        validation_message: None,
        stem_capabilities: vec!["Vocals".into(), "Instrumental".into()],
        notes: format!("catalog_id:{model_id}"),
    };
    let manifest = crate::manifest::ModelManifest {
        id: entry.id.clone(),
        display_name: entry.display_name.clone(),
        architecture: entry.arch.as_str().into(),
        file: target.to_string_lossy().into_owned(),
        sha256: sha256.clone(),
        trusted_sha256: model.trusted_sha256.map(str::to_owned),
        size_bytes: downloaded,
        source: model.provenance.into(),
        added_at: chrono_like_timestamp(),
        provenance: crate::manifest::Provenance::Downloaded { url: url.into() },
        catalog_version: Some(1),
    };
    if let Err(error) =
        crate::manifest::write_manifest(&target.with_extension("manifest.json"), &manifest)
    {
        let _ = std::fs::remove_file(&target);
        return Err(error);
    }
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

fn chrono_like_timestamp() -> String {
    // Keep the manifest deterministic and dependency-free while recording that
    // it was generated by this catalog version.
    "catalog-v1".into()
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
