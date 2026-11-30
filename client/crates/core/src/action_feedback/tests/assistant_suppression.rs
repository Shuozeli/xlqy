//! Main.cpp:230-233: `GM_SYS_MSG` lines are dropped while the assistant runs.
use crate::action_feedback::{record_interaction_rejection, record_rejection};
use crate::WorldSnapshot;

const LOCAL: &str = "entity/player/玩家";

fn world(assistant_running: bool) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "玩家".into();
    world.assistant_running = assistant_running;
    world
}

#[test]
fn skill_failures_are_suppressed_while_the_assistant_runs() {
    for reason in [
        "cooldown",
        "out-of-range",
        "insufficient-resources",
        "target-required",
        "transformed",
        "teleport-out-of-range",
        "cast-item-missing",
        "Skill has no level",
        "法力不足，无法使用该技能",
    ] {
        // Arrange
        let mut world = world(true);

        // Act
        let changed = record_rejection(&mut world, LOCAL, reason);

        // Assert
        assert!(!changed, "{reason}");
        assert!(world.chat_log.is_empty(), "{reason}");
    }
}

#[test]
fn skill_failures_are_shown_while_the_assistant_is_stopped() {
    // Arrange
    let mut world = world(false);

    // Act
    let changed = record_rejection(&mut world, LOCAL, "out-of-range");

    // Assert
    assert!(changed);
    assert_eq!(world.chat_log.last().unwrap().text, "距离太远");
}

#[test]
fn treasure_chest_item_requirement_is_suppressed_while_running() {
    // Arrange
    let mut world = world(true);

    // Act
    let changed =
        record_interaction_rejection(&mut world, LOCAL, "", "打开宝箱", "需要钥匙才能打开宝箱");

    // Assert
    assert!(!changed);
    assert!(world.chat_log.is_empty());
}

#[test]
fn non_sys_msg_rejections_are_still_shown_while_running() {
    // Arrange
    let mut world = world(true);

    // Act
    let changed = record_rejection(&mut world, LOCAL, "invalid-target-or-range");

    // Assert
    assert!(changed);
    assert_eq!(world.chat_log.last().unwrap().text, "目标无效或距离太远");
}
