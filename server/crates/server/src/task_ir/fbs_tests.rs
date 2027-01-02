#![cfg(test)]
//! Regression & freshness gates for Script IR v2 Phase 3: pure `.xlqy`
//! compilation into `data/tasks/scripts.fbs` with zero load-time AST patches
//! and zero dependency on retired `task_ir.json`.

use super::{fbs, matching_end_if, TaskDialogueSession, TaskIrCatalogue};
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

fn collect_xlqy_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_xlqy_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("xlqy") {
            out.push(path);
        }
    }
}

fn hash_dsl_directory(scripts_dir: &Path) -> (usize, String) {
    let mut files = Vec::new();
    collect_xlqy_files(scripts_dir, &mut files);
    files.sort();
    let mut hasher = Sha256::new();
    for path in &files {
        let rel = path
            .strip_prefix(scripts_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let content = std::fs::read_to_string(path).expect("read .xlqy");
        hasher.update(rel.as_bytes());
        hasher.update([0u8]);
        hasher.update(content.as_bytes());
        hasher.update([0u8]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    (files.len(), out)
}

#[test]
fn scripts_fbs_is_fresh_pure_dsl_and_precomputed_across_all_3588_scripts() {
    let data = data_dir();
    let fbs_bytes = std::fs::read(data.join("tasks/scripts.fbs")).expect("read scripts.fbs");
    let pres_bytes = std::fs::read(data.join("tasks/task_presentation.json"))
        .expect("read task_presentation.json");
    let obj_bytes = std::fs::read(data.join("tasks/task_objectives.json"))
        .expect("read task_objectives.json");
    let dialogue_bytes = std::fs::read(data.join("ui/dialogue_assets.json"))
        .expect("read dialogue_assets.json");
    let (dsl_file_count, dsl_sha256) = hash_dsl_directory(&data.join("scripts"));

    // Pin freshness against all 3,588 `.xlqy` files and offline metadata inputs.
    let hashes = fbs::read_source_hashes(&fbs_bytes).expect("hashes");
    assert_eq!(
        hashes.dsl_sources, dsl_sha256,
        "scripts.fbs is stale relative to data/scripts/**/*.xlqy; re-run xlqy3-scriptc"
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

    let (_, audit, head_paths) = fbs::decode_catalogue(&fbs_bytes).expect("decode scripts.fbs");
    assert_eq!(dsl_file_count, 3_588, "expected all 3,588 scripts in data/scripts/");
    assert_eq!(audit.dsl_script_count, 3_588, "100% pure .xlqy compilation");
    assert_eq!(audit.legacy_script_count, 0, "zero legacy task_ir.json scripts");
    assert_eq!(head_paths.len(), 379, "dialogue portrait head paths count");
    assert!(
        fbs_bytes.len() < 15 * 1024 * 1024,
        "scripts.fbs unexpectedly large: {} bytes",
        fbs_bytes.len()
    );

    let catalogue = TaskIrCatalogue::load(&data).expect("load scripts.fbs");
    assert_eq!(catalogue.client_scripts.len(), 948);
    assert_eq!(catalogue.server_scripts.len(), 2_640);
    assert_eq!(catalogue.reset_capability_count(), 367);

    // Every precomputed `If` -> `EndIf` jump target in scripts.fbs matches linear scan.
    for script in catalogue
        .client_scripts
        .iter()
        .chain(&catalogue.server_scripts)
    {
        for (idx, ins) in script.instructions.iter().enumerate() {
            if ins.op == "if" {
                assert_eq!(
                    ins.jump_target,
                    matching_end_if(&script.instructions, idx),
                    "{}: precomputed jump_target mismatch at pc={idx}",
                    script.id
                );
            } else {
                assert_eq!(ins.jump_target, None);
            }
        }
    }
}

#[test]
fn scripts_fbs_executes_patched_item_scripts_without_load_time_patching() {
    let data = data_dir();
    let ir = TaskIrCatalogue::load(&data).expect("load scripts.fbs");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");

    for (item_name, script_id, expected_consumed) in [
        ("被禁锢的元神", r"task\物品\被禁锢的元神.txt", false),
        ("出师礼包", r"task\物品\出师礼包.txt", false),
        ("锄头", r"task\物品\锄头.txt", false),
        ("福包", r"task\物品\福包.txt", false),
        ("打扫工具", r"task\物品\打扫工具.txt", false),
        ("经验丹", r"task\物品\经验丹.txt", true),
    ] {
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
                &ir,
                &HashMap::new(),
                &portals,
                &crate::flowers::SourceFlowerCatalogue::default(),
                &mut crate::death_scripts::SourceDeathScriptCatalogue::default(),
            )
            .unwrap();
        assert!(advance.complete, "{item_name} should complete");
        assert_eq!(
            session.item_was_consumed(),
            Some(expected_consumed),
            "{item_name} consumption mismatch"
        );
    }
}

#[test]
fn corrupted_scripts_fbs_fails_closed() {
    assert!(fbs::decode_catalogue(&[]).is_err());
    assert!(fbs::decode_catalogue(&[0u8; 16]).is_err());
    assert!(fbs::decode_catalogue(b"not a valid flatbuffer payload").is_err());
}
