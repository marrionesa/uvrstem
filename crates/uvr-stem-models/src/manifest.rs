//! Model manifest with integrity and provenance.

use serde::{Deserialize, Serialize};
use std::path::Path;

use uvr_stem_core::Result;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelManifest {
    pub id: String,
    pub display_name: String,
    pub architecture: String,
    pub file: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub source: String,
    pub added_at: String,
    pub provenance: Provenance,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Provenance {
    /// Imported by the user from a local file.
    Imported,
    /// Downloaded from a verified model URL (recorded).
    Downloaded { url: String },
}

pub fn hash_file(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path)
        .map_err(|e| uvr_stem_core::Error::Model(format!("open {}: {e}", path.display())))?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher)
        .map_err(|e| uvr_stem_core::Error::Model(format!("hash read: {e}")))?;
    Ok(hex::encode(hasher.finalize()))
}
