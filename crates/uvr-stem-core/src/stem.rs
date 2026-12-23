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
    #[serde(default)]
    pub sample_rate: u32,
    #[serde(default)]
    pub channels: u16,
    #[serde(default)]
    pub frames: u64,
    #[serde(default)]
    pub source_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StemEntry {
    pub kind: StemKind,
    pub path: std::path::PathBuf,
    pub is_primary: bool,
}

impl StemSet {
    pub fn new(sample_rate: u32, channels: u16, frames: u64) -> Self {
        Self {
            stems: Vec::new(),
            sample_rate,
            channels,
            frames,
            source_model: None,
        }
    }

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

    pub fn validate_alignment(&self) -> Result<(), String> {
        if self.sample_rate == 0 || self.channels == 0 {
            return Err("stem set has invalid sample-rate or channel metadata".into());
        }
        if self.stems.is_empty() {
            return Err("stem set contains no stems".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stem_set_preserves_shared_alignment_metadata() {
        let mut set = StemSet::new(44_100, 2, 1_024);
        set.source_model = Some("model-id".into());
        set.push(StemKind::new(StemKind::VOCALS), "vocals.wav".into(), true);
        set.push(
            StemKind::new(StemKind::INSTRUMENTAL),
            "instrumental.wav".into(),
            false,
        );
        assert!(set.validate_alignment().is_ok());
        assert_eq!(set.frames, 1_024);
        assert_eq!(set.get(StemKind::VOCALS).unwrap().is_primary, true);
    }

    #[test]
    fn validate_alignment_rejects_invalid_metadata_and_empty_stems() {
        let mut zero_rate = StemSet::new(0, 2, 1_024);
        zero_rate.push(StemKind::new(StemKind::VOCALS), "vocals.wav".into(), true);
        assert!(zero_rate.validate_alignment().is_err());

        let mut zero_channels = StemSet::new(44_100, 0, 1_024);
        zero_channels.push(StemKind::new(StemKind::VOCALS), "vocals.wav".into(), true);
        assert!(zero_channels.validate_alignment().is_err());

        let empty_stems = StemSet::new(44_100, 2, 1_024);
        assert!(empty_stems.validate_alignment().is_err());

        let mut valid = StemSet::new(44_100, 2, 1_024);
        valid.push(StemKind::new(StemKind::VOCALS), "vocals.wav".into(), true);
        assert!(valid.validate_alignment().is_ok());
    }
}
