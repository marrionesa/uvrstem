//! Unified error type for UVR Stem.

use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("audio decoding failed: {0}")]
    Decode(String),

    #[error("audio encoding failed: {0}")]
    Encode(String),

    #[error("DSP error: {0}")]
    Dsp(String),

    #[error("model error: {0}")]
    Model(String),

    #[error("inference error: {0}")]
    Inference(String),

    #[error("pipeline error: {0}")]
    Pipeline(String),

    #[error("model not found: {0}")]
    ModelNotFound(String),

    #[error("unsupported: {0}")]
    Unsupported(String),

    #[error("cancelled by user")]
    Cancelled,

    #[error("{0}")]
    Other(String),
}

impl Error {
    pub fn dsp<S: Into<String>>(msg: S) -> Self {
        Error::Dsp(msg.into())
    }

    pub fn model<S: Into<String>>(msg: S) -> Self {
        Error::Model(msg.into())
    }

    pub fn inference<S: Into<String>>(msg: S) -> Self {
        Error::Inference(msg.into())
    }
}
