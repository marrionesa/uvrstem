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
    pub size_bytes: u64,
    pub primary_stem: &'static str,
    pub description: &'static str,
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

const CATALOG: [DownloadableModel; 11] = [
    DownloadableModel {
        id: "uvr-mdx-voc-ft",
        display_name: "UVR-MDX-NET-Voc_FT",
        arch: ModelArch::Mdx,
        size_bytes: 0,
        primary_stem: "Vocals",
        description: "Separación de voz, compatible con el motor MDX de UVR Stem.",
        dim_f: 3072,
        dim_t: 256,
        n_fft: 8192,
        compensate: 1.035,
    },
    DownloadableModel {
        id: "uvr-mdx-inst-hq-3",
        display_name: "UVR-MDX-NET-Inst_HQ_3",
        arch: ModelArch::Mdx,
        size_bytes: 0,
        primary_stem: "Instrumental",
        description: "Separación instrumental, compatible con el motor MDX de UVR Stem.",
        dim_f: 2048,
        dim_t: 256,
        n_fft: 8192,
        compensate: 1.035,
    },
    DownloadableModel {
        id: "mdx-inst-hq-1",
        display_name: "UVR-MDX-NET-Inst_HQ_1",
        arch: ModelArch::Mdx,
        size_bytes: 0,
        primary_stem: "Instrumental",
        description: "Instrumental de alta calidad · MDX-Net.",
        dim_f: 3072,
        dim_t: 256,
        n_fft: 6144,
        compensate: 1.035,
    },
    DownloadableModel {
        id: "mdx-inst-hq-2",
        display_name: "UVR-MDX-NET-Inst_HQ_2",
        arch: ModelArch::Mdx,
        size_bytes: 0,
        primary_stem: "Instrumental",
        description: "Instrumental de alta calidad · MDX-Net.",
        dim_f: 3072,
        dim_t: 256,
        n_fft: 6144,
        compensate: 1.035,
    },
    DownloadableModel {
        id: "mdx-inst-1",
        display_name: "UVR-MDX-NET-Inst_1",
        arch: ModelArch::Mdx,
        size_bytes: 0,
        primary_stem: "Instrumental",
        description: "Separación instrumental · MDX-Net.",
        dim_f: 3072,
        dim_t: 256,
        n_fft: 7680,
        compensate: 1.035,
    },
    DownloadableModel {
        id: "mdx-inst-2",
        display_name: "UVR-MDX-NET-Inst_2",
        arch: ModelArch::Mdx,
        size_bytes: 0,
        primary_stem: "Instrumental",
        description: "Separación instrumental · MDX-Net.",
        dim_f: 3072,
        dim_t: 256,
        n_fft: 7680,
        compensate: 1.035,
    },
    DownloadableModel {
        id: "mdx-inst-3",
        display_name: "UVR-MDX-NET-Inst_3",
        arch: ModelArch::Mdx,
        size_bytes: 0,
        primary_stem: "Instrumental",
        description: "Separación instrumental · MDX-Net.",
        dim_f: 3072,
        dim_t: 256,
        n_fft: 7680,
        compensate: 1.035,
    },
    DownloadableModel {
        id: "mdx-main",
        display_name: "UVR_MDXNET_Main",
        arch: ModelArch::Mdx,
        size_bytes: 0,
        primary_stem: "Vocals",
        description: "Separación vocal general · MDX-Net.",
        dim_f: 2048,
        dim_t: 256,
        n_fft: 6144,
        compensate: 1.035,
    },
    DownloadableModel {
        id: "mdx-net-1",
        display_name: "UVR_MDXNET_1_9703",
        arch: ModelArch::Mdx,
        size_bytes: 0,
        primary_stem: "Vocals",
        description: "Separación vocal · MDX-Net.",
        dim_f: 2048,
        dim_t: 256,
        n_fft: 6144,
        compensate: 1.035,
    },
    DownloadableModel {
        id: "mdx-net-2",
        display_name: "UVR_MDXNET_2_9682",
        arch: ModelArch::Mdx,
        size_bytes: 0,
        primary_stem: "Vocals",
        description: "Separación vocal · MDX-Net.",
        dim_f: 2048,
        dim_t: 256,
        n_fft: 6144,
        compensate: 1.035,
    },
    DownloadableModel {
        id: "mdx-karaoke",
        display_name: "UVR_MDXNET_KARA",
        arch: ModelArch::Mdx,
        size_bytes: 0,
        primary_stem: "Instrumental",
        description: "Aislamiento de instrumental tipo karaoke · MDX-Net.",
        dim_f: 2048,
        dim_t: 256,
        n_fft: 6144,
        compensate: 1.035,
    },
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
