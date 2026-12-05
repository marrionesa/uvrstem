//! Stem types used by the UVR Stem processing pipeline.

use serde::{Deserialize, Serialize};

/// A stem kind such as vocals, instrumental, other, bass, or drums.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StemKind(pub String);

impl StemKind {
    pub const VOCALS: &'static str = "Vocals";
    pub const INSTRUMENTAL: &'static str = "Instrumental";
    pub const OTHER: &'static str = "Other";
    pub const BASS: &'static str = "Bass";
    pub const DRUMS: &'static str = "Drums";

    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    pub fn name(&self) -> &str {
        &self.0
    }

    /// The complementary stem produced together with this one:
    /// a model yields a primary stem and its secondary is the residual/inverse).
    pub fn secondary(&self) -> Self {
        match self.name() {
            Self::VOCALS => Self::new(Self::INSTRUMENTAL),
            Self::INSTRUMENTAL => Self::new(Self::VOCALS),
            Self::OTHER => Self::new("Instrumental"),
            Self::BASS | Self::DRUMS => Self::new("Instrumental"),
            _ => Self::new("Instrumental"),
        }
    }
}

/// The set of stems for one job, keyed by stem kind.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StemSet {
    pub stems: Vec<StemEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StemEntry {
    pub kind: StemKind,
    pub path: std::path::PathBuf,
    pub is_primary: bool,
}

impl StemSet {
    pub fn get(&self, kind: &str) -> Option<&StemEntry> {
        self.stems.iter().find(|s| s.kind.name() == kind)
    }

    pub fn push(&mut self, kind: StemKind, path: std::path::PathBuf, is_primary: bool) {
        self.stems.push(StemEntry {
            kind,
            path,
            is_primary,
        });
    }
}
