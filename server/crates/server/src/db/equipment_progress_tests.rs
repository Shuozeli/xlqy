//! Save version 12: uncapped `inlay_stacks`, 洗练 lines, pity counters,
//! and v11→v12 migration of retired `timed_effects` & legacy attribute scrolls.
#![cfg(test)]

use super::*;
use xlqy3_shared::equipment_progression::{
    EquipmentProgress, InlayStack, InlayStat, RefineLine, RefineStat, RefineTier,
};
use xlqy3_shared::models::ItemSlot;

/// 仙器 roll (3, 22, 12, 16, 8) plus a second 附加攻 bit (13) from a scroll.
const NATIVE: u32 = (1 << 3) | (1 << 22) | (1 << 12) | (1 << 16) | (1 << 8);

fn weapon(flags: u32) -> ItemSlot {
    ItemSlot {
        source_instance_id: 9,
        name: "霜冥刃".into(),
        quantity: 1,
        kind: 6,
        item_class: 3,
        quality: 4,
        appearance_flags: flags,
        ..ItemSlot::default()
    }
}

fn saved(player: &PlayerState) -> serde_json::Value {
    serde_json::from_str(&encode_player(player).unwrap()).unwrap()
}

#[test]
fn progression_fields_survive_a_save_round_trip() {
    // Arrange
    let mut player = PlayerState {
        name: "洗练保存".into(),
        ..Default::default()
    };
    let mut item = weapon(NATIVE | (1 << 13));
    item.inlay_stacks = vec![InlayStack {
        stat: InlayStat::FireAttack,
        count: 3,
        bonus: 24,
    }];
    item.refine_lines = vec![RefineLine {
        stat: RefineStat::FireAttack,
        tier: RefineTier::Gold,
        value: 60,
    }];
    player.inventory.equip[7] = Some(item.clone());
    player.equipment_progress = EquipmentProgress {
        enhance_pity_points: 120,
        refine_rolls_since_purple: 7,
        refine_rolls_since_gold: 55,
        ..EquipmentProgress::default()
    }.into();
    let encoded = serde_json::to_string(&saved(&player)).unwrap();

    // Act
    let (loaded, migrated) = decode_player(&encoded).unwrap();

    // Assert
    assert!(!migrated);
    assert_eq!(loaded.inventory.equip[7].as_ref(), Some(&item));
    assert_eq!(loaded.equipment_progress, player.equipment_progress);
}

#[test]
fn version_eleven_save_migrates_timed_effects_and_legacy_scrolls() {
    // Arrange
    let mut player = PlayerState {
        name: "旧卷轴".into(),
        ..Default::default()
    };
    player.inventory.equip[7] = Some(weapon(NATIVE));
    player.inventory.bag[0] = Some(ItemSlot {
        name: "提高力量卷轴".into(),
        quantity: 3,
        kind: 11,
        identified: true,
        ..ItemSlot::default()
    });
    let mut old = saved(&player);
    old["version"] = serde_json::json!(11);
    old["player"]["event_log"] =
        serde_json::to_value(&xlqy3_shared::player_log::PlayerEventLog::default()).unwrap();
    old["player"]["inventory"]["equip"][7]["timed_effects"] = serde_json::json!([
        { "bit": 13, "expires_at_unix": 1_900_000_000 }
    ]);

    // Act
    let (loaded, migrated) = decode_player(&serde_json::to_string(&old).unwrap()).unwrap();

    // Assert
    assert!(migrated);
    let item = loaded.inventory.equip[7].as_ref().unwrap();
    assert_eq!(item.appearance_flags, NATIVE | (1 << 13));
    let migrated_gem = loaded.inventory.bag[0].as_ref().unwrap();
    assert_eq!(migrated_gem.name, "力量宝石");
    assert_eq!(migrated_gem.quantity, 3);
    assert_eq!(migrated_gem.kind, 9);
}

#[test]
fn current_save_with_permanent_bits_is_not_migrated_again() {
    // Arrange
    let mut player = PlayerState {
        name: "新存档".into(),
        ..Default::default()
    };
    player.inventory.bag[0] = Some(weapon(NATIVE | (1 << 13)));
    let encoded = serde_json::to_string(&saved(&player)).unwrap();

    // Act
    let (loaded, migrated) = decode_player(&encoded).unwrap();

    // Assert
    assert!(!migrated);
    assert!(loaded.inventory.bag[0].as_ref().unwrap().inlay_stacks.is_empty());
}

#[test]
fn unknown_refine_stat_in_a_save_fails_closed() {
    // Arrange
    let mut player = PlayerState {
        name: "坏洗练".into(),
        ..Default::default()
    };
    let mut item = weapon(NATIVE);
    item.refine_lines = vec![RefineLine {
        stat: RefineStat::IceAttack,
        tier: RefineTier::White,
        value: 3,
    }];
    player.inventory.bag[0] = Some(item);
    let mut value = saved(&player);
    value["player"]["inventory"]["bag"][0]["refine_lines"][0]["stat"] =
        serde_json::json!("MoonAttack");

    // Act
    let result = decode_player(&serde_json::to_string(&value).unwrap());

    // Assert
    assert!(result.is_err());
}

#[test]
fn a_welfare_record_saved_before_tower_points_loads_with_none_earned() {
    // Arrange
    let mut player = PlayerState {
        name: "旧福利存档".into(),
        ..Default::default()
    };
    player.welfare.points = 30;
    let current = encode_player(&player).unwrap();
    assert!(current.contains("\"tower_points\":0,"));
    let legacy = current.replacen("\"tower_points\":0,", "", 1);

    // Act
    let (loaded, _) = decode_player(&legacy).unwrap();

    // Assert
    assert_eq!(loaded.welfare.tower_points, 0);
    assert_eq!(loaded.welfare.points, 30);
}
