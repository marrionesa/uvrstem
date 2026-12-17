//! Ordered, reproducible multi-stage processing workflows.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use uvr_stem_core::{Error, Result, StemKind};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkflowStage {
    pub id: String,
    pub model_id: String,
    pub input_stems: Vec<StemKind>,
    pub output_stems: Vec<StemKind>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessingWorkflow {
    pub name: String,
    pub stages: Vec<WorkflowStage>,
}

impl ProcessingWorkflow {
    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() || self.stages.is_empty() {
            return Err(Error::Pipeline(
                "workflow requires a name and at least one stage".into(),
            ));
        }
        let mut ids = HashSet::new();
        for stage in &self.stages {
            if stage.id.trim().is_empty()
                || stage.model_id.trim().is_empty()
                || !ids.insert(&stage.id)
            {
                return Err(Error::Pipeline(
                    "workflow stage IDs must be non-empty and unique".into(),
                ));
            }
            if stage.input_stems.is_empty() || stage.output_stems.is_empty() {
                return Err(Error::Pipeline(format!(
                    "stage '{}' must declare input and output stems",
                    stage.id
                )));
            }
            if stage
                .input_stems
                .iter()
                .any(|stem| stage.output_stems.contains(stem))
            {
                return Err(Error::Pipeline(format!(
                    "stage '{}' cannot overwrite an input stem",
                    stage.id
                )));
            }
        }
        Ok(())
    }

    pub fn secondary_refinement(model_id: impl Into<String>, stem: &str) -> Self {
        Self {
            name: "Secondary refinement".into(),
            stages: vec![WorkflowStage {
                id: "secondary-refinement".into(),
                model_id: model_id.into(),
                input_stems: vec![StemKind::new(stem)],
                output_stems: vec![StemKind::new(format!("{stem} refined"))],
            }],
        }
    }

    /// Validates vocal outputs against the capabilities of the model used by
    /// each stage before any inference starts.
    pub fn validate_capabilities(
        &self,
        capabilities: &HashMap<String, VocalSplitCapabilities>,
    ) -> Result<()> {
        self.validate()?;
        for stage in &self.stages {
            if let Some(model_capabilities) = capabilities.get(&stage.model_id) {
                let vocal_outputs = stage
                    .output_stems
                    .iter()
                    .filter(|stem| {
                        matches!(stem.name(), "Lead vocals" | "Backing vocals" | "Vocals")
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                model_capabilities.validate_selection(&vocal_outputs)?;
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VocalSplitCapabilities {
    pub lead: bool,
    pub backing: bool,
    pub multi_vocal: bool,
}

pub struct WorkflowExecutor;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StageExecution {
    pub stage_id: String,
    pub outputs: Vec<StemKind>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkflowExecution {
    pub stages: Vec<StageExecution>,
}

impl WorkflowExecutor {
    pub fn execute<F>(
        workflow: &ProcessingWorkflow,
        initial: &mut Vec<StemKind>,
        mut run_stage: F,
    ) -> Result<WorkflowExecution>
    where
        F: FnMut(&WorkflowStage, &[StemKind]) -> Result<Vec<StemKind>>,
    {
        workflow.validate()?;
        let mut available = initial.iter().cloned().collect::<HashSet<_>>();
        let mut report = WorkflowExecution { stages: Vec::new() };
        for stage in &workflow.stages {
            if stage
                .input_stems
                .iter()
                .any(|stem| !available.contains(stem))
            {
                return Err(Error::Pipeline(format!(
                    "stage '{}' references an unavailable input stem",
                    stage.id
                )));
            }
            let outputs = run_stage(stage, &stage.input_stems)?;
            if outputs.is_empty() {
                return Err(Error::Pipeline(format!(
                    "stage '{}' produced no outputs",
                    stage.id
                )));
            }
            for output in &outputs {
                available.insert(output.clone());
                initial.push(output.clone());
            }
            report.stages.push(StageExecution {
                stage_id: stage.id.clone(),
                outputs,
            });
        }
        Ok(report)
    }
}

impl VocalSplitCapabilities {
    pub fn validate_selection(&self, selected: &[StemKind]) -> Result<()> {
        for stem in selected {
            let supported = match stem.name() {
                "Lead vocals" => self.lead,
                "Backing vocals" => self.backing,
                "Vocals" => self.multi_vocal,
                _ => false,
            };
            if !supported {
                return Err(Error::Unsupported(format!(
                    "vocal stem '{}' is not supported by this model",
                    stem.name()
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secondary_refinement_is_ordered_and_reproducible() {
        let workflow = ProcessingWorkflow::secondary_refinement("model-2", "Vocals");
        assert!(workflow.validate().is_ok());
        assert_eq!(workflow.stages[0].model_id, "model-2");
    }

    #[test]
    fn duplicate_or_overwriting_stages_are_rejected() {
        let stage = WorkflowStage {
            id: "stage".into(),
            model_id: "m".into(),
            input_stems: vec![StemKind::new("Vocals")],
            output_stems: vec![StemKind::new("Vocals")],
        };
        let workflow = ProcessingWorkflow {
            name: "bad".into(),
            stages: vec![stage.clone(), stage],
        };
        assert!(workflow.validate().is_err());
    }

    #[test]
    fn vocal_capabilities_reject_unsupported_outputs() {
        let capabilities = VocalSplitCapabilities {
            lead: true,
            backing: false,
            multi_vocal: false,
        };
        assert!(capabilities
            .validate_selection(&[StemKind::new("Lead vocals")])
            .is_ok());
        assert!(capabilities
            .validate_selection(&[StemKind::new("Backing vocals")])
            .is_err());
    }

    #[test]
    fn executor_runs_stages_in_order_and_preserves_original_stems() {
        let workflow = ProcessingWorkflow {
            name: "chain".into(),
            stages: vec![
                WorkflowStage {
                    id: "refine".into(),
                    model_id: "m1".into(),
                    input_stems: vec![StemKind::new("Vocals")],
                    output_stems: vec![StemKind::new("Vocals refined")],
                },
                WorkflowStage {
                    id: "split".into(),
                    model_id: "m2".into(),
                    input_stems: vec![StemKind::new("Vocals refined")],
                    output_stems: vec![StemKind::new("Lead vocals")],
                },
            ],
        };
        let mut initial = vec![StemKind::new("Vocals"), StemKind::new("Instrumental")];
        let report = WorkflowExecutor::execute(&workflow, &mut initial, |stage, _| {
            Ok(stage.output_stems.clone())
        })
        .unwrap();
        assert_eq!(report.stages.len(), 2);
        assert!(initial.iter().any(|stem| stem.name() == "Vocals"));
        assert!(initial.iter().any(|stem| stem.name() == "Lead vocals"));
    }

    #[test]
    fn workflow_capabilities_reject_unsupported_vocal_outputs() {
        let workflow = ProcessingWorkflow {
            name: "vocal split".into(),
            stages: vec![WorkflowStage {
                id: "split".into(),
                model_id: "mdx".into(),
                input_stems: vec![StemKind::new("Vocals")],
                output_stems: vec![StemKind::new("Lead vocals")],
            }],
        };
        let capabilities = HashMap::from([(
            "mdx".into(),
            VocalSplitCapabilities {
                lead: false,
                backing: false,
                multi_vocal: false,
            },
        )]);
        assert!(workflow.validate_capabilities(&capabilities).is_err());
    }
}
