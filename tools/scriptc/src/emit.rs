//! Per-script FlatBuffers emission, comment/unreachable/raw stripping, and
//! `If` -> `EndIf` jump-target precomputation.

use crate::compile::{canonical_script_id, AuditStats, StringPool};
use crate::encode_atoms::{
    build_arg, build_operand, build_source, compare_op_to_fb, op_to_fb,
};
use crate::input::{IrInstruction, IrScript};
use crate::schema::xlqy_3::script_ir as fb;
use anyhow::{bail, Result};
use std::collections::{BTreeMap, HashSet};

/// Scripts whose legacy load-time patchers or raw-line tests still inspect
/// `instruction.raw` in Phase 1/2 (to be retired in Phase 3).
const PHASE1_RAW_RETAINED_SCRIPTS: &[&str] = &[
    r"talk\杭州城\儒家传功长老.txt",
    r"talk\杭州城\道家传功长老.txt",
    r"talk\杭州城\释家传功长老.txt",
    r"talk\杭州城\萧木.txt",
    r"task\情侣任务\一往情深的奖励.txt",
    r"talk\杭州城\马致远.txt",
    r"task\主线任务\玉剑青桐奖励.txt",
    r"task\杭州城\意外之喜奖励.txt",
    r"task\杭州城\补雷盟的法杖.txt",
    r"task\情侣任务\宝藏尽现奖励.txt",
    r"task\情侣任务\斩除蝎妖奖励.txt",
    r"task\特殊任务\循环\行者之路奖励.txt",
    r"talk\杭州城\智者.txt",
    r"talk\杭州城\聚义碑.txt",
    r"talk\杭州城\欧冶子.txt",
];

pub fn script_needs_raw_replay(script: &IrScript) -> bool {
    script.instructions.iter().any(|ins| {
        ins.source_vm_reachable && (ins.left.kind == "invalid" || ins.right.kind == "invalid")
    })
}

pub fn script_keep_all_raw(script: &IrScript) -> bool {
    script_needs_raw_replay(script)
        || PHASE1_RAW_RETAINED_SCRIPTS
            .iter()
            .any(|id| script.id.eq_ignore_ascii_case(id))
}

pub fn instruction_needs_raw(script_keep_all_raw: bool, ins: &IrInstruction) -> bool {
    if script_keep_all_raw || ins.op == "unsupported" {
        return true;
    }
    if ins.op == "host_call" {
        match ins.host_name.as_str() {
            "SendCommand" | "SendMsgToMap" | "ChoiceTitle" | "AddChoice" => return true,
            "UseItem" => {
                let first_typed = ins
                    .arguments
                    .first()
                    .is_some_and(|a| a.kind == "integer" || a.kind == "variable");
                if !first_typed {
                    return true;
                }
            }
            "GetItem" if ins.arguments.len() < 3 => return true,
            _ => {}
        }
    }
    false
}

fn matching_end_if(instructions: &[&IrInstruction], start: usize) -> Option<usize> {
    let mut nested = 0usize;
    for (idx, ins) in instructions.iter().enumerate().skip(start + 1) {
        match ins.op.as_str() {
            "if" => nested += 1,
            "end_if" if nested == 0 => return Some(idx),
            "end_if" => nested -= 1,
            _ => {}
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub fn build_script<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    pool: &mut StringPool,
    script: &IrScript,
    known_scripts: &HashSet<String>,
    allows_batch: bool,
    from_dsl: bool,
    stats: &mut AuditStats,
) -> Result<flatbuffers::WIPOffset<fb::ScriptStorage<'a>>> {
    let raw_replay = script_needs_raw_replay(script);
    let keep_all_raw = script_keep_all_raw(script);
    if script.source_vm_parse_status == "source-vm-truncated" {
        stats.truncated_script_count += 1;
    }
    if from_dsl {
        stats.dsl_script_count += 1;
    } else {
        stats.legacy_script_count += 1;
    }
    if allows_batch
        && script.runtime == "server"
        && (script.id.starts_with(r"task\物品\") || script.id.starts_with(r"task\特殊道具\"))
    {
        stats.batch_item_script_count += 1;
    }

    let mut kept: Vec<&IrInstruction> = Vec::with_capacity(script.instructions.len());
    let mut index_map: Vec<Option<usize>> = vec![None; script.instructions.len()];
    for (old_idx, ins) in script.instructions.iter().enumerate() {
        if !ins.source_vm_reachable {
            stats.stripped_unreachable_count += 1;
            continue;
        }
        if ins.op == "comment" && !raw_replay {
            stats.stripped_comment_count += 1;
            continue;
        }
        index_map[old_idx] = Some(kept.len());
        kept.push(ins);
    }

    let remap_index = |old: usize| -> Option<usize> {
        if old >= index_map.len() {
            return None;
        }
        index_map[old].or_else(|| index_map[old + 1..].iter().flatten().copied().next())
    };

    let proc_pairs: BTreeMap<&str, usize> = script
        .procedure_indices
        .iter()
        .filter_map(|(name, &old)| remap_index(old).map(|idx| (name.as_str(), idx)))
        .collect();
    let label_pairs: BTreeMap<&str, usize> = script
        .label_indices
        .iter()
        .filter_map(|(name, &old)| remap_index(old).map(|idx| (name.as_str(), idx)))
        .collect();

    let mut fb_instructions = Vec::with_capacity(kept.len());
    for (idx, ins) in kept.iter().enumerate() {
        stats.compiled_instruction_count += 1;
        if ins.op == "script_handoff" {
            let target = canonical_script_id(&ins.normalized_target);
            if target.is_empty() || !known_scripts.contains(&target) {
                stats.dangling_handoff_count += 1;
            }
        }
        let jump_target_plus_one = if ins.op == "if" {
            matching_end_if(&kept, idx).map_or(0, |end_idx| {
                stats.precomputed_if_jump_count += 1;
                (end_idx + 1) as u32
            })
        } else {
            0
        };
        let raw_idx = if instruction_needs_raw(keep_all_raw, ins) && !ins.raw.is_empty() {
            stats.retained_raw_count += 1;
            pool.intern(&ins.raw)
        } else {
            if !ins.raw.is_empty() {
                stats.stripped_raw_count += 1;
            }
            0
        };
        let target = build_operand(b, pool, &ins.target)?;
        let value = build_operand(b, pool, &ins.value)?;
        let left = build_operand(b, pool, &ins.left)?;
        let right = build_operand(b, pool, &ins.right)?;
        let arguments = if ins.arguments.is_empty() {
            None
        } else {
            let mut arg_offs = Vec::with_capacity(ins.arguments.len());
            for a in &ins.arguments {
                arg_offs.push(build_arg(b, pool, a)?);
            }
            Some(b.create_vector(&arg_offs))
        };
        let choices = if ins.choices.is_empty() {
            None
        } else {
            let choice_offs: Vec<_> = ins
                .choices
                .iter()
                .map(|c| {
                    let id_idx = pool.intern(&c.id);
                    let label_idx = pool.intern(&c.label);
                    fb::ChoiceStorage::create(
                        b,
                        &fb::ChoiceStorageArgs {
                            id_idx,
                            source_ordinal: c.source_ordinal,
                            label_idx,
                        },
                    )
                })
                .collect();
            Some(b.create_vector(&choice_offs))
        };
        let id_idx = pool.intern(&ins.id);
        let host_name_idx = pool.intern(&ins.host_name);
        let portrait_idx = pool.intern(&ins.portrait);
        let speaker_idx = pool.intern(&ins.speaker);
        let text_idx = pool.intern(&ins.text);
        let target_runtime_idx = pool.intern(&ins.target_runtime);
        let normalized_target_idx = pool.intern(&ins.normalized_target);
        let resolution_idx = pool.intern(&ins.resolution);
        let token_idx = pool.intern(&ins.token);
        let reason_idx = pool.intern(&ins.reason);
        fb_instructions.push(fb::InstructionStorage::create(
            b,
            &fb::InstructionStorageArgs {
                op: op_to_fb(&ins.op)?,
                source_line: ins.source_line,
                jump_target_plus_one,
                raw_idx,
                id_idx,
                host_name_idx,
                target,
                value,
                left,
                right,
                operator: compare_op_to_fb(&ins.operator.normalized)?,
                arguments,
                portrait_idx,
                speaker_idx,
                text_idx,
                choices,
                target_runtime_idx,
                normalized_target_idx,
                resolution_idx,
                token_idx,
                reason_idx,
            },
        ));
    }

    let make_named = |b: &mut flatbuffers::FlatBufferBuilder<'a>,
                      pool: &mut StringPool,
                      pairs: BTreeMap<&str, usize>| {
        let offs: Vec<_> = pairs
            .into_iter()
            .map(|(name, index)| {
                let name_idx = pool.intern(name);
                fb::NamedIndexStorage::create(
                    b,
                    &fb::NamedIndexStorageArgs {
                        name_idx,
                        index: index as u32,
                    },
                )
            })
            .collect();
        Some(b.create_vector(&offs))
    };

    let procedures = make_named(b, pool, proc_pairs);
    let labels = make_named(b, pool, label_pairs);
    let id_idx = pool.intern(&script.id);
    let virtual_path_idx = pool.intern(&script.virtual_path);
    let entry_procedure_idx = pool.intern(&script.entry_procedure);
    let source = Some(build_source(b, pool, &script.source));
    let runtime = match script.runtime.as_str() {
        "client" => fb::ScriptRuntimeStorage::Client,
        "server" => fb::ScriptRuntimeStorage::Server,
        other => bail!("unknown script runtime '{other}'"),
    };
    let (parse_status, parse_status_raw_idx) = match script.source_vm_parse_status.as_str() {
        "source-vm-parseable" => (fb::ParseStatusStorage::Parseable, 0),
        "source-vm-truncated" => (fb::ParseStatusStorage::Truncated, 0),
        other => (fb::ParseStatusStorage::Other, pool.intern(other)),
    };
    let instructions = Some(b.create_vector(&fb_instructions));

    Ok(fb::ScriptStorage::create(
        b,
        &fb::ScriptStorageArgs {
            id_idx,
            runtime,
            virtual_path_idx,
            source,
            entry_procedure_idx,
            parse_status,
            parse_status_raw_idx,
            has_first_invalid_line: script.source_vm_first_invalid_line.is_some(),
            first_invalid_line: script.source_vm_first_invalid_line.unwrap_or(0),
            procedures,
            labels,
            instructions,
            allows_batch,
            from_dsl,
        },
    ))
}
