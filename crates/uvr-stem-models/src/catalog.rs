//! Model catalog: persistent registry of models known to UVR Stem.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use uvr_stem_core::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelArch {
    Mdx,
    MdxC,
    Vr,
    Demucs,
}

impl ModelArch {
    pub fn as_str(&self) -> &'static str {
        match self {
            ModelArch::Mdx => "mdx",
            ModelArch::MdxC => "mdxc",
            ModelArch::Vr => "vr",
            ModelArch::Demucs => "demucs",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelEntry {
    pub id: String,
    pub display_name: String,
    pub arch: ModelArch,
    pub file: PathBuf,
    pub sha256: Option<String>,
    /// Publisher checksum, distinct from the locally computed checksum.
    #[serde(default)]
    pub trusted_sha256: Option<String>,
    pub size_bytes: u64,
    pub primary_stem: String,
    pub compatible_cpu: bool,
    pub compatible_gpu: bool,
    pub status: ModelStatus,
    #[serde(default)]
    pub integrity: crate::manifest::IntegrityStatus,
    #[serde(default)]
    pub catalog_version: Option<u32>,
    #[serde(default)]
    pub validation: ModelValidation,
    #[serde(default)]
    pub validation_message: Option<String>,
    #[serde(default)]
    pub stem_capabilities: Vec<String>,
    pub notes: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelValidation {
    NotValidated,
    Compatible,
    Incompatible,
}

impl Default for ModelValidation {
    fn default() -> Self {
        Self::NotValidated
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelStatus {
    Ready,
    NeedsConversion,
    Blocked,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ModelCatalog {
    pub models: Vec<ModelEntry>,
}

impl ModelCatalog {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path)?;
        serde_json::from_str(&text).map_err(|e| Error::Model(format!("catalog parse: {e}")))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| Error::Model(format!("catalog serialize: {e}")))?;
        std::fs::write(path, json)?;
        Ok(())
    }

    pub fn add_imported(&mut self, path: &Path, display_name: Option<&str>) -> Result<&ModelEntry> {
        if !path.exists() {
            return Err(Error::ModelNotFound(path.display().to_string()));
        }
        let meta = std::fs::metadata(path).map_err(|e| Error::Model(format!("stat: {e}")))?;
        let arch = ModelArch::detect_from_extension(path)?;
        let id = crate::manifest::hash_file(path)?;
        let name = display_name.map(|s| s.to_string()).unwrap_or_else(|| {
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string()
        });

        let entry = ModelEntry {
            id: id[..16].to_string(),
            display_name: name,
            arch,
            file: path.to_path_buf(),
            sha256: Some(id),
            trusted_sha256: None,
            size_bytes: meta.len(),
            primary_stem: "Vocals".into(),
            compatible_cpu: true,
            compatible_gpu: arch != ModelArch::Vr,
            status: match arch {
                ModelArch::Mdx | ModelArch::MdxC | ModelArch::Demucs => ModelStatus::Ready,
                _ => ModelStatus::NeedsConversion,
            },
            integrity: crate::manifest::IntegrityStatus::Unverified,
            catalog_version: None,
            validation: ModelValidation::NotValidated,
            validation_message: None,
            stem_capabilities: match arch {
                ModelArch::Demucs => vec![
                    "Vocals".into(),
                    "Drums".into(),
                    "Bass".into(),
                    "Other".into(),
                ],
                _ => vec!["Vocals".into(), "Instrumental".into()],
            },
            notes: String::new(),
        };
        self.models.push(entry);
        Ok(self.models.last().unwrap())
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.models.len();
        self.models.retain(|m| m.id != id);
        before != self.models.len()
    }

    pub fn find(&self, id: &str) -> Option<&ModelEntry> {
        self.models.iter().find(|m| m.id == id)
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut ModelEntry> {
        self.models.iter_mut().find(|m| m.id == id)
    }
}

impl ModelArch {
    /// Detect architecture from file extension + naming heuristics.
    pub fn detect_from_extension(path: &Path) -> Result<Self> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "onnx" => {
                let name = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_lowercase();
                if name.contains("htdemucs") || name.contains("demucs") {
                    Ok(ModelArch::Demucs)
                } else if name.contains("mdx23c") || name.contains("mdxc") {
                    Ok(ModelArch::MdxC)
                } else {
                    Ok(ModelArch::Mdx)
                }
            }
            "pth" => Ok(ModelArch::Vr),
            "chpt" | "ckpt" => Ok(ModelArch::Demucs),
            _ => Err(Error::Model(format!(
                "cannot detect architecture for {} (unknown extension)",
                path.display()
            ))),
        }
    }
}
