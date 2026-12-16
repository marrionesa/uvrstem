//! Model manifest with integrity and provenance.

use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::path::Path;

use uvr_stem_core::{Error, Result};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelManifest {
    pub id: String,
    pub display_name: String,
    pub architecture: String,
    pub file: String,
    /// SHA-256 computed from the installed bytes.
    pub sha256: String,
    /// SHA-256 published by the catalog owner, when one is available.
    #[serde(default)]
    pub trusted_sha256: Option<String>,
    pub size_bytes: u64,
    pub source: String,
    pub added_at: String,
    pub provenance: Provenance,
    /// Version of the catalog entry that authorized this installation.
    #[serde(default)]
    pub catalog_version: Option<u32>,
}

impl ModelManifest {
    pub fn integrity_status(&self) -> IntegrityStatus {
        match self.trusted_sha256.as_deref() {
            Some(trusted) if trusted.eq_ignore_ascii_case(&self.sha256) => {
                IntegrityStatus::Verified
            }
            Some(_) => IntegrityStatus::Mismatch,
            None => IntegrityStatus::Unverified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IntegrityStatus {
    Verified,
    Unverified,
    Mismatch,
}

impl Default for IntegrityStatus {
    fn default() -> Self {
        Self::Unverified
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CatalogManifest {
    pub version: u32,
    pub publisher: String,
    pub models: Vec<TrustedModelMetadata>,
    /// Detached signature supplied by the catalog publisher. Signature
    /// verification is deliberately explicit: an absent signature is never
    /// treated as trusted metadata.
    #[serde(default)]
    pub signature: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrustedModelMetadata {
    pub id: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub source: String,
    pub license: String,
}

impl CatalogManifest {
    pub fn validate(&self) -> Result<()> {
        if self.version == 0 || self.publisher.trim().is_empty() {
            return Err(Error::Model(
                "catalog manifest has invalid version or publisher".into(),
            ));
        }
        let mut ids = std::collections::HashSet::new();
        for model in &self.models {
            if !ids.insert(&model.id) {
                return Err(Error::Model(format!(
                    "catalog contains duplicate model id: {}",
                    model.id
                )));
            }
            if model.sha256.len() != 64 || !model.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(Error::Model(format!(
                    "catalog has invalid SHA-256 for {}",
                    model.id
                )));
            }
            if model.size_bytes == 0
                || !model.source.starts_with("https://")
                || model.license.trim().is_empty()
            {
                return Err(Error::Model(format!(
                    "catalog metadata is unsafe for {}",
                    model.id
                )));
            }
        }
        Ok(())
    }

    pub fn trusted_model(&self, id: &str) -> Option<&TrustedModelMetadata> {
        self.models.iter().find(|model| model.id == id)
    }

    fn signed_payload(&self) -> Result<Vec<u8>> {
        let mut models = self.models.clone();
        models.sort_by(|left, right| left.id.cmp(&right.id));
        serde_json::to_vec(&(self.version, &self.publisher, models))
            .map_err(|e| Error::Model(format!("catalog signing payload: {e}")))
    }

    pub fn verify_signature(&self, public_key: &[u8; 32]) -> Result<()> {
        self.validate()?;
        let signature_hex = self
            .signature
            .as_deref()
            .filter(|value| !value.is_empty())
            .ok_or_else(|| Error::Model("catalog manifest has no publisher signature".into()))?;
        let signature_bytes = hex::decode(signature_hex)
            .map_err(|_| Error::Model("catalog manifest signature is not valid hex".into()))?;
        let signature = Signature::from_slice(&signature_bytes)
            .map_err(|_| Error::Model("catalog manifest signature has invalid length".into()))?;
        let key = VerifyingKey::from_bytes(public_key)
            .map_err(|_| Error::Model("catalog public key is invalid".into()))?;
        key.verify(&self.signed_payload()?, &signature)
            .map_err(|_| Error::Model("catalog manifest signature verification failed".into()))
    }

    pub fn validate_update(
        &self,
        current: Option<&CatalogManifest>,
        public_key: &[u8; 32],
    ) -> Result<()> {
        self.validate()?;
        self.verify_signature(public_key)?;
        if let Some(current) = current {
            if self.version <= current.version {
                return Err(Error::Model("catalog manifest version is not newer".into()));
            }
            for existing in &current.models {
                if let Some(updated) = self.trusted_model(&existing.id) {
                    if updated.sha256 != existing.sha256
                        || updated.size_bytes != existing.size_bytes
                    {
                        return Err(Error::Model(format!(
                            "signed catalog cannot silently replace trusted metadata for {}",
                            existing.id
                        )));
                    }
                }
            }
        }
        Ok(())
    }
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

pub fn write_manifest(path: &Path, manifest: &ModelManifest) -> Result<()> {
    let json = serde_json::to_vec_pretty(manifest)
        .map_err(|e| Error::Model(format!("manifest serialize: {e}")))?;
    let temporary = path.with_extension("json.part");
    std::fs::write(&temporary, json).map_err(|e| Error::Model(format!("manifest write: {e}")))?;
    if let Err(error) = std::fs::rename(&temporary, path) {
        let _ = std::fs::remove_file(&temporary);
        return Err(Error::Model(format!("manifest install: {error}")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn metadata(hash: &str) -> TrustedModelMetadata {
        TrustedModelMetadata {
            id: "model".into(),
            sha256: hash.into(),
            size_bytes: 10,
            source: "https://example.test/model.onnx".into(),
            license: "test".into(),
        }
    }

    #[test]
    fn integrity_status_distinguishes_trusted_and_unverified_hashes() {
        let mut manifest = ModelManifest {
            id: "model".into(),
            display_name: "Model".into(),
            architecture: "mdx".into(),
            file: "model.onnx".into(),
            sha256: "a".repeat(64),
            trusted_sha256: None,
            size_bytes: 1,
            source: "https://example.test".into(),
            added_at: "catalog-v1".into(),
            provenance: Provenance::Imported,
            catalog_version: None,
        };
        assert_eq!(manifest.integrity_status(), IntegrityStatus::Unverified);
        manifest.trusted_sha256 = Some("a".repeat(64));
        assert_eq!(manifest.integrity_status(), IntegrityStatus::Verified);
        manifest.trusted_sha256 = Some("b".repeat(64));
        assert_eq!(manifest.integrity_status(), IntegrityStatus::Mismatch);
    }

    #[test]
    fn signed_catalog_updates_reject_trusted_metadata_replacement() {
        let current = CatalogManifest {
            version: 1,
            publisher: "test".into(),
            models: vec![metadata(&"a".repeat(64))],
            signature: Some("sig".into()),
        };
        let updated = CatalogManifest {
            version: 2,
            publisher: "test".into(),
            models: vec![metadata(&"b".repeat(64))],
            signature: Some("sig".into()),
        };
        assert!(updated.validate_update(Some(&current), &[0; 32]).is_err());
    }

    #[test]
    fn signed_catalog_manifest_verifies_canonical_payload() {
        let signing_key = SigningKey::from_bytes(&[7; 32]);
        let mut manifest = CatalogManifest {
            version: 1,
            publisher: "test".into(),
            models: vec![metadata(&"a".repeat(64))],
            signature: None,
        };
        let signature = signing_key.sign(&manifest.signed_payload().unwrap());
        manifest.signature = Some(hex::encode(signature.to_bytes()));
        assert!(manifest
            .verify_signature(&signing_key.verifying_key().to_bytes())
            .is_ok());
        manifest.publisher = "tampered".into();
        assert!(manifest
            .verify_signature(&signing_key.verifying_key().to_bytes())
            .is_err());
    }
}
