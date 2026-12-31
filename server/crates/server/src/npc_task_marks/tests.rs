use std::collections::HashMap;

use xlqy3_shared::models::PlayerState;
use xlqy3_shared::npc_task_marks::{decode_marks_frame, NpcTaskMarkKind};

use super::catalogue::{OfferSlot, Vip};
use super::*;

const MAP: &str = "测试城";

/// 老板 offers 甲 (Lv 10) then 乙 (Lv 1); 村长 is 甲's step-0 NPC and 丙's
/// step-1 NPC; 推广员 is a flagged VIP (Lv <= 30), 掌柜 an unflagged one.
fn tables() -> MarkCatalogue {
    let mut catalogue = MarkCatalogue::default();
    catalogue.offers.insert(
        "老板".into(),
        vec![
            OfferSlot {
                task: "甲".into(),
                level: 10,
            },
            OfferSlot {
                task: "乙".into(),
                level: 1,
            },
        ],
    );
    catalogue.vips.insert(
        "推广员".into(),
        Vip {
            level: 30,
            flag: true,
        },
    );
    catalogue.vips.insert(
        "掌柜".into(),
        Vip {
            level: 30,
            flag: false,
        },
    );
    catalogue.step_npcs.insert(
        "甲".into(),
        HashMap::from([(0, vec!["村长".to_owned()]), (1, vec!["老板".to_owned()])]),
    );
    catalogue
        .step_npcs
        .insert("丙".into(), HashMap::from([(1, vec!["掌柜".to_owned()])]));
    catalogue.map_npcs.insert(
        MAP.into(),
        ["老板", "村长", "推广员", "掌柜", "路人"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
    );
    catalogue
}

fn player(level: u8, logs: &[(&str, i32)]) -> PlayerState {
    let mut player = PlayerState {
        name: "测试".into(),
        map: MAP.into(),
        level,
        ..PlayerState::default()
    };
    for (task, step) in logs {
        player.task_state.source_logs.insert((*task).into(), *step);
    }
    player
}

fn kind_of(marks: &NpcTaskMarks, npc: &str) -> Option<NpcTaskMarkKind> {
    marks
        .marks
        .iter()
        .find(|mark| mark.name == npc)
        .map(|mark| mark.kind)
}

#[test]
fn unlogged_task_at_or_below_the_level_shows_the_offer_mark() {
    // Arrange
    let catalogue = tables();
    let player = player(10, &[]);

    // Act
    let marks = compute(&catalogue, &player);

    // Assert
    assert_eq!(kind_of(&marks, "老板"), Some(NpcTaskMarkKind::Offer));
}

#[test]
fn first_slot_within_four_levels_shows_the_near_level_mark_before_later_slots() {
    // Arrange: 甲 needs Lv 10; Lv 6 is 4 short, so slot 1 decides.
    let catalogue = tables();
    let player = player(6, &[]);

    // Act
    let marks = compute(&catalogue, &player);

    // Assert
    assert_eq!(kind_of(&marks, "老板"), Some(NpcTaskMarkKind::NearOffer));
}

#[test]
fn slot_five_or_more_levels_away_is_skipped_for_the_next_slot() {
    // Arrange: 甲 is 5 levels away, so 乙 (Lv 1) decides.
    let catalogue = tables();
    let player = player(5, &[]);

    // Act
    let marks = compute(&catalogue, &player);

    // Assert
    assert_eq!(kind_of(&marks, "老板"), Some(NpcTaskMarkKind::Offer));
}

#[test]
fn every_offered_task_logged_leaves_only_question_marks() {
    // Arrange: 甲 is on step 1 (老板's step) and 乙 is finished.
    let catalogue = tables();
    let player = player(10, &[("甲", 1), ("乙", 3)]);

    // Act
    let marks = compute(&catalogue, &player);

    // Assert
    assert_eq!(kind_of(&marks, "老板"), Some(NpcTaskMarkKind::Question));
    assert_eq!(kind_of(&marks, "村长"), None);
}

#[test]
fn in_progress_task_marks_its_current_step_npc_with_a_question_mark() {
    // Arrange
    let catalogue = tables();
    let player = player(10, &[("甲", 0)]);

    // Act
    let marks = compute(&catalogue, &player);

    // Assert
    assert_eq!(kind_of(&marks, "村长"), Some(NpcTaskMarkKind::Question));
}

#[test]
fn finished_task_value_names_no_section_and_marks_nobody() {
    // Arrange: 完成 = 2 has no numeric section in 甲.
    let catalogue = tables();
    let player = player(1, &[("甲", 2)]);

    // Act
    let marks = compute(&catalogue, &player);

    // Assert
    assert_eq!(kind_of(&marks, "村长"), None);
}

#[test]
fn flagged_vip_within_its_level_shows_the_blue_question_mark() {
    // Arrange
    let catalogue = tables();
    let player = player(30, &[]);

    // Act
    let marks = compute(&catalogue, &player);

    // Assert
    assert_eq!(
        kind_of(&marks, "推广员"),
        Some(NpcTaskMarkKind::VipQuestion)
    );
}

#[test]
fn vip_above_its_level_shows_nothing() {
    // Arrange
    let catalogue = tables();
    let player = player(31, &[]);

    // Act
    let marks = compute(&catalogue, &player);

    // Assert
    assert_eq!(kind_of(&marks, "推广员"), None);
}

#[test]
fn unflagged_vip_shows_nothing_even_as_a_task_npc() {
    // Arrange: 丙 step 1 names 掌柜, an unflagged VIP.
    let catalogue = tables();
    let player = player(40, &[("丙", 1)]);

    // Act
    let marks = compute(&catalogue, &player);

    // Assert
    assert_eq!(kind_of(&marks, "掌柜"), None);
}

#[test]
fn npc_without_any_task_role_is_not_listed() {
    // Arrange
    let catalogue = tables();
    let player = player(10, &[]);

    // Act
    let marks = compute(&catalogue, &player);

    // Assert
    assert_eq!(kind_of(&marks, "路人"), None);
    assert_eq!(marks.map_id, MAP);
}

#[test]
fn new_character_in_hangzhou_sees_the_starter_offer_and_vip_marks() {
    // Arrange
    let catalogue = test_catalogue();
    let mut player = player(1, &[]);
    player.map = "杭州城".into();

    // Act
    let marks = compute(catalogue, &player);

    // Assert: TaskNPC.ini 新手指导员 任务1=【启缘篇】 等级1=1; VIP.ini 禄星 等级=10 标识=1.
    assert_eq!(kind_of(&marks, "新手指导员"), Some(NpcTaskMarkKind::Offer));
    assert_eq!(kind_of(&marks, "禄星"), Some(NpcTaskMarkKind::VipQuestion));
}

#[test]
fn watch_pushes_once_per_input_change() {
    // Arrange
    let mut watch = NpcTaskMarkWatch::new(Some(std::sync::Arc::clone(test_catalogue())));
    let mut player = player(1, &[]);
    player.map = "杭州城".into();

    // Act
    let first = watch.take_frame(&player);
    let unchanged = watch.take_frame(&player);
    player.level = 2;
    let levelled = watch.take_frame(&player);

    // Assert
    let first = first
        .and_then(|frame| decode_marks_frame(&frame))
        .expect("login frame");
    assert_eq!(first.map_id, "杭州城");
    assert!(unchanged.is_none());
    assert!(levelled.is_some());
}

#[test]
fn scripts_fbs_npc_task_marks_match_legacy_json_exactly() {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let from_fbs = MarkCatalogue::load(&data).expect("load marks from scripts.fbs");
    let from_json = MarkCatalogue::load_from_json(&data).expect("load marks from legacy json");
    assert_eq!(from_fbs, from_json);
}
