//! Modular processing pipeline: validation → decode → preprocess → inference → postprocess → export.

pub mod ensemble;
pub mod jobs;
pub mod mdx;

pub use ensemble::{weighted_audio, weighted_spectral, EnsembleMember};
pub use jobs::{JobEvent, JobHandle, JobQueue, JobRequest, JobStatus};
pub use mdx::{MdxParams, MdxSeparator};
