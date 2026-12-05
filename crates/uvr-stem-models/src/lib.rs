//! Native model manager: catalog, manifests, SHA-256, import/remove, architecture detection.

pub mod catalog;
pub mod download;
pub mod manifest;

pub use catalog::{ModelArch, ModelCatalog, ModelEntry};
pub use manifest::{hash_file, ModelManifest};
