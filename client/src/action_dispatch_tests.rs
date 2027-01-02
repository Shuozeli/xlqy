use super::*;

#[derive(Default)]
struct RecordingTransport {
    typed: Vec<Vec<u8>>,
    fail: bool,
}

impl UiActionTransport for RecordingTransport {
    type Error = &'static str;

    fn send_flatbuffer(&mut self, payload: &[u8]) -> Result<(), Self::Error> {
        if self.fail {
            Err("offline")
        } else {
            self.typed.push(payload.to_vec());
            Ok(())
        }
    }
}

#[test]
fn typed_actions_are_encoded_before_the_transport_boundary() {
    let mut transport = RecordingTransport::default();
    assert_eq!(
        dispatch_ui_action(&mut transport, &WorldSnapshot::default(), "equip", "", 7),
        Ok(DispatchOutcome::Typed)
    );
    assert_eq!(transport.typed[0], xlqy_wire::encode_equip(7));
}

#[test]
fn attack_and_cast_preserve_the_selected_entity_identity() {
    let mut transport = RecordingTransport::default();
    let mut world = WorldSnapshot::default();
    world.char.x = 100;
    world.char.y = 200;
    world.combat = Some(xlqy_core::Combat {
        target_id: "entity/npc-spawn/debug-preview/actor".into(),
        name: "七彩锦鸡".into(),
        hp: 1000,
    });
    world.entities.push(xlqy_core::Entity {
        id: "entity/npc-spawn/same-name-but-not-selected".into(),
        name: "七彩锦鸡".into(),
        kind: "enemy".into(),
        x: 999,
        y: 999,
        ..Default::default()
    });
    world.entities.push(xlqy_core::Entity {
        id: "entity/npc-spawn/debug-preview/actor".into(),
        name: "七彩锦鸡".into(),
        kind: "enemy".into(),
        x: 260,
        y: 248,
        ..Default::default()
    });
    world.quick_skill_ids[1] = "道家/剑术/003".into();

    dispatch_ui_action(
        &mut transport,
        &world,
        "attack",
        "entity/npc-spawn/debug-preview/actor",
        0,
    )
    .unwrap();
    dispatch_ui_action(&mut transport, &world, "cast", "道家/剑术/001", 0).unwrap();
    dispatch_ui_action(&mut transport, &world, "quickskill", "", 1).unwrap();
    assert_eq!(
        transport.typed[0],
        xlqy_wire::encode_attack("entity/npc-spawn/debug-preview/actor")
    );
    assert_eq!(
        transport.typed[1],
        xlqy_wire::encode_use_skill(
            "道家/剑术/001",
            "entity/npc-spawn/debug-preview/actor",
            260,
            248,
        )
    );
    assert_eq!(
        transport.typed[2],
        xlqy_wire::encode_use_skill(
            "道家/剑术/003",
            "entity/npc-spawn/debug-preview/actor",
            260,
            248,
        )
    );
    assert!(matches!(
        dispatch_ui_action(&mut transport, &world, "quickskill", "", 9),
        Err(DispatchError::Command(CommandError::InvalidArgument { .. }))
    ));
}

#[test]
fn harvest_and_skin_resolve_the_live_entity_interaction_before_encoding() {
    let mut transport = RecordingTransport::default();
    let mut world = WorldSnapshot::default();
    for (id, kind, interaction) in [
        (
            "entity/resource/ore",
            "task",
            xlqy_core::EntityInteraction::Dig,
        ),
        (
            "entity/resource/herb",
            "task",
            xlqy_core::EntityInteraction::Gather,
        ),
        (
            "entity/enemy/corpse",
            "corpse",
            xlqy_core::EntityInteraction::PassiveAttack,
        ),
    ] {
        world.entities.push(xlqy_core::Entity {
            id: id.into(),
            name: id.into(),
            kind: kind.into(),
            interaction,
            ..Default::default()
        });
    }

    for (action, id) in [
        ("harvest", "entity/resource/ore"),
        ("harvest", "entity/resource/herb"),
        ("skin", "entity/enemy/corpse"),
    ] {
        dispatch_ui_action(&mut transport, &world, action, id, 0).unwrap();
        assert_eq!(
            xlqy_wire::c2s_message_kind(transport.typed.last().unwrap()).unwrap(),
            xlqy_wire::proto::wrapper::xlqy3::proto::AnyC2s::C2sResourceAction.0,
        );
    }
    for (action, id) in [
        ("skin", "entity/resource/ore"),
        ("harvest", "entity/enemy/corpse"),
        ("skin", "missing"),
    ] {
        assert!(matches!(
            dispatch_ui_action(&mut transport, &world, action, id, 0),
            Err(DispatchError::Command(CommandError::InvalidArgument { .. }))
        ));
    }
    assert_eq!(transport.typed.len(), 3);
}

#[test]
fn quick_items_use_the_authoritative_quick_container_and_fail_closed() {
    let mut transport = RecordingTransport::default();
    let mut world = WorldSnapshot::default();
    world.quick_items.push(xlqy_core::ItemInstance {
        i: 3,
        name: "金创药".into(),
        qty: 2,
        ..Default::default()
    });

    assert_eq!(
        dispatch_ui_action(&mut transport, &world, "quickitem", "", 3),
        Ok(DispatchOutcome::Typed)
    );
    assert_eq!(transport.typed, [xlqy_wire::encode_use_quick_item(3)]);

    for empty_or_invalid in [0, 4, 5, u64::MAX] {
        assert!(matches!(
            dispatch_ui_action(&mut transport, &world, "quickitem", "", empty_or_invalid,),
            Err(DispatchError::Command(CommandError::InvalidArgument { .. }))
        ));
    }
    assert_eq!(transport.typed.len(), 1, "rejected slots reached transport");
}

#[test]
fn social_rows_resolve_to_typed_server_identities() {
    let mut transport = RecordingTransport::default();
    let mut world = WorldSnapshot::default();
    world.nearby.push(xlqy_core::NearbyPlayer {
        id: "entity/player/team-member".into(),
        name: "队友乙".into(),
        level: 90,
        prof: "世家".into(),
    });
    world.entities.push(xlqy_core::Entity {
        id: "entity/player/team-member".into(),
        name: "队友乙".into(),
        kind: "player".into(),
        ..Default::default()
    });
    world.team.members.push(xlqy_core::TeamMember {
        name: "队友乙".into(),
        ..Default::default()
    });
    world.friends.push(xlqy_core::FriendRow {
        name: "好友丙".into(),
        ..Default::default()
    });
    use xlqy_wire::proto::wrapper::xlqy3::proto::AnyC2s;

    for (action, expected_kind) in [
        ("teaminvite", AnyC2s::C2sTeamInvite.0),
        ("friendadd", AnyC2s::C2sFriendAdd.0),
        ("tradereq", AnyC2s::C2sTradeCommand.0),
        ("kick", AnyC2s::C2sTeamKick.0),
        ("transferleader", AnyC2s::C2sTeamControl.0),
    ] {
        dispatch_ui_action(&mut transport, &world, action, "", 0).unwrap();
        assert_eq!(
            xlqy_wire::c2s_message_kind(transport.typed.last().unwrap()).unwrap(),
            expected_kind,
            "{action}"
        );
    }
    dispatch_ui_action(&mut transport, &world, "frienddel", "", 0).unwrap();
    assert_eq!(
        xlqy_wire::c2s_message_kind(transport.typed.last().unwrap()).unwrap(),
        AnyC2s::C2sFriendRemove.0
    );
    for (action, argument) in [("enemyadd", "仇敌丁"), ("blockadd", "屏蔽戊")] {
        dispatch_ui_action(&mut transport, &world, action, argument, 0).unwrap();
        assert_eq!(
            xlqy_wire::c2s_message_kind(transport.typed.last().unwrap()).unwrap(),
            AnyC2s::C2sFriendRelationSet.0,
            "{action}"
        );
    }
}

#[test]
fn questions_about_a_player_go_out_by_name_and_never_by_row() {
    use xlqy_wire::proto::wrapper::xlqy3::proto::AnyC2s;
    // Arrange
    let mut transport = RecordingTransport::default();
    let mut world = WorldSnapshot::default();
    world.entities.push(xlqy_core::Entity {
        id: "entity/player/stranger".into(),
        name: "路人乙".into(),
        kind: "player".into(),
        ..Default::default()
    });

    for (verb, message) in [
        ("teaminspectattributes", AnyC2s::C2sTeamControl),
        ("teaminspectequipment", AnyC2s::C2sTeamControl),
        ("teamlocate", AnyC2s::C2sTeamControl),
        ("seefriend", AnyC2s::C2sFriendInspect),
        ("inspectguild", AnyC2s::C2sGuildInspect),
    ] {
        // Act
        dispatch_ui_action(&mut transport, &world, verb, "路人丙", 0).unwrap();
        let unnamed = dispatch_ui_action(&mut transport, &world, verb, "", 0);

        // Assert
        let sent = transport.typed.last().unwrap();
        assert_eq!(xlqy_wire::c2s_message_kind(sent).unwrap(), message.0, "{verb}");
        let name = "路人丙".as_bytes();
        assert!(sent.windows(name.len()).any(|part| part == name), "{verb}");
        assert!(unnamed.is_err(), "{verb}");
    }
}

#[test]
fn task_reset_and_hint_use_capability_bound_flatbuffers_commands() {
    let mut transport = RecordingTransport::default();
    let mut world = WorldSnapshot::default();
    world.quests.push(xlqy_core::Quest {
        id: "task/newbie/pests".into(),
        revision: 7,
        title: "消灭害虫".into(),
        ..Default::default()
    });

    dispatch_ui_action(&mut transport, &world, "taskreset", "", 0).unwrap();
    dispatch_ui_action(&mut transport, &world, "taskhint", "", 0).unwrap();
    for payload in &transport.typed {
        assert_eq!(
            xlqy_wire::c2s_message_kind(payload).unwrap(),
            xlqy_wire::proto::wrapper::xlqy3::proto::AnyC2s::C2sTaskCommand.0
        );
    }
}

#[test]
fn unmigrated_actions_fail_before_transport() {
    let mut transport = RecordingTransport::default();
    assert!(matches!(
        dispatch_ui_action(&mut transport, &WorldSnapshot::default(), "chat", "你好", 2),
        Err(DispatchError::Command(
            CommandError::UnsupportedAction { .. }
        ))
    ));
    assert!(transport.typed.is_empty());
}

#[test]
fn encoding_and_both_transport_failures_are_observable() {
    let mut transport = RecordingTransport::default();
    assert!(matches!(
        dispatch_ui_action(&mut transport, &WorldSnapshot::default(), "equip", "", 1000),
        Err(DispatchError::Command(CommandError::InvalidIndex { .. }))
    ));

    transport.fail = true;
    assert_eq!(
        dispatch_ui_action(&mut transport, &WorldSnapshot::default(), "equip", "", 1),
        Err(DispatchError::Transport("offline"))
    );
    assert!(matches!(
        dispatch_ui_action(&mut transport, &WorldSnapshot::default(), "chat", "x", 0),
        Err(DispatchError::Command(
            CommandError::UnsupportedAction { .. }
        ))
    ));
}

#[test]
fn dialogue_actions_use_server_issued_capabilities() {
    let mut transport = RecordingTransport::default();
    let mut world = WorldSnapshot::default();
    world.convo = Some(xlqy_core::Convo {
        interaction_id: "interaction-1".into(),
        node_id: "node-1".into(),
        kind: xlqy_core::DialogueNodeKind::Choice,
        speaker: "大壮".into(),
        text: "要接任务吗？".into(),
        choices: vec![
            xlqy_core::DialogueChoice {
                id: "accept".into(),
                label: "接受".into(),
                ..Default::default()
            },
            xlqy_core::DialogueChoice {
                id: "leave".into(),
                label: "离开".into(),
                ..Default::default()
            },
        ],
        requires_response: true,
        allow_cancel: true,
        ..Default::default()
    });

    assert_eq!(
        dispatch_ui_action(&mut transport, &world, "talk", "npc-7", 0),
        Ok(DispatchOutcome::Typed)
    );
    assert_eq!(
        dispatch_ui_action(&mut transport, &world, "say", "", 1),
        Ok(DispatchOutcome::Typed)
    );
    assert_eq!(
        dispatch_ui_action(&mut transport, &world, "endtalk", "", 0),
        Ok(DispatchOutcome::Typed)
    );
    let dialogue = world.convo.as_mut().unwrap();
    dialogue.kind = xlqy_core::DialogueNodeKind::Input;
    dialogue.choices.clear();
    assert_eq!(
        dispatch_ui_action(&mut transport, &world, "dialogue-input", "少侠", 0),
        Ok(DispatchOutcome::Typed)
    );
    assert_eq!(
        dispatch_ui_action(&mut transport, &world, "dialogue-cancel", "", 0),
        Ok(DispatchOutcome::Typed)
    );
    world.convo.as_mut().unwrap().kind = xlqy_core::DialogueNodeKind::ChoiceTable;
    assert_eq!(
        dispatch_ui_action(&mut transport, &world, "dialogue-cancel", "", 0),
        Ok(DispatchOutcome::Typed)
    );
    assert_eq!(transport.typed.len(), 6);
}

#[test]
fn dialogue_response_without_a_live_capability_fails_closed() {
    let mut transport = RecordingTransport::default();
    assert!(matches!(
        dispatch_ui_action(&mut transport, &WorldSnapshot::default(), "say", "", 0),
        Err(DispatchError::Command(CommandError::InvalidArgument { .. }))
    ));
    assert!(transport.typed.is_empty());
}

#[test]
fn guild_panel_actions_cross_the_typed_flatbuffers_boundary() {
    use xlqy_wire::proto::wrapper::xlqy3::proto as p;

    let mut transport = RecordingTransport::default();
    let mut world = WorldSnapshot::default();
    world.guild.revision = 42;
    world.guild.members.push(xlqy_core::GuildMember {
        name: "帮众甲".into(),
        ..Default::default()
    });
    world.guild.notices.push(xlqy_core::GuildNotice {
        id: 77,
        text: "旧公告".into(),
        ..Default::default()
    });

    for (action, argument, expected) in [
        ("guild-inspect", "帮众甲", p::AnyC2s::C2sGuildInspect),
        ("guild-create", "青云会", p::AnyC2s::C2sGuildCreate),
        ("guild-apply", "掌门", p::AnyC2s::C2sGuildApply),
        ("guild-invite", "新人甲", p::AnyC2s::C2sGuildInvite),
        (
            "guild-notice-publish",
            "今晚集合",
            p::AnyC2s::C2sGuildPublishNotice,
        ),
        ("guild-notice-delete", "", p::AnyC2s::C2sGuildDeleteNotice),
        ("guild-rank-assign", "长老", p::AnyC2s::C2sGuildAssignRank),
        ("guild-title-assign", "护法", p::AnyC2s::C2sGuildAssignTitle),
        ("guild-member-kick", "违规", p::AnyC2s::C2sGuildKick),
        ("guild-leave", "云游", p::AnyC2s::C2sGuildLeave),
        (
            "guild-master-transfer",
            "传位",
            p::AnyC2s::C2sGuildTransferMaster,
        ),
        ("guild-donate", "5000", p::AnyC2s::C2sGuildDonate),
        ("guild-dissolve", "重整山门", p::AnyC2s::C2sGuildDissolve),
        (
            "guild-invitation-accept",
            "青云会",
            p::AnyC2s::C2sGuildInvitationDecision,
        ),
        (
            "guild-application-reject",
            "新人甲",
            p::AnyC2s::C2sGuildApplicationDecision,
        ),
    ] {
        dispatch_ui_action(&mut transport, &world, action, argument, 0).unwrap();
        let frame = transport.typed.last().unwrap();
        assert_eq!(
            xlqy_wire::c2s_message_kind(frame).unwrap(),
            expected.0,
            "{action}"
        );
    }
}
