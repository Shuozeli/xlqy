use xlqy_core::WorldSnapshot;
use xlqy_wire::{apply_s2c_to_world, decode_s2c, proto::wrapper::xlqy3::proto as p};

fn result(
    actor: &str,
    kind: p::ActionKind,
    outcome: p::ActionResult,
    reason: &str,
) -> xlqy_wire::S2cKind {
    result_with_skill_and_ability(actor, kind, outcome, reason, "", "")
}

fn result_with_skill(
    actor: &str,
    kind: p::ActionKind,
    outcome: p::ActionResult,
    reason: &str,
    skill: &str,
) -> xlqy_wire::S2cKind {
    result_with_skill_and_ability(actor, kind, outcome, reason, skill, "")
}

fn result_with_skill_and_ability(
    actor: &str,
    kind: p::ActionKind,
    outcome: p::ActionResult,
    reason: &str,
    skill: &str,
    ability: &str,
) -> xlqy_wire::S2cKind {
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let actor = builder.create_string(actor);
    let reason = builder.create_string(reason);
    let skill = builder.create_string(skill);
    let ability = builder.create_string(ability);
    let action = p::S2cActionResult::create(
        &mut builder,
        &p::S2cActionResultArgs {
            actor_id: Some(actor),
            kind,
            result: outcome,
            reason: Some(reason),
            skill_id: Some(skill),
            ability: Some(ability),
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cActionResult,
            msg: Some(action.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    decode_s2c(builder.finished_data())
}

#[test]
fn rejected_local_life_upgrade_reaches_the_visible_system_log() {
    // Arrange
    let mut world = WorldSnapshot::default();
    world.char.name = "玩家".into();
    let event = result(
        "entity/player/玩家",
        p::ActionKind::Skill,
        p::ActionResult::Rejected,
        "Need 400 proficiency",
    );
    // Act
    let changed = apply_s2c_to_world(&mut world, &event);
    // Assert
    assert!(changed, "rejection must invalidate the HUD projection");
    assert_eq!(world.chat_log.len(), 1);
    assert_eq!(world.chat_log[0].channel, 6);
    assert_eq!(world.chat_log[0].text, "熟练度不足，无法加点");
}

#[test]
fn rejected_resource_and_item_actions_keep_the_server_reason_visible() {
    for kind in [
        p::ActionKind::Interact,
        p::ActionKind::ItemUse,
        p::ActionKind::Equip,
    ] {
        // Arrange
        let mut world = WorldSnapshot::default();
        world.char.name = "玩家".into();
        let event = result(
            "entity/player/玩家",
            kind,
            p::ActionResult::Rejected,
            "需要青铜钥匙",
        );
        // Act
        let changed = apply_s2c_to_world(&mut world, &event);
        // Assert
        assert!(changed);
        assert_eq!(world.chat_log[0].text, "需要青铜钥匙");
    }
}

#[test]
fn accepted_and_other_player_results_do_not_create_false_errors() {
    for (actor, outcome) in [
        ("entity/player/玩家", p::ActionResult::Accepted),
        ("entity/player/别人", p::ActionResult::Rejected),
    ] {
        // Arrange
        let mut world = WorldSnapshot::default();
        world.char.name = "玩家".into();
        let event = result(actor, p::ActionKind::Skill, outcome, "Need 400 proficiency");
        // Act
        let changed = apply_s2c_to_world(&mut world, &event);
        // Assert
        assert!(!changed);
        assert!(world.chat_log.is_empty());
    }
}

#[test]
fn deliberate_resource_cancellation_keeps_the_receipt_but_not_a_false_chat_error() {
    for skill in ["生活/采集", "生活/挖矿", "生活/剥取"] {
        for reason in ["interrupted-by-action", "interrupted-by-movement"] {
            // Arrange
            let mut world = WorldSnapshot::default();
            world.char.name = "玩家".into();
            let event = result_with_skill(
                "entity/player/玩家",
                p::ActionKind::Interact,
                p::ActionResult::Rejected,
                reason,
                skill,
            );
            // Act
            let changed = apply_s2c_to_world(&mut world, &event);
            // Assert
            assert!(!changed);
            assert!(world.chat_log.is_empty());
            assert!(matches!(&event, xlqy_wire::S2cKind::ActionResult(action)
                if action.reason == reason && action.skill_id == skill
                && action.result == p::ActionResult::Rejected.0));
        }
    }
}

#[test]
fn deliberate_treasure_cancellation_keeps_the_receipt_but_not_a_false_chat_error() {
    for reason in ["interrupted-by-action", "interrupted-by-movement"] {
        // Arrange
        let mut world = WorldSnapshot::default();
        world.char.name = "玩家".into();
        let event = result_with_skill_and_ability(
            "entity/player/玩家",
            p::ActionKind::Interact,
            p::ActionResult::Rejected,
            reason,
            "",
            "打开宝箱",
        );

        // Act
        let changed = apply_s2c_to_world(&mut world, &event);

        // Assert
        assert!(!changed);
        assert!(world.chat_log.is_empty());
        assert!(matches!(&event, xlqy_wire::S2cKind::ActionResult(action)
            if action.reason == reason && action.ability == "打开宝箱"
            && action.result == p::ActionResult::Rejected.0));
    }
}

#[test]
fn cancellation_policy_does_not_hide_real_errors_or_unrelated_actions() {
    for (kind, skill, reason, expected) in [
        (
            p::ActionKind::Interact,
            "生活/采集",
            "resource-too-far",
            "距离太远，请靠近目标",
        ),
        (
            p::ActionKind::Interact,
            "生活/挖矿",
            "需要青铜钥匙",
            "需要青铜钥匙",
        ),
        (
            p::ActionKind::Interact,
            "生活/剥取",
            "life-skill-level-too-low",
            "剥取这个动物需要更高的技能等级",
        ),
        (
            p::ActionKind::Interact,
            "生活/采集",
            "interrupted-unknown",
            "操作未成功",
        ),
        (
            p::ActionKind::Interact,
            "",
            "interrupted-by-action",
            "当前操作已取消",
        ),
        (
            p::ActionKind::Interact,
            "other",
            "interrupted-by-movement",
            "移动已中断当前操作",
        ),
        (
            p::ActionKind::Skill,
            "生活/采集",
            "interrupted-by-action",
            "当前操作已取消",
        ),
    ] {
        // Arrange
        let mut world = WorldSnapshot::default();
        world.char.name = "玩家".into();
        let event = result_with_skill(
            "entity/player/玩家",
            kind,
            p::ActionResult::Rejected,
            reason,
            skill,
        );
        // Act
        let changed = apply_s2c_to_world(&mut world, &event);
        // Assert
        assert!(changed);
        assert_eq!(world.chat_log[0].text, expected);
    }
}
