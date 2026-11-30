use super::*;

fn enemy(name: &str, hp: i64, state: i64) -> crate::ui::Entity {
    crate::ui::Entity {
        name: name.into(),
        kind: "enemy".into(),
        interaction: crate::ui::EntityInteraction::PassiveAttack,
        hp,
        hp_max: 10,
        state,
        ..Default::default()
    }
}

#[test]
fn generated_targets_are_sorted_and_contain_the_source_table() {
    // Arrange
    let targets = targets::PEEL_TARGETS;

    // Act
    let sorted = targets.windows(2).all(|pair| pair[0] < pair[1]);

    // Assert
    assert!(sorted);
    assert_eq!(targets.len(), 45);
    assert!(targets.contains(&"野兔"));
}

#[test]
fn a_live_npc_died_enemy_listed_in_the_table_is_peelable() {
    // Arrange
    let corpse = enemy("野兔", 0, DEAD_STATE);

    // Act
    let peelable = is_peelable_corpse(&corpse);

    // Assert
    assert!(peelable);
}

#[test]
fn a_snapshot_corpse_listed_in_the_table_is_peelable() {
    // Arrange
    let corpse = crate::ui::Entity {
        kind: "corpse".into(),
        ..enemy("白狼", 0, DEAD_STATE)
    };

    // Act
    let peelable = is_peelable_corpse(&corpse);

    // Assert
    assert!(peelable);
}

#[test]
fn an_unlisted_corpse_is_neither_peelable_nor_selectable() {
    // Arrange
    let corpse = enemy("恶蛆", 0, DEAD_STATE);

    // Act
    let selectable = is_selectable(&corpse);

    // Assert
    assert!(!selectable);
    assert!(!is_peelable_corpse(&corpse));
}

#[test]
fn a_live_listed_enemy_is_selectable_but_not_peelable() {
    // Arrange
    let live = enemy("野兔", 10, 1);

    // Act
    let peelable = is_peelable_corpse(&live);

    // Assert
    assert!(!peelable);
    assert!(is_selectable(&live));
}

#[test]
fn npcs_and_players_named_like_a_target_are_never_corpses() {
    // Arrange
    let npc = crate::ui::Entity {
        kind: "npc".into(),
        ..enemy("野兔", 0, DEAD_STATE)
    };
    let player = crate::ui::Entity {
        kind: "player".into(),
        ..enemy("野兔", 0, DEAD_STATE)
    };

    // Act
    let peelable = [is_peelable_corpse(&npc), is_peelable_corpse(&player)];

    // Assert
    assert_eq!(peelable, [false, false]);
    assert!(is_selectable(&npc) && is_selectable(&player));
}

#[test]
fn an_enemy_without_known_life_is_not_a_corpse() {
    // Arrange
    let unknown = crate::ui::Entity {
        hp_max: 0,
        ..enemy("野兔", 0, 1)
    };

    // Act
    let dead = is_dead_enemy(&unknown);

    // Assert
    assert!(!dead);
}

#[test]
fn an_opened_chest_is_neither_selectable_nor_peelable() {
    // Arrange: RecvNpcDie leaves a 土宝箱 task object in NPC_DIE.
    let chest = crate::ui::Entity {
        kind: "task".into(),
        ..enemy("土宝箱", 0, DEAD_STATE)
    };
    let closed = crate::ui::Entity {
        kind: "task".into(),
        ..enemy("土宝箱", 0, 1)
    };

    // Act
    let selectable = (is_selectable(&chest), is_selectable(&closed));

    // Assert
    assert_eq!(selectable, (false, true));
    assert!(is_dead_task_object(&chest) && !is_peelable_corpse(&chest));
}
