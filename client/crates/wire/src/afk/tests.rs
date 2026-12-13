use super::*;
use xlqy_core::afk::AfkAction;

fn status_frame(with_report: bool) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::with_capacity(512);
    let target = b.create_string("野猪");
    let map = b.create_string("杭州城郊");
    let reward = b.create_string("铜钱×2000");
    let commission = p::AfkCommission::create(
        &mut b,
        &p::AfkCommissionArgs {
            kind: 0,
            target: Some(target),
            map: Some(map),
            required: 20,
            progress: 7,
            accepted: true,
            completed: false,
            reward: Some(reward),
        },
    );
    let commissions = b.create_vector(&[commission]);
    let log_line = b.create_string("接受了除妖");
    let quest_log = b.create_vector(&[log_line]);
    let item_name = b.create_string("人参");
    let item_rate = p::AfkItemRate::create(
        &mut b,
        &p::AfkItemRateArgs {
            name: Some(item_name),
            milli_per_hour: 2500,
        },
    );
    let rate_items = b.create_vector(&[item_rate]);
    let rate = p::AfkRate::create(
        &mut b,
        &p::AfkRateArgs {
            numen_per_hour: 30,
            gold_per_hour: 12_000,
            items: Some(rate_items),
            sample_days: 3,
        },
    );
    let last_report = with_report.then(|| {
        let name = b.create_string("人参");
        let count = p::AfkItemCount::create(
            &mut b,
            &p::AfkItemCountArgs {
                name: Some(name),
                count: 4,
            },
        );
        let items = b.create_vector(&[count]);
        p::AfkOfflineReport::create(
            &mut b,
            &p::AfkOfflineReportArgs {
                at_unix_ms: 1_790_000_000_000,
                offline_secs: 7200,
                settled_secs: 3600,
                free_secs: 3000,
                extra_secs: 600,
                numen: 21,
                gold: 8400,
                items: Some(items),
            },
        )
    });
    // An older server still filled the deprecated 任务挂机 slots.
    let task = b.create_string("除妖");
    let body = p::S2cAfkStatus::create(
        &mut b,
        &p::S2cAfkStatusArgs {
            result: p::AfkResult::Ok,
            quest_cycle: true,
            quest_running: true,
            quest_phase: p::AfkQuestPhase::Hunting,
            quest_task: Some(task),
            cycle_done_today: 3,
            cycle_max: 10,
            quest_log: Some(quest_log),
            commission_day: 20_410,
            commissions: Some(commissions),
            offline_enabled: true,
            offline_rate: Some(rate),
            offline_free_left_secs: 28_800,
            offline_percent: 70,
            last_report,
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cAfkStatus,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

#[test]
fn afk_status_frame_decodes_into_the_core_model() {
    // Arrange
    let frame = status_frame(true);

    // Act
    let status = decode_afk_frame(&frame).expect("status");

    // Assert
    assert_eq!(status.result, 1);
    assert_eq!((status.cycle_done_today, status.cycle_max), (3, 10));
    assert_eq!(status.commissions.len(), 1);
    let row = &status.commissions[0];
    assert_eq!(
        (row.target.as_str(), row.map.as_str()),
        ("野猪", "杭州城郊")
    );
    assert_eq!((row.required, row.progress, row.accepted), (20, 7, true));
    assert_eq!(row.reward, "铜钱×2000");
    assert_eq!(status.offline_rate.gold_per_hour, 12_000);
    assert_eq!(status.offline_rate.items[0].amount, 2500);
    assert_eq!(status.offline_percent, 70);
    let report = status.last_report.expect("report");
    assert_eq!(
        (report.offline_secs, report.extra_secs, report.gold),
        (7200, 600, 8400)
    );
    assert_eq!(report.items[0].amount, 4);
}

#[test]
fn a_status_without_a_report_has_none() {
    // Arrange
    let frame = status_frame(false);

    // Act
    let status = decode_afk_frame(&frame).expect("status");

    // Assert
    assert_eq!(status.last_report, None);
}

#[test]
fn afk_status_is_an_other_kind_for_s2c_consumers() {
    // Arrange
    let frame = status_frame(false);

    // Act
    let kind = crate::decode_s2c(&frame);

    // Assert
    assert!(matches!(kind, crate::S2cKind::Other(value) if is_afk_kind(value)));
}

#[test]
fn malformed_frames_are_rejected() {
    // Arrange
    let frame = [4u8, 0, 0, 0, 1, 2, 3, 4];

    // Act
    let status = decode_afk_frame(&frame);

    // Assert
    assert_eq!(status, None);
}

#[test]
fn offline_request_leaves_the_deprecated_quest_slots_unset() {
    // Arrange
    let request = AfkRequest::offline(true);

    // Act
    let frame = encode_afk_request(request);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
    let body = wrapper.msg_as_c2s_afk_request().expect("afk request");
    assert_eq!(body.action(), p::AfkAction::SetOffline);
    assert_eq!(
        (
            body.quest_cycle(),
            body.quest_side(),
            body.quest_commissions()
        ),
        (false, false, false)
    );
}

#[test]
fn status_and_offline_requests_round_trip() {
    // Arrange
    let requests = [
        AfkRequest::new(AfkAction::Status),
        AfkRequest::offline(true),
    ];

    // Act
    let frames = requests.map(encode_afk_request);

    // Assert
    let decoded = frames.map(|frame| {
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
        let body = wrapper.msg_as_c2s_afk_request().unwrap();
        (body.action(), body.offline_enabled())
    });
    assert_eq!(
        decoded,
        [
            (p::AfkAction::Status, false),
            (p::AfkAction::SetOffline, true)
        ]
    );
}

#[test]
fn daily_tasks_decode_with_their_sources_and_purchases() {
    // Arrange
    let mut b = flatbuffers::FlatBufferBuilder::with_capacity(512);
    let (material, skill, map, node, reward, pet) = (
        b.create_string("铁矿石"),
        b.create_string("挖矿"),
        b.create_string("杭州城"),
        b.create_string("初级矿藏"),
        b.create_string("仙币×5000"),
        b.create_string("灵泉露×1"),
    );
    let from = b.create_vector(&[node]);
    let source = p::AfkMaterialSource::create(
        &mut b,
        &p::AfkMaterialSourceArgs { map: Some(map), from: Some(from) },
    );
    let sources = b.create_vector(&[source]);
    let task = p::AfkDailyTask::create(
        &mut b,
        &p::AfkDailyTaskArgs {
            kind: 2,
            target: Some(material),
            required: 10,
            chosen: true,
            skill: Some(skill),
            sources: Some(sources),
            ..Default::default()
        },
    );
    let tasks = b.create_vector(&[task]);
    let purchase = p::AfkMaterialPurchase::create(
        &mut b,
        &p::AfkMaterialPurchaseArgs {
            material: Some(material),
            skill: Some(skill),
            rank: 1,
            count: 10,
            reward: Some(reward),
            pet_reward: Some(pet),
            ..Default::default()
        },
    );
    let purchases = b.create_vector(&[purchase]);
    let choices = b.create_vector(&[reward, pet]);
    let daily = p::AfkDailyTasks::create(
        &mut b,
        &p::AfkDailyTasksArgs {
            revision: 41,
            tasks: Some(tasks),
            picks: 3,
            points: 35,
            deliver_picks: 2,
            deliver_choices: Some(choices),
            purchases_left: 4,
            purchases: Some(purchases),
            ..Default::default()
        },
    );
    let body = p::S2cAfkStatus::create(
        &mut b,
        &p::S2cAfkStatusArgs { daily: Some(daily), ..Default::default() },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cAfkStatus,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);

    // Act
    let status = decode_afk_frame(b.finished_data()).expect("status");

    // Assert
    let daily = status.daily.expect("daily");
    assert_eq!((daily.revision, daily.picks, daily.deliver_picks, daily.purchases_left), (41, 3, 2, 4));
    let task = &daily.tasks[0];
    assert!(task.deliver && task.chosen && !task.completed);
    assert_eq!(task.sources, [MaterialSource { map: "杭州城".into(), from: vec!["初级矿藏".into()] }]);
    assert_eq!(daily.deliver_choices, ["仙币×5000", "灵泉露×1"]);
    assert_eq!((daily.purchases[0].rank, daily.purchases[0].pet_reward.as_str()), (1, "灵泉露×1"));
}

#[test]
fn a_daily_command_carries_its_row_choice_and_revision() {
    // Arrange
    let request = AfkRequest { index: 1, option: 2, revision: 41, ..AfkRequest::new(AfkAction::PickDailyReward) };

    // Act
    let frame = encode_afk_request(request);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
    let body = wrapper.msg_as_c2s_afk_request().unwrap();
    assert_eq!(
        (body.action(), body.index(), body.option(), body.revision()),
        (p::AfkAction::PickDailyReward, 1, 2, 41)
    );
}
