//! `S2cTaskSnapshot` → the client's task log (`WorldSnapshot::quests`).

use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::world::{Quest, QuestObj};

fn s(o: Option<&str>) -> String {
    o.unwrap_or("").to_string()
}

pub(super) fn task_status_label(v: u8) -> String {
    match v {
        1 => xlqy_core::tr!("可接"),
        2 => "进行中",
        3 => xlqy_core::tr!("已拒绝"),
        4 => xlqy_core::tr!("已放弃"),
        5 => "已完成",
        6 => xlqy_core::tr!("失败"),
        _ => "",
    }
    .to_string()
}

pub(super) fn task_objective_kind_label(v: u8) -> String {
    match v {
        1 => "talk",
        2 => "item",
        3 => "kill",
        4 => "travel",
        5 => "interact",
        6 => "gather",
        7 => "timer",
        8 => "escort",
        9 => "party",
        10 => "scripted",
        _ => "",
    }
    .to_string()
}

/// Whether a lifecycle record is a visible task-log entry: the original
/// TaskLog is built from the ordered `任务记录` namespace, not from durable
/// lifecycle audit rows (Reset deletes the source-log entry while retaining an
/// Abandoned record for server audit/reoffer). A 活动任务 (`activity`) has no
/// source-log entry and is always shown.
fn visible(record: &p::TaskLifecycleRecord, snapshot: &p::S2cTaskSnapshot) -> bool {
    if record.activity() {
        return true;
    }
    let source_logs = snapshot.source_logs();
    record.id().is_some_and(|task_id| {
        source_logs.is_some_and(|logs| logs.iter().any(|log| log.key() == Some(task_id)))
    })
}

/// Seconds left on the record's current timed step, from the snapshot's
/// wall-clock timer, else from its timer objective (`required - progress`).
fn timer_remaining(
    record: &p::TaskLifecycleRecord,
    snapshot: &p::S2cTaskSnapshot,
) -> Option<i64> {
    let task_id = record.id()?;
    let from_timer = snapshot.timers().and_then(|timers| {
        timers
            .iter()
            .find(|timer| timer.task_id() == Some(task_id) && timer.step() == record.step())
            .map(|timer| {
                (timer.deadline_epoch_seconds() - snapshot.server_time_epoch_seconds()).max(0)
            })
    });
    from_timer.or_else(|| {
        snapshot.objectives().and_then(|objectives| {
            objectives
                .iter()
                .find(|objective| {
                    objective.task_id() == Some(task_id)
                        && objective.step() == record.step()
                        && objective.kind().0 == 7
                })
                .map(|objective| {
                    (i64::from(objective.required()) - i64::from(objective.progress())).max(0)
                })
        })
    })
}

/// Source `KmTaskLog::Update` walks `m_IniFile` (the ordered `任务记录`
/// sections), so rows follow `source_logs` order; 活动任务 rows follow.
fn source_log_position(record: &p::TaskLifecycleRecord, snapshot: &p::S2cTaskSnapshot) -> usize {
    snapshot
        .source_logs()
        .and_then(|logs| {
            logs.iter()
                .position(|log| log.key().is_some() && log.key() == record.id())
        })
        .unwrap_or(usize::MAX)
}

pub(super) fn quests_from_task_snapshot(snapshot: p::S2cTaskSnapshot) -> Vec<Quest> {
    let objectives = snapshot.objectives();
    snapshot
        .records()
        .map(|records| {
            let mut records = records
                .iter()
                .filter(|record| visible(record, &snapshot))
                .collect::<Vec<_>>();
            records.sort_by_key(|record| source_log_position(record, &snapshot));
            records
                .into_iter()
                .map(|record| {
                    let task_id = s(record.id());
                    Quest {
                        id: task_id.clone(),
                        revision: record.revision(),
                        step: record.step(),
                        title: s(record.title()),
                        status: task_status_label(record.status().0),
                        text: if record
                            .requirement_text()
                            .is_some_and(|text| !text.is_empty())
                        {
                            s(record.requirement_text())
                        } else {
                            s(record.failure_reason())
                        },
                        description: s(record.description()),
                        reward_text: s(record.reward_text()),
                        category: s(record.task_type()),
                        npc: record
                            .npc_names()
                            .map(|names| names.iter().collect::<Vec<_>>().join("、"))
                            .unwrap_or_default(),
                        objectives: objectives
                            .map(|objectives| {
                                objectives
                                    .iter()
                                    .filter(|objective| {
                                        objective.task_id() == Some(task_id.as_str())
                                    })
                                    .map(|objective| QuestObj {
                                        kind: task_objective_kind_label(objective.kind().0),
                                        target: s(objective.target()),
                                        progress: objective.progress() as i64,
                                        required: objective.required() as i64,
                                        complete: objective.complete(),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                        activity: record.activity(),
                        location: s(record.activity_map()),
                        hierarchy: record
                            .hierarchy()
                            .map(|levels| levels.iter().map(str::to_string).collect())
                            .unwrap_or_default(),
                        timer_remaining_seconds: if record.status().0 == 5 {
                            None
                        } else {
                            timer_remaining(&record, &snapshot)
                        },
                        ..Default::default()
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}
