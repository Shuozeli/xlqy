//! Pet/mount progression in the player save: item 灵泉 expiry/资质/阶 and
//! the daily trial runs round-trip; out-of-range values fail closed; a
//! retired 灵泉值 pool migrates to a 7-day buff.
#![cfg(test)]

use super::*;
use xlqy3_shared::models::ItemSlot;
use xlqy3_shared::pet_mount::{Trial, TrialProgress};

fn character() -> PlayerState {
    let mut player = PlayerState {
        name: "灵兽主人".into(),
        ..Default::default()
    };
    player.inventory.equip[8] = Some(ItemSlot {
        source_instance_id: 3,
        name: "灵风".into(),
        quantity: 1,
        kind: 7,
        mount_tier: 7,
        ..ItemSlot::default()
    });
    player.inventory.equip[9] = Some(ItemSlot {
        source_instance_id: 4,
        name: "雪刃虎".into(),
        quantity: 1,
        kind: 8,
        pet_level: 30,
        pet_life: 500,
        pet_spring_expires_day: 20_783,
        pet_aptitude: 6,
        ..ItemSlot::default()
    });
    player.trials.record_run(Trial::WindTerrace, 20_776);
    player
}

#[test]
fn pet_and_mount_progression_survives_a_save_round_trip() {
    // Arrange
    let player = character();
    let encoded = encode_player(&player).unwrap();

    // Act
    let (loaded, migrated) = decode_player(&encoded).unwrap();

    // Assert
    assert!(!migrated);
    assert_eq!(loaded.inventory.equip[8], player.inventory.equip[8]);
    assert_eq!(loaded.inventory.equip[9], player.inventory.equip[9]);
    assert_eq!(loaded.trials.runs_on(Trial::WindTerrace, 20_776), 1);
}

#[test]
fn a_save_without_the_new_fields_loads_with_none() {
    // Arrange
    let player = PlayerState {
        name: "旧存档".into(),
        ..Default::default()
    };
    let encoded = encode_player(&player).unwrap();

    // Act
    let (loaded, _) = decode_player(&encoded).unwrap();

    // Assert
    assert!(!encoded.contains("\"trials\""));
    assert!(!encoded.contains("pet_spring"));
    assert_eq!(loaded.trials, TrialProgress::default());
}

#[test]
fn an_out_of_range_aptitude_fails_closed() {
    // Arrange
    let mut value: serde_json::Value =
        serde_json::from_str(&encode_player(&character()).unwrap()).unwrap();
    value["player"]["inventory"]["equip"][9]["pet_aptitude"] = serde_json::json!(11);

    // Act
    let result = decode_player(&serde_json::to_string(&value).unwrap());

    // Assert
    assert!(result.is_err());
}

#[test]
fn an_unknown_trial_progress_version_fails_closed() {
    // Arrange
    let mut value: serde_json::Value =
        serde_json::from_str(&encode_player(&character()).unwrap()).unwrap();
    value["player"]["trials"]["schema_version"] = serde_json::json!(2);

    // Act
    let result = decode_player(&serde_json::to_string(&value).unwrap());

    // Assert
    assert!(result.is_err());
}

#[test]
fn an_invalid_value_is_never_written() {
    // Arrange
    let mut player = character();
    player.inventory.equip[8].as_mut().unwrap().mount_tier = 12;

    // Act
    let result = encode_player(&player);

    // Assert
    assert!(result.is_err());
}

#[test]
fn a_retired_spring_pool_loads_as_a_seven_day_buff() {
    // Arrange
    let mut value: serde_json::Value =
        serde_json::from_str(&encode_player(&character()).unwrap()).unwrap();
    let pet = &mut value["player"]["inventory"]["equip"][9];
    pet["pet_spring"] = serde_json::json!(1_200);
    pet.as_object_mut().unwrap().remove("pet_spring_expires_day");
    let today = crate::inventory::source_local_day();

    // Act
    let (loaded, migrated) = decode_player(&serde_json::to_string(&value).unwrap()).unwrap();

    // Assert
    assert!(migrated);
    let pet = loaded.inventory.equip[9].as_ref().unwrap();
    assert_eq!((pet.pet_spring, pet.pet_spring_expires_day), (0, today + 7));
    assert!(!encode_player(&loaded).unwrap().contains("\"pet_spring\""));
}

/// A synthetic save that holds the retired 宠物忠诚卷轴 in every place a
/// character stores items: the stored count and validity must survive.
fn legacy_faith_scroll_save() -> PlayerState {
    let scroll = |id: u64, quantity: u16, expires_at_day: i32| ItemSlot {
        source_instance_id: id,
        name: "宠物忠诚卷轴".into(),
        quantity,
        kind: 15,
        expires_at_day,
        ..ItemSlot::default()
    };
    let mut player = PlayerState {
        name: "旧卷轴".into(),
        ..Default::default()
    };
    player.inventory.equip[0] = Some(scroll(11, 1, 20_800));
    player.inventory.bag[0] = Some(scroll(12, 7, 0));
    player.inventory.quick[1] = Some(scroll(13, 1, 20_790));
    player.inventory.craft[2] = Some(scroll(14, 2, 0));
    player.inventory.sale[3] = Some(scroll(15, 3, 20_810));
    player.inventory.store[4] = Some(scroll(16, 9, 20_820));
    player.inventory.trade[0] = Some(scroll(17, 1, 0));
    player.inventory.cursor = Some(scroll(18, 4, 20_830));
    player.inventory.pending_pick_items.push(scroll(19, 1, 20_840));
    player.mailbox.deliver(
        xlqy3_shared::mailbox::NewMail {
            title: "灵兽谷通关奖励".into(),
            body: "奖励".into(),
            sender: "活动大使".into(),
            source: "beast_valley.clear".into(),
            attachments: vec![xlqy3_shared::mailbox::MailAttachment::Item {
                name: "宠物忠诚卷轴".into(),
                count: 2,
            }],
        },
        1_000,
    );
    player
}

fn stored_scrolls(player: &PlayerState) -> Vec<(String, u64, u16, i32)> {
    let inventory = &player.inventory;
    inventory
        .equip
        .iter()
        .chain(&inventory.bag)
        .chain(&inventory.quick)
        .chain(&inventory.craft)
        .chain(&inventory.sale)
        .chain(&inventory.store)
        .chain(&inventory.trade)
        .chain(std::iter::once(&inventory.cursor))
        .flatten()
        .chain(inventory.pending_pick_items.iter())
        .map(|item| {
            (
                item.name.clone(),
                item.source_instance_id,
                item.quantity,
                item.expires_at_day,
            )
        })
        .collect()
}

#[test]
fn a_save_holding_the_retired_faith_scroll_loads_with_the_auto_revive_scroll() {
    // Arrange
    let legacy = legacy_faith_scroll_save();
    let encoded = encode_player(&legacy).unwrap();

    // Act
    let (loaded, migrated) = decode_player(&encoded).unwrap();

    // Assert
    assert!(migrated);
    let expected: Vec<_> = stored_scrolls(&legacy)
        .into_iter()
        .map(|(_, id, quantity, expiry)| ("宠物自动复活卷轴".to_string(), id, quantity, expiry))
        .collect();
    assert_eq!(expected.len(), 9);
    assert_eq!(stored_scrolls(&loaded), expected);
    assert_eq!(
        loaded.mailbox.mails[0].attachments,
        vec![xlqy3_shared::mailbox::MailAttachment::Item {
            name: "宠物自动复活卷轴".into(),
            count: 2,
        }]
    );
    assert!(!encode_player(&loaded).unwrap().contains("宠物忠诚卷轴"));
}

#[test]
fn a_migrated_save_reloads_without_further_migration() {
    // Arrange
    let (loaded, _) = decode_player(&encode_player(&legacy_faith_scroll_save()).unwrap()).unwrap();
    let encoded = encode_player(&loaded).unwrap();

    // Act
    let (_, migrated) = decode_player(&encoded).unwrap();

    // Assert
    assert!(!migrated);
}

/// A save written by `version` holding a +7 雪刃虎 in the bag.
fn save_with_seven_star_tiger(version: u32) -> String {
    let mut player = character();
    player.inventory.bag[0] = Some(ItemSlot {
        source_instance_id: 11,
        name: "雪刃虎".into(),
        quantity: 1,
        kind: 8,
        enchant: 7,
        pet_level: 80,
        pet_life: 900,
        ..ItemSlot::default()
    });
    let mut value: serde_json::Value =
        serde_json::from_str(&encode_player(&player).unwrap()).unwrap();
    value["version"] = version.into();
    if version < 14 {
        // Saves carried the 日志 themselves before version 14.
        value["player"]["event_log"] =
            serde_json::to_value(xlqy3_shared::player_log::PlayerEventLog::default()).unwrap();
    }
    value.to_string()
}

#[test]
fn a_version_twelve_save_gets_its_snowblade_tigers_raised_and_marked_migrated() {
    // Arrange
    let saved = save_with_seven_star_tiger(12);

    // Act
    let (loaded, migrated) = decode_player(&saved).unwrap();

    // Assert
    assert!(migrated, "the save is written back at version 13");
    assert_eq!(loaded.inventory.bag[0].as_ref().unwrap().enchant, 11);
    assert_eq!(loaded.inventory.equip[9].as_ref().unwrap().enchant, 11);
    assert_eq!(loaded.inventory.bag[0].as_ref().unwrap().pet_life, 900);
}

#[test]
fn a_current_save_keeps_a_later_snowblade_tiger_at_its_own_stars() {
    // Arrange: a 雪刃虎 obtained after the one-time raise (version 13).
    let saved = save_with_seven_star_tiger(PLAYER_SAVE_VERSION);

    // Act
    let (loaded, migrated) = decode_player(&saved).unwrap();

    // Assert
    assert!(!migrated);
    assert_eq!(loaded.inventory.bag[0].as_ref().unwrap().enchant, 7);
}
