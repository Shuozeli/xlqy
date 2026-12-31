//! Input Task IR JSON schemas and fail-closed contract validation.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::collections::HashMap;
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

#[derive(Debug, Deserialize)]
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

#[derive(Debug, Deserialize)]
pub struct IrInstruction {
    pub op: String,
    pub source_line: u32,
    pub raw: String,
    #[serde(default = "default_reachable")]
    pub source_vm_reachable: bool,
    #[serde(default)]
    pub id: String,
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

#[derive(Debug, Default, Deserialize)]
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

#[derive(Debug, Default, Deserialize)]
pub struct IrOperator {
    #[serde(default)]
    pub normalized: String,
}

#[derive(Debug, Default, Deserialize)]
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

#[derive(Debug, Default, Deserialize)]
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
