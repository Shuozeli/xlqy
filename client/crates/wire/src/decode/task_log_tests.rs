//! 活动任务 rows of `S2cTaskSnapshot` reach the task log.

use super::*;
use flatbuffers::FlatBufferBuilder;

fn activity_snapshot(builder: &mut FlatBufferBuilder<'_>, progress: u32) {
    let id = builder.create_string("activity:commission/kill/仙霞岭/野狗");
    let title = builder.create_string("每日委托：击败野狗");
    let task_type = builder.create_string("活动任务");
    let requirement = builder.create_string("到仙霞岭击败野狗，共30只");
    let reward = builder.create_string("元神×30、铜钱×10000");
    let map = builder.create_string("仙霞岭");
    let npc = builder.create_string("活动大使");
    let npcs = builder.create_vector(&[npc]);
    let record = p::TaskLifecycleRecord::create(
        builder,
        &p::TaskLifecycleRecordArgs {
            id: Some(id),
            title: Some(title),
            status: p::TaskLifecycleStatus::Active,
            revision: 12,
            task_type: Some(task_type),
            npc_names: Some(npcs),
            requirement_text: Some(requirement),
            reward_text: Some(reward),
            activity: true,
            activity_map: Some(map),
            ..Default::default()
        },
    );
    let records = builder.create_vector(&[record]);
    let target = builder.create_string("野狗");
    let objective_id = builder.create_string("activity:commission/kill/仙霞岭/野狗#1");
    let objective = p::TaskObjectiveRecord::create(
        builder,
        &p::TaskObjectiveRecordArgs {
            id: Some(objective_id),
            task_id: Some(id),
            kind: p::TaskObjectiveKind::Kill,
            target: Some(target),
            required: 30,
            progress,
            ..Default::default()
        },
    );
    let objectives = builder.create_vector(&[objective]);
    let snapshot = p::S2cTaskSnapshot::create(
        builder,
        &p::S2cTaskSnapshotArgs {
            records: Some(records),
            objectives: Some(objectives),
            ..Default::default()
        },
    );
    builder.finish(snapshot, None);
}

fn source_task_snapshot(builder: &mut FlatBufferBuilder<'_>) {
    // Records arrive id-sorted; `source_logs` carries the 任务记录 order.
    let ids = ["乙任务", "甲任务"];
    let mut records = Vec::new();
    for id in ids {
        let id_offset = builder.create_string(id);
        let level = builder.create_string("【结缘篇】");
        let hierarchy = builder.create_vector(&[level]);
        records.push(p::TaskLifecycleRecord::create(
            builder,
            &p::TaskLifecycleRecordArgs {
                id: Some(id_offset),
                title: Some(id_offset),
                status: p::TaskLifecycleStatus::Active,
                step: 2,
                hierarchy: Some(hierarchy),
                ..Default::default()
            },
        ));
    }
    let records = builder.create_vector(&records);
    let logs = ["甲任务", "乙任务"].map(|key| {
        let key = builder.create_string(key);
        p::TaskVar::create(builder, &p::TaskVarArgs { key: Some(key), value: 2 })
    });
    let logs = builder.create_vector(&logs);
    let timer_task = builder.create_string("甲任务");
    let timer = p::TaskPresentationTimer::create(
        builder,
        &p::TaskPresentationTimerArgs {
            task_id: Some(timer_task),
            step: 2,
            duration_seconds: 900,
            deadline_epoch_seconds: 1_600,
            ..Default::default()
        },
    );
    let timers = builder.create_vector(&[timer]);
    let snapshot = p::S2cTaskSnapshot::create(
        builder,
        &p::S2cTaskSnapshotArgs {
            records: Some(records),
            source_logs: Some(logs),
            timers: Some(timers),
            server_time_epoch_seconds: 1_000,
            ..Default::default()
        },
    );
    builder.finish(snapshot, None);
}

#[test]
fn source_tasks_follow_the_task_record_order_with_hierarchy_and_time_left() {
    // Arrange
    let mut builder = FlatBufferBuilder::new();
    source_task_snapshot(&mut builder);
    let snapshot = flatbuffers::root::<p::S2cTaskSnapshot>(builder.finished_data()).unwrap();

    // Act
    let quests = quests_from_task_snapshot(snapshot);

    // Assert
    assert_eq!(
        quests.iter().map(|quest| quest.id.as_str()).collect::<Vec<_>>(),
        ["甲任务", "乙任务"]
    );
    assert_eq!(quests[0].hierarchy, ["【结缘篇】"]);
    assert_eq!(quests[0].timer_remaining_seconds, Some(600));
    assert_eq!(quests[1].timer_remaining_seconds, None);
}

#[test]
fn an_activity_task_without_a_source_log_is_in_the_task_log() {
    // Arrange
    let mut builder = FlatBufferBuilder::new();
    activity_snapshot(&mut builder, 1);
    let snapshot = flatbuffers::root::<p::S2cTaskSnapshot>(builder.finished_data()).unwrap();

    // Act
    let quests = quests_from_task_snapshot(snapshot);

    // Assert
    assert_eq!(quests.len(), 1);
    let quest = &quests[0];
    assert!(quest.activity);
    assert_eq!(quest.id, "activity:commission/kill/仙霞岭/野狗");
    assert_eq!(quest.revision, 12);
    assert_eq!(quest.category, "活动任务");
    assert_eq!(quest.npc, "活动大使");
    assert_eq!(quest.location, "仙霞岭");
    assert_eq!(quest.status, "进行中");
    assert_eq!(quest.text, "到仙霞岭击败野狗，共30只");
    assert_eq!(quest.objectives.len(), 1);
    let objective = &quest.objectives[0];
    assert_eq!(
        (objective.kind.as_str(), objective.target.as_str(), objective.progress, objective.required),
        ("kill", "野狗", 1, 30)
    );
}
