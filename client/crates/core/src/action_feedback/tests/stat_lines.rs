use crate::action_feedback::StatBaseline;
use crate::WorldSnapshot;

fn world() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "玩家".into();
    world.char.exp = 50_000;
    world.char.numen = 100;
    world.char.fame = 10;
    world.char.favor = 100;
    world
}

fn lines(world: &WorldSnapshot) -> Vec<&str> {
    world
        .chat_log
        .iter()
        .map(|line| line.text.as_str())
        .collect()
}

#[test]
fn source_thresholds_for_exp_numen_fame_and_favor_gains() {
    // Arrange
    let mut world = world();
    let baseline = StatBaseline::capture(&world);
    world.char.exp += 1_000;
    world.char.numen += 10;
    world.char.fame += 1;
    world.char.favor += 10;

    // Act
    baseline.record_changes(&mut world);

    // Assert
    assert_eq!(
        lines(&world),
        [
            "你得到了1000经验",
            "你得到了10元神",
            "你得到了1声望",
            "你得到了10好感"
        ]
    );
}

#[test]
fn gains_below_the_source_thresholds_are_silent() {
    // Arrange
    let mut world = world();
    let baseline = StatBaseline::capture(&world);
    world.char.exp += 999;
    world.char.numen += 9;
    world.char.favor += 9;
    world.char.gold += 9;

    // Act
    let changed = baseline.record_changes(&mut world);

    // Assert
    assert!(!changed);
    assert!(world.chat_log.is_empty());
}

#[test]
fn death_penalty_style_losses_are_logged() {
    // Arrange
    let mut world = world();
    let baseline = StatBaseline::capture(&world);
    world.char.exp -= 10;
    world.char.numen -= 10;
    world.char.fame -= 2;
    world.char.favor -= 10;

    // Act
    baseline.record_changes(&mut world);

    // Assert
    assert_eq!(
        lines(&world),
        [
            "你失去了10经验",
            "你失去了10元神",
            "你失去了2声望",
            "你失去了10好感"
        ]
    );
}

#[test]
fn switching_characters_is_a_new_baseline() {
    // Arrange
    let mut world = world();
    let baseline = StatBaseline::capture(&world);
    world.char.name = "另一个".into();
    world.char.gold = 1_000_000;

    // Act
    let changed = baseline.record_changes(&mut world);

    // Assert
    assert!(!changed);
    assert!(world.chat_log.is_empty());
}

#[test]
fn warehouse_withdrawal_is_logged_once_known() {
    // Arrange
    let mut world = world();
    world.store_gold_known = true;
    world.store_gold = 500;
    let baseline = StatBaseline::capture(&world);
    world.store_gold = 200;
    world.char.gold += 300;

    // Act
    baseline.record_changes(&mut world);

    // Assert
    assert_eq!(lines(&world), ["你得到了300仙币", "你取了300仙币"]);
}
