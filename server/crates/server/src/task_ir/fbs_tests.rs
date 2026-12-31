#![cfg(test)]
//! Differential regression gate for Script IR v2 Phase 1 (`scripts.fbs` vs
//! legacy `task_ir.json` + `task_presentation.json` + all 21 load-time patches).

use super::{
    fbs, matching_end_if, IrInstruction, IrScript, TaskDialogueSession, TaskIrCatalogue,
};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use xlqy3_shared::models::{AscClass, ItemContainer, PlayerState};

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn assert_instruction_semantic_parity(script_id: &str, a: &IrInstruction, b: &IrInstruction) {
    assert_eq!(a.op, b.op, "{script_id}: op mismatch");
    assert_eq!(a.source_line, b.source_line, "{script_id}: source_line mismatch");
    assert_eq!(a.id, b.id, "{script_id}: id mismatch");
    assert_eq!(a.host_name, b.host_name, "{script_id}: host_name mismatch");
    assert_eq!(a.target.kind, b.target.kind, "{script_id}: target.kind");
    assert_eq!(a.target.name, b.target.name, "{script_id}: target.name");
    assert_eq!(a.target.value, b.target.value, "{script_id}: target.value");
    assert_eq!(a.value.kind, b.value.kind, "{script_id}: value.kind");
    assert_eq!(a.value.name, b.value.name, "{script_id}: value.name");
    assert_eq!(a.value.value, b.value.value, "{script_id}: value.value");
    assert_eq!(a.left.kind, b.left.kind, "{script_id}: left.kind");
    assert_eq!(a.left.name, b.left.name, "{script_id}: left.name");
    assert_eq!(a.left.value, b.left.value, "{script_id}: left.value");
    assert_eq!(a.right.kind, b.right.kind, "{script_id}: right.kind");
    assert_eq!(a.right.name, b.right.name, "{script_id}: right.name");
    assert_eq!(a.right.value, b.right.value, "{script_id}: right.value");
    assert_eq!(
        a.operator.normalized, b.operator.normalized,
        "{script_id}: operator"
    );
    assert_eq!(a.arguments.len(), b.arguments.len(), "{script_id}: arg count");
    for (i, (aa, bb)) in a.arguments.iter().zip(&b.arguments).enumerate() {
        assert_eq!(aa.kind, bb.kind, "{script_id}: arg[{i}].kind");
        assert_eq!(aa.name, bb.name, "{script_id}: arg[{i}].name");
        assert_eq!(aa.value, bb.value, "{script_id}: arg[{i}].value");
        assert_eq!(aa.raw, bb.raw, "{script_id}: arg[{i}].raw");
    }
    assert_eq!(a.portrait, b.portrait, "{script_id}: portrait");
    assert_eq!(a.speaker, b.speaker, "{script_id}: speaker");
    assert_eq!(a.text, b.text, "{script_id}: text");
    assert_eq!(a.choices, b.choices, "{script_id}: choices");
    assert_eq!(a.target_runtime, b.target_runtime, "{script_id}: target_runtime");
    assert_eq!(
        a.normalized_target, b.normalized_target,
        "{script_id}: normalized_target"
    );
    assert_eq!(a.resolution, b.resolution, "{script_id}: resolution");
    assert_eq!(a.token, b.token, "{script_id}: token");
    assert_eq!(a.reason, b.reason, "{script_id}: reason");
}

fn assert_script_parity(fbs_script: &IrScript, json_script: &IrScript) {
    assert_eq!(fbs_script.id, json_script.id);
    assert_eq!(fbs_script.runtime, json_script.runtime);
    assert_eq!(fbs_script.virtual_path, json_script.virtual_path);
    assert_eq!(fbs_script.source, json_script.source);
    assert_eq!(fbs_script.entry_procedure, json_script.entry_procedure);
    assert_eq!(
        fbs_script.source_vm_parse_status,
        json_script.source_vm_parse_status
    );
    assert_eq!(
        fbs_script.source_vm_first_invalid_line,
        json_script.source_vm_first_invalid_line
    );
    assert_eq!(
        fbs_script.solo_team_gate_blocked,
        json_script.solo_team_gate_blocked,
        "{}: solo_team_gate_blocked mismatch",
        fbs_script.id
    );

    let raw_replay = json_script.instructions.iter().any(|ins| {
        ins.source_vm_reachable && (ins.left.kind == "invalid" || ins.right.kind == "invalid")
    });
    let json_exec: Vec<&IrInstruction> = json_script
        .instructions
        .iter()
        .filter(|ins| ins.source_vm_reachable && (raw_replay || ins.op != "comment"))
        .collect();
    let fbs_exec: Vec<&IrInstruction> = fbs_script
        .instructions
        .iter()
        .filter(|ins| raw_replay || ins.op != "comment")
        .collect();
    assert_eq!(
        fbs_exec.len(),
        json_exec.len(),
        "{}: executable instruction count mismatch",
        fbs_script.id
    );
    for (a, b) in fbs_exec.iter().zip(&json_exec) {
        assert_instruction_semantic_parity(&fbs_script.id, a, b);
    }

    // Verify every precomputed `If` -> `EndIf` jump target matches linear scan.
    for (idx, ins) in fbs_script.instructions.iter().enumerate() {
        if ins.op == "if" {
            assert_eq!(
                ins.jump_target,
                matching_end_if(&fbs_script.instructions, idx),
                "{}: precomputed jump_target mismatch at pc={idx}",
                fbs_script.id
            );
        } else {
            assert_eq!(ins.jump_target, None);
        }
    }
}

#[test]
fn scripts_fbs_matches_legacy_json_across_all_3588_scripts() {
    let data = data_dir();
    let fbs_bytes = std::fs::read(data.join("tasks/scripts.fbs")).expect("read scripts.fbs");
    let ir_bytes = std::fs::read(data.join("tasks/task_ir.json")).expect("read task_ir.json");
    let pres_bytes = std::fs::read(data.join("tasks/task_presentation.json"))
        .expect("read task_presentation.json");
    let obj_bytes = std::fs::read(data.join("tasks/task_objectives.json"))
        .expect("read task_objectives.json");
    let dialogue_bytes = std::fs::read(data.join("ui/dialogue_assets.json"))
        .expect("read dialogue_assets.json");

    // Pin freshness against all compiled source inputs.
    let hashes = fbs::read_source_hashes(&fbs_bytes).expect("hashes");
    assert_eq!(
        hashes.source_ir,
        sha256_hex(&ir_bytes),
        "scripts.fbs is stale relative to task_ir.json; re-run xlqy3-scriptc"
    );
    assert_eq!(
        hashes.presentation,
        sha256_hex(&pres_bytes),
        "scripts.fbs is stale relative to task_presentation.json; re-run xlqy3-scriptc"
    );
    assert_eq!(
        hashes.objectives,
        sha256_hex(&obj_bytes),
        "scripts.fbs is stale relative to task_objectives.json; re-run xlqy3-scriptc"
    );
    assert_eq!(
        hashes.dialogue_assets,
        sha256_hex(&dialogue_bytes),
        "scripts.fbs is stale relative to dialogue_assets.json; re-run xlqy3-scriptc"
    );
    assert_eq!(hashes.dsl_sources.len(), 64, "dsl_sources_sha256 missing");

    let (_, audit, head_paths) = fbs::decode_catalogue(&fbs_bytes).expect("decode scripts.fbs");
    assert!(
        audit.dsl_script_count >= 1_000,
        "expected >= 1000 migrated .xlqy scripts, found {}",
        audit.dsl_script_count
    );
    assert_eq!(
        audit.dsl_script_count + audit.legacy_script_count,
        3_588,
        "hybrid DSL + legacy count must cover all 3,588 scripts"
    );
    assert_eq!(head_paths.len(), 379, "dialogue portrait head paths count");

    // Compression gate: 44.0 MiB JSON inputs -> compact FlatBuffers (< 15 MiB).
    assert!(
        fbs_bytes.len() < 15 * 1024 * 1024,
        "scripts.fbs unexpectedly large: {} bytes",
        fbs_bytes.len()
    );

    let from_fbs = TaskIrCatalogue::load(&data).expect("load scripts.fbs");
    let from_json = TaskIrCatalogue::load_from_json(&data).expect("load legacy json");

    assert_eq!(from_fbs.client_scripts.len(), from_json.client_scripts.len());
    assert_eq!(from_fbs.server_scripts.len(), from_json.server_scripts.len());
    assert_eq!(
        from_fbs.client_scripts.len() + from_fbs.server_scripts.len(),
        3_588
    );
    assert_eq!(from_fbs.reset_capability_count(), from_json.reset_capability_count());
    assert_eq!(from_fbs.query_rows(), from_json.query_rows());

    for (a, b) in from_fbs
        .client_scripts
        .iter()
        .zip(&from_json.client_scripts)
    {
        assert_script_parity(a, b);
    }
    for (a, b) in from_fbs
        .server_scripts
        .iter()
        .zip(&from_json.server_scripts)
    {
        assert_script_parity(a, b);
    }
}

#[test]
fn scripts_fbs_matches_legacy_json_for_vm_item_script_execution() {
    let data = data_dir();
    let from_fbs = TaskIrCatalogue::load(&data).expect("load scripts.fbs");
    let from_json = TaskIrCatalogue::load_from_json(&data).expect("load legacy json");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");

    for (item_name, script_id) in [
        ("被禁锢的元神", r"task\物品\被禁锢的元神.txt"),
        ("出师礼包", r"task\物品\出师礼包.txt"),
        ("锄头", r"task\物品\锄头.txt"),
        ("福包", r"task\物品\福包.txt"),
        ("打扫工具", r"task\物品\打扫工具.txt"),
        ("经验丹", r"task\物品\经验丹.txt"),
    ] {
        let run_one = |ir: &TaskIrCatalogue| {
            let script = ir.script(script_id).expect(script_id);
            let slot = items.new_slot(item_name, 1).expect(item_name);
            let mut player = PlayerState {
                level: 20,
                asc_class: AscClass::Mortal,
                ..PlayerState::default()
            };
            player.inventory.bag[0] = Some(slot.clone());
            let intent = crate::inventory::ItemScriptUse {
                container: ItemContainer::Bag,
                slot: 0,
                selected_item: slot,
                script_file: script.virtual_path.clone(),
                delay_ticks: 0,
            };
            let mut session =
                TaskDialogueSession::new_item_script(script, &player, &intent).unwrap();
            let advance = session
                .start_with_world_runtime(
                    &mut player,
                    &objectives,
                    &items,
                    &crate::crafting::CraftingCatalogue::default(),
                    &skills,
                    ir,
                    &HashMap::new(),
                    &portals,
                    &crate::flowers::SourceFlowerCatalogue::default(),
                    &mut crate::death_scripts::SourceDeathScriptCatalogue::default(),
                )
                .unwrap();
            (
                advance.complete,
                session.item_was_consumed(),
                player.level,
                player.exp,
                player.inventory.bag[0].as_ref().map(|i| i.quantity),
                advance.effects.system_messages,
            )
        };
        assert_eq!(
            run_one(&from_fbs),
            run_one(&from_json),
            "VM execution diverged for {item_name} ({script_id})"
        );
    }
}

#[test]
fn corrupted_scripts_fbs_fails_closed() {
    assert!(fbs::decode_catalogue(&[]).is_err());
    assert!(fbs::decode_catalogue(&[0u8; 16]).is_err());
    assert!(fbs::decode_catalogue(b"not a valid flatbuffer payload").is_err());
}
