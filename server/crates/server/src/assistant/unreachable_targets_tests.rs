// Departure from `Assistant.cpp`: a target without a way to it is left alone
// after a few refused walks (see `unreachable_targets.rs`).
use super::*;
use crate::assistant::unreachable_targets::{LEFT_ALONE_MS, TRIES};

fn no_way(runtime: &mut Runtime, intent: &Intent, from: (u16, u16), now_ms: u64) {
    let Intent::NavigateToEntity { navigation_id, .. } = intent else {
        panic!("{intent:?}")
    };
    runtime.remember_unreachable(intent, from, now_ms);
    runtime.navigation_rejected(*navigation_id);
}

/// One decision a second; each walk to `id` is refused. Returns the seconds
/// at which the assistant wanted to go there.
fn refused_walks(
    runtime: &mut Runtime,
    seconds: std::ops::Range<u64>,
    actor: &PlayerObservation,
    targets: &[TargetObservation],
    id: &str,
) -> Vec<u64> {
    let mut asked = Vec::new();
    for second in seconds {
        let now_ms = second * 1_000;
        for intent in runtime.tick(now_ms, actor, targets, &[skill("fire", 100)]) {
            if matches!(&intent, Intent::NavigateToEntity { target_entity_id, .. } if target_entity_id == id)
            {
                asked.push(second);
                no_way(runtime, &intent, (actor.x, actor.y), now_ms);
            }
        }
    }
    asked
}

#[test]
fn a_drop_without_a_way_is_asked_for_a_few_times_and_again_a_minute_later() {
    // Arrange
    let mut runtime = running(config(vec![activity(ActivityKind::Pickup)]));
    let drop = target("drop", "铁矿石", TargetCapability::PickupItem, 1_300);
    let tries = u64::from(TRIES);

    // Act
    let asked = refused_walks(&mut runtime, 1..80, &player(), &[drop], "drop");

    // Assert
    let again = tries + LEFT_ALONE_MS / 1_000;
    let expected: Vec<_> = (1..=tries).chain(again..again + tries).collect();
    assert_eq!(asked, expected);
}

#[test]
fn a_monster_without_a_way_is_left_for_the_next_one() {
    // Arrange: both are too far for an attack.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let mut actor = player();
    actor.has_living_companions = true;
    let targets = [
        target("near", "强盗", TargetCapability::Enemy, 1_500),
        target("far", "强盗", TargetCapability::Enemy, 1_600),
    ];
    let tries = u64::from(TRIES);
    let asked = refused_walks(&mut runtime, 1..tries + 1, &actor, &targets, "near");

    // Act
    let gives_up = runtime.tick((tries + 1) * 1_000, &actor, &targets, &[]);
    let next = runtime.tick((tries + 2) * 1_000, &actor, &targets, &[]);

    // Assert: the pet is called back too, and nobody calls the monster dead
    // or hopeless for the rest of the run.
    assert_eq!(asked.len(), usize::from(TRIES));
    let Some(Intent::ReleaseCompanions { token }) = gives_up.last() else {
        panic!("{gives_up:?}")
    };
    assert!(runtime.accepts_companion_release(token));
    assert!(runtime.ignored_combat_targets.is_empty());
    assert!(
        matches!(next.last(), Some(Intent::NavigateToEntity { target_entity_id, .. }) if target_entity_id == "far"),
        "{next:?}"
    );
}

#[test]
fn refusals_at_different_places_do_not_add_up() {
    // Arrange: the player walks himself while the assistant is on.
    let mut runtime = running(config(vec![activity(ActivityKind::Pickup)]));
    let drop = target("drop", "铁矿石", TargetCapability::PickupItem, 1_300);
    let mut actor = player();
    let mut asked = 0;

    // Act
    for second in 1..=20 {
        actor.y = 1_000 + u16::try_from(second).unwrap();
        let targets = std::slice::from_ref(&drop);
        asked += refused_walks(&mut runtime, second..second + 1, &actor, targets, "drop").len();
    }

    // Assert
    assert_eq!(asked, 20);
}

#[test]
fn a_character_who_waits_for_his_skill_keeps_his_monster() {
    // Arrange: the monster is in range behind a wall, and the skill needs a
    // moment. There is no way to it, and none is needed.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let monster = target("enemy", "强盗", TargetCapability::Enemy, 1_300);
    let mut fire = skill("fire", 400);
    fire.ready = false;
    for second in 1..=20 {
        let now_ms = second * 1_000;
        let targets = std::slice::from_ref(&monster);
        for intent in runtime.tick(now_ms, &player(), targets, std::slice::from_ref(&fire)) {
            if matches!(intent, Intent::NavigateToEntity { .. }) {
                no_way(&mut runtime, &intent, (1_000, 1_000), now_ms);
            }
        }
    }
    fire.ready = true;

    // Act
    let intents = runtime.tick(21_000, &player(), &[monster], &[fire]);

    // Assert
    assert!(
        matches!(intents.last(), Some(Intent::UseSkill { target_entity_id, .. }) if target_entity_id == "enemy"),
        "{intents:?}"
    );
}

#[test]
fn a_monster_the_pet_hurts_is_not_left_alone() {
    // Arrange
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let mut actor = player();
    actor.has_living_companions = true;
    let mut monster = target("enemy", "强盗", TargetCapability::Enemy, 1_500);
    let mut asked = 0;

    // Act: the pet hits every third second.
    for second in 1..=30 {
        if second % 3 == 0 {
            monster.life -= 1;
            monster.team_damage += 1;
        }
        let targets = std::slice::from_ref(&monster);
        asked += refused_walks(&mut runtime, second..second + 1, &actor, targets, "enemy").len();
    }

    // Assert
    assert_eq!(asked, 30);
}
