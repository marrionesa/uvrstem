//! Inference engine abstraction over ONNX Runtime (ort crate).

pub mod backend;
pub mod session;

pub use backend::{
    detect_providers, Architecture, BackendCapabilities, BackendOutput, BackendRegistry,
    BackendSession, DemucsBackend, DeviceKind, InferenceBackend, MdxBackend, MdxCBackend,
    ProviderInfo, ProviderPolicy, ProviderSelectionStatus, ProviderStatus,
};
pub use session::{InferenceSession, SessionManager};
