//! Zero-copy FlatBuffers loader for the compiled Task Script IR v2 catalogue
//! (`data/tasks/scripts.fbs`).
//!
//! Pure in-memory verification and decoding: performs no filesystem I/O (so the
//! game-thread ratchet remains green) and uses zero dynamic JSON decoding.

mod decode;
mod meta;

use super::{
    TaskIrCatalogue, TaskIrContract, TaskIrSummary, TaskQueryDestination, TaskQueryRow,
    TaskResetCapability,
};
use anyhow::{anyhow, ensure, Result};
use decode::{decode_script, decode_source, pool_str};
#[cfg(test)]
pub(crate) use meta::decode_dialogue_head_paths;
pub(crate) use meta::{decode_npc_task_marks, decode_task_objectives};
use std::collections::{HashMap, HashSet};

#[allow(dead_code, unused_imports, clippy::all)]
pub(super) mod schema {
    include!(concat!(env!("OUT_DIR"), "/script_catalogue_generated.rs"));
}

use schema::xlqy_3::script_ir as fb;

pub const SCRIPT_IR_FBS_SCHEMA_VERSION: u8 = 3;

/// Static compilation & audit metrics embedded inside `scripts.fbs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct ScriptAuditSummary {
    pub source_client_script_count: u32,
    pub source_server_script_count: u32,
    pub source_definition_count: u32,
    pub source_instruction_count: u32,
    pub compiled_instruction_count: u32,
    pub stripped_comment_count: u32,
    pub stripped_unreachable_count: u32,
    pub stripped_raw_count: u32,
    pub retained_raw_count: u32,
    pub string_pool_count: u32,
    pub precomputed_if_jump_count: u32,
    pub dangling_handoff_count: u32,
    pub truncated_script_count: u32,
    pub dsl_script_count: u32,
    pub legacy_script_count: u32,
    pub batch_item_script_count: u32,
    pub task_objective_count: u32,
    pub task_objective_step_count: u32,
    pub task_objective_requirement_count: u32,
}

fn decode_reset_capabilities<'a>(
    pool: &flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>,
    root: fb::ScriptCatalogueStorage<'a>,
) -> Result<HashMap<String, TaskResetCapability>> {
    let mut reset_capabilities = HashMap::new();
    let Some(caps) = root.reset_capabilities() else {
        return Ok(reset_capabilities);
    };
    for cap in caps.iter() {
        let task_id = cap
            .has_task_id()
            .then(|| pool_str(pool, cap.task_id_idx()).map(str::to_owned))
            .transpose()?;
        let mut op_counts = HashMap::new();
        if let Some(ops) = cap.operation_counts() {
            for entry in ops.iter() {
                op_counts.insert(
                    pool_str(pool, entry.op_idx())?.to_owned(),
                    entry.count() as usize,
                );
            }
        }
        let decoded = TaskResetCapability {
            capability_id: pool_str(pool, cap.capability_id_idx())?.to_owned(),
            basename: pool_str(pool, cap.basename_idx())?.to_owned(),
            task_id: task_id.clone(),
            ir_id: pool_str(pool, cap.ir_id_idx())?.to_owned(),
            virtual_path: pool_str(pool, cap.virtual_path_idx())?.to_owned(),
            source: decode_source(pool, cap.source())?,
            parse_status: pool_str(pool, cap.parse_status_idx())?.to_owned(),
            first_invalid_line: cap
                .has_first_invalid_line()
                .then_some(cap.first_invalid_line()),
            operation_counts: op_counts,
            unsupported_instruction_count: cap.unsupported_instruction_count() as usize,
            delete_task_log_call_count: cap.delete_task_log_call_count() as usize,
        };
        if let Some(key) = task_id {
            reset_capabilities.insert(key, decoded);
        }
    }
    Ok(reset_capabilities)
}

fn decode_query_rows<'a>(
    pool: &flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>,
    root: fb::ScriptCatalogueStorage<'a>,
) -> Result<Vec<TaskQueryRow>> {
    let mut query_rows = Vec::new();
    let Some(rows) = root.query_rows() else {
        return Ok(query_rows);
    };
    query_rows.reserve(rows.len());
    for row in rows.iter() {
        let mut destinations = Vec::new();
        if let Some(dests) = row.destinations() {
            destinations.reserve(dests.len());
            for d in dests.iter() {
                destinations.push(TaskQueryDestination {
                    map: pool_str(pool, d.map_idx())?.to_owned(),
                    x: d.x(),
                    y: d.y(),
                });
            }
        }
        query_rows.push(TaskQueryRow {
            npc: pool_str(pool, row.npc_idx())?.to_owned(),
            task_id: pool_str(pool, row.task_id_idx())?.to_owned(),
            level: row.level(),
            destinations,
        });
    }
    Ok(query_rows)
}

fn decode_task_hierarchies<'a>(
    pool: &flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>,
    root: fb::ScriptCatalogueStorage<'a>,
) -> Result<HashMap<String, Vec<String>>> {
    let mut task_hierarchies = HashMap::new();
    let Some(hierarchies) = root.task_hierarchies() else {
        return Ok(task_hierarchies);
    };
    for h in hierarchies.iter() {
        let task_id = pool_str(pool, h.task_id_idx())?.to_owned();
        let mut parents = Vec::new();
        if let Some(indices) = h.parents() {
            parents.reserve(indices.len());
            for idx in indices.iter() {
                parents.push(pool_str(pool, idx)?.to_owned());
            }
        }
        task_hierarchies.insert(task_id, parents);
    }
    Ok(task_hierarchies)
}

/// Verify and decode a size-prefixed `scripts.fbs` payload into a runtime
/// [`TaskIrCatalogue`], its embedded [`ScriptAuditSummary`], and the validated
/// dialogue portrait head path set.
pub(super) fn decode_catalogue(
    bytes: &[u8],
) -> Result<(TaskIrCatalogue, ScriptAuditSummary, HashSet<String>)> {
    let root = flatbuffers::size_prefixed_root::<fb::ScriptCatalogueStorage>(bytes)
        .map_err(|err| anyhow!("verify compiled script IR FlatBuffer: {err}"))?;
    ensure!(
        root.schema_version() == SCRIPT_IR_FBS_SCHEMA_VERSION,
        "unsupported compiled script IR schema version {}",
        root.schema_version()
    );
    let pool = root
        .strings()
        .ok_or_else(|| anyhow!("compiled script IR missing string pool"))?;
    ensure!(
        !pool.is_empty() && pool.get(0).is_empty(),
        "compiled script IR string pool index 0 must be empty string"
    );
    let audit_fb = root
        .audit()
        .ok_or_else(|| anyhow!("compiled script IR missing audit summary"))?;
    let audit = ScriptAuditSummary {
        source_client_script_count: audit_fb.source_client_script_count(),
        source_server_script_count: audit_fb.source_server_script_count(),
        source_definition_count: audit_fb.source_definition_count(),
        source_instruction_count: audit_fb.source_instruction_count(),
        compiled_instruction_count: audit_fb.compiled_instruction_count(),
        stripped_comment_count: audit_fb.stripped_comment_count(),
        stripped_unreachable_count: audit_fb.stripped_unreachable_count(),
        stripped_raw_count: audit_fb.stripped_raw_count(),
        retained_raw_count: audit_fb.retained_raw_count(),
        string_pool_count: audit_fb.string_pool_count(),
        precomputed_if_jump_count: audit_fb.precomputed_if_jump_count(),
        dangling_handoff_count: audit_fb.dangling_handoff_count(),
        truncated_script_count: audit_fb.truncated_script_count(),
        dsl_script_count: audit_fb.dsl_script_count(),
        legacy_script_count: audit_fb.legacy_script_count(),
        batch_item_script_count: audit_fb.batch_item_script_count(),
        task_objective_count: audit_fb.task_objective_count(),
        task_objective_step_count: audit_fb.task_objective_step_count(),
        task_objective_requirement_count: audit_fb.task_objective_requirement_count(),
    };

    let fb_clients = root.client_scripts().unwrap_or_default();
    let mut client_scripts = Vec::with_capacity(fb_clients.len());
    for s in fb_clients.iter() {
        client_scripts.push(decode_script(&pool, s)?);
    }
    let fb_servers = root.server_scripts().unwrap_or_default();
    let mut server_scripts = Vec::with_capacity(fb_servers.len());
    for s in fb_servers.iter() {
        server_scripts.push(decode_script(&pool, s)?);
    }
    ensure!(
        client_scripts.len() == audit.source_client_script_count as usize
            && server_scripts.len() == audit.source_server_script_count as usize,
        "compiled script IR counts do not match embedded audit summary"
    );

    let reset_capabilities = decode_reset_capabilities(&pool, root)?;
    let query_rows = decode_query_rows(&pool, root)?;
    let task_hierarchies = decode_task_hierarchies(&pool, root)?;
    let dialogue_head_paths = meta::decode_dialogue_head_paths_from_root(&pool, root)?;

    let choice_option_count: usize = client_scripts
        .iter()
        .chain(&server_scripts)
        .flat_map(|s| &s.instructions)
        .map(|ins| ins.choices.len())
        .sum();

    let catalogue = TaskIrCatalogue {
        schema_version: 1,
        contract: TaskIrContract {
            format: "xlqy3-task-ir".to_owned(),
            authority: "server".to_owned(),
            client_execution: "forbidden".to_owned(),
            browser_boundary: "server-only".to_owned(),
            lua_boundary: "forbidden".to_owned(),
            unsupported_policy: "source parser truncation executes the compiled prefix then stops; other reachable unsupported forms fail closed with exact source diagnostic".to_owned(),
        },
        summary: TaskIrSummary {
            client_script_count: client_scripts.len(),
            server_script_count: server_scripts.len(),
            definition_count: audit.source_definition_count as usize,
            instruction_count: audit.compiled_instruction_count as usize,
            source_vm_reachable_instruction_count: audit.compiled_instruction_count as usize,
            dialogue_count: 0,
            choice_prompt_count: 0,
            choice_option_count,
            unsupported_instruction_count: 0,
        },
        client_scripts,
        server_scripts,
        task_definitions: Vec::new(),
        reset_capabilities,
        query_rows,
        task_hierarchies,
    };

    Ok((catalogue, audit, dialogue_head_paths))
}

#[cfg(test)]
pub(super) struct PinnedSourceHashes {
    pub presentation: String,
    pub objectives: String,
    pub dialogue_assets: String,
    pub dsl_sources: String,
}

#[cfg(test)]
pub(super) fn read_source_hashes(bytes: &[u8]) -> Result<PinnedSourceHashes> {
    let root = flatbuffers::size_prefixed_root::<fb::ScriptCatalogueStorage>(bytes)
        .map_err(|err| anyhow!("verify compiled script IR FlatBuffer: {err}"))?;
    Ok(PinnedSourceHashes {
        presentation: root.presentation_sha256().unwrap_or_default().to_owned(),
        objectives: root.objectives_sha256().unwrap_or_default().to_owned(),
        dialogue_assets: root.dialogue_assets_sha256().unwrap_or_default().to_owned(),
        dsl_sources: root.dsl_sources_sha256().unwrap_or_default().to_owned(),
    })
}
