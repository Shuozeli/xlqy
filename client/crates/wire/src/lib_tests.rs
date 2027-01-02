use super::*;

#[test]
fn server_driven_assistant_start_is_a_typed_union_round_trip() {
    use proto::wrapper::xlqy3::proto as p;

    let mut fbb = flatbuffers::FlatBufferBuilder::new();
    let start = p::C2sAssistantStart::create(
        &mut fbb,
        &p::C2sAssistantStartArgs {
            client_request_id: 41,
            expected_runtime_revision: 9,
            expected_config_revision: 12,
        },
    );
    let wrapper = p::C2sWrapper::create(
        &mut fbb,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sAssistantStart,
            msg: Some(start.as_union_value()),
        },
    );
    fbb.finish_size_prefixed(wrapper, None);

    let decoded = flatbuffers::size_prefixed_root::<p::C2sWrapper>(fbb.finished_data())
        .expect("typed assistant start wrapper");
    assert_eq!(decoded.msg_type(), p::AnyC2s::C2sAssistantStart);
    let start = decoded
        .msg_as_c2s_assistant_start()
        .expect("assistant start payload");
    assert_eq!(start.client_request_id(), 41);
    assert_eq!(start.expected_runtime_revision(), 9);
    assert_eq!(start.expected_config_revision(), 12);
}

#[test]
fn assistant_reconnect_snapshot_carries_runtime_statistics_and_timeline() {
    use proto::wrapper::xlqy3::proto as p;

    let mut fbb = flatbuffers::FlatBufferBuilder::new();
    let currency_id = fbb.create_string("gold");
    let currency = p::AssistantAmount::create(
        &mut fbb,
        &p::AssistantAmountArgs {
            stable_id: Some(currency_id),
            amount: 8_888,
        },
    );
    let currencies = fbb.create_vector(&[currency]);
    let failures = p::AssistantFailureCount::create(
        &mut fbb,
        &p::AssistantFailureCountArgs {
            kind: p::AssistantFailureKind::NavigationUnreachable,
            count: 3,
        },
    );
    let failure_counts = fbb.create_vector(&[failures]);
    let statistics = p::AssistantStatisticsSnapshot::create(
        &mut fbb,
        &p::AssistantStatisticsSnapshotArgs {
            sequence: 17,
            running_ms: 90_000,
            combat_ms: 70_000,
            kills: 12,
            experience: 6_600,
            currencies: Some(currencies),
            failures: Some(failure_counts),
            ..Default::default()
        },
    );

    let from = p::MovePoint::create(&mut fbb, &p::MovePointArgs { x: 100, y: 200 });
    let waypoint_a = p::MovePoint::create(&mut fbb, &p::MovePointArgs { x: 120, y: 210 });
    let waypoint_b = p::MovePoint::create(&mut fbb, &p::MovePointArgs { x: 150, y: 240 });
    let waypoints = fbb.create_vector(&[waypoint_a, waypoint_b]);
    let actor_id = fbb.create_string("player-1");
    let map_id = fbb.create_string("武夷山");
    let motion = p::ActorMotionPlan::create(
        &mut fbb,
        &p::ActorMotionPlanArgs {
            movement_id: 51,
            actor_id: Some(actor_id),
            map_id: Some(map_id),
            server_started_at_ms: 10_000,
            from: Some(from),
            waypoints: Some(waypoints),
            speed: 180,
            direction: 3,
            source: p::MotionPlanSource::Assistant,
            run_id: 77,
            assistant_runtime_revision: 5,
            ..Default::default()
        },
    );

    let cast_id = fbb.create_string("cast-91");
    let skill_actor = fbb.create_string("player-1");
    let target = fbb.create_string("npc-9");
    let skill_id = fbb.create_string("skill-fire-001");
    let skill_map = fbb.create_string("武夷山");
    let seed = fbb.create_string("seed-3");
    let active_skill = p::AssistantActiveSkillPresentation::create(
        &mut fbb,
        &p::AssistantActiveSkillPresentationArgs {
            cast_id: Some(cast_id),
            actor_id: Some(skill_actor),
            target_id: Some(target),
            skill_id: Some(skill_id),
            map_id: Some(skill_map),
            geometry_seed: Some(seed),
            started_at_server_ms: 10_250,
            duration_ms: 1_500,
            ..Default::default()
        },
    );
    let snapshot_target = fbb.create_string("npc-9");
    let snapshot_skill = fbb.create_string("skill-fire-001");
    let snapshot = p::S2cAssistantSnapshot::create(
        &mut fbb,
        &p::S2cAssistantSnapshotArgs {
            run_id: 77,
            runtime_revision: 5,
            config_revision: 12,
            phase: p::AssistantPhase::PreparingCast,
            target_entity_id: Some(snapshot_target),
            current_skill_id: Some(snapshot_skill),
            started_at_server_ms: 1_000,
            config_version: 1,
            statistics: Some(statistics),
            active_motion: Some(motion),
            active_skill: Some(active_skill),
            run_checkbox_checked: true,
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut fbb,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cAssistantSnapshot,
            msg: Some(snapshot.as_union_value()),
        },
    );
    fbb.finish_size_prefixed(wrapper, None);

    let decoded = flatbuffers::size_prefixed_root::<p::S2cWrapper>(fbb.finished_data())
        .expect("typed assistant snapshot wrapper");
    assert_eq!(decoded.msg_type(), p::AnyS2c::S2cAssistantSnapshot);
    let snapshot = decoded
        .msg_as_s2c_assistant_snapshot()
        .expect("assistant snapshot payload");
    assert_eq!((snapshot.run_id(), snapshot.runtime_revision()), (77, 5));
    assert_eq!(snapshot.config_revision(), 12);
    assert_eq!(snapshot.phase(), p::AssistantPhase::PreparingCast);
    assert!(snapshot.run_checkbox_checked());
    assert!(matches!(
        crate::decode_s2c(fbb.finished_data()),
        crate::S2cKind::AssistantSnapshot(state) if state.run_checkbox_checked
    ));
    assert_eq!(snapshot.statistics().unwrap().kills(), 12);
    assert_eq!(
        snapshot
            .statistics()
            .unwrap()
            .currencies()
            .unwrap()
            .get(0)
            .amount(),
        8_888
    );
    let motion = snapshot.active_motion().expect("resumable motion plan");
    assert_eq!(motion.source(), p::MotionPlanSource::Assistant);
    assert_eq!(motion.waypoints().unwrap().get(1).x(), 150);
    assert_eq!(snapshot.active_skill().unwrap().cast_id(), Some("cast-91"));
}

#[test]
fn assistant_control_statistics_and_motion_events_are_closed_union_members() {
    use proto::wrapper::xlqy3::proto as p;

    assert_ne!(p::AnyC2s::C2sAssistantStop, p::AnyC2s::NONE);
    assert_ne!(p::AnyC2s::C2sAssistantUpdateConfig, p::AnyC2s::NONE);
    assert_ne!(p::AnyC2s::C2sAssistantSnapshotRequest, p::AnyC2s::NONE);
    assert_ne!(p::AnyC2s::C2sAssistantExchange, p::AnyC2s::NONE);
    let pull = crate::encode_assistant_snapshot_request(99);
    let pull_wrap = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&pull).unwrap();
    assert_eq!(pull_wrap.msg_type(), p::AnyC2s::C2sAssistantSnapshotRequest);
    assert_eq!(
        pull_wrap
            .msg_as_c2s_assistant_snapshot_request()
            .unwrap()
            .client_request_id(),
        99
    );
    assert_ne!(p::AnyS2c::S2cAssistantStateChanged, p::AnyS2c::NONE);
    assert_ne!(p::AnyS2c::S2cAssistantControlResult, p::AnyS2c::NONE);
    assert_ne!(p::AnyS2c::S2cAssistantStatisticsDelta, p::AnyS2c::NONE);
    assert_ne!(p::AnyS2c::S2cActorMotionPlan, p::AnyS2c::NONE);
    assert_ne!(p::AnyS2c::S2cActorRunReaffirmed, p::AnyS2c::NONE);
    assert_ne!(p::AnyS2c::S2cActorMotionStopped, p::AnyS2c::NONE);
    assert_ne!(p::AnyS2c::S2cAssistantConfigChanged, p::AnyS2c::NONE);
}

#[test]
fn exchange_helper_encodes_only_the_closed_kind_and_running_flag() {
    use proto::wrapper::xlqy3::proto as p;
    use xlqy_core::assistant::basic::{ExchangeCommand, ExchangeKind};

    // Arrange / Act
    let bytes = crate::encode_assistant_exchange(ExchangeCommand::Start(ExchangeKind::DemonSoul));
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    let exchange = wrapper.msg_as_c2s_assistant_exchange().unwrap();

    // Assert
    assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sAssistantExchange);
    assert_eq!(exchange.kind(), p::AssistantExchangeKind::DemonSoul);
    assert!(exchange.running());
}

#[test]
fn assistant_stop_preserves_run_and_optimistic_revision() {
    use proto::wrapper::xlqy3::proto as p;

    let mut fbb = flatbuffers::FlatBufferBuilder::new();
    let stop = p::C2sAssistantStop::create(
        &mut fbb,
        &p::C2sAssistantStopArgs {
            client_request_id: 42,
            run_id: 77,
            expected_runtime_revision: 5,
        },
    );
    let wrapper = p::C2sWrapper::create(
        &mut fbb,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sAssistantStop,
            msg: Some(stop.as_union_value()),
        },
    );
    fbb.finish_size_prefixed(wrapper, None);

    let decoded = flatbuffers::size_prefixed_root::<p::C2sWrapper>(fbb.finished_data())
        .expect("typed assistant stop wrapper")
        .msg_as_c2s_assistant_stop()
        .expect("assistant stop payload");
    assert_eq!(decoded.client_request_id(), 42);
    assert_eq!(
        (decoded.run_id(), decoded.expected_runtime_revision()),
        (77, 5)
    );
}

#[test]
fn assistant_config_update_and_server_broadcast_use_config_revision() {
    use proto::wrapper::xlqy3::proto as p;

    let mut update_builder = flatbuffers::FlatBufferBuilder::new();
    let include_name = update_builder.create_string("武夷山强盗");
    let include_names = update_builder.create_vector(&[include_name]);
    let filter = p::AssistantTargetFilter::create(
        &mut update_builder,
        &p::AssistantTargetFilterArgs {
            include_exact_names: Some(include_names),
            ..Default::default()
        },
    );
    let combat = p::AssistantActivityConfig::create(
        &mut update_builder,
        &p::AssistantActivityConfigArgs {
            kind: p::AssistantActivityKind::Combat,
            enabled: true,
            filter: Some(filter),
        },
    );
    let activities = update_builder.create_vector(&[combat]);
    let config = p::AssistantConfig::create(
        &mut update_builder,
        &p::AssistantConfigArgs {
            activities: Some(activities),
            ..Default::default()
        },
    );
    let update = p::C2sAssistantUpdateConfig::create(
        &mut update_builder,
        &p::C2sAssistantUpdateConfigArgs {
            client_request_id: 43,
            run_id: 77,
            expected_runtime_revision: 5,
            expected_config_revision: 12,
            config_version: 1,
            config: Some(config),
        },
    );
    let wrapper = p::C2sWrapper::create(
        &mut update_builder,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sAssistantUpdateConfig,
            msg: Some(update.as_union_value()),
        },
    );
    update_builder.finish_size_prefixed(wrapper, None);
    let update = flatbuffers::size_prefixed_root::<p::C2sWrapper>(update_builder.finished_data())
        .expect("typed config update")
        .msg_as_c2s_assistant_update_config()
        .expect("config update payload");
    assert_eq!(update.expected_config_revision(), 12);
    assert_eq!(
        update
            .config()
            .unwrap()
            .activities()
            .unwrap()
            .get(0)
            .filter()
            .unwrap()
            .include_exact_names()
            .unwrap()
            .get(0),
        "武夷山强盗"
    );

    let mut broadcast_builder = flatbuffers::FlatBufferBuilder::new();
    let empty_activities = broadcast_builder
        .create_vector::<flatbuffers::WIPOffset<p::AssistantActivityConfig<'_>>>(&[]);
    let validated = p::AssistantConfig::create(
        &mut broadcast_builder,
        &p::AssistantConfigArgs {
            activities: Some(empty_activities),
            ..Default::default()
        },
    );
    let changed = p::S2cAssistantConfigChanged::create(
        &mut broadcast_builder,
        &p::S2cAssistantConfigChangedArgs {
            config_revision: 13,
            config_version: 1,
            validated_config: Some(validated),
            changed_at_server_ms: 99_000,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut broadcast_builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cAssistantConfigChanged,
            msg: Some(changed.as_union_value()),
        },
    );
    broadcast_builder.finish_size_prefixed(wrapper, None);
    let changed =
        flatbuffers::size_prefixed_root::<p::S2cWrapper>(broadcast_builder.finished_data())
            .expect("typed config broadcast")
            .msg_as_s2c_assistant_config_changed()
            .expect("config broadcast payload");
    assert_eq!(changed.config_revision(), 13);
    assert!(changed.validated_config().is_some());
}

#[test]
fn assistant_owned_config_encoder_preserves_editable_fields() {
    use proto::wrapper::xlqy3::proto as p;

    let config = AssistantConfigState {
        medicine: Default::default(),
        meditation: Default::default(),
        escape: Default::default(),
        auto_mount: false,
        auto_team: false,
        auto_repair: false,
        auto_open_package: false,
        efficiency: Default::default(),
        show_life: true,
        auto_capture: true,
        auto_open_treasure: true,
        chat: Default::default(),
        activities: vec![AssistantActivityConfigState {
            kind: p::AssistantActivityKind::Combat.0,
            enabled: true,
            filter: AssistantTargetFilterState {
                include_exact_names: vec!["七彩锦鸡".into(), "杭州城盗匪".into()],
                excluded_monster_grades: vec![p::MonsterGrade::Green.0, p::MonsterGrade::Gold.0],
                boss_policy: p::AssistantBossPolicy::ExcludeBosses.0,
                preferences: vec![AssistantTargetPreferenceState {
                    exact_name: "杭州城盗匪".into(),
                    priority: 1,
                    ..Default::default()
                }],
                ..Default::default()
            },
        }],
        attack_skills: vec![AssistantSkillSlotState {
            disabled: false,
            quick_slot: None,
            skill_id: "道家/符术/001".into(),
            min_interval_ms: 850,
            condition: AssistantSkillConditionState::default(),
        }],
        support_skills: Vec::new(),
    };
    let bytes = encode_assistant_config(91, 7, 12, 4, 1, &config);
    let update = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes)
        .expect("typed assistant config")
        .msg_as_c2s_assistant_update_config()
        .expect("assistant update");
    assert_eq!((update.run_id(), update.expected_config_revision()), (7, 4));
    let decoded = update.config().expect("config");
    let combat = decoded.activities().unwrap().get(0);
    let filter = combat.filter().unwrap();
    assert_eq!(filter.include_exact_names().unwrap().len(), 2);
    assert_eq!(filter.excluded_monster_grades().unwrap().len(), 2);
    assert_eq!(filter.boss_policy(), p::AssistantBossPolicy::ExcludeBosses);
    let preference = filter.preferences().unwrap().get(0);
    assert_eq!(preference.exact_name(), Some("杭州城盗匪"));
    assert_eq!(preference.priority(), 1);
    let slot = decoded.attack_skills().unwrap().get(0);
    assert_eq!(slot.skill_id(), Some("道家/符术/001"));
    assert_eq!(slot.min_interval_ms(), 850);
}

#[test]
fn assistant_statistics_delta_and_motion_stop_are_typed_round_trips() {
    use proto::wrapper::xlqy3::proto as p;

    let mut delta_builder = flatbuffers::FlatBufferBuilder::new();
    let item_id = delta_builder.create_string("item-potion-1");
    let item = p::AssistantAmount::create(
        &mut delta_builder,
        &p::AssistantAmountArgs {
            stable_id: Some(item_id),
            amount: 2,
        },
    );
    let items = delta_builder.create_vector(&[item]);
    let delta = p::S2cAssistantStatisticsDelta::create(
        &mut delta_builder,
        &p::S2cAssistantStatisticsDeltaArgs {
            run_id: 77,
            runtime_revision: 5,
            sequence: 18,
            running_ms: 1_000,
            combat_ms: 800,
            kills: 1,
            experience: 550,
            items_gained: Some(items),
            ..Default::default()
        },
    );
    let delta_wrapper = p::S2cWrapper::create(
        &mut delta_builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cAssistantStatisticsDelta,
            msg: Some(delta.as_union_value()),
        },
    );
    delta_builder.finish_size_prefixed(delta_wrapper, None);
    let decoded_delta =
        flatbuffers::size_prefixed_root::<p::S2cWrapper>(delta_builder.finished_data())
            .expect("typed statistics delta wrapper")
            .msg_as_s2c_assistant_statistics_delta()
            .expect("statistics delta payload");
    assert_eq!((decoded_delta.sequence(), decoded_delta.kills()), (18, 1));
    assert_eq!(
        decoded_delta.items_gained().unwrap().get(0).stable_id(),
        Some("item-potion-1")
    );

    let mut stop_builder = flatbuffers::FlatBufferBuilder::new();
    let actor_id = stop_builder.create_string("player-1");
    let map_id = stop_builder.create_string("武夷山");
    let position = p::MovePoint::create(&mut stop_builder, &p::MovePointArgs { x: 150, y: 240 });
    let stop = p::S2cActorMotionStopped::create(
        &mut stop_builder,
        &p::S2cActorMotionStoppedArgs {
            movement_id: 51,
            actor_id: Some(actor_id),
            map_id: Some(map_id),
            server_time_ms: 11_000,
            position: Some(position),
            direction: 3,
            reason: p::MotionStopReason::ManualOverride,
        },
    );
    let stop_wrapper = p::S2cWrapper::create(
        &mut stop_builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cActorMotionStopped,
            msg: Some(stop.as_union_value()),
        },
    );
    stop_builder.finish_size_prefixed(stop_wrapper, None);
    let decoded_stop =
        flatbuffers::size_prefixed_root::<p::S2cWrapper>(stop_builder.finished_data())
            .expect("typed motion stop wrapper")
            .msg_as_s2c_actor_motion_stopped()
            .expect("motion stop payload");
    assert_eq!(decoded_stop.movement_id(), 51);
    assert_eq!(decoded_stop.position().unwrap().x(), 150);
    assert_eq!(decoded_stop.reason(), p::MotionStopReason::ManualOverride);
}

#[test]
fn empty_buffer_is_rejected_not_panics() {
    // A too-short buffer must be a clean Err (verifier works), not a panic.
    assert!(s2c_message_kind(&[0u8; 3]).is_err());
}

#[test]
fn generated_enum_constants_are_reachable() {
    assert_eq!(item_kind_weapon_value(), 6); // ItemWeapon = 6 (faithful ITEM_*)
}

#[test]
fn world_snapshot_encodes_and_decodes() {
    let (cn, bn) = snapshot_roundtrip("测试侠客", "暗龙冠").expect("round-trip");
    assert_eq!(cn, "测试侠客");
    assert_eq!(bn, "暗龙冠");
}
