use super::*;
use crate::{encode_create_char, encode_select_char};
use flatbuffers::FlatBufferBuilder as Fbb;
use xlqy_core::open_requests::guild_decision_id;

#[test]
fn guarded_warehouse_selection_preserves_slot_and_all_guard_bits() {
    let bytes = encode_client_command(&ClientCommand::StoreBatch {
        deposit: false,
        picks: vec![(256, 17), (1999, u64::MAX)],
    });
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    let m = wrapper.msg_as_c2s_store_batch().unwrap();
    assert!(!m.deposit());
    assert_eq!(m.slots().get(1), 1999);
    assert_eq!(m.guards().get(1), u64::MAX);
}

#[test]
fn map_request_encoder_keeps_the_map_and_connection_request_id() {
    // Arrange
    let request_id = 41;

    // Act
    let bytes = encode_map_request(request_id, "杭州城");
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();

    // Assert
    assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sMapRequest);
    let request = wrapper.msg_as_c2s_map_request().unwrap();
    assert_eq!(request.request_id(), request_id);
    assert_eq!(request.map(), Some("杭州城"));
}

#[test]
fn path_request_encoder_keeps_strict_source_and_mounted_coordinates() {
    // Arrange
    let request_id = 42;

    // Act
    let bytes = encode_path_request(request_id, "杭州城", (12, 34), (56, 78), true, true);
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();

    // Assert
    assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sPathRequest);
    let request = wrapper.msg_as_c2s_path_request().unwrap();
    assert_eq!(request.request_id(), request_id);
    assert_eq!(request.map(), Some("杭州城"));
    assert_eq!(
        (request.start().unwrap().x(), request.start().unwrap().y()),
        (12, 34)
    );
    assert_eq!(
        (request.end().unwrap().x(), request.end().unwrap().y()),
        (56, 78)
    );
    assert!(request.mounted());
    assert!(request.strict_source());
}

#[test]
fn correlated_path_response_is_not_mistaken_for_legacy_http_path() {
    // Arrange
    let mut builder = Fbb::new();
    let map = builder.create_string("杭州城");
    let response = p::S2cPathResponse::create(
        &mut builder,
        &p::S2cPathResponseArgs {
            request_id: 43,
            map: Some(map),
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cPathResponse,
            msg: Some(response.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);

    // Act
    let decoded = decode_s2c(builder.finished_data());

    // Assert
    assert!(matches!(
        decoded,
        S2cKind::CorrelatedPathResponse { request_id: 43, map, .. } if map == "杭州城"
    ));
}

#[test]
fn correlated_path_without_map_fails_closed_instead_of_becoming_local_path() {
    // Arrange
    let mut builder = Fbb::new();
    let response = p::S2cPathResponse::create(
        &mut builder,
        &p::S2cPathResponseArgs {
            request_id: 43,
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cPathResponse,
            msg: Some(response.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);

    // Act
    let decoded = decode_s2c(builder.finished_data());

    // Assert
    assert!(matches!(decoded, S2cKind::Invalid(_)));
}

#[test]
fn resource_error_decodes_as_typed_correlated_failure() {
    // Arrange
    let mut builder = Fbb::new();
    let map = builder.create_string("杭州城");
    let error = p::S2cResourceError::create(
        &mut builder,
        &p::S2cResourceErrorArgs {
            request_id: 44,
            map: Some(map),
            kind: p::ResourceErrorKind::NoPath,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cResourceError,
            msg: Some(error.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);

    // Act
    let decoded = decode_s2c(builder.finished_data());

    // Assert
    assert!(matches!(
        decoded,
        S2cKind::ResourceError {
            request_id: 44,
            map,
            kind: ResourceErrorKind::NoPath,
        } if map == "杭州城"
    ));
}

#[test]
fn legacy_http_path_response_keeps_zero_correlation_id() {
    // Arrange
    let mut builder = Fbb::new();
    let response = p::S2cPathResponse::create(&mut builder, &p::S2cPathResponseArgs::default());
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cPathResponse,
            msg: Some(response.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);

    // Act
    let decoded = decode_s2c(builder.finished_data());

    // Assert
    assert!(matches!(decoded, S2cKind::PathResponse(_)));
}

#[test]
fn destroy_item_command_carries_the_bag_slot_and_whole_stack() {
    // Arrange: the confirm box's action for a 3-item stack in bag slot 4.
    let action = xlqy_core::ServerAction::Discard {
        target: xlqy_core::DiscardTarget::Drop {
            slot: 4,
            quantity: 3,
        },
        guard: u64::MAX,
    };
    let command = xlqy_app::ClientCommand::try_from(action).expect("typed drop command");

    // Act
    let bytes = encode_client_command(&command);

    // Assert: the server's C2sDropItem fields.
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes)
        .expect("valid drop command wrapper");
    assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sDropItem);
    let drop = wrapper.msg_as_c2s_drop_item().unwrap();
    assert_eq!(
        (drop.bag_slot(), drop.quantity(), drop.discard_guard()),
        (4, 3, u64::MAX)
    );
}

#[test]
fn menu_and_life_skill_destroy_echo_the_confirmation_guard() {
    use xlqy_core::{DiscardTarget, ServerAction};
    for target in [DiscardTarget::Menu(999), DiscardTarget::Craft(7)] {
        let action = ServerAction::Discard {
            target,
            guard: u64::MAX,
        };
        let command = xlqy_app::ClientCommand::try_from(action).unwrap();
        let bytes = encode_client_command(&command);
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
        if let Some(cmd) = wrapper.msg_as_c2s_item_command() {
            assert_eq!(
                (cmd.command().0, cmd.slot(), cmd.discard_guard()),
                (6, 999, u64::MAX)
            );
        } else {
            let cmd = wrapper.msg_as_c2s_craft().unwrap();
            assert_eq!((cmd.action(), cmd.discard_guard()), (20, u64::MAX));
        }
    }
}

#[test]
fn clear_quick_skill_command_is_the_source_clear_quick_kind() {
    // Arrange
    let action = xlqy_core::ServerAction::Act {
        verb: "clearquickskill".into(),
        arg: "道家/剑术/001".into(),
        idx: 0,
    };
    let command = xlqy_app::ClientCommand::try_from(action).expect("typed clear command");

    // Act
    let bytes = encode_client_command(&command);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    let skill = wrapper.msg_as_c2s_skill_command().expect("skill command");
    assert_eq!(skill.kind(), p::SkillCommandKind::ClearQuick);
    assert_eq!(skill.skill_id(), Some("道家/剑术/001"));
}

#[test]
fn revive_command_is_a_typed_flatbuffer_with_the_selected_method() {
    let bytes = encode_client_command(&ClientCommand::Revive { method: 0 });
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes)
        .expect("valid revive command wrapper");
    assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sRevive);
    assert_eq!(wrapper.msg_as_c2s_revive().unwrap().method(), 0);
}

#[test]
fn task_log_projection_follows_source_logs_not_lifecycle_audit_rows() {
    let mut builder = Fbb::new();
    let active_id = builder.create_string("进行中任务");
    let active_title = builder.create_string("进行中任务");
    let abandoned_id = builder.create_string("已重置任务");
    let abandoned_title = builder.create_string("已重置任务");
    let empty = builder.create_string("");
    let active = p::TaskLifecycleRecord::create(
        &mut builder,
        &p::TaskLifecycleRecordArgs {
            id: Some(active_id),
            title: Some(active_title),
            status: p::TaskLifecycleStatus::Active,
            step: 7,
            failure_reason: Some(empty),
            ..Default::default()
        },
    );
    let abandoned = p::TaskLifecycleRecord::create(
        &mut builder,
        &p::TaskLifecycleRecordArgs {
            id: Some(abandoned_id),
            title: Some(abandoned_title),
            status: p::TaskLifecycleStatus::Abandoned,
            failure_reason: Some(empty),
            ..Default::default()
        },
    );
    let records = builder.create_vector(&[active, abandoned]);
    let source_log = p::TaskVar::create(
        &mut builder,
        &p::TaskVarArgs {
            key: Some(active_id),
            value: 0,
        },
    );
    let source_logs = builder.create_vector(&[source_log]);
    let exact_variable = p::TaskVar::create(
        &mut builder,
        &p::TaskVarArgs {
            key: Some(active_id),
            value: 8,
        },
    );
    let variables = builder.create_vector(&[exact_variable]);
    let snapshot = p::S2cTaskSnapshot::create(
        &mut builder,
        &p::S2cTaskSnapshotArgs {
            records: Some(records),
            variables: Some(variables),
            source_logs: Some(source_logs),
            ..Default::default()
        },
    );
    builder.finish(snapshot, None);
    let snapshot = flatbuffers::root::<p::S2cTaskSnapshot>(builder.finished_data()).unwrap();

    let quests = quests_from_task_snapshot(snapshot);
    assert_eq!(quests.len(), 1);
    assert_eq!(quests[0].id, "进行中任务");
    assert_eq!(quests[0].step, 7);
    assert_eq!(
        task_variables_from_task_snapshot(snapshot).get("进行中任务"),
        Some(&8)
    );
}

#[test]
fn motion_plan_is_transient_but_correlated_stop_commits_final_position() {
    let mut world = WorldSnapshot::default();
    world.char.name = "侠客".into();
    world.char.map = "武夷山".into();
    world.char.x = 100;
    world.char.y = 200;

    let plan = S2cKind::ActorMotionPlan(xlqy_core::ActorMotionPlan {
        movement_id: 7,
        actor_id: "entity/player/侠客".into(),
        map_id: "武夷山".into(),
        server_started_at_ms: 1_000,
        from_x: 100,
        from_y: 200,
        waypoints: vec![(300, 200)],
        speed: 4,
        direction: 6,
        mounted: false,
        source: xlqy_core::MotionPlanSource::Assistant,
        run_id: 3,
        assistant_runtime_revision: 9,
        requested_destination: Some((310, 200)),
    });
    assert!(apply_s2c_to_world(&mut world, &plan));
    assert_eq!((world.char.x, world.char.y), (100, 200));

    let stopped = S2cKind::ActorMotionStopped(xlqy_core::ActorMotionStopped {
        movement_id: 7,
        actor_id: "entity/player/侠客".into(),
        map_id: "武夷山".into(),
        server_time_ms: 2_000,
        x: 300,
        y: 200,
        direction: 6,
        reason: xlqy_core::MotionStopReason::Arrived,
    });
    assert!(apply_s2c_to_world(&mut world, &stopped));
    assert_eq!((world.char.x, world.char.y), (300, 200));
}

#[test]
fn successful_guild_decision_consumes_only_the_answered_application() {
    let first = GuildApplication {
        request_id: 41,
        guild_name: "测试帮派".into(),
        applicant: "甲".into(),
        applicant_level: 90,
        expires_at_unix_ms: 1_000,
    };
    let second = GuildApplication {
        request_id: 42,
        guild_name: "测试帮派".into(),
        applicant: "乙".into(),
        applicant_level: 90,
        expires_at_unix_ms: 2_000,
    };
    let mut world = WorldSnapshot::default();

    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::GuildApplication(first.clone()),
    ));
    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::GuildApplication(second.clone()),
    ));
    assert_eq!(
        world.guild.pending_applications,
        vec![first, second.clone()]
    );

    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::GuildCommandResult(GuildCommandResult {
            client_request_id: guild_decision_id(7, "甲"),
            operation: GuildOperation::DecideApplication,
            ok: false,
            reason: "权限不足".into(),
            guild_revision: 3,
        }),
    ));
    assert_eq!(world.guild.pending_applications.len(), 2);

    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::GuildCommandResult(GuildCommandResult {
            client_request_id: guild_decision_id(8, "甲"),
            operation: GuildOperation::DecideApplication,
            ok: true,
            reason: String::new(),
            guild_revision: 4,
        }),
    ));
    assert_eq!(world.guild.pending_applications, vec![second]);
    assert_eq!(
        world
            .guild
            .last_command_result
            .as_ref()
            .map(|result| result.client_request_id),
        Some(guild_decision_id(8, "甲"))
    );
}

#[test]
fn accepted_basic_attack_selects_the_typed_entity_for_followup_casts() {
    let mut world = WorldSnapshot {
        entities: vec![Entity {
            id: "npc-7".into(),
            name: "七彩锦鸡".into(),
            kind: "enemy".into(),
            hp: 1000,
            hp_max: 1000,
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::ActionResult(ActionOutcome {
            kind: p::ActionKind::BasicAttack.0,
            result: p::ActionResult::Accepted.0,
            actor_id: "player-1".into(),
            target_id: "npc-7".into(),
            ability: "普通攻击".into(),
            item_name: String::new(),
            quantity: 0,
            skill_id: String::new(),
            client_action_id: 0,
            target_x: 260,
            target_y: 248,
            direction: 6,
            target_life: 1000,
            target_life_max: 1000,
            critical: false,
            reason: String::new(),
        }),
    ));
    assert_eq!(
        world.combat,
        Some(Combat {
            target_id: "npc-7".into(),
            name: "七彩锦鸡".into(),
            hp: 1000
        })
    );
}

#[test]
fn typed_map_resource_decodes_to_owned_core_model() {
    let mut builder = Fbb::new();
    let map_name = builder.create_string("五行山东");
    let image = builder.create_string("assets/maps/6057442b.jpg");
    let tile_base = builder.create_string("assets/tiles/五行山东");
    let tile_name = builder.create_string("0003_f002");
    let tile_names = builder.create_vector(&[tile_name]);
    let tile_indices = builder.create_vector(&[1u16, 0]);
    let sprite_name = builder.create_string("/png/source/image/tree.png");
    let sprite_names = builder.create_vector(&[sprite_name]);
    let quad_points = [
        p::MapCoord::new(100, 95),
        p::MapCoord::new(90, 100),
        p::MapCoord::new(100, 105),
        p::MapCoord::new(110, 100),
    ];
    let quad = builder.create_vector(&quad_points);
    let object = p::MapSceneObject::create(
        &mut builder,
        &p::MapSceneObjectArgs {
            sprite_index: 0,
            x: 100,
            y: 100,
            x1: 80,
            y1: 60,
            x2: 120,
            y2: 110,
            quad: Some(quad),
            ..Default::default()
        },
    );
    let objects = builder.create_vector(&[object]);
    let npc_name = builder.create_string("铁铺掌柜");
    let npc = p::MapNpcPlacement::create(
        &mut builder,
        &p::MapNpcPlacementArgs {
            name: Some(npc_name),
            x: 6587,
            y: 8428,
            behavior: p::MapNpcBehavior::Friendly,
        },
    );
    let npc_placements = builder.create_vector(&[npc]);
    let resource = p::S2cMapResource::create(
        &mut builder,
        &p::S2cMapResourceArgs {
            map: Some(map_name),
            image: Some(image),
            tile_base: Some(tile_base),
            world_width: 256,
            world_height: 64,
            tile_columns: 2,
            tile_rows: 1,
            cell_width: 128.0,
            cell_height: 64.0,
            tile_names: Some(tile_names),
            tile_indices: Some(tile_indices),
            sprite_names: Some(sprite_names),
            scene_objects: Some(objects),
            npc_placements: Some(npc_placements),
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cMapResource,
            msg: Some(resource.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);

    let S2cKind::MapResource(map) = decode_s2c(builder.finished_data()) else {
        panic!("expected typed map resource");
    };
    assert_eq!(map.map, "五行山东");
    assert_eq!(map.tile_name(0, 0), Some("0003_f002"));
    assert_eq!(map.tile_name(0, 1), None);
    assert_eq!(map.scene_objects.len(), 1);
    assert_eq!(map.scene_objects[0].sprite, "/png/source/image/tree.png");
    assert!(map.scene_objects[0].has_area());
    assert_eq!(map.npc_placements.len(), 1);
    assert_eq!(map.npc_placements[0].name, "铁铺掌柜");
    assert_eq!(map.npc_placements[0].behavior, MapNpcBehavior::Friendly);
}

#[test]
fn every_scalar_wire_mapping_has_an_explicit_fallback() {
    assert_eq!(gender(2), Gender::Female);
    assert_eq!(gender(0), Gender::Male);
    for (raw, expected) in [
        (0, ItemKind::Hat),
        (1, ItemKind::Adorn),
        (2, ItemKind::Ring),
        (3, ItemKind::Wrist),
        (4, ItemKind::Cloth),
        (5, ItemKind::Shoes),
        (6, ItemKind::Weapon),
        (7, ItemKind::Mount),
        (8, ItemKind::Pet),
        (9, ItemKind::Gem),
        (10, ItemKind::Material),
        (11, ItemKind::Food),
        (12, ItemKind::PetFood),
        (13, ItemKind::Charm),
        (14, ItemKind::Task),
        (15, ItemKind::Obj),
        (255, ItemKind::Unknown),
    ] {
        assert_eq!(item_kind(raw), expected);
    }
    for (raw, expected) in [(1, "释家"), (2, "道家"), (3, "儒家"), (9, "")] {
        assert_eq!(profession_label(raw), expected);
    }
    for (raw, expected) in [
        (1, "player"),
        (2, "npc"),
        (3, "task"),
        (4, "enemy"),
        (5, "pet"),
        (6, "summon"),
        (9, ""),
    ] {
        assert_eq!(entity_kind_label(raw), expected);
    }
    for (raw, expected) in [
        (1, "可接"),
        (2, "进行中"),
        (3, "已拒绝"),
        (4, "已放弃"),
        (5, "已完成"),
        (6, "失败"),
        (9, ""),
    ] {
        assert_eq!(task_status_label(raw), expected);
    }
    for (raw, expected) in [
        (1, "talk"),
        (2, "item"),
        (3, "kill"),
        (4, "travel"),
        (5, "interact"),
        (6, "gather"),
        (7, "timer"),
        (8, "escort"),
        (9, "party"),
        (10, "scripted"),
        (11, ""),
    ] {
        assert_eq!(task_objective_kind_label(raw), expected);
    }
    for (delta, expected) in [
        ((0, -1), 0),
        ((1, -1), 1),
        ((1, 0), 2),
        ((1, 1), 3),
        ((0, 1), 4),
        ((-1, 1), 5),
        ((-1, 0), 6),
        ((-1, -1), 7),
        ((0, 0), 0),
    ] {
        assert_eq!(direction_from_delta(delta.0, delta.1), expected);
    }
}

#[test]
fn movement_enum_bridges_cover_every_protocol_state() {
    for (core, wire) in [
        (MoveCommandKind::Start, p::MoveCommandKind::Start),
        (MoveCommandKind::Checkpoint, p::MoveCommandKind::Checkpoint),
        (MoveCommandKind::Stop, p::MoveCommandKind::Stop),
        (MoveCommandKind::Cancel, p::MoveCommandKind::Cancel),
        (
            MoveCommandKind::TeleportRequest,
            p::MoveCommandKind::TeleportRequest,
        ),
    ] {
        assert_eq!(fbs_move_command_kind(core), wire);
    }
    for (core, wire) in [
        (MoveInputKind::Unknown, p::MoveInputKind::Unknown),
        (MoveInputKind::ClickToMove, p::MoveInputKind::ClickToMove),
        (MoveInputKind::Keyboard, p::MoveInputKind::Keyboard),
        (MoveInputKind::AutoPath, p::MoveInputKind::AutoPath),
        (MoveInputKind::Scripted, p::MoveInputKind::Scripted),
    ] {
        assert_eq!(fbs_move_input_kind(core), wire);
    }
    for (wire, core) in [
        (p::MoveAckKind::Ack, MoveAckKind::Ack),
        (p::MoveAckKind::Stale, MoveAckKind::Stale),
        (p::MoveAckKind::Correction, MoveAckKind::Correction),
        (p::MoveAckKind::Resync, MoveAckKind::Resync),
        (p::MoveAckKind::Rejected, MoveAckKind::Rejected),
        (p::MoveAckKind(255), MoveAckKind::Rejected),
    ] {
        assert_eq!(move_ack_kind(wire), core);
    }
    for (wire, core) in [
        (p::MoveRejectReason::None, MoveRejectReason::None),
        (
            p::MoveRejectReason::StaleSequence,
            MoveRejectReason::StaleSequence,
        ),
        (
            p::MoveRejectReason::InvalidMap,
            MoveRejectReason::InvalidMap,
        ),
        (p::MoveRejectReason::Blocked, MoveRejectReason::Blocked),
        (
            p::MoveRejectReason::SpeedLimit,
            MoveRejectReason::SpeedLimit,
        ),
        (
            p::MoveRejectReason::TooFarFromConfirmed,
            MoveRejectReason::TooFarFromConfirmed,
        ),
        (
            p::MoveRejectReason::SessionNotReady,
            MoveRejectReason::SessionNotReady,
        ),
        (p::MoveRejectReason(255), MoveRejectReason::SessionNotReady),
    ] {
        assert_eq!(move_reject_reason(wire), core);
    }
    for (wire, core) in [
        (p::EntityMoveKind::Start, EntityMoveKind::Start),
        (p::EntityMoveKind::Checkpoint, EntityMoveKind::Checkpoint),
        (p::EntityMoveKind::Stop, EntityMoveKind::Stop),
        (p::EntityMoveKind::Teleport, EntityMoveKind::Teleport),
        (p::EntityMoveKind::Despawn, EntityMoveKind::Despawn),
        (p::EntityMoveKind(255), EntityMoveKind::Checkpoint),
    ] {
        assert_eq!(entity_move_kind(wire), core);
    }
    assert_eq!(move_point(None), MovePoint { x: 0, y: 0 });
}

#[test]
fn session_command_encoders_preserve_all_fields() {
    let login = encode_login("account", "secret", 42, xlqy_core::OnlineClient::Web);
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&login).unwrap();
    let login = wrapper.msg_as_c2s_login().unwrap();
    assert_eq!(login.account(), Some("account"));
    assert_eq!(login.password(), Some("secret"));
    assert_eq!(login.version(), 42);
    assert_eq!(login.client_kind(), p::ClientKind::Web);

    let select = encode_select_char("李逍遥");
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&select).unwrap();
    assert_eq!(
        wrapper.msg_as_c2s_select_char().unwrap().name(),
        Some("李逍遥")
    );

    let create = encode_create_char("赵灵儿", 2, 17, 3);
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&create).unwrap();
    let create = wrapper.msg_as_c2s_create_char().unwrap();
    assert_eq!(create.name(), Some("赵灵儿"));
    assert_eq!(
        (create.gender(), create.portrait(), create.profession()),
        (2, 17, 3)
    );
}

#[test]
fn malformed_lobby_enum_fails_closed() {
    // Arrange
    let mut builder = Fbb::new();
    let name = builder.create_string("损坏角色");
    let character = p::CharBrief::create(
        &mut builder,
        &p::CharBriefArgs {
            name: Some(name),
            profession: p::Profession(255),
            gender: p::Gender::Male,
            ..Default::default()
        },
    );
    let characters = builder.create_vector(&[character]);
    let login = p::S2cLoginOk::create(
        &mut builder,
        &p::S2cLoginOkArgs {
            chars: Some(characters),
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cLoginOk,
            msg: Some(login.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);

    // Act
    let decoded = decode_s2c(builder.finished_data());

    // Assert
    let S2cKind::Invalid(reason) = decoded else {
        panic!("malformed lobby character must fail closed");
    };
    assert!(reason.contains("invalid lobby profession 255"), "{reason}");
}

/// Encode a many-field snapshot, decode it, and assert the owned `WorldSnapshot`
/// via typed `==` — no strings, no JSON. Proves enum bridges (Gender / ItemKind),
/// paired `[cur,max]` fields, nested structs (Six6), and vectors all round-trip.
#[test]
fn full_snapshot_decodes_to_typed_world() {
    let mut b = Fbb::new();

    // char
    let cname = b.create_string("李逍遥");
    let mapname = b.create_string("杭州城");
    let guild_name = b.create_string("临安盟");
    let guild_title = b.create_string("护法");
    let ch = {
        let a = p::SnapCharArgs {
            name: Some(cname),
            level: 12,
            gender: p::Gender::Female,
            strength: 20,
            life: 100,
            life_max: 120,
            phys_atk: 30,
            phys_def: 8,
            gold: 777,
            x: 42,
            y: 17,
            map: Some(mapname),
            guild_name: Some(guild_name),
            guild_title: Some(guild_title),
            dead: false,
            speed: 5,
            mount: true,
            ..Default::default()
        };
        p::SnapChar::create(&mut b, &a)
    };

    // bag: one equippable weapon instance
    let iname = b.create_string("轩辕剑");
    let it = p::SnapItem::create(
        &mut b,
        &p::SnapItemArgs {
            i: 3,
            name: Some(iname),
            qty: 1,
            enchant: 5,
            equippable: true,
            equip_slot: 7,
            ..Default::default()
        },
    );
    let bag = b.create_vector(&[it]);

    // skills
    let sid = b.create_string("s.sword");
    let sname = b.create_string("御剑术");
    let se = p::SnapSkillEntry::create(
        &mut b,
        &p::SnapSkillEntryArgs {
            skill_id: Some(sid),
            name: Some(sname),
            level: 3,
            cooldown: 2,
            exp: 123,
        },
    );
    let skills = b.create_vector(&[se]);

    // friends
    let fname = b.create_string("赵灵儿");
    let fr = p::SnapFriend::create(
        &mut b,
        &p::SnapFriendArgs {
            name: Some(fname),
            level: 15,
            online: true,
            favor: 99,
        },
    );
    let friends = b.create_vector(&[fr]);

    // userdata (male, to exercise the other gender branch)
    let uname = b.create_string("林月如");
    let ud = p::SnapUserData::create(
        &mut b,
        &p::SnapUserDataArgs {
            name: Some(uname),
            gender: p::Gender::Male,
            portrait: 7,
            favor: 88,
            ..Default::default()
        },
    );

    // a world entity carrying a sprite descriptor (with one action override)
    let ename = b.create_string("客栈老板");
    let ekind = b.create_string("npc");
    let eid = b.create_string("npc.42");
    let fb = b.create_string("head/城镇/掌柜");
    let aname = b.create_string("走");
    let action_frame_base = b.create_string("head/城镇/掌柜-走");
    let action_offsets = b.create_vector(&[17, 18, 19, 20, 21, 22, 23, 24]);
    let act = p::SnapSpriteAction::create(
        &mut b,
        &p::SnapSpriteActionArgs {
            name: Some(aname),
            frames: 4,
            frame_ms: 100,
            frame_base: Some(action_frame_base),
            fw: 80.0,
            fh: 96.0,
            cx: 39.0,
            cy: 72.0,
            dirs: 8,
            first_frame_offset_y_by_direction: Some(action_offsets),
            sheet_width: 320,
            sheet_height: 768,
            cell_width: 80,
            cell_height: 96,
            ..Default::default()
        },
    );
    let acts = b.create_vector(&[act]);
    let offsets = b.create_vector(&[7, 8, 9, 10, 11, 12, 13, 14]);
    let esp = p::SnapSprite::create(
        &mut b,
        &p::SnapSpriteArgs {
            frame_base: Some(fb),
            fw: 48.0,
            fh: 64.0,
            dirs: 8,
            frames: 2,
            cx: 24.0,
            cy: 64.0,
            frame_ms: 120,
            actions: Some(acts),
            first_frame_offset_y_by_direction: Some(offsets),
            sheet_width: 96,
            sheet_height: 512,
            cell_width: 48,
            cell_height: 64,
            ..Default::default()
        },
    );
    let sale_ad = b.create_string("好货");
    let ent = p::SnapEntity::create(
        &mut b,
        &p::SnapEntityArgs {
            id: Some(eid),
            name: Some(ename),
            on_sale: true,
            sale_ad: Some(sale_ad),
            x: 30,
            y: 12,
            kind: Some(ekind),
            hp: 80,
            hp_max: 100,
            page: 3,
            interaction: p::EntityInteraction::Item,
            monster_grade: p::MonsterGrade::Blue,
            boss_kind: p::BossKind::NotBoss,
            asc_class: p::AscensionClass::Second,
            honor: 7,
            sprite: Some(esp),
            ..Default::default()
        },
    );
    let entities = b.create_vector(&[ent]);

    // world overlays
    let pto = b.create_string("苏州");
    let portal0 = p::SnapPortal::create(
        &mut b,
        &p::SnapPortalArgs {
            x: 5,
            y: 9,
            to: Some(pto),
        },
    );
    let portals = b.create_vector(&[portal0]);
    let cbname = b.create_string("客栈老板");
    let cbtarget = b.create_string("combat-target");
    let cb = p::SnapCombat::create(
        &mut b,
        &p::SnapCombatArgs {
            name: Some(cbname),
            hp: 55,
            target_id: Some(cbtarget),
        },
    );
    let spk = b.create_string("丫鬟小玉");
    let ctext = b.create_string("公子请留步");
    let opt0 = b.create_string("好");
    let opt1 = b.create_string("不了");
    let opts = b.create_vector(&[opt0, opt1]);
    let cv = p::SnapConvo::create(
        &mut b,
        &p::SnapConvoArgs {
            speaker: Some(spk),
            text: Some(ctext),
            options: Some(opts),
        },
    );

    let snap = p::S2cWorldSnapshot::create(
        &mut b,
        &p::S2cWorldSnapshotArgs {
            char: Some(ch),
            entities: Some(entities),
            bag: Some(bag),
            skills: Some(skills),
            friends: Some(friends),
            userdata: Some(ud),
            portals: Some(portals),
            combat: Some(cb),
            convo: Some(cv),
            autoplay: true,
            ..Default::default()
        },
    );
    b.finish(snap, None);

    let w = decode_world_snapshot(b.finished_data()).expect("decode");

    // ── typed assertions (no text) ──
    assert_eq!(
        w.char,
        CharSnap {
            name: "李逍遥".into(),
            level: 12,
            guild_name: "临安盟".into(),
            guild_title: "护法".into(),
            gender: Gender::Female,
            attack_wu_xing: 1,
            defend_wu_xing: 1,
            str_: 20,
            life: [100, 120],
            phys: [30, 8],
            gold: 777,
            x: 42,
            y: 17,
            map: "杭州城".into(),
            dead: false,
            speed: 5,
            mount: true,
            ..Default::default()
        }
    );
    assert_eq!(
        w.bag,
        vec![ItemInstance {
            i: 3,
            name: "轩辕剑".into(),
            qty: 1,
            enchant: 5,
            equippable: true,
            equip_slot: 7,
            ..Default::default()
        }]
    );
    assert_eq!(
        w.skills,
        vec![SkillEntry {
            skill_id: "s.sword".into(),
            name: "御剑术".into(),
            level: 3,
            cooldown: 2,
            exp: 123,
        }]
    );
    assert_eq!(
        w.friends,
        vec![FriendRow {
            name: "赵灵儿".into(),
            level: 15,
            online: true,
            favor: 99,
            ..Default::default()
        }]
    );
    assert_eq!(w.userdata.gender, Gender::Male);
    assert_eq!(w.userdata.portrait, 7);
    assert_eq!(w.userdata.name, "林月如");

    assert_eq!(w.entities.len(), 1);
    let en = &w.entities[0];
    assert_eq!(en.name, "客栈老板");
    assert_eq!((en.x, en.y), (30, 12));
    assert_eq!(en.kind, "npc");
    assert_eq!((en.hp, en.hp_max), (80, 100));
    assert_eq!(en.page, 3);
    assert_eq!(en.interaction, EntityInteraction::Item);
    assert_eq!(en.monster_grade, MonsterGrade::Blue);
    assert_eq!(en.boss_kind, BossKind::NotBoss);
    assert_eq!(en.asc_class, AscensionClass::Second);
    assert_eq!(en.honor, 7);
    assert_eq!((en.on_sale, en.sale_ad.as_str()), (true, "好货"));
    let sp = en.sprite.as_ref().expect("entity sprite present");
    assert_eq!(sp.frame_base, "head/城镇/掌柜");
    assert_eq!(
        sp.first_frame_offset_y_by_direction,
        vec![7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0]
    );
    assert_eq!((sp.fw, sp.fh), (48.0, 64.0));
    assert_eq!((sp.dirs, sp.cx, sp.cy), (8, 24.0, 64.0));
    assert_eq!((sp.sheet_width, sp.sheet_height), (96, 512));
    assert_eq!((sp.cell_width, sp.cell_height), (48, 64));
    assert_eq!(
        sp.actions,
        vec![SpriteAction {
            name: "走".into(),
            frames: 4,
            frame_ms: 100,
            frame_base: "head/城镇/掌柜-走".into(),
            fw: 80.0,
            fh: 96.0,
            cx: 39.0,
            cy: 72.0,
            dirs: 8,
            first_frame_offset_y_by_direction: vec![17.0, 18.0, 19.0, 20.0, 21.0, 22.0, 23.0, 24.0,],
            sheet_width: 320,
            sheet_height: 768,
            cell_width: 80,
            cell_height: 96,
        }]
    );
    // char had no sprite set → None (present-or-absent semantics)
    assert!(w.char.sprite.is_none());

    // world overlays
    assert_eq!(
        w.portals,
        vec![Portal {
            x: 5,
            y: 9,
            to: "苏州".into()
        }]
    );
    assert_eq!(
        w.combat,
        Some(Combat {
            target_id: "combat-target".into(),
            name: "客栈老板".into(),
            hp: 55
        })
    );
    assert_eq!(
        w.convo,
        Some(Convo {
            speaker: "丫鬟小玉".into(),
            text: "公子请留步".into(),
            choices: vec![
                DialogueChoice {
                    label: "好".into(),
                    ..Default::default()
                },
                DialogueChoice {
                    label: "不了".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        })
    );
    assert!(w.autoplay);
    // absent vectors decode to empty, not error
    assert!(w.quests.is_empty() && w.nearby.is_empty() && w.enemies.is_empty());
}

/// A too-short buffer (can't even hold the root offset) is a clean `Err`,
/// never a panic — the verifier runs before any field access.
#[test]
fn truncated_buffer_is_rejected() {
    assert!(decode_world_snapshot(&[0u8; 3]).is_err());
}

/// The live-stream entry point: a size-prefixed `S2cWrapper` carrying an
/// `S2cWorldSnapshot` (the exact shape the server pushes) decodes to a world;
/// a non-frame buffer yields `None`, never a panic.
#[test]
fn s2c_frame_unwraps_snapshot() {
    let mut b = Fbb::new();
    let cname = b.create_string("苏媚");
    let ch = p::SnapChar::create(
        &mut b,
        &p::SnapCharArgs {
            name: Some(cname),
            level: 5,
            gender: p::Gender::Male,
            ..Default::default()
        },
    );
    let snap = p::S2cWorldSnapshot::create(
        &mut b,
        &p::S2cWorldSnapshotArgs {
            char: Some(ch),
            ..Default::default()
        },
    );
    // frame it exactly like the server: size-prefixed S2cWrapper union
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cWorldSnapshot,
            msg: Some(snap.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);

    let w = decode_s2c_frame(b.finished_data()).expect("frame carries a snapshot");
    assert_eq!(w.char.name, "苏媚");
    assert_eq!(w.char.level, 5);
    assert_eq!(w.char.gender, Gender::Male);

    // garbage / non-frame → None, not a panic
    assert!(decode_s2c_frame(&[0u8; 4]).is_none());
}

/// An empty-but-well-formed snapshot decodes to the default world (every field
/// absent), not an error — a partial snapshot is a valid partial world.
#[test]
fn empty_snapshot_decodes_to_default() {
    let mut b = Fbb::new();
    let snap = p::S2cWorldSnapshot::create(&mut b, &p::S2cWorldSnapshotArgs::default());
    b.finish(snap, None);
    let w = decode_world_snapshot(b.finished_data()).expect("decode");
    assert_eq!(w, WorldSnapshot::default());
}

/// The login catalogue frame (S2cCatalogue) decodes to typed item + skill defs.
#[test]
fn catalogue_frame_round_trips() {
    let mut b = Fbb::new();
    // one item def
    let definition_id = b.create_string("item/xyj");
    let visual_asset_id = b.create_string("item-visual/xyj");
    let dname = b.create_string("轩辕剑");
    let req = p::SnapItemReq::create(
        &mut b,
        &p::SnapItemReqArgs {
            level: 10,
            strength: 18,
            ..Default::default()
        },
    );
    let atk = p::Six6::new(50, 0, 0, 0, 0, 0);
    let stats = p::SnapItemStats::create(
        &mut b,
        &p::SnapItemStatsArgs {
            attack: Some(&atk),
            accuracy: 5,
            ..Default::default()
        },
    );
    let idef = p::SnapItemDef::create(
        &mut b,
        &p::SnapItemDefArgs {
            definition_id: Some(definition_id),
            visual_asset_id: Some(visual_asset_id),
            name: Some(dname),
            kind: p::ItemKind::ItemWeapon,
            equip_slot: 7,
            req: Some(req),
            stats: Some(stats),
            ..Default::default()
        },
    );
    let item_defs = b.create_vector(&[idef]);
    // one skill def with a level
    let sid = b.create_string("s.sword");
    let snm = b.create_string("御剑术");
    let func = b.create_string("ATTACK");
    let profession = b.create_string("道家");
    let school = b.create_string("剑术");
    let req_profession = b.create_string("道家");
    let lvl = p::SnapSkillLevel::create(
        &mut b,
        &p::SnapSkillLevelArgs {
            fight_point_cost: 2,
            req_level: 5,
            req_numen: 0,
            mana: 10,
            thew: 3,
            cooldown: 8,
            cast_delay: 2,
            max_distance: 400,
            ..Default::default()
        },
    );
    let levels = b.create_vector(&[lvl]);
    let automation = p::SnapSkillAutomation::create(
        &mut b,
        &p::SnapSkillAutomationArgs {
            profession: Some(profession),
            school: Some(school),
            req_profession: Some(req_profession),
            activation: p::SkillActivationStorage::Active,
            function: p::SkillFunctionStorage::Attack,
            target: p::SkillTargetStorage::Entity,
            delivery: p::SkillDeliveryStorage::SingleTrace,
            attack_range: 400,
            move_code: 2,
            ..Default::default()
        },
    );
    let sdef = p::SnapSkillDef::create(
        &mut b,
        &p::SnapSkillDefArgs {
            skill_id: Some(sid),
            name: Some(snm),
            func: Some(func),
            max_level: 9,
            unlock_req_level: 5,
            levels: Some(levels),
            automation: Some(automation),
            ..Default::default()
        },
    );
    let skill_defs = b.create_vector(&[sdef]);
    let visual_chr = b.create_string("char/地图/华东/杭州城/花蝴蝶.chr");
    let visual_frame = b.create_string("sprite/flower-butterfly");
    let visual_sprite = p::SnapSprite::create(
        &mut b,
        &p::SnapSpriteArgs {
            frame_base: Some(visual_frame),
            fw: 128.0,
            fh: 96.0,
            dirs: 8,
            frames: 6,
            frame_ms: 120,
            ..Default::default()
        },
    );
    let visual = p::SnapEntityVisual::create(
        &mut b,
        &p::SnapEntityVisualArgs {
            entity_kind: p::EntityKind::Enemy,
            chr_file: Some(visual_chr),
            sprite: Some(visual_sprite),
        },
    );
    let entity_visuals = b.create_vector(&[visual]);
    let cat = p::S2cCatalogue::create(
        &mut b,
        &p::S2cCatalogueArgs {
            item_defs: Some(item_defs),
            skill_defs: Some(skill_defs),
            entity_visuals: Some(entity_visuals),
            task_query: None,
            craft_recipes: None,
            display_names: None,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cCatalogue,
            msg: Some(cat.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);

    let (items, skills, entity_visuals, task_query, craft_recipes) =
        decode_catalogue_frame(b.finished_data()).expect("catalogue");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].definition_id, "item/xyj");
    assert_eq!(items[0].visual_asset_id, "item-visual/xyj");
    assert_eq!(items[0].name, "轩辕剑");
    assert_eq!(items[0].kind, ItemKind::Weapon);
    assert_eq!(items[0].equip_slot, 7);
    assert_eq!(
        items[0].req,
        ItemReq {
            level: 10,
            strength: 18,
            ..Default::default()
        }
    );
    assert_eq!(items[0].stats.attack, [50, 0, 0, 0, 0, 0]);
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0].skill_id, "s.sword");
    assert_eq!(skills[0].func, "ATTACK");
    assert_eq!(skills[0].max_level, 9);
    assert_eq!(skills[0].levels[0].mana, 10);
    assert_eq!(skills[0].levels[0].cooldown, 8);
    assert_eq!(skills[0].levels[0].cast_delay, 2);
    assert!(task_query.is_empty());
    assert!(craft_recipes.is_empty());
    assert_eq!(skills[0].levels[0].max_distance, 400);
    assert_eq!(skills[0].automation.profession, "道家");
    assert_eq!(skills[0].automation.school, "剑术");
    assert_eq!(skills[0].automation.activation, SkillActivation::Active);
    assert_eq!(skills[0].automation.function, SkillFunction::Attack);
    assert_eq!(skills[0].automation.target, SkillTarget::Entity);
    assert_eq!(skills[0].automation.delivery, SkillDelivery::SingleTrace);
    assert!(skills[0].automation.function.is_offensive());
    let sprite = entity_visuals
        .get(&entity_visual_key(
            "enemy",
            "/CHAR\\地图/华东/杭州城/花蝴蝶.CHR",
        ))
        .expect("normalized CHR visual");
    assert_eq!(sprite.frame_base, "sprite/flower-butterfly");
    // a non-catalogue frame → None
    assert!(decode_catalogue_frame(&[0u8; 4]).is_none());
}

#[test]
fn source_movement_commands_encode_typed_fields() {
    let run_bytes = encode_run(100, 200, 356, 328, 4);
    let run_wrapper =
        flatbuffers::size_prefixed_root::<p::C2sWrapper>(&run_bytes).expect("run wrapper");
    assert_eq!(run_wrapper.msg_type(), p::AnyC2s::C2sRun);
    let run = run_wrapper.msg_as_c2s_run().expect("run payload");
    assert_eq!((run.x(), run.y()), (100, 200));
    assert_eq!((run.dest_x(), run.dest_y()), (356, 328));
    assert_eq!(run.speed(), 4);

    let move_bytes = encode_move(164, 232);
    let move_wrapper =
        flatbuffers::size_prefixed_root::<p::C2sWrapper>(&move_bytes).expect("move wrapper");
    let movement = move_wrapper.msg_as_c2s_move().expect("move payload");
    assert_eq!((movement.dest_x(), movement.dest_y()), (164, 232));

    let stand_bytes = encode_stand(164, 232, 15, 3, "目标");
    let stand_wrapper =
        flatbuffers::size_prefixed_root::<p::C2sWrapper>(&stand_bytes).expect("stand wrapper");
    let stand = stand_wrapper.msg_as_c2s_stand().expect("stand payload");
    assert_eq!((stand.x(), stand.y()), (164, 232));
    assert_eq!(stand.direction(), 7);
    assert_eq!(stand.appearance_action(), 3);
    assert_eq!(stand.contact_name(), Some("目标"));
}

#[test]
fn movement_v2_command_encodes_prediction_metadata() {
    let frame = encode_move_command(&MoveCommand {
        client_move_seq: 7,
        client_time_ms: 123_456,
        map_id: "杭州城".into(),
        kind: MoveCommandKind::Checkpoint,
        input: MoveInputKind::ClickToMove,
        from: MovePoint { x: 100, y: 200 },
        to: MovePoint { x: 300, y: 400 },
        speed: 27,
        direction: 9,
        mounted: true,
    });
    let wrapper =
        flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).expect("move command wrapper");
    assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sMoveCommand);
    let command = wrapper
        .msg_as_c2s_move_command()
        .expect("move command payload");
    assert_eq!(command.client_move_seq(), 7);
    assert_eq!(command.client_time_ms(), 123_456);
    assert_eq!(command.map_id(), Some("杭州城"));
    assert_eq!(command.kind(), p::MoveCommandKind::Checkpoint);
    assert_eq!(command.input(), p::MoveInputKind::ClickToMove);
    assert_eq!(command.from().map(|p| (p.x(), p.y())), Some((100, 200)));
    assert_eq!(command.to().map(|p| (p.x(), p.y())), Some((300, 400)));
    assert_eq!(command.speed(), 27);
    assert_eq!(command.direction(), 1);
    assert!(command.mounted());
}

#[test]
fn movement_v2_ack_and_entity_replication_decode() {
    let mut b = Fbb::new();
    let map_id = b.create_string("杭州城");
    let point = p::MovePoint::create(&mut b, &p::MovePointArgs { x: 640, y: 320 });
    let ack = p::S2cMoveAck::create(
        &mut b,
        &p::S2cMoveAckArgs {
            acked_client_move_seq: 9,
            server_move_seq: 10,
            server_time_ms: 123_456,
            map_id: Some(map_id),
            kind: p::MoveAckKind::Correction,
            reason: p::MoveRejectReason::SpeedLimit,
            position: Some(point),
            direction: 3,
            speed: 28,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cMoveAck,
            msg: Some(ack.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);

    match decode_s2c(b.finished_data()) {
        S2cKind::MoveAck(ack) => {
            assert_eq!(ack.acked_client_move_seq, 9);
            assert_eq!(ack.server_move_seq, 10);
            assert_eq!(ack.map_id, "杭州城");
            assert_eq!(ack.kind, MoveAckKind::Correction);
            assert_eq!(ack.reason, MoveRejectReason::SpeedLimit);
            assert_eq!(ack.position, MovePoint { x: 640, y: 320 });
        }
        _ => panic!("expected movement v2 ack"),
    }

    let mut b = Fbb::new();
    let entity_id = b.create_string("player.2");
    let map_id = b.create_string("杭州城");
    let from = p::MovePoint::create(&mut b, &p::MovePointArgs { x: 10, y: 20 });
    let to = p::MovePoint::create(&mut b, &p::MovePointArgs { x: 30, y: 40 });
    let movement = p::S2cEntityMovement::create(
        &mut b,
        &p::S2cEntityMovementArgs {
            entity_id: Some(entity_id),
            map_id: Some(map_id),
            server_move_seq: 11,
            server_time_ms: 123_999,
            kind: p::EntityMoveKind::Stop,
            from: Some(from),
            to: Some(to),
            speed: 25,
            direction: 4,
            mounted: false,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cEntityMovement,
            msg: Some(movement.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);

    match decode_s2c(b.finished_data()) {
        S2cKind::EntityMovement(movement) => {
            assert_eq!(movement.entity_id, "player.2");
            assert_eq!(movement.kind, EntityMoveKind::Stop);
            assert_eq!(movement.from, MovePoint { x: 10, y: 20 });
            assert_eq!(movement.to, MovePoint { x: 30, y: 40 });
        }
        _ => panic!("expected entity movement"),
    }
}

#[test]
fn movement_result_decodes_as_a_first_class_event() {
    let mut b = Fbb::new();
    let result = p::S2cMoveResult::create(
        &mut b,
        &p::S2cMoveResultArgs {
            x: 640,
            y: 320,
            accepted: false,
            kind: p::MoveResultKind::Correction,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cMoveResult,
            msg: Some(result.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);

    match decode_s2c(b.finished_data()) {
        S2cKind::MoveResult { x, y, accepted } => {
            assert_eq!((x, y, accepted), (640, 320, false));
        }
        _ => panic!("expected movement result"),
    }
}

fn encoded_skill_presentation(kind: p::SkillPresentationKind) -> Vec<u8> {
    let mut b = Fbb::new();
    let cast_id = b.create_string("cast-42");
    let geometry_seed = b.create_string("987654");
    let actor_id = b.create_string("player/李逍遥");
    let target_id = b.create_string("npc/山贼");
    let skill_id = b.create_string("道家/符术/001");
    let map_id = b.create_string("武夷山");
    let event = p::S2cSkillPresentation::create(
        &mut b,
        &p::S2cSkillPresentationArgs {
            kind,
            cast_id: Some(cast_id),
            geometry_seed: Some(geometry_seed),
            actor_id: Some(actor_id),
            target_id: Some(target_id),
            skill_id: Some(skill_id),
            level: 7,
            actor_x: 100,
            actor_y: 200,
            target_x: 300,
            target_y: 400,
            direction: 5,
            geometry_phase: 3,
            retire_x: 295,
            retire_y: 397,
            explode: true,
            map_id: Some(map_id),
            timer_carry: 2,
            duration_ms: 0,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cSkillPresentation,
            msg: Some(event.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

#[test]
fn skill_presentation_lifecycle_decodes_as_owned_typed_events() {
    for (wire_kind, core_kind) in [
        (
            p::SkillPresentationKind::Released,
            SkillPresentationKind::Released,
        ),
        (
            p::SkillPresentationKind::Retired,
            SkillPresentationKind::Retired,
        ),
        (
            p::SkillPresentationKind::ActorEffect,
            SkillPresentationKind::ActorEffect,
        ),
    ] {
        let S2cKind::SkillPresentation(event) = decode_s2c(&encoded_skill_presentation(wire_kind))
        else {
            panic!("expected typed skill presentation");
        };
        assert_eq!(event.kind, core_kind);
        assert_eq!(event.cast_id, "cast-42");
        assert_eq!(event.geometry_seed, "987654");
        assert_eq!(event.actor_id, "player/李逍遥");
        assert_eq!(event.target_id, "npc/山贼");
        assert_eq!(event.skill_id, "道家/符术/001");
        assert_eq!(event.level, 7);
        assert_eq!((event.actor_x, event.actor_y), (100, 200));
        assert_eq!((event.target_x, event.target_y), (300, 400));
        assert_eq!(event.direction, 5);
        assert_eq!(event.geometry_phase, 3);
        assert_eq!((event.retire_x, event.retire_y), (295, 397));
        assert!(event.explode);
        assert_eq!(event.map_id, "武夷山");
        assert_eq!(event.timer_carry, 2);
    }
}

#[test]
fn heartbeat_decodes_as_liveness_event() {
    let mut b = Fbb::new();
    let heartbeat = p::S2cHeartbeat::create(
        &mut b,
        &p::S2cHeartbeatArgs {
            server_time_ms: 1_234_567,
            sequence: 42,
            session_revision: 99,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cHeartbeat,
            msg: Some(heartbeat.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);

    match decode_s2c(b.finished_data()) {
        S2cKind::Heartbeat {
            server_time_ms,
            sequence,
            session_revision,
        } => {
            assert_eq!(server_time_ms, 1_234_567);
            assert_eq!(sequence, 42);
            assert_eq!(session_revision, 99);
        }
        _ => panic!("expected heartbeat"),
    }
}

#[test]
fn state_update_decodes_and_replaces_typed_status_effects() {
    let mut b = Fbb::new();
    let self_id = b.create_string("道家/剑术/003");
    let received_id = b.create_string("道家/咒术/002");
    let system_id = b.create_string("source-flag/0");
    let hint_name = b.create_string("护体");
    let hint_level = b.create_string("等级 4/10");
    let self_hint = b.create_vector(&[hint_name, hint_level]);
    let self_effect = p::ActiveStatusEffect::create(
        &mut b,
        &p::ActiveStatusEffectArgs {
            kind: 1,
            effect_id: Some(self_id),
            level: 4,
            remaining_seconds: 12,
            hint: Some(self_hint),
        },
    );
    let received_effect = p::ActiveStatusEffect::create(
        &mut b,
        &p::ActiveStatusEffectArgs {
            kind: 2,
            effect_id: Some(received_id),
            level: 3,
            remaining_seconds: 8,
            hint: None,
        },
    );
    let system_effect = p::ActiveStatusEffect::create(
        &mut b,
        &p::ActiveStatusEffectArgs {
            kind: 3,
            effect_id: Some(system_id),
            level: 1,
            remaining_seconds: 60,
            hint: None,
        },
    );
    let status_effects = b.create_vector(&[self_effect, received_effect, system_effect]);
    let state = p::S2cStateUpdate::create(
        &mut b,
        &p::S2cStateUpdateArgs {
            life: 90,
            life_max: 100,
            dander: 17,
            dander_max: 80,
            asc_class: p::AscensionClass::Third,
            profession: 3,
            status_effects: Some(status_effects),
            fixup_seconds: 3,
            faint_seconds: 2,
            speed_seconds: 7,
            hide_seconds: 12,
            find_hide_seconds: 9,
            immunity_seconds: 5,
            speed_change: -1,
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cStateUpdate,
            msg: Some(state.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);

    let event = decode_s2c(b.finished_data());
    let S2cKind::StateUpdate {
        asc_class,
        profession,
        status_effects,
        ..
    } = &event
    else {
        panic!("expected state update");
    };
    assert_eq!(*asc_class, AscensionClass::Third);
    assert_eq!(profession, "儒家");
    assert_eq!(status_effects.len(), 3);
    assert_eq!(status_effects[0].kind, StatusEffectKind::SelfSkill);
    assert_eq!(status_effects[1].kind, StatusEffectKind::ReceivedSkill);
    assert_eq!(status_effects[2].kind, StatusEffectKind::System);
    assert_eq!(status_effects[0].effect_id, "道家/剑术/003");
    assert_eq!(status_effects[0].remaining_seconds, 12);
    assert_eq!(status_effects[0].hint, ["护体", "等级 4/10"]);
    assert!(status_effects[1].hint.is_empty());

    let mut world = WorldSnapshot {
        status_effects: vec![StatusEffect {
            effect_id: "stale".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(apply_s2c_to_world(&mut world, &event));
    assert_eq!(world.char.asc_class, AscensionClass::Third);
    assert_eq!(world.char.prof, "儒家");
    assert_eq!(world.char.dander, [17, 80]);
    assert_eq!(world.status_effects, *status_effects);
    assert_eq!(
        world.control,
        xlqy_core::ControlTimers {
            speed_seconds: 7,
            fixup_seconds: 3,
            faint_seconds: 2,
            hide_seconds: 12,
            find_hide_seconds: 9,
            immunity_seconds: 5,
            speed_change: -1,
        }
    );

    let clear = S2cKind::StateUpdate {
        life: 90,
        life_max: 100,
        mana: 0,
        mana_max: 0,
        thew: 0,
        thew_max: 0,
        dander: 0,
        dander_max: 80,
        level: 1,
        exp: 0,
        speed: 0,
        mounted: false,
        dead: false,
        item_locked: false,
        asc_class: AscensionClass::First,
        asc_path: 2,
        profession: "道家".into(),
        on_sale: false,
        sale_ad: String::new(),
        status_effects: Vec::new(),
        control: Default::default(),
    };
    assert!(apply_s2c_to_world(&mut world, &clear));
    assert_eq!(world.char.asc_path, 2);
    assert!(world.status_effects.is_empty());
    assert_eq!(world.control, Default::default());
}

#[test]
fn enter_map_decodes_and_replaces_only_map_local_state() {
    let mut builder = Fbb::new();
    let map_id = builder.create_string("杭州城");
    let enter = p::S2cEnterMap::create(
        &mut builder,
        &p::S2cEnterMapArgs {
            map_id: Some(map_id),
            x: 7135,
            y: 9949,
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cEnterMap,
            msg: Some(enter.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);

    let event = decode_s2c(builder.finished_data());
    let S2cKind::EnterMap { map_id, x, y, .. } = &event else {
        panic!("expected typed EnterMap");
    };
    assert_eq!((map_id.as_str(), *x, *y), ("杭州城", 7135, 9949));

    let mut world = WorldSnapshot::default();
    world.char.gold = 42;
    world.quests.push(Quest::default());
    world.portals.push(Portal::default());
    world.convo = Some(Convo::default());
    assert!(apply_s2c_to_world(&mut world, &event));
    assert_eq!(
        (world.char.map.as_str(), world.char.x, world.char.y),
        ("杭州城", 7135, 9949)
    );
    assert_eq!(world.char.gold, 42);
    assert_eq!(world.quests.len(), 1);
    assert!(world.portals.is_empty());
    assert!(world.convo.is_none());
}

#[test]
fn attribute_update_keeps_relationship_and_wuxing_fields() {
    let mut builder = Fbb::new();
    let update = p::S2cAttrUpdate::create(
        &mut builder,
        &p::S2cAttrUpdateArgs {
            married: true,
            attack_wu_xing: p::WuXing::Fire,
            defend_wu_xing: p::WuXing::Water,
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cAttrUpdate,
            msg: Some(update.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);

    let event = decode_s2c(builder.finished_data());
    assert!(matches!(
        event,
        S2cKind::AttrUpdate {
            married: true,
            attack_wu_xing: 5,
            defend_wu_xing: 4,
            ..
        }
    ));
    let mut world = WorldSnapshot::default();
    assert!(apply_s2c_to_world(&mut world, &event));
    assert!(world.char.married);
    assert_eq!(world.char.attack_wu_xing, 5);
    assert_eq!(world.char.defend_wu_xing, 4);
}

#[test]
fn pk_update_applies_fame_and_honor_without_reconnect() {
    let mut builder = Fbb::new();
    let update = p::S2cPkUpdate::create(
        &mut builder,
        &p::S2cPkUpdateArgs {
            pk: 3,
            honor: 8,
            fame: 13,
            feud_lock_remaining_ms: 3_600_000,
            is_red: true,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cPkUpdate,
            msg: Some(update.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);

    let event = decode_s2c(builder.finished_data());
    assert!(matches!(
        event,
        S2cKind::PkUpdate {
            pk: 3,
            honor: 8,
            fame: 13,
            feud_lock_remaining_ms: 3_600_000,
            is_red: true,
        }
    ));
    let mut world = WorldSnapshot::default();
    assert!(apply_s2c_to_world(&mut world, &event));
    assert_eq!(world.char.honor, 8);
    assert_eq!(world.char.fame, 13);
    assert_eq!(world.char.feud_lock_remaining_ms, 3_600_000);
    assert!(world.char.is_red);
}

#[test]
fn typed_events_apply_to_existing_world_without_ack_position_overwrite() {
    let mut world = WorldSnapshot::default();
    world.char.x = 10;
    world.char.y = 20;
    std::sync::Arc::make_mut(&mut world.item_defs).push(ItemDef {
        definition_id: "item/herb".into(),
        visual_asset_id: "item-visual/herb".into(),
        name: "药草".into(),
        ..Default::default()
    });

    assert!(!apply_s2c_to_world(
        &mut world,
        &S2cKind::MoveResult {
            x: 99,
            y: 88,
            accepted: true,
        },
    ));
    assert_eq!((world.char.x, world.char.y), (10, 20));

    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::MoveResult {
            x: 11,
            y: 22,
            accepted: false,
        },
    ));
    assert_eq!((world.char.x, world.char.y), (11, 22));

    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::Inventory {
            patch: None,
            quick_items: Vec::new(),
            bag: vec![ItemInstance {
                i: 3,
                name: "药草".into(),
                qty: 2,
                ..Default::default()
            }],
            equip: Vec::new(),
            craft: Vec::new(),
            store: vec![ItemInstance {
                i: 12,
                name: "药草".into(),
                qty: 4,
                ..Default::default()
            }],
            sale: Vec::new(),
            cursor: Some(ItemInstance {
                i: 0,
                name: "药草".into(),
                qty: 1,
                ..Default::default()
            }),
            gold: 123,
            store_gold: 456,
            item_gold: 789,
            cloth_appearance: 2,
            weapon_appearance: 7,
            cloth_class_override: 0,
            weapon_class_override: 0,
            aura_tint: 0,
        },
    ));
    assert_eq!(world.bag[0].name, "药草");
    assert_eq!(world.bag[0].definition_id, "item/herb");
    assert_eq!(
        world
            .cursor
            .as_ref()
            .map(|item| item.definition_id.as_str()),
        Some("item/herb")
    );
    assert_eq!(world.char.gold, 123);
    assert_eq!(world.store[0].definition_id, "item/herb");
    assert_eq!(world.store_gold, 456);
    assert_eq!(world.item_gold, 789);
}

#[test]
fn inspected_and_traded_item_slots_rejoin_the_login_item_catalogue() {
    // Arrange
    let mut world = WorldSnapshot::default();
    std::sync::Arc::make_mut(&mut world.item_defs).extend([
        ItemDef {
            definition_id: "item/knife".into(),
            visual_asset_id: "item-visual/knife".into(),
            name: "金鳞刀".into(),
            ..Default::default()
        },
        ItemDef {
            definition_id: "item/bun".into(),
            visual_asset_id: "item-visual/bun".into(),
            name: "馒头".into(),
            ..Default::default()
        },
    ]);
    let slot = |i: i64, name: &str| ItemInstance {
        i,
        name: name.into(),
        qty: 1,
        ..Default::default()
    };
    let inspection = S2cKind::TeamUpdate {
        team: TeamSnap::default(),
        userdata: Some(UserData {
            inspection_kind: TeamInspectionKind::Equipment,
            name: "社交乙".into(),
            equip: vec![slot(7, "金鳞刀")],
            bag: vec![slot(3, "馒头")],
            ..Default::default()
        }),
    };
    let trade = S2cKind::TradeState(TradeSnap {
        partner: "社交乙".into(),
        mine: TradeSideSnap {
            items: vec![slot(9, "馒头")],
            ..Default::default()
        },
        theirs: TradeSideSnap {
            items: vec![slot(0, "金鳞刀")],
            ..Default::default()
        },
        ..Default::default()
    });

    // Act
    apply_s2c_to_world(&mut world, &inspection);
    apply_s2c_to_world(&mut world, &trade);

    // Assert
    assert_eq!(world.userdata.equip[0].definition_id, "item/knife");
    assert_eq!(world.userdata.bag[0].definition_id, "item/bun");
    assert_eq!(world.trade.mine.items[0].definition_id, "item/bun");
    assert_eq!(world.trade.theirs.items[0].definition_id, "item/knife");
}

#[test]
fn migrated_ui_actions_encode_the_exact_typed_c2s_tables() {
    let cases = [
        ("alloc", "strength", 3, p::AnyC2s::C2sAllocStat),
        ("equip", "", 7, p::AnyC2s::C2sEquip),
        ("unequip", "", 7, p::AnyC2s::C2sUnequip),
        ("movebag", "2", 9, p::AnyC2s::C2sMoveItem),
        ("sortbag", "", 0, p::AnyC2s::C2sSortBag),
        ("use", "", 5, p::AnyC2s::C2sUseItem),
        ("portrait", "", 17, p::AnyC2s::C2sSetPortrait),
        ("upskill", "dao/jian", 0, p::AnyC2s::C2sSkillCommand),
        ("attack", "npc-7", 0, p::AnyC2s::C2sAttack),
        ("tradelock", "", 0, p::AnyC2s::C2sTradeCommand),
        ("tradeok", "", 0, p::AnyC2s::C2sTradeCommand),
        ("tradecancel", "", 0, p::AnyC2s::C2sTradeCommand),
    ];
    for (action, argument, index, expected_kind) in cases {
        let bytes = encode_ui_action(action, argument, index).expect("valid migrated action");
        let wrapper =
            flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).expect("valid c2s wrapper");
        assert_eq!(wrapper.msg_type(), expected_kind, "{action}");
    }

    let alloc = encode_ui_action("alloc", "body", 0).unwrap();
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&alloc).unwrap();
    let alloc = wrapper.msg_as_c2s_alloc_stat().unwrap();
    assert_eq!((alloc.stat(), alloc.points()), (Some("body"), 1));

    for (action, argument, quantity) in [("use", "", 1), ("itemusemany", "25", 25)] {
        let used = encode_ui_action(action, argument, 5).unwrap();
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&used).unwrap();
        let used = wrapper.msg_as_c2s_use_item().unwrap();
        assert_eq!(used.container(), p::ItemContainer::Bag);
        assert_eq!((used.slot(), used.quantity()), (5, quantity), "{action}");
    }

    let moved = encode_ui_action("movebag", "2", 9).unwrap();
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&moved).unwrap();
    let moved = wrapper.msg_as_c2s_move_item().unwrap();
    assert_eq!(moved.from_container(), p::ItemContainer::Bag);
    assert_eq!((moved.from_slot(), moved.to_slot()), (2, 9));

    let upgrade = encode_ui_action("upskill", "dao/jian", 0).unwrap();
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&upgrade).unwrap();
    let upgrade = wrapper.msg_as_c2s_skill_command().unwrap();
    assert_eq!(upgrade.kind(), p::SkillCommandKind::Upgrade);
    assert_eq!(upgrade.skill_id(), Some("dao/jian"));

    let cast = encode_use_skill_with_action_id("dao/jian", "npc-7", 123, 456, 42);
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&cast).unwrap();
    let cast = wrapper.msg_as_c2s_use_skill().unwrap();
    assert_eq!(cast.skill_id(), Some("dao/jian"));
    assert_eq!(cast.target_id(), Some("npc-7"));
    assert_eq!((cast.target_x(), cast.target_y()), (123, 456));
    assert_eq!(cast.client_action_id(), 42);

    let portrait = encode_ui_action("portrait", "", 17).unwrap();
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&portrait).unwrap();
    assert_eq!(wrapper.msg_as_c2s_set_portrait().unwrap().portrait(), 17);
}

#[test]
fn storage_commands_encode_exact_flatbuffers_containers_and_signed_gold() {
    let moved = encode_client_command(&ClientCommand::MoveItem {
        from_container: p::ItemContainer::Store.0,
        from: 63,
        to_container: p::ItemContainer::Bag.0,
        to: 39,
    });
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&moved).unwrap();
    assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sMoveItem);
    let moved = wrapper.msg_as_c2s_move_item().unwrap();
    assert_eq!(moved.from_container(), p::ItemContainer::Store);
    assert_eq!(moved.from_slot(), 63);
    assert_eq!(moved.to_container(), p::ItemContainer::Bag);
    assert_eq!(moved.to_slot(), 39);

    let gold = encode_client_command(&ClientCommand::TransferStoreGold { amount: -250 });
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&gold).unwrap();
    assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sTransferStoreGold);
    assert_eq!(
        wrapper.msg_as_c2s_transfer_store_gold().unwrap().amount(),
        -250
    );
}

#[test]
fn shop_open_commands_distinguish_npc_shop_from_original_cash_menu() {
    let normal = encode_client_command(&ClientCommand::OpenShop {
        shop_id: "normal/杭州城/药铺".into(),
        npc_id: "entity/npc-spawn/杭州城/药铺郎中".into(),
    });
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&normal).unwrap();
    assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sOpenShop);
    let normal = wrapper.msg_as_c2s_open_shop().unwrap();
    assert_eq!(normal.shop_id(), Some("normal/杭州城/药铺"));
    assert_eq!(normal.npc_id(), Some("entity/npc-spawn/杭州城/药铺郎中"));
    assert!(!normal.cash_menu());

    let cash = encode_client_command(&ClientCommand::OpenCashShopMenu);
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&cash).unwrap();
    assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sOpenShop);
    let cash = wrapper.msg_as_c2s_open_shop().unwrap();
    assert_eq!(cash.shop_id(), Some(""));
    assert_eq!(cash.npc_id(), Some(""));
    assert!(cash.cash_menu());
}

#[test]
fn structured_trade_intents_preserve_slots_gold_and_unlock() {
    for (intent, expected_command, expected_bag, expected_offer, expected_gold) in [
        (
            xlqy_core::TradeIntent::AddItem {
                bag_slot: 9,
                offer_slot: 7,
            },
            p::TradeCommand::AddItem,
            9,
            7,
            0,
        ),
        (
            xlqy_core::TradeIntent::RemoveItem { offer_slot: 7 },
            p::TradeCommand::RemoveItem,
            0,
            7,
            0,
        ),
        (
            xlqy_core::TradeIntent::SetGold { gold: 250 },
            p::TradeCommand::SetGold,
            0,
            0,
            250,
        ),
        (
            xlqy_core::TradeIntent::Unlock,
            p::TradeCommand::Unlock,
            0,
            0,
            0,
        ),
    ] {
        let bytes = encode_trade_action(intent);
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
        let command = wrapper.msg_as_c2s_trade_command().unwrap();
        assert_eq!(command.command(), expected_command);
        assert_eq!(command.bag_slot(), expected_bag);
        assert_eq!(command.offer_slot(), expected_offer);
        assert_eq!(command.gold(), expected_gold);
    }
}

#[test]
fn every_guild_command_has_a_distinct_flatbuffers_table() {
    use xlqy_app::GuildDecision;

    let cases = vec![
        (
            ClientCommand::GuildInspect {
                client_request_id: 1,
                target: "侠客".into(),
            },
            p::AnyC2s::C2sGuildInspect,
        ),
        (
            ClientCommand::GuildCreate {
                client_request_id: 2,
                expected_revision: 3,
                name: "青云会".into(),
            },
            p::AnyC2s::C2sGuildCreate,
        ),
        (
            ClientCommand::GuildApply {
                client_request_id: 4,
                expected_revision: 5,
                officer: "掌门".into(),
            },
            p::AnyC2s::C2sGuildApply,
        ),
        (
            ClientCommand::GuildApplicationDecision {
                client_request_id: 6,
                expected_revision: 7,
                applicant: "新人".into(),
                decision: GuildDecision::Accept,
            },
            p::AnyC2s::C2sGuildApplicationDecision,
        ),
        (
            ClientCommand::GuildInvite {
                client_request_id: 8,
                expected_revision: 9,
                target: "新人".into(),
            },
            p::AnyC2s::C2sGuildInvite,
        ),
        (
            ClientCommand::GuildInvitationDecision {
                client_request_id: 10,
                expected_revision: 11,
                guild_name: "青云会".into(),
                decision: GuildDecision::Reject,
            },
            p::AnyC2s::C2sGuildInvitationDecision,
        ),
        (
            ClientCommand::GuildPublishNotice {
                client_request_id: 12,
                expected_revision: 13,
                text: "今晚集合".into(),
            },
            p::AnyC2s::C2sGuildPublishNotice,
        ),
        (
            ClientCommand::GuildDeleteNotice {
                client_request_id: 14,
                expected_revision: 15,
                notice_id: 16,
            },
            p::AnyC2s::C2sGuildDeleteNotice,
        ),
        (
            ClientCommand::GuildAssignRank {
                client_request_id: 17,
                expected_revision: 18,
                target: "帮众".into(),
                rank: "长老".into(),
            },
            p::AnyC2s::C2sGuildAssignRank,
        ),
        (
            ClientCommand::GuildAssignTitle {
                client_request_id: 19,
                expected_revision: 20,
                target: "帮众".into(),
                title: "护法".into(),
            },
            p::AnyC2s::C2sGuildAssignTitle,
        ),
        (
            ClientCommand::GuildKick {
                client_request_id: 21,
                expected_revision: 22,
                target: "帮众".into(),
                reason: "违规".into(),
            },
            p::AnyC2s::C2sGuildKick,
        ),
        (
            ClientCommand::GuildLeave {
                client_request_id: 23,
                expected_revision: 24,
                reason: "云游".into(),
            },
            p::AnyC2s::C2sGuildLeave,
        ),
        (
            ClientCommand::GuildTransferMaster {
                client_request_id: 25,
                expected_revision: 26,
                target: "副帮主".into(),
                reason: "传位".into(),
            },
            p::AnyC2s::C2sGuildTransferMaster,
        ),
        (
            ClientCommand::GuildDissolve {
                client_request_id: 27,
                expected_revision: 28,
                reason: "解散".into(),
            },
            p::AnyC2s::C2sGuildDissolve,
        ),
        (
            ClientCommand::GuildDonate {
                client_request_id: 29,
                expected_revision: 30,
                gold: 31,
            },
            p::AnyC2s::C2sGuildDonate,
        ),
    ];

    for (command, expected_kind) in cases {
        let bytes = encode_client_command(&command);
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes)
            .expect("valid guild command wrapper");
        assert_eq!(wrapper.msg_type(), expected_kind, "{command:?}");
    }

    let bytes = encode_guild_assign_rank(41, 42, "帮众", "长老");
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    let command = wrapper.msg_as_c2s_guild_assign_rank().unwrap();
    assert_eq!(
        (command.client_request_id(), command.expected_revision()),
        (41, 42)
    );
    assert_eq!(
        (command.target(), command.rank()),
        (Some("帮众"), Some("长老"))
    );
}

#[test]
fn assistant_observation_preserves_loadout_and_action_correlation() {
    let mut quick_skill_ids: [String; 10] = Default::default();
    quick_skill_ids[0] = "dao/jian".into();
    let loadout = S2cKind::SkillList {
        skills: vec![SkillEntry {
            skill_id: "dao/jian".into(),
            name: "御剑术".into(),
            level: 9,
            cooldown: 0,
            exp: 0,
        }],
        quick_skill_ids,
    };
    assert!(matches!(
        loadout.assistant_observation(),
        Some(xlqy_core::AssistantObservation::SkillLoadout(loadout))
            if loadout.quick_skill_ids[0] == "dao/jian"
                && loadout.skills[0].skill_id == "dao/jian"
    ));

    let action = S2cKind::ActionResult(ActionOutcome {
        kind: p::ActionKind::Skill.0,
        result: p::ActionResult::Accepted.0,
        actor_id: "player-1".into(),
        target_id: "npc-7".into(),
        ability: "御剑术".into(),
        item_name: String::new(),
        quantity: 0,
        skill_id: "dao/jian".into(),
        client_action_id: 42,
        target_x: 123,
        target_y: 456,
        direction: 3,
        target_life: 100,
        target_life_max: 100,
        critical: false,
        reason: String::new(),
    });
    assert!(matches!(
        action.assistant_observation(),
        Some(xlqy_core::AssistantObservation::Action(action))
            if action.kind == xlqy_core::AssistantActionKind::Skill
                && action.result == xlqy_core::AssistantActionResultKind::Accepted
                && action.skill_id == "dao/jian"
                && action.client_action_id == 42
    ));
}

#[test]
fn debug_dead_skill_fixture_preserves_the_dead_flag() {
    let bytes = encode_debug_skill_fixture("道家/符术/007", 1, true);
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    let fixture = wrapper
        .msg_as_c2s_debug_skill_fixture()
        .expect("debug skill fixture");
    assert_eq!(fixture.skill_id(), Some("道家/符术/007"));
    assert_eq!(fixture.level(), 1);
    assert!(fixture.player_dead());
    assert_eq!(fixture.player_level(), 90);
    assert!(fixture.learned());
}

#[test]
fn debug_skill_state_fixture_preserves_level_and_unlearned_state() {
    let bytes = encode_debug_skill_state_fixture("生活/采集", 2, false, 19, false);
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    let fixture = wrapper
        .msg_as_c2s_debug_skill_fixture()
        .expect("debug skill state fixture");
    assert_eq!(fixture.skill_id(), Some("生活/采集"));
    assert_eq!(fixture.level(), 2);
    assert!(!fixture.player_dead());
    assert_eq!(fixture.player_level(), 19);
    assert!(!fixture.learned());
}

#[test]
fn ui_action_encoder_rejects_unsupported_and_malformed_commands() {
    assert!(matches!(
        encode_ui_action("legacy", "", 0),
        Err(UiActionEncodeError::UnsupportedAction { .. })
    ));
    assert!(matches!(
        encode_ui_action("equip", "", 1000),
        Err(UiActionEncodeError::InvalidIndex { .. })
    ));
    assert!(matches!(
        encode_ui_action("movebag", "not-a-slot", 1),
        Err(UiActionEncodeError::InvalidArgument { .. })
    ));
    assert!(matches!(
        encode_ui_action("cast", "", 0),
        Err(UiActionEncodeError::InvalidArgument { .. })
    ));
    assert!(matches!(
        encode_ui_action("upskill", "", 0),
        Err(UiActionEncodeError::InvalidArgument { .. })
    ));
}

#[test]
fn typed_entity_events_upsert_update_and_remove() {
    let mut world = WorldSnapshot::default();
    let entity = Entity {
        id: "npc.1".into(),
        name: "山贼".into(),
        x: 1,
        y: 2,
        hp: 10,
        hp_max: 20,
        ..Default::default()
    };

    assert!(apply_s2c_to_world(&mut world, &S2cKind::NpcChanged(entity)));
    assert_eq!(world.entities.len(), 1);
    assert_eq!(world.entities[0].name, "山贼");

    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::NpcUpdate {
            id: "npc.1".into(),
            hp: 7,
        },
    ));
    assert_eq!(world.entities[0].hp, 7);

    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::PlayerStand {
            id: "npc.1".into(),
            x: 5,
            y: 6,
            direction: 3,
            appearance_action: 23,
            contact_name: String::new(),
        },
    ));
    assert_eq!((world.entities[0].x, world.entities[0].y), (5, 6));
    assert_eq!(world.entities[0].state, 1);
    assert_eq!(world.entities[0].appearance_action, 23);

    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::PlayerSit { id: "npc.1".into() }
    ));
    assert_eq!(world.entities[0].state, 3);
    assert_eq!(world.entities[0].appearance_action, 0);

    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::NpcDespawned("npc.1".into())
    ));
    assert!(world.entities.is_empty());
}

#[test]
fn generic_player_snapshots_do_not_erase_transport_only_expression_state() {
    // Arrange: the dedicated PlayerStand packet is the only generic world
    // transport that carries the selected client's appearance action.
    let mut world = WorldSnapshot::default();
    let player = Entity {
        id: "entity/player/observer-target".into(),
        name: "表情目标".into(),
        kind: "player".into(),
        appearance_action: 20,
        ..Default::default()
    };
    world.entities.push(player.clone());
    let mut generic = player;
    generic.appearance_action = 0;
    generic.hp = 90;

    // Act: periodic NpcChanged and NpcVisibility projections update the
    // actor but cannot express the appearance field at all.
    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::NpcChanged(generic.clone()),
    ));
    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::NpcVisibility(vec![generic]),
    ));

    // Assert: neither generic snapshot clears the held source pose. An
    // explicit PlayerStand action zero remains the authoritative cancel.
    assert_eq!(world.entities[0].appearance_action, 20);
    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::PlayerStand {
            id: "entity/player/observer-target".into(),
            x: 1,
            y: 2,
            direction: 3,
            appearance_action: 0,
            contact_name: String::new(),
        },
    ));
    assert_eq!(world.entities[0].appearance_action, 0);
}

#[test]
fn player_sit_decodes_as_a_typed_actor_event() {
    // Arrange
    let mut builder = Fbb::new();
    let id = builder.create_string("entity/player/少侠");
    let sit = p::S2cPlayerSit::create(&mut builder, &p::S2cPlayerSitArgs { id: Some(id) });
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cPlayerSit,
            msg: Some(sit.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);

    // Act
    let event = decode_s2c(builder.finished_data());

    // Assert
    assert!(matches!(
        event,
        S2cKind::PlayerSit { ref id } if id == "entity/player/少侠"
    ));
}

#[test]
fn player_stand_keeps_the_source_expression_and_contact_fields() {
    // Arrange
    let mut builder = Fbb::new();
    let id = builder.create_string("entity/player/琴师");
    let contact = builder.create_string("同伴");
    let stand = p::S2cPlayerStand::create(
        &mut builder,
        &p::S2cPlayerStandArgs {
            id: Some(id),
            x: 100,
            y: 200,
            direction: 6,
            appearance_action: 25,
            contact_name: Some(contact),
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cPlayerStand,
            msg: Some(stand.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);

    // Act
    let event = decode_s2c(builder.finished_data());

    // Assert
    assert!(matches!(
        event,
        S2cKind::PlayerStand {
            ref id,
            x: 100,
            y: 200,
            direction: 6,
            appearance_action: 25,
            ref contact_name,
        } if id == "entity/player/琴师" && contact_name == "同伴"
    ));
}

#[test]
fn spawned_player_decodes_through_the_typed_entity_upsert_path() {
    let mut builder = Fbb::new();
    let id = builder.create_string("entity/player/late-joiner");
    let name = builder.create_string("后登录者");
    let sale_ad = builder.create_string("物美价廉");
    let npc = p::NpcView::create(
        &mut builder,
        &p::NpcViewArgs {
            id: Some(id),
            name: Some(name),
            x: 320,
            y: 160,
            level: 90,
            entity_kind: p::EntityKind::Player,
            profession: 2,
            gender: 1,
            cloth_appearance: 2,
            weapon_appearance: 4,
            on_sale: true,
            sale_ad: Some(sale_ad),
            ..Default::default()
        },
    );
    let spawned = p::S2cNpcSpawned::create(&mut builder, &p::S2cNpcSpawnedArgs { npc: Some(npc) });
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cNpcSpawned,
            msg: Some(spawned.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);

    match decode_s2c(builder.finished_data()) {
        S2cKind::NpcChanged(entity) => {
            assert_eq!(entity.id, "entity/player/late-joiner");
            assert_eq!(entity.name, "后登录者");
            assert_eq!(entity.kind, "player");
            assert_eq!((entity.x, entity.y), (320, 160));
            assert!(entity.on_sale);
            assert_eq!(entity.sale_ad, "物美价廉");
            let sprite = entity.sprite.expect("remote player paper doll");
            assert_eq!(sprite.frame_base, "player/taoist-female");
            assert_eq!(sprite.extra, "cloth=2&weapon=4");
            assert_eq!(sprite.first_frame_offset_y_by_direction[0], 74.0);
            let sit = sprite
                .actions
                .iter()
                .find(|action| action.name == "打坐")
                .expect("remote player sit animation");
            assert_eq!((sit.frames, sit.frame_ms), (1, 160));
            assert_eq!(sit.first_frame_offset_y_by_direction[0], 116.0);
        }
        _ => panic!("spawn must decode as a typed entity upsert"),
    }
}

#[test]
fn incremental_visibility_hydrates_new_entities_from_typed_visual_registry() {
    let mut world = WorldSnapshot::default();
    let sprite = Sprite {
        frame_base: "sprite/flower-butterfly".into(),
        fw: 128.0,
        fh: 96.0,
        dirs: 8,
        frames: 6,
        frame_ms: 120,
        ..Default::default()
    };
    std::sync::Arc::make_mut(&mut world.entity_visuals).insert(
        entity_visual_key("enemy", "/char/地图/华东/杭州城/花蝴蝶.chr"),
        sprite.clone(),
    );
    let entity = Entity {
        id: "entity/flower-butterfly/1".into(),
        name: "花蝴蝶".into(),
        kind: "enemy".into(),
        chr_file: "CHAR\\地图\\华东\\杭州城\\花蝴蝶.CHR".into(),
        ..Default::default()
    };

    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::NpcVisibility(vec![entity]),
    ));
    assert_eq!(world.entities[0].sprite, Some(sprite));
}

#[test]
fn incremental_upsert_preserves_sprite_for_the_same_visual_identity() {
    // Arrange
    let sprite = Sprite {
        frame_base: "sprite/source-001".into(),
        ..Default::default()
    };
    let mut world = WorldSnapshot {
        entities: vec![Entity {
            id: "entity/debug-preview".into(),
            name: "旧名字".into(),
            kind: "enemy".into(),
            chr_file: "/Char/人物/001.chr".into(),
            sprite: Some(sprite.clone()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let incoming = Entity {
        id: "entity/debug-preview".into(),
        name: "新名字".into(),
        kind: "enemy".into(),
        chr_file: "CHAR\\人物\\001.CHR".into(),
        ..Default::default()
    };

    // Act
    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::NpcChanged(incoming),
    ));

    // Assert
    assert_eq!(world.entities[0].name, "新名字");
    assert_eq!(world.entities[0].sprite, Some(sprite));
}

#[test]
fn incremental_upsert_drops_stale_sprite_when_chr_identity_changes() {
    // Arrange
    let mut world = WorldSnapshot {
        entities: vec![Entity {
            id: "entity/debug-preview".into(),
            name: "焦二".into(),
            kind: "enemy".into(),
            chr_file: "/char/任务/焦二.chr".into(),
            sprite: Some(Sprite {
                frame_base: "sprite/9a2f53ca96ddf9124b79".into(),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let incoming = Entity {
        id: "entity/debug-preview".into(),
        name: "烟馆打手".into(),
        kind: "enemy".into(),
        chr_file: "/Char/人物/002.chr".into(),
        ..Default::default()
    };

    // Act
    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::NpcChanged(incoming),
    ));

    // Assert: fail closed instead of painting the old actor under the new name.
    assert_eq!(world.entities[0].name, "烟馆打手");
    assert!(world.entities[0].sprite.is_none());
}

#[test]
fn incremental_upsert_hydrates_the_new_chr_instead_of_reusing_the_old_sprite() {
    // Arrange
    let new_sprite = Sprite {
        frame_base: "sprite/01d700475be209c7069c".into(),
        ..Default::default()
    };
    let mut world = WorldSnapshot {
        entities: vec![Entity {
            id: "entity/debug-preview".into(),
            name: "焦二".into(),
            kind: "enemy".into(),
            chr_file: "/char/任务/焦二.chr".into(),
            sprite: Some(Sprite {
                frame_base: "sprite/9a2f53ca96ddf9124b79".into(),
                ..Default::default()
            }),
            ..Default::default()
        }],
        entity_visuals: std::collections::HashMap::from([(
            entity_visual_key("enemy", "/Char/人物/002.chr"),
            new_sprite.clone(),
        )])
        .into(),
        ..Default::default()
    };
    let incoming = Entity {
        id: "entity/debug-preview".into(),
        name: "烟馆打手".into(),
        kind: "enemy".into(),
        chr_file: "/Char/人物/002.chr".into(),
        ..Default::default()
    };

    // Act
    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::NpcChanged(incoming),
    ));

    // Assert
    assert_eq!(world.entities[0].sprite, Some(new_sprite));
}

#[test]
fn corpse_transition_preserves_the_source_enemy_sprite() {
    // Arrange
    let sprite = Sprite {
        frame_base: "sprite/mountain-chicken".into(),
        ..Default::default()
    };
    let mut world = WorldSnapshot {
        entities: vec![Entity {
            id: "entity/mountain-chicken".into(),
            name: "山鸡".into(),
            kind: "enemy".into(),
            chr_file: "/char/动物/山鸡.chr".into(),
            sprite: Some(sprite.clone()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let corpse = Entity {
        id: "entity/mountain-chicken".into(),
        name: "山鸡".into(),
        kind: "corpse".into(),
        chr_file: "/char/动物/山鸡.chr".into(),
        ..Default::default()
    };

    // Act
    assert!(apply_s2c_to_world(&mut world, &S2cKind::NpcChanged(corpse),));

    // Assert
    assert_eq!(world.entities[0].kind, "corpse");
    assert_eq!(world.entities[0].sprite, Some(sprite));
}

#[test]
fn incremental_dead_enemy_reuses_its_source_enemy_visual() {
    // Arrange
    let chr_file = "/char/地图/华东/杭州城/山鸡.chr";
    let sprite = Sprite {
        frame_base: "sprite/mountain-chicken".into(),
        fw: 128.0,
        fh: 96.0,
        dirs: 8,
        frames: 6,
        frame_ms: 120,
        ..Default::default()
    };
    let registry =
        std::collections::HashMap::from([(entity_visual_key("enemy", chr_file), sprite.clone())]);
    let mut entities = [Entity {
        id: "entity/corpse/mountain-chicken".into(),
        name: "山鸡".into(),
        kind: "corpse".into(),
        chr_file: chr_file.into(),
        ..Default::default()
    }];

    // Act
    hydrate_entity_visuals(&mut entities, &registry);

    // Assert
    assert_eq!(entities[0].sprite, Some(sprite));
}

fn talk_npc_sprite(frame_base: &str) -> Sprite {
    Sprite {
        frame_base: frame_base.into(),
        fw: 96.0,
        fh: 128.0,
        dirs: 8,
        frames: 4,
        frame_ms: 150,
        ..Default::default()
    }
}

#[test]
fn script_hostile_npc_with_only_a_talk_visual_still_hydrates() {
    // Arrange: an older catalogue publishes 钟兴 only under the talk kind.
    let chr_file = "/char/任务/钟兴.chr";
    let sprite = talk_npc_sprite("sprite/zhong-xing");
    let registry =
        std::collections::HashMap::from([(entity_visual_key("npc", chr_file), sprite.clone())]);
    let mut entities = [Entity {
        id: "entity/npc/zhong-xing".into(),
        name: "钟兴".into(),
        kind: "enemy".into(),
        chr_file: chr_file.into(),
        ..Default::default()
    }];

    // Act
    hydrate_entity_visuals(&mut entities, &registry);

    // Assert
    assert_eq!(entities[0].sprite, Some(sprite));
    let notices = take_entity_visual_fallback_notices();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices[0].contains("钟兴"), "{notices:?}");
}

#[test]
fn entity_visual_fallback_is_reported_once_per_chr() {
    // Arrange
    let chr_file = "/char/任务/张果老.chr";
    let registry = std::collections::HashMap::from([(
        entity_visual_key("npc", chr_file),
        talk_npc_sprite("sprite/zhang-guo-lao"),
    )]);
    let hostile = |id: &str| Entity {
        id: id.into(),
        name: "张果老".into(),
        kind: "enemy".into(),
        chr_file: chr_file.into(),
        ..Default::default()
    };
    let mut entities = [hostile("entity/npc/a"), hostile("entity/npc/b")];

    // Act
    hydrate_entity_visuals(&mut entities, &registry);

    // Assert
    assert!(entities.iter().all(|entity| entity.sprite.is_some()));
    assert_eq!(take_entity_visual_fallback_notices().len(), 1);
}

#[test]
fn npc_changed_to_hostile_prefers_its_previous_kind_visual() {
    // Arrange: the same CHR is published under two other kinds; the upsert
    // must keep the presentation of the kind the NPC had before the change.
    let chr_file = "/char/任务/钟兴.chr";
    let talk = talk_npc_sprite("sprite/zhong-xing-talk");
    let task = talk_npc_sprite("sprite/zhong-xing-task");
    // Without the previous kind, the default order would pick the talk entry.
    let mut world = WorldSnapshot {
        entity_visuals: std::sync::Arc::new(std::collections::HashMap::from([
            (entity_visual_key("npc", chr_file), talk),
            (entity_visual_key("task", chr_file), task.clone()),
        ])),
        ..Default::default()
    };
    world.entities.push(Entity {
        id: "entity/npc/zhong-xing".into(),
        name: "钟兴".into(),
        kind: "task".into(),
        chr_file: chr_file.into(),
        sprite: Some(task.clone()),
        ..Default::default()
    });
    let changed = Entity {
        id: "entity/npc/zhong-xing".into(),
        name: "钟兴".into(),
        kind: "enemy".into(),
        chr_file: chr_file.into(),
        ..Default::default()
    };

    // Act
    apply_s2c_to_world(&mut world, &S2cKind::NpcChanged(changed));

    // Assert
    assert_eq!(world.entities.len(), 1);
    assert_eq!(world.entities[0].kind, "enemy");
    assert_eq!(world.entities[0].sprite, Some(task));
}

/// One `NpcVisibility` snapshot, the refresh the server sends each time the
/// player has walked far enough, with these floor items (id, name, x, y).
fn nearby_refresh(items: &[(&str, &str, u16, u16)]) -> S2cKind {
    let mut builder = Fbb::new();
    let items: Vec<_> = items
        .iter()
        .map(|(id, name, x, y)| {
            let id = builder.create_string(id);
            let name = builder.create_string(name);
            p::FloorItemView::create(
                &mut builder,
                &p::FloorItemViewArgs {
                    id: Some(id),
                    name: Some(name),
                    x: *x,
                    y: *y,
                    ..Default::default()
                },
            )
        })
        .collect();
    let items = builder.create_vector(&items);
    let map_id = builder.create_string("杭州城");
    let refresh = p::S2cNpcVisibility::create(
        &mut builder,
        &p::S2cNpcVisibilityArgs {
            map_id: Some(map_id),
            items: Some(items),
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cNpcVisibility,
            msg: Some(refresh.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    decode_s2c(builder.finished_data())
}

#[test]
fn a_nearby_refresh_keeps_the_floor_items_it_lists() {
    // Arrange: one drop lies on the ground, one is about to expire.
    let mut world = WorldSnapshot {
        item_defs: vec![ItemDef {
            definition_id: "item/兔毛".into(),
            visual_asset_id: "assets/items/rabbit.png".into(),
            name: "兔毛".into(),
            ..Default::default()
        }]
        .into(),
        ..Default::default()
    };
    apply_s2c_to_world(
        &mut world,
        &nearby_refresh(&[("kept", "兔毛", 1_000, 1_040), ("gone", "兔毛", 900, 900)]),
    );

    // Act: the player walks on and the server sends the next nearby list.
    apply_s2c_to_world(
        &mut world,
        &nearby_refresh(&[("kept", "兔毛", 1_000, 1_040)]),
    );

    // Assert: the listed drop is still there, clickable and with its icon.
    assert_eq!(world.entities.len(), 1);
    let item = &world.entities[0];
    assert_eq!((item.id.as_str(), item.kind.as_str()), ("kept", "item"));
    assert_eq!((item.x, item.y), (1_000, 1_040));
    assert_eq!(item.interaction, EntityInteraction::Item);
    assert_eq!(item.item_icon, "assets/items/rabbit.png");
}

#[test]
fn floor_item_resolves_its_real_catalogue_icon() {
    // Arrange
    let definitions = [ItemDef {
        definition_id: "item/天书残卷".into(),
        visual_asset_id: "assets/items/07f9f4f275196ca1.png".into(),
        name: "天书残卷".into(),
        ..Default::default()
    }];
    let mut entities = [Entity {
        id: "floor/天书残卷/1".into(),
        name: "天书残卷".into(),
        kind: "item".into(),
        ..Default::default()
    }];

    // Act
    hydrate_floor_item_visuals(&mut entities, &definitions);

    // Assert
    assert_eq!(entities[0].item_definition_id, "item/天书残卷");
    assert_eq!(entities[0].item_icon, "assets/items/07f9f4f275196ca1.png");
}

#[test]
fn typed_ui_session_events_apply_to_world() {
    let mut world = WorldSnapshot::default();

    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::DialogueNode(Some(Convo {
            speaker: "月老".into(),
            text: "是否结缘？".into(),
            choices: vec![
                DialogueChoice {
                    label: "是".into(),
                    ..Default::default()
                },
                DialogueChoice {
                    label: "否".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        })),
    ));
    assert_eq!(world.convo.as_ref().unwrap().speaker, "月老");

    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::TaskSnapshot(TaskSnapshotProjection {
            quests: vec![Quest {
                title: "除妖".into(),
                status: "进行中".into(),
                objectives: vec![QuestObj {
                    kind: "kill".into(),
                    target: "山贼".into(),
                    progress: 1,
                    required: 3,
                    complete: false,
                }],
                ..Default::default()
            }],
            variables: std::collections::BTreeMap::from([("除妖".into(), 2)]),
            completion_counts: std::collections::BTreeMap::from([("除妖".into(), 3)]),
        }),
    ));
    assert_eq!(world.quests[0].title, "除妖");
    assert_eq!(world.quests[0].objectives[0].target, "山贼");
    assert_eq!(world.task_variables.get("除妖"), Some(&2));

    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::TeamUpdate {
            team: TeamSnap {
                leader: "队友".into(),
                is_leader: true,
                exp_mode: TeamExpMode::Exclusive,
                item_mode: TeamItemMode::Free,
                members: vec![TeamMember {
                    name: "队友".into(),
                    level: 12,
                    prof: "道家".into(),
                    hp: [20, 30],
                    is_leader: false,
                    online_client: Default::default(),
                    gender: Gender::Male,
                }],
            },
            userdata: Some(UserData {
                name: "队友".into(),
                level: 12,
                prof: "道家".into(),
                ..Default::default()
            }),
        },
    ));
    assert_eq!(world.team.members[0].name, "队友");
    assert_eq!(world.userdata.name, "队友");

    world.friends = vec![FriendRow {
        name: "好友".into(),
        unread: true,
        favor: 7,
        ..Default::default()
    }];
    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::FriendList(vec![FriendRow {
            name: "好友".into(),
            online: true,
            favor: 88,
            other_favor: 66,
            ..Default::default()
        }]),
    ));
    assert_eq!(world.friends[0].name, "好友");
    assert!(
        world.friends[0].unread,
        "live replacement preserves local unread"
    );
    assert_eq!(world.friends[0].favor, 88);
    assert_eq!(world.friends[0].other_favor, 66);

    world.blocked = vec![FriendRow {
        name: "屏蔽者".into(),
        ..Default::default()
    }];
    let chat_count = world.chat_log.len();
    assert!(!apply_s2c_to_world(
        &mut world,
        &S2cKind::Chat(ChatLine {
            channel: 2,
            from: "屏蔽者".into(),
            to: String::new(),
            text: "不应显示".into(),
            ..Default::default()
        }),
    ));
    assert_eq!(world.chat_log.len(), chat_count);

    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::TradeState(TradeSnap {
            partner: "商人".into(),
            mine: TradeSideSnap {
                gold: 50,
                locked: true,
                confirmed: false,
                items: Vec::new(),
            },
            theirs: TradeSideSnap::default(),
            reason: "accepted".into(),
            ..Default::default()
        }),
    ));
    assert_eq!(world.trade.partner, "商人");
    assert!(world.trade.mine.locked);

    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::GuildInfo(GuildSnap {
            name: "青云".into(),
            master: "掌门".into(),
            member_count: 1,
            members: vec![GuildMember {
                name: "帮众".into(),
                rank: "堂主".into(),
                level: 90,
                online: true,
                ..Default::default()
            }],
            ..Default::default()
        }),
    ));
    assert_eq!(world.guild.name, "青云");
    assert_eq!(world.guild.members[0].rank, "堂主");

    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::GuildUpdate {
            name: "青云".into(),
            level: 3,
            exp: 700,
            fame: 12,
            money: 900,
            member_count: 8,
        },
    ));
    assert_eq!(world.guild.level, 3);
    assert_eq!(world.guild.member_count, 8);

    assert!(apply_s2c_to_world(&mut world, &S2cKind::DialogueNode(None)));
    assert!(world.convo.is_none());
}

#[test]
fn own_guild_stream_keeps_the_local_actor_label_current() {
    // Arrange
    let mut world = WorldSnapshot {
        char: CharSnap {
            name: "李逍遥".into(),
            prof: "道家".into(),
            ..Default::default()
        },
        ..Default::default()
    };
    let joined = S2cKind::GuildInfo(GuildSnap {
        revision: 1,
        scope: GuildViewScope::Own,
        name: "临安盟".into(),
        members: vec![GuildMember {
            name: "李逍遥".into(),
            title: "弟子".into(),
            ..Default::default()
        }],
        ..Default::default()
    });

    // Act
    assert!(apply_s2c_to_world(&mut world, &joined));

    // Assert
    assert_eq!(world.char.guild_name, "临安盟");
    assert_eq!(world.char.guild_title, "弟子");
    assert_ne!(world.char.guild_name, world.char.prof);

    // Arrange
    let promoted = S2cKind::GuildMemberDelta {
        guild_name: "临安盟".into(),
        revision: 2,
        kind: GuildMemberDeltaKind::Upsert,
        member: Some(GuildMember {
            name: "李逍遥".into(),
            title: "护法".into(),
            ..Default::default()
        }),
        member_name: "李逍遥".into(),
    };

    // Act
    assert!(apply_s2c_to_world(&mut world, &promoted));

    // Assert
    assert_eq!(world.char.guild_title, "护法");

    // Arrange
    let left = S2cKind::GuildUpdate {
        name: String::new(),
        level: 0,
        exp: 0,
        fame: 0,
        money: 0,
        member_count: 0,
    };

    // Act
    assert!(apply_s2c_to_world(&mut world, &left));

    // Assert
    assert!(world.char.guild_name.is_empty());
    assert!(world.char.guild_title.is_empty());
}

#[test]
fn dialogue_node_preserves_the_complete_source_presentation() {
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let plain_text = builder.create_string("少侠请留步");
    let glyph = p::DialogueGlyph::create(
        &mut builder,
        &p::DialogueGlyphArgs {
            source_offset: 2,
            x: 12,
            line: 1,
            advance: 12,
            font_index: 345,
            color_rgb: 0x0afac8,
        },
    );
    let glyphs = builder.create_vector(&[glyph]);
    let page = p::DialoguePage::create(
        &mut builder,
        &p::DialoguePageArgs {
            source_start: 0,
            source_end: 12,
            plain_text: Some(plain_text),
            glyphs: Some(glyphs),
        },
    );
    let pages = builder.create_vector(&[page]);
    let speaker_text = builder.create_string("新手指导员：");
    let resolved_portrait = builder.create_string("head/主角/女主角/050.img");
    let presentation = p::DialoguePresentation::create(
        &mut builder,
        &p::DialoguePresentationArgs {
            portrait_kind: p::DialoguePortraitKind::Explicit,
            speaker_text: Some(speaker_text),
            resolved_portrait: Some(resolved_portrait),
            portrait_loaded: true,
            pages: Some(pages),
        },
    );
    let choice_id = builder.create_string("remembered");
    let choice_label = builder.create_string("都记下来了");
    let column = builder.create_string("第一列");
    let columns = builder.create_vector(&[column]);
    let choice = p::DialogueChoice::create(
        &mut builder,
        &p::DialogueChoiceArgs {
            id: Some(choice_id),
            label: Some(choice_label),
            columns: Some(columns),
            source_ordinal: 2,
        },
    );
    let choices = builder.create_vector(&[choice]);
    let interaction_id = builder.create_string("interaction-7");
    let node_id = builder.create_string("node-9");
    let npc_id = builder.create_string("npc-guide");
    let speaker = builder.create_string("新手指导员");
    let portrait = builder.create_string("\\head\\主角\\女主角\\050.Img");
    let text = builder.create_string("少侠请留步");
    let node = p::S2cDialogueNode::create(
        &mut builder,
        &p::S2cDialogueNodeArgs {
            interaction_id: Some(interaction_id),
            node_id: Some(node_id),
            npc_id: Some(npc_id),
            kind: p::DialogueNodeKind::Line,
            speaker: Some(speaker),
            portrait: Some(portrait),
            text: Some(text),
            choices: Some(choices),
            input_max_bytes: 18,
            requires_response: true,
            allow_cancel: true,
            password_input: false,
            presentation: Some(presentation),
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cDialogueNode,
            msg: Some(node.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);

    let S2cKind::DialogueNode(Some(convo)) = decode_s2c(builder.finished_data()) else {
        panic!("expected a typed dialogue node");
    };
    assert_eq!(convo.kind, DialogueNodeKind::Line);
    assert_eq!(convo.npc_id, "npc-guide");
    assert_eq!(convo.portrait, "\\head\\主角\\女主角\\050.Img");
    assert_eq!(convo.input_max_bytes, 18);
    assert!(convo.allow_cancel && convo.requires_response);
    assert_eq!(convo.choices[0].id, "remembered");
    assert_eq!(convo.choices[0].columns, vec!["第一列"]);
    assert_eq!(
        convo.presentation.portrait_kind,
        DialoguePortraitKind::Explicit
    );
    assert_eq!(
        convo.presentation.resolved_portrait,
        "head/主角/女主角/050.img"
    );
    assert!(convo.presentation.portrait_loaded);
    assert_eq!(convo.presentation.pages[0].glyphs[0].font_index, 345);
    assert_eq!(convo.presentation.pages[0].glyphs[0].color_rgb, 0x0afac8);
}

#[test]
fn screen_fade_decodes_as_a_capability_bound_typed_event() {
    let mut builder = FlatBufferBuilder::new();
    let interaction_id = builder.create_string("interaction-7");
    let fade_id = builder.create_string("fade-9");
    let sequence = builder.create_string("1");
    let fade = p::S2cScreenFade::create(
        &mut builder,
        &p::S2cScreenFadeArgs {
            interaction_id: Some(interaction_id),
            fade_id: Some(fade_id),
            sequence: Some(sequence),
            from_level: 32,
            target_level: 0,
            step_ms: 40,
            first_step_immediate: true,
            requires_completion: true,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cScreenFade,
            msg: Some(fade.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);

    let S2cKind::ScreenFade(decoded) = decode_s2c(builder.finished_data()) else {
        panic!("expected a typed screen fade");
    };
    assert_eq!(
        decoded,
        ScreenFade {
            interaction_id: "interaction-7".into(),
            fade_id: "fade-9".into(),
            sequence: "1".into(),
            from_level: 32,
            target_level: 0,
            step_ms: 40,
            first_step_immediate: true,
            requires_completion: true,
        }
    );
}

#[test]
fn captured_size_prefixed_movement_result_is_wire_compatible() {
    let frame = [
        48, 0, 0, 0, 12, 0, 0, 0, 8, 0, 14, 0, 7, 0, 8, 0, 8, 0, 0, 0, 0, 0, 0, 26, 16, 0, 0, 0, 0,
        0, 10, 0, 12, 0, 8, 0, 10, 0, 7, 0, 10, 0, 0, 0, 0, 0, 0, 1, 118, 67, 221, 45,
    ];
    match decode_s2c(&frame) {
        S2cKind::MoveResult { x, y, accepted } => {
            assert_eq!((x, y, accepted), (17_270, 11_741, true));
        }
        _ => panic!("expected captured server movement result"),
    }
    assert!(matches!(decode_s2c(&frame[4..]), S2cKind::Invalid(_)));
}

#[test]
fn team_and_trade_invitations_are_typed_prompt_capabilities() {
    let mut builder = FlatBufferBuilder::new();
    let leader = builder.create_string("队长甲");
    let invitation = p::S2cTeamInvitation::create(
        &mut builder,
        &p::S2cTeamInvitationArgs {
            leader: Some(leader),
            active: true,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cTeamInvitation,
            msg: Some(invitation.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    let opened = decode_s2c(builder.finished_data());
    let mut world = WorldSnapshot::default();
    assert!(apply_s2c_to_world(&mut world, &opened));
    assert_eq!(
        world.pending_team_invitations,
        [TeamInvitation {
            leader: "队长甲".into()
        }]
    );

    let mut builder = FlatBufferBuilder::new();
    let leader = builder.create_string("队长甲");
    let invitation = p::S2cTeamInvitation::create(
        &mut builder,
        &p::S2cTeamInvitationArgs {
            leader: Some(leader),
            active: false,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cTeamInvitation,
            msg: Some(invitation.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    assert!(apply_s2c_to_world(
        &mut world,
        &decode_s2c(builder.finished_data())
    ));
    assert!(world.pending_team_invitations.is_empty());

    let mut builder = FlatBufferBuilder::new();
    let requester = builder.create_string("好友甲");
    let invitation = p::S2cFriendInvitation::create(
        &mut builder,
        &p::S2cFriendInvitationArgs {
            requester: Some(requester),
            active: true,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cFriendInvitation,
            msg: Some(invitation.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    assert!(apply_s2c_to_world(
        &mut world,
        &decode_s2c(builder.finished_data())
    ));
    assert_eq!(
        world.pending_friend_invitations,
        [FriendInvitation {
            requester: "好友甲".into()
        }]
    );
    let decision = encode_friend_decision("好友甲", true);
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&decision).unwrap();
    let decision = wrapper.msg_as_c2s_friend_decision().unwrap();
    assert_eq!(decision.requester(), Some("好友甲"));
    assert!(decision.accept());

    let mut builder = FlatBufferBuilder::new();
    let requester_id = builder.create_string("entity/player/trader");
    let requester_name = builder.create_string("商人乙");
    let invitation = p::S2cTradeInvitation::create(
        &mut builder,
        &p::S2cTradeInvitationArgs {
            requester_id: Some(requester_id),
            requester_name: Some(requester_name),
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cTradeInvitation,
            msg: Some(invitation.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    assert!(apply_s2c_to_world(
        &mut world,
        &decode_s2c(builder.finished_data())
    ));
    assert_eq!(
        world.pending_trade_invitations,
        [TradeInvitation {
            requester_id: "entity/player/trader".into(),
            requester_name: "商人乙".into(),
        }]
    );
}

#[test]
fn forced_attack_encodes_a_targetless_forced_c2s_attack() {
    // Arrange
    let (x, y) = (1_056, 624);

    // Act
    let bytes = encode_forced_attack(x, y);

    // Assert
    let wrapper =
        flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).expect("valid c2s wrapper");
    let attack = wrapper.msg_as_c2s_attack().expect("C2sAttack");
    assert!(attack.forced());
    assert_eq!((attack.dest_x(), attack.dest_y()), (x, y));
    assert_eq!(attack.target_id(), None);
}

#[test]
fn an_auto_revived_pet_replaces_its_corpse_at_full_life() {
    // Arrange: the owner's pet was just killed (宠物自动复活卷轴 server flow:
    // NpcDied for the corpse, then NpcDespawned + NpcSpawned on the spot).
    let mut world = WorldSnapshot::default();
    let pet = Entity {
        id: "entity/pet/宠主".into(),
        name: "护主鸡".into(),
        x: 300,
        y: 200,
        hp: 40,
        hp_max: 400,
        ..Default::default()
    };
    apply_s2c_to_world(&mut world, &S2cKind::NpcChanged(pet.clone()));
    apply_s2c_to_world(
        &mut world,
        &S2cKind::NpcDied {
            id: pet.id.clone(),
            life_before_death: 40,
        },
    );
    let revived = Entity { hp: 400, ..pet.clone() };

    // Act
    apply_s2c_to_world(&mut world, &S2cKind::NpcDespawned(pet.id.clone()));
    apply_s2c_to_world(&mut world, &S2cKind::NpcChanged(revived));

    // Assert
    assert_eq!(world.entities.len(), 1);
    let shown = &world.entities[0];
    assert_eq!((shown.hp, shown.hp_max, shown.x, shown.y), (400, 400, 300, 200));
    assert_ne!(shown.state, 8);
}

#[test]
fn bag_commands_keep_the_full_slot_number_through_the_wire() {
    for slot in [0u16, 199, 200, 255, 256, 999] {
        let idx = u64::from(slot);
        let used = encode_ui_action("use", "", idx).unwrap();
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&used).unwrap();
        assert_eq!(wrapper.msg_as_c2s_use_item().unwrap().slot(), slot);
        let equipped = encode_ui_action("equip", "", idx).unwrap();
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&equipped).unwrap();
        assert_eq!(wrapper.msg_as_c2s_equip().unwrap().bag_slot(), slot);
        let moved = encode_ui_action("movebag", &slot.to_string(), 999 - idx).unwrap();
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&moved).unwrap();
        let moved = wrapper.msg_as_c2s_move_item().unwrap();
        assert_eq!((moved.from_slot(), moved.to_slot()), (slot, 999 - slot));
        let dropped = encode_drop_item(slot, 7, 23);
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&dropped).unwrap();
        let dropped = wrapper.msg_as_c2s_drop_item().unwrap();
        assert_eq!((dropped.bag_slot(), dropped.discard_guard()), (slot, 23));
    }
}

#[test]
fn a_skill_placement_moves_the_owner_but_never_back_to_a_previous_map() {
    let mut b = Fbb::new();
    let map = b.create_string("杭州城");
    let point = p::MovePoint::create(&mut b, &p::MovePointArgs { x: 640, y: 320 });
    let ack = p::S2cMoveAck::create(
        &mut b,
        &p::S2cMoveAckArgs {
            kind: p::MoveAckKind::Resync,
            map_id: Some(map),
            position: Some(point),
            ..Default::default()
        },
    );
    let frame = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cMoveAck,
            msg: Some(ack.as_union_value()),
        },
    );
    b.finish_size_prefixed(frame, None);
    let event = decode_s2c(b.finished_data());
    assert!(event.is_placement());
    let mut world = xlqy_core::WorldSnapshot::default();
    world.char.map = "杭州城".into();
    assert!(apply_s2c_to_world(&mut world, &event));
    assert_eq!((world.char.x, world.char.y), (640, 320));
    world.char.map = "扬州城".into();
    world.char.x = 128;
    assert!(!apply_s2c_to_world(&mut world, &event));
    assert_eq!(world.char.x, 128);
}

#[test]
fn action_result_critical_and_player_hit_is_crit_decode_from_wire() {
    // 1. S2cActionResult with critical = true
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let actor = b.create_string("entity/pet/wukong");
    let target = b.create_string("v3_boss_wudang");
    let inner = p::S2cActionResult::create(
        &mut b,
        &p::S2cActionResultArgs {
            kind: p::ActionKind::BasicAttack,
            result: p::ActionResult::Hit,
            actor_id: Some(actor),
            target_id: Some(target),
            damage: 1_234,
            critical: true,
            target_life: 5_000,
            target_life_max: 10_000,
            ..Default::default()
        },
    );
    let wrap = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cActionResult,
            msg: Some(inner.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrap, None);
    match decode_s2c(b.finished_data()) {
        S2cKind::ActionResult(outcome) => {
            assert!(outcome.critical);
            assert_eq!(outcome.actor_id, "entity/pet/wukong");
            assert_eq!(outcome.target_id, "v3_boss_wudang");
        }
        _ => panic!("expected ActionResult"),
    }

    // 2. S2cPlayerHit with is_crit = true
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let target = b.create_string("少侠");
    let attacker = b.create_string("幽冥血王");
    let inner = p::S2cPlayerHit::create(
        &mut b,
        &p::S2cPlayerHitArgs {
            target_name: Some(target),
            attacker_name: Some(attacker),
            damage: 888,
            is_crit: true,
            ..Default::default()
        },
    );
    let wrap = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cPlayerHit,
            msg: Some(inner.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrap, None);
    match decode_s2c(b.finished_data()) {
        S2cKind::PlayerHit {
            target,
            attacker,
            damage,
            is_crit,
        } => {
            assert_eq!(target, "少侠");
            assert_eq!(attacker, "幽冥血王");
            assert_eq!(damage, 888);
            assert!(is_crit);
        }
        _ => panic!("expected PlayerHit"),
    }
}
