//! Input task presentation schema and fail-closed allowlist validation.

use crate::input::{IrSource, TaskIrFile};
use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Deserialize)]
struct PresentationFile {
    schema_version: u32,
    contract: PresentationContract,
    summary: PresentationSummary,
    reset_capabilities: Vec<ResetCapability>,
    offer_npcs: Vec<OfferNpc>,
    maps: Vec<PresentationMap>,
    #[serde(default)]
    tasks: Vec<PresentationHierarchy>,
}

#[derive(Debug, Deserialize)]
struct PresentationContract {
    format: String,
    authority: String,
    reset_execution: String,
    browser_execution: String,
}

#[derive(Debug, Deserialize)]
struct PresentationSummary {
    reset_capability_count: usize,
    task_with_reset_count: usize,
    task_without_reset_count: usize,
    reset_without_task_count: usize,
    offer_npc_count: usize,
    offer_slot_count: usize,
    resolved_offer_slot_count: usize,
    blank_offer_slot_count: usize,
    unresolved_offer_slot_count: usize,
    map_count: usize,
    placement_count: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ResetCapability {
    pub capability_id: String,
    pub basename: String,
    pub task_id: Option<String>,
    pub ir_id: String,
    pub virtual_path: String,
    pub source: IrSource,
    pub parse_status: String,
    pub first_invalid_line: Option<u32>,
    #[serde(default)]
    pub operation_counts: HashMap<String, usize>,
    pub unsupported_instruction_count: usize,
    pub delete_task_log_call_count: usize,
}

#[derive(Debug, Deserialize)]
struct OfferNpc {
    name: String,
    rows: Vec<OfferRow>,
}

#[derive(Debug, Deserialize)]
struct OfferRow {
    task_id: String,
    resolution: String,
    query_level: i32,
}

#[derive(Debug, Deserialize)]
struct PresentationMap {
    name: String,
    placements: Vec<PresentationPlacement>,
}

#[derive(Debug, Deserialize)]
struct PresentationPlacement {
    name: String,
    x: i32,
    y: i32,
}

#[derive(Debug, Deserialize)]
struct PresentationHierarchy {
    id: String,
    #[serde(default)]
    hierarchy: Vec<PresentationHierarchyLevel>,
}

#[derive(Debug, Deserialize)]
struct PresentationHierarchyLevel {
    value: String,
}

pub type QueryRowData = (String, String, i32, Vec<(String, i32, i32)>);

pub struct ValidatedPresentation {
    pub reset_capabilities: Vec<ResetCapability>,
    pub query_rows: Vec<QueryRowData>,
    pub task_hierarchies: Vec<(String, Vec<String>)>,
}

pub fn load_and_validate_presentation(
    path: &Path,
    ir: &TaskIrFile,
) -> Result<(ValidatedPresentation, Vec<u8>)> {
    let raw_bytes =
        std::fs::read(path).with_context(|| format!("read presentation {}", path.display()))?;
    let pres: PresentationFile = serde_json::from_slice(&raw_bytes)
        .with_context(|| format!("decode presentation {}", path.display()))?;
    if pres.schema_version != 1
        || pres.contract.format != "xlqy3-task-presentation"
        || pres.contract.authority != "server-state-with-static-client-presentation-data"
        || pres.contract.reset_execution != "server-only allowlisted compiled IR capability"
        || pres.contract.browser_execution
            != "presentation data only; reset instructions are intentionally excluded"
    {
        bail!("invalid task reset authority contract");
    }
    if pres.summary.reset_capability_count != pres.reset_capabilities.len()
        || pres.summary.reset_capability_count != 400
        || pres.summary.task_with_reset_count != 367
        || pres.summary.task_without_reset_count != 19
        || pres.summary.reset_without_task_count != 33
    {
        bail!("task reset summary does not match the selected source package");
    }
    if pres.summary.offer_npc_count != pres.offer_npcs.len()
        || pres.summary.offer_slot_count != 181
        || pres.summary.resolved_offer_slot_count != 179
        || pres.summary.blank_offer_slot_count != 1
        || pres.summary.unresolved_offer_slot_count != 1
        || pres.summary.map_count != pres.maps.len()
        || pres.summary.map_count != 80
        || pres.summary.placement_count != 1600
    {
        bail!("task query summary does not match the selected source package");
    }

    let mut destinations_by_npc: HashMap<String, Vec<(String, i32, i32)>> = HashMap::new();
    let mut placement_count = 0usize;
    for map in &pres.maps {
        if map.name.trim().is_empty() {
            bail!("task query contains an empty map name");
        }
        placement_count += map.placements.len();
        for p in &map.placements {
            if p.name.trim().is_empty() {
                continue;
            }
            destinations_by_npc
                .entry(p.name.clone())
                .or_default()
                .push((map.name.clone(), p.x, p.y));
        }
    }
    if placement_count != pres.summary.placement_count {
        bail!("task query placement count mismatch");
    }

    let mut query_rows = Vec::with_capacity(pres.summary.offer_slot_count);
    let mut resolved_rows = 0usize;
    for npc in &pres.offer_npcs {
        if npc.name.trim().is_empty() {
            bail!("task query contains an empty NPC name");
        }
        for row in &npc.rows {
            if row.query_level < 0 {
                bail!("task query contains a negative level");
            }
            match row.resolution.as_str() {
                "resolved" if !row.task_id.trim().is_empty() => resolved_rows += 1,
                "blank" if row.task_id.is_empty() => {}
                "unresolved" if !row.task_id.trim().is_empty() => {}
                "resolved" | "blank" | "unresolved" => {
                    bail!("task query row does not match its resolution")
                }
                _ => bail!("task query contains an unknown resolution"),
            }
            let dests = destinations_by_npc
                .get(&npc.name)
                .cloned()
                .unwrap_or_default();
            query_rows.push((npc.name.clone(), row.task_id.clone(), row.query_level, dests));
        }
    }
    if resolved_rows != pres.summary.resolved_offer_slot_count
        || query_rows.len() != pres.summary.offer_slot_count
    {
        bail!("task query row count mismatch");
    }

    let mut server_scripts = HashMap::with_capacity(ir.server_scripts.len());
    for script in &ir.server_scripts {
        if server_scripts.insert(script.id.as_str(), script).is_some() {
            bail!("duplicate server task IR id '{}'", script.id);
        }
    }
    let definition_ids: HashSet<&str> = ir
        .task_definitions
        .iter()
        .filter_map(|def| def.get("id").and_then(serde_json::Value::as_str))
        .collect();
    let selected_reset_ids: HashSet<String> = ir
        .server_scripts
        .iter()
        .filter(|s| s.id.to_lowercase().starts_with("task\\删除任务\\"))
        .map(|s| s.id.clone())
        .collect();
    if selected_reset_ids.len() != pres.summary.reset_capability_count {
        bail!("task reset presentation does not cover every selected reset IR script");
    }

    let mut seen_caps = HashSet::new();
    let mut seen_ir = HashSet::new();
    let mut seen_tasks = HashSet::new();
    let mut mapped_caps = Vec::with_capacity(pres.summary.task_with_reset_count);
    let mut reset_only_count = 0usize;
    for cap in pres.reset_capabilities {
        let valid_id = cap.capability_id.strip_prefix("task-reset:").is_some_and(|s| {
            s.len() == 24 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        });
        if !valid_id
            || !seen_caps.insert(cap.capability_id.clone())
            || !seen_ir.insert(cap.ir_id.clone())
            || !selected_reset_ids.contains(cap.ir_id.as_str())
        {
            bail!("invalid or duplicate task reset capability");
        }
        let script = server_scripts
            .get(cap.ir_id.as_str())
            .copied()
            .ok_or_else(|| anyhow!("task reset capability references missing IR '{}'", cap.ir_id))?;
        let delete_count = script
            .instructions
            .iter()
            .filter(|ins| ins.op == "host_call" && ins.host_name == "DeleTaskLog")
            .count();
        if cap.basename.is_empty()
            || cap.ir_id != format!("task\\删除任务\\{}.txt", cap.basename)
            || script.runtime != "server"
            || script.virtual_path != cap.virtual_path
            || script.source != cap.source
            || script.source.sha256.len() != 64
            || !script
                .source
                .sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || script.source_vm_parse_status != "source-vm-parseable"
            || script.source_vm_parse_status != cap.parse_status
            || script.source_vm_first_invalid_line != cap.first_invalid_line
            || script.operation_counts != cap.operation_counts
            || cap.unsupported_instruction_count != 0
            || script.operation_counts.get("unsupported").copied().unwrap_or(0) != 0
            || delete_count != cap.delete_task_log_call_count
        {
            bail!(
                "task reset capability '{}' does not match its hash-pinned IR",
                cap.capability_id
            );
        }
        if let Some(ref task_id) = cap.task_id {
            if task_id != &cap.basename
                || !definition_ids.contains(task_id.as_str())
                || !seen_tasks.insert(task_id.clone())
            {
                bail!("invalid or duplicate exact task reset mapping");
            }
            mapped_caps.push(cap);
        } else {
            reset_only_count += 1;
        }
    }
    if seen_ir != selected_reset_ids
        || mapped_caps.len() != pres.summary.task_with_reset_count
        || reset_only_count != pres.summary.reset_without_task_count
    {
        bail!("task reset allowlist coverage mismatch");
    }

    let task_hierarchies = pres
        .tasks
        .into_iter()
        .filter(|t| !t.hierarchy.is_empty())
        .map(|t| {
            let parents: Vec<String> = t
                .hierarchy
                .into_iter()
                .map(|l| l.value)
                .filter(|v| !v.is_empty())
                .collect();
            (t.id.trim().to_string(), parents)
        })
        .collect();

    Ok((
        ValidatedPresentation {
            reset_capabilities: mapped_caps,
            query_rows,
            task_hierarchies,
        },
        raw_bytes,
    ))
}
