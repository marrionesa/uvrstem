//! Inference engine abstraction over ONNX Runtime (ort crate).

pub mod backend;
pub mod session;

pub use backend::{detect_providers, DeviceKind, ProviderInfo};
pub use session::{InferenceSession, SessionManager};
