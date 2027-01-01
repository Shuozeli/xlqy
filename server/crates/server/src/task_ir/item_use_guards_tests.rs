//! Behavioral regression tests verifying that item scripts with precondition
//! early returns emit `UseItem(0)` before returning (baked directly into `.xlqy`).

use super::{TaskDialogueSession, TaskIrCatalogue};
use std::collections::HashMap;
use std::path::Path;
use xlqy3_shared::models::{AscClass, ItemContainer, PlayerState};

const GUARDED_RETURNS: &[(&str, &[u32])] = &[
    (r"task\物品\打扫工具.txt", &[8, 18]),
    (r"task\物品\锄头.txt", &[8, 19, 30]),
    (r"task\物品\凤烛.txt", &[5]),
    (r"task\物品\青炔玉.txt", &[4]),
    (r"task\物品\出师礼包.txt", &[8]),
    (r"task\物品\师傅的心意.txt", &[4]),
    (r"task\物品\福包.txt", &[7]),
];

fn data_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

#[test]
fn every_guarded_item_script_emits_use_item_zero_before_precondition_returns() {
    let ir = TaskIrCatalogue::load(&data_dir()).expect("task IR");
    for &(script_id, return_lines) in GUARDED_RETURNS {
        let script = ir.script(script_id).expect("guarded script");
        for &ret_line in return_lines {
            let ret_pos = script
                .instructions
                .iter()
                .position(|ins| ins.op == "return" && ins.source_line == ret_line)
                .unwrap_or_else(|| panic!("{script_id} missing Return L{ret_line}"));
            let has_use_zero = script.instructions[..ret_pos].iter().rev().take(2).any(|ins| {
                ins.op == "host_call"
                    && ins.host_name == "UseItem"
                    && ins.arguments.first().and_then(|a| a.integer()) == Some(0)
            });
            assert!(
                has_use_zero,
                "{script_id} L{ret_line} must execute UseItem(0) before Return",
            );
        }
    }
}

#[test]
fn low_level_player_keeps_gift_packs_on_precondition_refusal() {
    let data = data_dir();
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");

    for (item_name, script_id) in [
        ("出师礼包", r"task\物品\出师礼包.txt"),
        ("福包", r"task\物品\福包.txt"),
        ("打扫工具", r"task\物品\打扫工具.txt"),
        ("锄头", r"task\物品\锄头.txt"),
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
            Some(false),
            "{item_name} must not be consumed on level < 30 refusal"
        );
        assert_eq!(
            player.inventory.bag[0].as_ref().map(|i| i.quantity),
            Some(1),
            "{item_name} quantity must remain 1"
        );
    }
}
