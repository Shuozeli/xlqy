// Departure from `Assistant.cpp`: a monster whose life does not fall for some
// minutes is left alone for a while, and the player is told; so he is when
// his pet is dead (see `fruitless_fights.rs`).
use super::*;

fn wolf(id: &str, x: u16, life: i32, team_damage: i64) -> TargetObservation {
    TargetObservation {
        life,
        life_max: 1_000,
        team_damage,
        ..target(id, "野狼", TargetCapability::Enemy, x)
    }
}

/// One decision; the ordinary attack or a skill always comes to an end.
/// Returns the monster that the assistant is at.
fn decide(
    runtime: &mut Runtime,
    second: u64,
    actor: &PlayerObservation,
    targets: &[TargetObservation],
) -> Option<String> {
    let now_ms = second * 1_000;
    for intent in runtime.tick(now_ms, actor, targets, &[skill("fire", 600)]) {
        if let Intent::UseSkill { action_id, .. } = intent {
            runtime.action_resolved(action_id, true, true, now_ms);
        }
    }
    runtime.target.as_ref().map(|lease| lease.entity_id.clone())
}

/// The seconds at which the assistant is at the monster "near", whose life in
/// each second is given, and the seconds at which it said something.
fn fight(seconds: u64, life: impl Fn(u64) -> i32) -> (Vec<u64>, Vec<u64>) {
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let (mut near, mut said) = (Vec::new(), Vec::new());
    for second in 1..seconds {
        let targets = [
            wolf("near", 1_100, life(second), second as i64),
            wolf("far", 1_500, 1_000, 0),
        ];
        if decide(&mut runtime, second, &player(), &targets).as_deref() == Some("near") {
            near.push(second);
        }
        if !runtime.take_notices().is_empty() {
            said.push(second);
        }
    }
    (near, said)
}

/// Thirty seconds of blows, then a rest in which the monster heals. Every
/// round it comes a little lower than ever before.
fn healing_in_every_rest(second: u64) -> i32 {
    let (round, second) = ((second / 40) as i32, (second % 40) as i32);
    1_000 - second.min(30) * (100 + round) / 10
}

#[test]
fn a_monster_that_heals_in_every_rest_is_left_for_the_next_one() {
    // Arrange, Act
    let (near, said) = fight(600, healing_in_every_rest);

    // Assert
    let last = *near.last().unwrap();
    assert!((240..=400).contains(&last), "{last}");
    assert_eq!(said, [last + 1]);
}

#[test]
fn a_long_fight_that_goes_forward_is_fought_to_the_end() {
    // Arrange, Act: half an hour for one monster.
    let (near, said) = fight(1_800, |second| 1_000 - (second / 2) as i32);

    // Assert
    assert_eq!(near.len(), 1_799);
    assert!(said.is_empty(), "{said:?}");
}

#[test]
fn a_monster_that_healed_once_is_still_fought_to_the_end() {
    for healed in (160..=240).step_by(10) {
        // Arrange, Act: it is whole again at this second.
        let (near, said) = fight(1_000, |second| {
            if second < healed {
                1_000 - second as i32 * 4
            } else {
                1_000 - (second - healed) as i32
            }
        });

        // Assert
        assert_eq!(near.len(), 999, "{healed}");
        assert!(said.is_empty(), "{said:?}");
    }
}

#[test]
fn a_monster_that_dies_and_comes_back_is_a_new_fight() {
    // Arrange: each life lasts about ninety seconds, and every one has the same name.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let mut said = Vec::new();

    // Act
    for second in 1..1_800 {
        let mut near = wolf(
            "near",
            1_100,
            1_000 - (second % 100) as i32 * 11,
            second as i64,
        );
        near.source_dead = near.life <= 0;
        decide(&mut runtime, second, &player(), &[near]);
        said.extend(runtime.take_notices());
    }

    // Assert
    assert!(said.is_empty(), "{said:?}");
}

#[test]
fn a_monster_left_alone_is_fought_again_ten_minutes_later() {
    // Arrange, Act
    let (near, _) = fight(1_200, healing_in_every_rest);

    // Assert
    let pause = near.windows(2).map(|pair| pair[1] - pair[0]).max();
    assert!(pause.is_some_and(|pause| pause >= 600), "{pause:?}");
}

/// The seconds at which the player is told something, with no monster near.
fn told_about_the_pet(seconds: u64, dead: impl Fn(u64) -> bool) -> Vec<u64> {
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let mut told = Vec::new();
    for second in 1..seconds {
        let mut actor = player();
        actor.pet_is_dead = dead(second);
        decide(&mut runtime, second, &actor, &[]);
        for line in runtime.take_notices() {
            assert!(line.contains("宠物自动复活卷轴"), "{line}");
            told.push(second);
        }
    }
    told
}

#[test]
fn a_dead_pet_is_told_at_once_and_again_every_ten_minutes() {
    // Arrange, Act
    let told = told_about_the_pet(1_500, |second| second >= 5);

    // Assert
    assert_eq!(told, [5, 605, 1_205]);
}

#[test]
fn a_pet_that_dies_again_after_it_was_revived_is_told_again() {
    // Arrange, Act
    let told = told_about_the_pet(100, |second| (5..20).contains(&second) || second >= 50);

    // Assert
    assert_eq!(told, [5, 50]);
}

#[test]
fn a_living_pet_is_not_mentioned() {
    // Arrange, Act
    let told = told_about_the_pet(1_500, |_| false);

    // Assert
    assert!(told.is_empty());
}
