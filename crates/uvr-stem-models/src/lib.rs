//! Native model manager: catalog, manifests, SHA-256, import/remove, architecture detection.

pub mod catalog;
pub mod manifest;
pub mod download;

pub use catalog::{ModelCatalog, ModelEntry, ModelArch};
pub use manifest::{hash_file, ModelManifest};
