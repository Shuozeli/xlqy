//! Top-level pure-`.xlqy` FlatBuffers compilation driver and string pool for `xlqy3-scriptc`.

use crate::dsl::{CompiledDslScript, LoadedDslDirectory};
use crate::emit::build_script;
use crate::encode_atoms::build_source;
use crate::encode_meta::{
    build_npc_task_marks, build_quest_people_placements, build_task_objectives,
};
use crate::input::{IrScript, ValidatedObjectives};
use crate::presentation::{ResetCapability, ValidatedPresentation};
use crate::schema::xlqy_3::script_ir as fb;
use anyhow::{bail, Result};
use std::collections::{HashMap, HashSet};

pub const SCHEMA_VERSION: u8 = 3;

/// Host calls that read or mutate a specific teammate, or bind two characters
/// together (mirrors `server/crates/server/src/task_ir/solo_team_gate.rs`).
const PAIR_DEPENDENT_HOSTS: &[&str] = &[
    "GetTeamSex",
    "GetTeamLevel",
    "GetTeamClassLevel",
    "GetTeamProfession",
    "GetTeamPartner",
    "GetTeamFavor",
    "GetTeamFame",
    "GetTeamFriendFavor",
    "GetTeamItem",
    "GetTeamTaskLog",
    "GetTeamTaskVar",
    "GetTeamKillNum",
    "TakeTeamItem",
    "GiveTeamItem",
    "GiveTeamTaskItem",
    "SetTeamVar",
    "SetTeamLog",
    "AddTeamLog",
    "DeleTeamTaskLog",
    "SetTeamFlower",
    "MakePartner",
    "FreePartner",
    "MakeMarry",
    "FreeMarry",
    "BecomeMaster",
    "ReleaseMaster",
    "KickMaster",
    "KickPrentice",
    "AddPartnerFavor",
    "SetPartnerBody",
    "AskCoupleConsent",
];

#[derive(Debug, Default, Clone)]
pub struct AuditStats {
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

pub struct CompileInputs<'a> {
    pub pres: &'a ValidatedPresentation,
    pub objectives: &'a ValidatedObjectives,
    pub quest_people_placements: &'a [(String, bool)],
    pub dialogue_head_paths: &'a [String],
    pub dsl: &'a LoadedDslDirectory,
    pub presentation_sha256: &'a str,
    pub objectives_sha256: &'a str,
    pub dialogue_assets_sha256: &'a str,
}

pub struct StringPool {
    values: Vec<String>,
    index: HashMap<String, u32>,
}

impl StringPool {
    fn new() -> Self {
        let mut index = HashMap::with_capacity(32_768);
        index.insert(String::new(), 0);
        Self {
            values: vec![String::new()],
            index,
        }
    }

    pub fn intern(&mut self, value: &str) -> u32 {
        if value.is_empty() {
            return 0;
        }
        if let Some(&idx) = self.index.get(value) {
            return idx;
        }
        let idx = self.values.len() as u32;
        self.values.push(value.to_owned());
        self.index.insert(value.to_owned(), idx);
        idx
    }
}

pub fn canonical_script_id(id: &str) -> String {
    id.trim()
        .replace('/', "\\")
        .trim_start_matches('\\')
        .to_ascii_lowercase()
}

fn build_reset_cap<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    pool: &mut StringPool,
    cap: &ResetCapability,
) -> flatbuffers::WIPOffset<fb::ResetCapabilityStorage<'a>> {
    let capability_id_idx = pool.intern(&cap.capability_id);
    let basename_idx = pool.intern(&cap.basename);
    let task_id_idx = cap.task_id.as_deref().map_or(0, |t| pool.intern(t));
    let ir_id_idx = pool.intern(&cap.ir_id);
    let virtual_path_idx = pool.intern(&cap.virtual_path);
    let parse_status_idx = pool.intern(&cap.parse_status);
    let source = Some(build_source(b, pool, &cap.source));
    let mut sorted_ops: Vec<(&str, usize)> = cap
        .operation_counts
        .iter()
        .map(|(k, &v)| (k.as_str(), v))
        .collect();
    sorted_ops.sort_unstable_by_key(|(k, _)| *k);
    let op_offs: Vec<_> = sorted_ops
        .into_iter()
        .map(|(k, count)| {
            let op_idx = pool.intern(k);
            fb::OpCountStorage::create(
                b,
                &fb::OpCountStorageArgs {
                    op_idx,
                    count: count as u32,
                },
            )
        })
        .collect();
    let operation_counts = Some(b.create_vector(&op_offs));
    fb::ResetCapabilityStorage::create(
        b,
        &fb::ResetCapabilityStorageArgs {
            capability_id_idx,
            basename_idx,
            has_task_id: cap.task_id.is_some(),
            task_id_idx,
            ir_id_idx,
            virtual_path_idx,
            source,
            parse_status_idx,
            has_first_invalid_line: cap.first_invalid_line.is_some(),
            first_invalid_line: cap.first_invalid_line.unwrap_or(0),
            operation_counts,
            unsupported_instruction_count: cap.unsupported_instruction_count as u32,
            delete_task_log_call_count: cap.delete_task_log_call_count as u32,
        },
    )
}

/// Collect all compiled `.xlqy` scripts for `runtime` in deterministic order.
fn collect_dsl_scripts<'a>(
    dsl: &'a LoadedDslDirectory,
    runtime: &str,
) -> Vec<(&'a IrScript, bool)> {
    let mut list: Vec<(&String, &'a CompiledDslScript)> = dsl
        .scripts
        .iter()
        .filter(|(_, c)| c.script.runtime == runtime)
        .collect();
    list.sort_unstable_by_key(|(canon, _)| canon.as_str());
    list.into_iter()
        .map(|(_, c)| (&c.script, c.report.allows_batch))
        .collect()
}

fn needs_concrete_teammate(script: &IrScript) -> bool {
    script.instructions.iter().any(|ins| {
        ins.source_vm_reachable
            && ins.op == "host_call"
            && PAIR_DEPENDENT_HOSTS.contains(&ins.host_name.as_str())
    })
}

fn handoffs_need_teammate(by_canon: &HashMap<String, &IrScript>, root: &IrScript) -> bool {
    let mut visited = HashSet::from([canonical_script_id(&root.id)]);
    let mut pending = vec![root];
    while let Some(script) = pending.pop() {
        if script.source_vm_parse_status == "source-vm-truncated" {
            return true;
        }
        for handoff in script
            .instructions
            .iter()
            .filter(|ins| ins.source_vm_reachable && ins.op == "script_handoff")
        {
            if handoff.resolution != "resolved" {
                return true;
            }
            let target_key = canonical_script_id(&handoff.normalized_target);
            let Some(&target) = by_canon.get(&target_key) else {
                return true;
            };
            if needs_concrete_teammate(target) {
                return true;
            }
            if visited.insert(target_key) {
                pending.push(target);
            }
        }
    }
    false
}

fn compute_solo_team_gate_blocked(
    clients: &[(&IrScript, bool)],
    servers: &[(&IrScript, bool)],
) -> HashSet<String> {
    let by_canon: HashMap<String, &IrScript> = clients
        .iter()
        .chain(servers)
        .map(|(s, _)| (canonical_script_id(&s.id), *s))
        .collect();
    clients
        .iter()
        .chain(servers)
        .filter(|(s, _)| {
            s.instructions
                .iter()
                .any(|ins| ins.source_vm_reachable && ins.op == "host_call" && ins.host_name == "GetTeamNum")
        })
        .filter(|(s, _)| handoffs_need_teammate(&by_canon, s))
        .map(|(s, _)| canonical_script_id(&s.id))
        .collect()
}

pub fn compile_to_flatbuffers(inputs: &CompileInputs<'_>) -> Result<(Vec<u8>, AuditStats)> {
    let client_list = collect_dsl_scripts(inputs.dsl, "client");
    let server_list = collect_dsl_scripts(inputs.dsl, "server");

    let known_scripts: HashSet<String> = client_list
        .iter()
        .chain(&server_list)
        .map(|(s, _)| canonical_script_id(&s.id))
        .collect();
    let blocked_solo_gates = compute_solo_team_gate_blocked(&client_list, &server_list);
    let total_instructions: usize = client_list
        .iter()
        .chain(&server_list)
        .map(|(s, _)| s.instructions.len())
        .sum();

    let mut stats = AuditStats {
        source_client_script_count: client_list.len() as u32,
        source_server_script_count: server_list.len() as u32,
        source_definition_count: inputs.objectives.tasks.len() as u32,
        source_instruction_count: total_instructions as u32,
        task_objective_count: inputs.objectives.tasks.len() as u32,
        task_objective_step_count: inputs.objectives.step_count as u32,
        task_objective_requirement_count: inputs.objectives.requirement_count as u32,
        ..AuditStats::default()
    };

    let mut pool = StringPool::new();
    let mut b = flatbuffers::FlatBufferBuilder::with_capacity(8 * 1024 * 1024);

    let mut client_offs = Vec::with_capacity(client_list.len());
    for (script, batch) in &client_list {
        let blocked = blocked_solo_gates.contains(&canonical_script_id(&script.id));
        client_offs.push(build_script(
            &mut b,
            &mut pool,
            script,
            &known_scripts,
            *batch,
            true,
            blocked,
            &mut stats,
        )?);
    }
    let mut server_offs = Vec::with_capacity(server_list.len());
    for (script, batch) in &server_list {
        let blocked = blocked_solo_gates.contains(&canonical_script_id(&script.id));
        server_offs.push(build_script(
            &mut b,
            &mut pool,
            script,
            &known_scripts,
            *batch,
            true,
            blocked,
            &mut stats,
        )?);
    }
    let cap_offs: Vec<_> = inputs
        .pres
        .reset_capabilities
        .iter()
        .map(|cap| build_reset_cap(&mut b, &mut pool, cap))
        .collect();
    let row_offs: Vec<_> = inputs
        .pres
        .query_rows
        .iter()
        .map(|(npc, task_id, level, dests)| {
            let npc_idx = pool.intern(npc);
            let task_id_idx = pool.intern(task_id);
            let dest_offs: Vec<_> = dests
                .iter()
                .map(|(map, x, y)| {
                    let map_idx = pool.intern(map);
                    fb::QueryDestinationStorage::create(
                        &mut b,
                        &fb::QueryDestinationStorageArgs {
                            map_idx,
                            x: *x,
                            y: *y,
                        },
                    )
                })
                .collect();
            let destinations = Some(b.create_vector(&dest_offs));
            fb::QueryRowStorage::create(
                &mut b,
                &fb::QueryRowStorageArgs {
                    npc_idx,
                    task_id_idx,
                    level: *level,
                    destinations,
                },
            )
        })
        .collect();
    let hier_offs: Vec<_> = inputs
        .pres
        .task_hierarchies
        .iter()
        .map(|(task_id, parents)| {
            let task_id_idx = pool.intern(task_id);
            let parent_indices: Vec<u32> = parents.iter().map(|p| pool.intern(p)).collect();
            let parents_vec = Some(b.create_vector(&parent_indices));
            fb::TaskHierarchyStorage::create(
                &mut b,
                &fb::TaskHierarchyStorageArgs {
                    task_id_idx,
                    parents: parents_vec,
                },
            )
        })
        .collect();

    let objective_offs = build_task_objectives(&mut b, &mut pool, inputs.objectives);
    let placement_offs =
        build_quest_people_placements(&mut b, &mut pool, inputs.quest_people_placements);
    let npc_task_marks = Some(build_npc_task_marks(
        &mut b,
        &mut pool,
        &inputs.pres.npc_task_marks,
    ));
    let head_indices: Vec<u32> = inputs
        .dialogue_head_paths
        .iter()
        .map(|p| pool.intern(p))
        .collect();

    stats.string_pool_count = pool.values.len() as u32;

    let string_offs: Vec<_> = pool.values.iter().map(|s| b.create_string(s)).collect();
    let strings = Some(b.create_vector(&string_offs));
    let client_scripts = Some(b.create_vector(&client_offs));
    let server_scripts = Some(b.create_vector(&server_offs));
    let reset_capabilities = Some(b.create_vector(&cap_offs));
    let query_rows = Some(b.create_vector(&row_offs));
    let task_hierarchies = Some(b.create_vector(&hier_offs));
    let task_objectives = Some(b.create_vector(&objective_offs));
    let quest_people_placements = Some(b.create_vector(&placement_offs));
    let dialogue_head_paths = Some(b.create_vector(&head_indices));

    let source_ir_sha256_off = Some(b.create_string(""));
    let presentation_sha256_off = Some(b.create_string(inputs.presentation_sha256));
    let objectives_sha256_off = Some(b.create_string(inputs.objectives_sha256));
    let dialogue_assets_sha256_off = Some(b.create_string(inputs.dialogue_assets_sha256));
    let dsl_sources_sha256_off = Some(b.create_string(&inputs.dsl.sources_sha256));

    let audit = Some(fb::ScriptAuditSummaryStorage::create(
        &mut b,
        &fb::ScriptAuditSummaryStorageArgs {
            source_client_script_count: stats.source_client_script_count,
            source_server_script_count: stats.source_server_script_count,
            source_definition_count: stats.source_definition_count,
            source_instruction_count: stats.source_instruction_count,
            compiled_instruction_count: stats.compiled_instruction_count,
            stripped_comment_count: stats.stripped_comment_count,
            stripped_unreachable_count: stats.stripped_unreachable_count,
            stripped_raw_count: stats.stripped_raw_count,
            retained_raw_count: stats.retained_raw_count,
            string_pool_count: stats.string_pool_count,
            precomputed_if_jump_count: stats.precomputed_if_jump_count,
            dangling_handoff_count: stats.dangling_handoff_count,
            truncated_script_count: stats.truncated_script_count,
            dsl_script_count: stats.dsl_script_count,
            legacy_script_count: stats.legacy_script_count,
            batch_item_script_count: stats.batch_item_script_count,
            task_objective_count: stats.task_objective_count,
            task_objective_step_count: stats.task_objective_step_count,
            task_objective_requirement_count: stats.task_objective_requirement_count,
        },
    ));

    let root = fb::ScriptCatalogueStorage::create(
        &mut b,
        &fb::ScriptCatalogueStorageArgs {
            schema_version: SCHEMA_VERSION,
            source_ir_sha256: source_ir_sha256_off,
            presentation_sha256: presentation_sha256_off,
            objectives_sha256: objectives_sha256_off,
            dialogue_assets_sha256: dialogue_assets_sha256_off,
            dsl_sources_sha256: dsl_sources_sha256_off,
            audit,
            strings,
            client_scripts,
            server_scripts,
            reset_capabilities,
            query_rows,
            task_hierarchies,
            task_objectives,
            quest_people_placements,
            npc_task_marks,
            dialogue_head_paths,
        },
    );
    b.finish_size_prefixed(root, None);
    let bytes = b.finished_data().to_vec();

    let verified = flatbuffers::size_prefixed_root::<fb::ScriptCatalogueStorage>(&bytes)
        .map_err(|e| anyhow::anyhow!("verify generated scripts.fbs: {e}"))?;
    if verified.schema_version() != SCHEMA_VERSION {
        bail!("verified schema version mismatch");
    }

    Ok((bytes, stats))
}
