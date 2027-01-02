use crate::action_feedback::{record_interaction_rejection, record_rejection};
use crate::{ChatLine, WorldSnapshot};

fn local_world() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "玩家".into();
    world
}

#[test]
fn local_rejection_is_projected_as_chinese_system_log() {
    // Arrange
    let mut world = local_world();
    // Act
    let changed = record_rejection(&mut world, "entity/player/玩家", "invalid-target-or-range");
    // Assert
    assert!(changed);
    assert_eq!(
        *world.chat_log,
        vec![ChatLine {
            channel: 6,
            text: "目标无效或距离太远".into(),
            serial: 1,
            system_kind: crate::SystemLineKind::Refusal,
            ..Default::default()
        }]
    );
}

#[test]
fn unknown_english_rejection_is_not_shown_verbatim() {
    // Arrange
    let mut world = local_world();
    // Act
    record_rejection(&mut world, "entity/player/玩家", "brand-new-server-reason");
    // Assert
    assert_eq!(world.chat_log.last().unwrap().text, "操作未成功");
}

#[test]
fn rejections_explained_by_a_server_chat_line_are_not_duplicated() {
    for reason in ["not-enough-gold", "missing-pill", "arena-limit", "punished"] {
        // Arrange
        let mut world = local_world();
        // Act
        let changed = record_rejection(&mut world, "entity/player/玩家", reason);
        // Assert
        assert!(!changed, "{reason}");
        assert!(world.chat_log.is_empty());
    }
}

#[test]
fn single_repair_without_enough_gold_is_silent() {
    // Arrange (SHOP-24, RepairItem GameMain.cpp:13114)
    let mut world = local_world();
    // Act
    let changed = record_rejection(&mut world, "entity/player/玩家", "repair-insufficient-gold");
    // Assert
    assert!(!changed);
    assert!(world.chat_log.is_empty());
}

#[test]
fn repeated_local_rejections_are_coalesced() {
    // Arrange
    let mut world = local_world();
    record_rejection(&mut world, "entity/player/玩家", "需要钥匙");
    // Act
    let changed = record_rejection(&mut world, "entity/player/玩家", "需要钥匙");
    // Assert: one line, marked as news again.
    assert!(changed);
    assert_eq!(world.chat_log.len(), 1);
    assert_eq!(world.chat_log[0].serial, 2);
}

#[test]
fn rejection_log_is_bounded_and_preserves_latest_feedback() {
    // Arrange
    let mut world = local_world();
    let system_line = ChatLine {
        channel: crate::chat_channel::SYSTEM,
        ..Default::default()
    };
    world.chat_log = vec![system_line; 1000].into();
    // Act
    let changed = record_rejection(&mut world, "entity/player/玩家", "需要钥匙");
    // Assert
    assert!(changed);
    assert_eq!(world.chat_log.len(), 1000);
    assert_eq!(world.chat_log.last().unwrap().text, "需要钥匙");
}

#[test]
fn delayed_other_actor_and_logged_out_feedback_is_ignored() {
    for name in ["", "新角色"] {
        // Arrange
        let mut world = WorldSnapshot::default();
        world.char.name = name.into();
        // Act
        let changed = record_rejection(&mut world, "entity/player/旧角色", "需要钥匙");
        // Assert
        assert!(!changed);
        assert!(world.chat_log.is_empty());
    }
}

#[test]
fn source_life_skill_rejections_use_original_system_log_wording() {
    // Arrange
    let cases = [
        (
            "生活/采集",
            "life-skill-level-too-low",
            "摘取需要更高的技能等级",
        ),
        (
            "生活/挖矿",
            "life-skill-level-too-low",
            "采矿需要更高的技能等级",
        ),
        (
            "生活/剥取",
            "life-skill-level-too-low",
            "剥取这个动物需要更高的技能等级",
        ),
        (
            "生活/采集",
            "life-skill-not-learned",
            "无法摘取，请找生活技能指导员学习摘取技能",
        ),
        (
            "生活/挖矿",
            "life-skill-not-learned",
            "无法采矿，请找生活技能指导员学习采矿技能",
        ),
        (
            "生活/剥取",
            "life-skill-not-learned",
            "无法剥取，请找生活技能指导员学习剥取技能",
        ),
        (
            "生活/挖矿",
            "player-level-too-low:20",
            "在这里采集挖矿需要角色达到20级",
        ),
        (
            "生活/采集",
            "player-level-too-low:10",
            "在这里采集挖矿需要角色达到10级",
        ),
        ("生活/采集", "resource-too-far", "距离太远，请靠近目标"),
    ];

    for (skill_id, reason, expected) in cases {
        let mut world = local_world();

        // Act
        let changed =
            record_interaction_rejection(&mut world, "entity/player/玩家", skill_id, "", reason);

        // Assert
        assert!(changed);
        assert_eq!(
            *world.chat_log,
            vec![ChatLine {
                channel: 6,
                text: expected.into(),
                serial: 1,
                system_kind: crate::SystemLineKind::Refusal,
                ..Default::default()
            }]
        );
    }
}

#[test]
fn deliberate_treasure_cancellation_is_not_presented_as_an_error() {
    for reason in ["interrupted-by-action", "interrupted-by-movement"] {
        // Arrange
        let mut world = local_world();

        // Act
        let changed =
            record_interaction_rejection(&mut world, "entity/player/玩家", "", "打开宝箱", reason);

        // Assert
        assert!(!changed);
        assert!(world.chat_log.is_empty());
    }
}

#[test]
fn stall_and_v3_rejection_codes_resolve_to_specific_chinese_never_generic() {
    use crate::action_feedback::{rejection_message, UNKNOWN_REASON_MESSAGE};

    for reason in [
        "sale-bound-item",
        "item-cannot-be-traded",
        "task-item",
        "item-locked",
        "empty-sale-slot",
        "invalid-sale-slot",
        "price-too-high",
        "price-below-source-minimum",
        "dead",
        "level-too-low",
        "pk-mode",
        "red-name",
        "vending-mounted",
        "trade-locked",
        "red-trade-locked",
        "v3-stalled-equip-must-reclaim-to-bag",
        "on-sale",
        "no-batch-space",
        "stale-selection",
        "invalid-store-batch",
        "insufficient-repair-materials",
        "feud-locked-no-repair",
        "item-already-identified",
        "cash-shop-disabled-in-v3",
        "item-delisted-in-v3",
        "map-forbids-afk",
    ] {
        let text = rejection_message(reason);
        assert_ne!(text, UNKNOWN_REASON_MESSAGE, "{reason:?} fell back to generic message");
        assert!(!text.is_empty(), "{reason:?} resolved to empty message");
    }

    // Server-chat-paired codes must not emit a duplicate local refusal line.
    for paired in [
        "on-sale",
        "no-batch-space",
        "stale-selection",
        "invalid-store-batch",
        "insufficient-repair-materials",
    ] {
        let mut world = local_world();
        assert!(!record_rejection(&mut world, "entity/player/玩家", paired), "{paired}");
        assert!(world.chat_log.is_empty(), "{paired}");
    }
}

#[test]
fn dragging_worn_equipment_to_stall_shows_unequip_notice() {
    let mut model = crate::UiModel::default();
    let world = local_world();
    model.carried = Some(crate::Carried {
        source: crate::SlotRef::Equip(crate::EquipSlot::Weapon),
        item: crate::ItemRef {
            id: 1,
            name: "金鳞刀".into(),
            icon: String::new(),
            qty: 1,
            equip_kind: Some(6),
            server_idx: 6,
            not_usable: false,
        },
    });

    let actions = crate::reduce_with_world(
        &mut model,
        crate::UiEvent::SlotClicked {
            slot: crate::SlotRef::Sale(0),
            occupant: None,
        },
        &world,
    );

    assert!(actions.is_empty());
    assert!(model.carried.is_none());
    assert_eq!(
        model.chat_notice.as_deref(),
        Some("请先将装备卸下至背包再摆摊")
    );
}
