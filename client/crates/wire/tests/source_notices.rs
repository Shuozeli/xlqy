//! SHOP-14 and QUEST-07: the seller's stall-sale line and the task
//! requirement-met line are 【系】 system lines, logged once.
use xlqy_core::{Quest, QuestObj, VendingCommand, VendingResult, WorldSnapshot};
use xlqy_wire::decode::TaskSnapshotProjection;
use xlqy_wire::{apply_s2c_to_world, S2cKind};

fn logged_in() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "玩家".into();
    world
}

fn system_lines(world: &WorldSnapshot) -> Vec<&str> {
    world
        .chat_log
        .iter()
        .filter(|line| line.channel == xlqy_core::chat_channel::SYSTEM)
        .map(|line| line.text.as_str())
        .collect()
}

fn sold(buyer_name: &str) -> S2cKind {
    S2cKind::VendingResult(VendingResult {
        command: VendingCommand::Buy,
        ok: true,
        item_name: "金创药".into(),
        quantity: 3,
        buyer_name: buyer_name.into(),
        ..Default::default()
    })
}

#[test]
fn the_seller_logs_who_bought_how_many_of_what() {
    // Arrange
    let mut world = logged_in();

    // Act
    apply_s2c_to_world(&mut world, &sold("买家"));

    // Assert
    assert_eq!(system_lines(&world), ["买家购买了3个金创药"]);
}

#[test]
fn the_buyer_result_without_a_buyer_name_logs_nothing() {
    // Arrange
    let mut world = logged_in();

    // Act
    apply_s2c_to_world(&mut world, &sold(""));

    // Assert
    assert!(system_lines(&world).is_empty());
}

fn tasks(progress: i64) -> S2cKind {
    S2cKind::TaskSnapshot(TaskSnapshotProjection {
        quests: vec![Quest {
            id: "task/采药".into(),
            step: 1,
            title: "采药".into(),
            objectives: vec![QuestObj {
                kind: "item".into(),
                target: "灵芝".into(),
                progress,
                required: 3,
                complete: progress >= 3,
            }],
            ..Default::default()
        }],
        ..Default::default()
    })
}

#[test]
fn a_requirement_that_becomes_complete_is_logged_once() {
    // Arrange
    let mut world = logged_in();
    apply_s2c_to_world(&mut world, &tasks(2));

    // Act
    apply_s2c_to_world(&mut world, &tasks(3));
    apply_s2c_to_world(&mut world, &tasks(3));

    // Assert
    assert_eq!(system_lines(&world), ["完成〖采药〗任务的 灵芝 "]);
}

#[test]
fn a_requirement_already_complete_at_login_is_not_logged() {
    // Arrange
    let mut world = logged_in();

    // Act
    apply_s2c_to_world(&mut world, &tasks(3));

    // Assert
    assert!(system_lines(&world).is_empty());
}
