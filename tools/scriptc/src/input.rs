//! Input JSON schemas and fail-closed contract validation for `xlqy3-scriptc`.

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Deserialize)]
pub struct TaskIrFile {
    pub schema_version: u32,
    pub contract: TaskIrContract,
    pub summary: TaskIrSummary,
    pub client_scripts: Vec<IrScript>,
    pub server_scripts: Vec<IrScript>,
    #[serde(default)]
    pub task_definitions: Vec<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct TaskIrContract {
    pub format: String,
    pub authority: String,
    pub client_execution: String,
    pub unsupported_policy: String,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct TaskIrSummary {
    pub client_script_count: usize,
    pub server_script_count: usize,
    pub definition_count: usize,
    pub instruction_count: usize,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct IrSource {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub bytes: usize,
    #[serde(default)]
    pub encoding: String,
    #[serde(default)]
    pub decode_replacement: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct IrScript {
    pub id: String,
    pub runtime: String,
    pub virtual_path: String,
    #[serde(default)]
    pub source: IrSource,
    pub entry_procedure: String,
    pub source_vm_parse_status: String,
    pub source_vm_first_invalid_line: Option<u32>,
    #[serde(default)]
    pub operation_counts: HashMap<String, usize>,
    #[serde(default)]
    pub procedure_indices: HashMap<String, usize>,
    #[serde(default)]
    pub label_indices: HashMap<String, usize>,
    #[serde(default)]
    pub instructions: Vec<IrInstruction>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct IrInstruction {
    pub op: String,
    pub source_line: u32,
    #[serde(default)]
    pub raw: String,
    #[serde(default = "default_reachable")]
    pub source_vm_reachable: bool,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub target: IrOperand,
    #[serde(default)]
    pub value: IrOperand,
    #[serde(default)]
    pub left: IrOperand,
    #[serde(default)]
    pub right: IrOperand,
    #[serde(default)]
    pub operator: IrOperator,
    #[serde(default)]
    pub host_name: String,
    #[serde(default)]
    pub arguments: Vec<IrArgument>,
    #[serde(default)]
    pub portrait: String,
    #[serde(default)]
    pub speaker: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub choices: Vec<IrChoice>,
    #[serde(default)]
    pub target_runtime: String,
    #[serde(default)]
    pub normalized_target: String,
    #[serde(default)]
    pub resolution: String,
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub reason: String,
}

fn default_reachable() -> bool {
    true
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct IrOperand {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: i64,
    #[serde(default)]
    pub raw: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct IrOperator {
    #[serde(default)]
    pub normalized: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct IrArgument {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub raw: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: serde_json::Value,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct IrChoice {
    pub id: String,
    pub source_ordinal: i64,
    pub label: String,
}

pub fn load_task_ir(path: &Path) -> Result<(TaskIrFile, Vec<u8>)> {
    let raw_bytes =
        std::fs::read(path).with_context(|| format!("read task IR {}", path.display()))?;
    let file: TaskIrFile = serde_json::from_slice(&raw_bytes)
        .with_context(|| format!("decode task IR {}", path.display()))?;
    if file.schema_version != 1 {
        bail!("unsupported task IR schema {}", file.schema_version);
    }
    if file.contract.format != "xlqy3-task-ir"
        || file.contract.authority != "server"
        || file.contract.client_execution != "forbidden"
        || file.contract.unsupported_policy
            != "source parser truncation executes the compiled prefix then stops; other reachable unsupported forms fail closed with exact source diagnostic"
    {
        bail!("invalid task IR authority contract");
    }
    if file.summary.client_script_count != file.client_scripts.len()
        || file.summary.server_script_count != file.server_scripts.len()
        || file.summary.definition_count != file.task_definitions.len()
    {
        bail!("task IR summary does not match catalogue payload");
    }
    Ok((file, raw_bytes))
}

#[derive(Debug, Clone, Deserialize)]
pub struct SourceRequirement {
    pub id: String,
    pub name: String,
    pub required: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SourceStep {
    pub index: i32,
    #[serde(default)]
    pub npc_names: Vec<String>,
    #[serde(default)]
    pub requirement_text: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub reward_text: String,
    pub timer_seconds: u32,
    pub requirements: Vec<SourceRequirement>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SourceTaskObjective {
    pub id: String,
    #[serde(default)]
    pub task_type: String,
    pub completion_steps: i32,
    pub steps: Vec<SourceStep>,
}

#[derive(Debug, Deserialize)]
struct SourceObjectiveSummary {
    task_count: usize,
    step_count: usize,
    requirement_count: usize,
}

#[derive(Debug, Deserialize)]
struct SourceObjectiveContract {
    authority: String,
    requirement_count_field: String,
    progress_resolution: String,
}

#[derive(Debug, Deserialize)]
struct SourceObjectiveCatalogue {
    schema_version: u8,
    contract: SourceObjectiveContract,
    summary: SourceObjectiveSummary,
    tasks: Vec<SourceTaskObjective>,
}

pub struct ValidatedObjectives {
    pub tasks: Vec<SourceTaskObjective>,
    pub step_count: usize,
    pub requirement_count: usize,
}

pub fn load_task_objectives(path: &Path) -> Result<(ValidatedObjectives, Vec<u8>)> {
    let raw = std::fs::read(path)
        .with_context(|| format!("read task objective catalogue {}", path.display()))?;
    let source: SourceObjectiveCatalogue = serde_json::from_slice(&raw)
        .with_context(|| format!("parse task objective catalogue {}", path.display()))?;
    if source.schema_version != 1
        || source.contract.authority != "server"
        || !source
            .contract
            .requirement_count_field
            .contains("cardinality")
        || !source
            .contract
            .progress_resolution
            .contains("inventory count")
        || source.summary.task_count != source.tasks.len()
    {
        bail!("invalid task objective catalogue contract");
    }
    let mut seen_ids = HashSet::with_capacity(source.tasks.len());
    let mut step_count = 0usize;
    let mut requirement_count = 0usize;
    let mut tasks = Vec::with_capacity(source.tasks.len());
    for mut task in source.tasks {
        task.id = task.id.trim().to_owned();
        if task.id.is_empty() || !seen_ids.insert(task.id.clone()) {
            bail!("invalid or duplicate task objective definition '{}'", task.id);
        }
        step_count += task.steps.len();
        for step in &task.steps {
            for req in &step.requirements {
                if req.id.is_empty() || req.name.is_empty() || req.required == 0 {
                    bail!("invalid source requirement in {} step {}", task.id, step.index);
                }
                requirement_count += 1;
            }
        }
        tasks.push(task);
    }
    if step_count != source.summary.step_count
        || requirement_count != source.summary.requirement_count
    {
        bail!("task objective catalogue summary mismatch");
    }
    Ok((
        ValidatedObjectives {
            tasks,
            step_count,
            requirement_count,
        },
        raw,
    ))
}

#[derive(Debug, Deserialize)]
struct MapPlacementEntry {
    name: String,
    interaction: String,
}

pub fn load_quest_people_placements(path: &Path) -> Result<(Vec<(String, bool)>, Vec<u8>)> {
    let raw = std::fs::read(path)
        .with_context(|| format!("read monster map placements {}", path.display()))?;
    let maps: HashMap<String, Vec<MapPlacementEntry>> = serde_json::from_slice(&raw)
        .with_context(|| format!("parse monster map placements {}", path.display()))?;
    let mut by_name: BTreeMap<String, bool> = BTreeMap::new();
    for entry in maps.into_values().flatten() {
        let is_talk = entry.interaction == "Talk";
        let flag = by_name.entry(entry.name).or_insert(false);
        *flag |= is_talk;
    }
    Ok((by_name.into_iter().collect(), raw))
}

#[derive(Debug, Deserialize)]
struct DialogueAssetManifest {
    schema_version: u32,
    heads: Vec<DialogueHeadAsset>,
}

#[derive(Debug, Deserialize)]
struct DialogueHeadAsset {
    normalized_path: String,
}

pub fn load_dialogue_head_paths(path: &Path) -> Result<(Vec<String>, Vec<u8>)> {
    let raw = std::fs::read(path)
        .with_context(|| format!("read dialogue asset manifest {}", path.display()))?;
    let manifest: DialogueAssetManifest = serde_json::from_slice(&raw)
        .with_context(|| format!("parse dialogue asset manifest {}", path.display()))?;
    ensure!(
        manifest.schema_version == 1,
        "unsupported dialogue asset manifest schema {}",
        manifest.schema_version
    );
    let mut paths: Vec<String> = manifest
        .heads
        .into_iter()
        .map(|h| {
            h.normalized_path
                .replace('\\', "/")
                .trim_start_matches('/')
                .to_lowercase()
        })
        .collect();
    paths.sort();
    paths.dedup();
    Ok((paths, raw))
}
