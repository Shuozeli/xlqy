use super::*;

fn bar(cast_id: &str) -> crate::preparation_lifecycle::CastPreparation {
    let mut preparation = crate::preparation_lifecycle::CastPreparation {
        active: Some(crate::preparation_lifecycle::ActiveCastPreparation {
            cast_id: cast_id.into(),
            skill_id: String::new(),
            skill_name: "土地符".into(),
            actor_action: String::new(),
            started_at_ms: 1_000,
            duration_ms: 4_000,
        }),
        ..Default::default()
    };
    preparation.actor_animation.prepare(cast_id, 1_000);
    preparation
}

fn owner(map: &str, dead: bool) -> LocalOwner {
    LocalOwner {
        name: "少侠".into(),
        map: map.into(),
        dead,
    }
}

#[test]
fn local_death_hides_a_half_finished_item_bar_immediately() {
    // Arrange
    let mut preparation = bar("item-prepare");
    let mut previous = Some(owner("杭州城", false));

    // Act
    retire(
        &mut preparation,
        &mut previous,
        Some(owner("杭州城", true)),
        3_000,
    );

    // Assert
    assert!(preparation.active.is_none());
    assert!(preparation.actor_animation.frame(3_000, 8, 40).is_none());
}

#[test]
fn a_bar_received_while_dead_is_not_shown() {
    // Arrange
    let mut preparation = bar("cast-7");
    let mut previous = Some(owner("杭州城", true));

    // Act
    retire(
        &mut preparation,
        &mut previous,
        Some(owner("杭州城", true)),
        1_500,
    );

    // Assert
    assert!(preparation.active.is_none());
}

#[test]
fn reviving_clears_a_bar_left_from_before_death() {
    // Arrange
    let mut preparation = bar("cast-7");
    let mut previous = Some(owner("杭州城", true));

    // Act
    retire(
        &mut preparation,
        &mut previous,
        Some(owner("杭州城", false)),
        1_500,
    );

    // Assert
    assert!(preparation.active.is_none());
}

#[test]
fn a_map_change_clears_a_skill_preparation_bar() {
    // Arrange
    let mut preparation = bar("cast-7");
    let mut previous = Some(owner("杭州城", false));

    // Act
    retire(
        &mut preparation,
        &mut previous,
        Some(owner("长安城", false)),
        1_500,
    );

    // Assert
    assert!(preparation.active.is_none());
    assert_eq!(previous, Some(owner("长安城", false)));
}

#[test]
fn leaving_the_world_clears_the_bar() {
    // Arrange
    let mut preparation = bar("cast-7");
    let mut previous = Some(owner("杭州城", false));

    // Act
    retire(&mut preparation, &mut previous, None, 1_500);

    // Assert
    assert!(preparation.active.is_none());
    assert!(previous.is_none());
}

#[test]
fn a_bar_without_a_release_hides_when_its_source_delay_runs_out() {
    // Arrange
    let mut preparation = bar("cast-7");
    let mut previous = Some(owner("杭州城", false));

    // Act
    retire(
        &mut preparation,
        &mut previous,
        Some(owner("杭州城", false)),
        5_000,
    );

    // Assert
    assert!(preparation.active.is_none());
}

#[test]
fn a_running_bar_of_a_living_character_on_the_same_map_stays() {
    // Arrange
    let mut preparation = bar("cast-7");
    let mut previous = Some(owner("杭州城", false));

    // Act
    retire(
        &mut preparation,
        &mut previous,
        Some(owner("杭州城", false)),
        4_999,
    );

    // Assert
    assert_eq!(preparation.active.expect("running bar").cast_id, "cast-7");
}

/// Runs the bar of `cast-7` out (4 s) with no word from the server.
fn expired_without_release() -> crate::preparation_lifecycle::CastPreparation {
    let mut preparation = bar("cast-7");
    let mut previous = Some(owner("杭州城", false));
    retire(&mut preparation, &mut previous, Some(owner("杭州城", false)), 5_000);
    preparation
}

#[test]
fn a_cast_broken_off_in_silence_frees_the_hero_for_the_next_skill() {
    // Arrange
    let mut preparation = expired_without_release();

    // Act
    let waiting = preparation.actor_animation.frame(6_999, 8, 40);
    let given_up = preparation.actor_animation.frame(7_000, 8, 40);

    // Assert
    assert_eq!(waiting.expect("the release may be late").phase, "preparing-hold");
    assert!(given_up.is_none());
    assert!(!preparation.actor_animation.is_active());
}

#[test]
fn a_late_release_still_plays_its_tail() {
    // Arrange
    let mut preparation = expired_without_release();

    // Act
    preparation.actor_animation.release("cast-7", 6_990);
    let tail = preparation.actor_animation.frame(7_000, 8, 40);

    // Assert
    assert_eq!(tail.expect("release tail").phase, "release-tail");
}

#[test]
fn a_map_change_after_the_bar_ran_out_ends_the_held_pose() {
    // Arrange
    let mut preparation = expired_without_release();
    let mut previous = Some(owner("杭州城", false));

    // Act
    retire(&mut preparation, &mut previous, Some(owner("长安城", false)), 5_500);

    // Assert
    assert!(!preparation.actor_animation.is_active());
}
