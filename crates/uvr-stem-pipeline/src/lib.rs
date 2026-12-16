//! Modular processing pipeline: validation → decode → preprocess → inference → postprocess → export.

pub mod jobs;
pub mod mdx;
pub mod workflow;

pub use jobs::{JobEvent, JobHandle, JobQueue, JobRequest, JobStatus};
pub use mdx::{MdxParams, MdxSeparator};
pub use workflow::{ProcessingWorkflow, VocalSplitCapabilities, WorkflowExecutor, WorkflowStage};
