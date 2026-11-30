use super::*;
use crate::{
    apply_s2c_to_world,
    decode::{S2cKind, TaskSnapshotProjection},
    proto::wrapper::xlqy3::proto as p,
};
use std::collections::BTreeMap;

#[test]
fn completion_counts_include_records_absent_from_visible_task_log() {
    // Arrange
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let name = builder.create_string("循环任务");
    let record = p::TaskLifecycleRecord::create(
        &mut builder,
        &p::TaskLifecycleRecordArgs {
            id: Some(name),
            completion_count: 9,
            status: p::TaskLifecycleStatus::Abandoned,
            ..Default::default()
        },
    );
    let records = builder.create_vector(&[record]);
    let root = p::S2cTaskSnapshot::create(
        &mut builder,
        &p::S2cTaskSnapshotArgs {
            records: Some(records),
            ..Default::default()
        },
    );
    builder.finish(root, None);
    let snapshot = flatbuffers::root::<p::S2cTaskSnapshot>(builder.finished_data()).unwrap();
    // Act
    let counts = completion_counts(snapshot);
    // Assert
    assert_eq!(counts, BTreeMap::from([("循环任务".into(), 9)]));
}

#[test]
fn empty_snapshot_is_authoritative_zero_not_loading() {
    // Arrange
    let mut world = xlqy_core::WorldSnapshot::default();
    assert!(world.task_completion_counts.is_none());
    let event = S2cKind::TaskSnapshot(TaskSnapshotProjection::default());
    // Act
    let changed = apply_s2c_to_world(&mut world, &event);
    // Assert
    assert!(changed);
    assert_eq!(world.task_completion_counts, Some(BTreeMap::new()));
}

#[test]
fn replacement_snapshot_clears_previous_accounts_counts() {
    // Arrange
    let mut world = xlqy_core::WorldSnapshot {
        task_completion_counts: Some(BTreeMap::from([("旧角色".into(), 10)])),
        ..Default::default()
    };
    let event = S2cKind::TaskSnapshot(TaskSnapshotProjection {
        completion_counts: BTreeMap::from([("新角色".into(), 2)]),
        ..Default::default()
    });
    // Act
    apply_s2c_to_world(&mut world, &event);
    // Assert
    assert_eq!(
        world.task_completion_counts,
        Some(BTreeMap::from([("新角色".into(), 2)]))
    );
}
