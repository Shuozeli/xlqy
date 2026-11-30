// Remake-only 自动捕捉 and the auxiliary self-cast guard. The original
// Assistant.cpp has no capture option (AutoAttack 526-605 / AutoUseSkill
// 1285-1308 only cast attack rows; AutoSkill 1312-1336 casts auxiliary rows
// at GpSpc->m_X/m_Y).
use super::*;

fn catch_skill() -> SkillObservation {
    let mut value = skill("catch", 100);
    value.offensive = true;
    value.requires_enemy_target = true;
    value
}

fn capturing_player(capturable: &[&str], bag_has_room: bool) -> PlayerObservation {
    let mut actor = player();
    actor.capture = capture::Observation {
        enabled: true,
        skill_id: Some("catch".into()),
        bag_has_room,
        capturable: capturable.iter().map(|id| (*id).to_owned()).collect(),
    };
    actor
}

fn enemy(id: &str) -> TargetObservation {
    target(id, "野兔", TargetCapability::Enemy, 1_010)
}

fn cast_skill(intents: &[Intent]) -> Option<(&str, &str)> {
    intents.iter().find_map(|intent| match intent {
        Intent::UseSkill {
            skill_id,
            target_entity_id,
            ..
        } => Some((skill_id.as_str(), target_entity_id.as_str())),
        _ => None,
    })
}

#[test]
fn plan_casts_catch_on_a_capturable_target() {
    // Arrange
    let actor = capturing_player(&["rabbit"], true);
    let skills = [skill("fire", 100), catch_skill()];

    // Act
    let plan = capture::plan(&actor, &enemy("rabbit"), &skills);

    // Assert
    assert_eq!(plan, capture::Plan::Cast(&skills[1]));
}

#[test]
fn plan_fights_when_capture_is_disabled() {
    // Arrange
    let mut actor = capturing_player(&["rabbit"], true);
    actor.capture.enabled = false;
    let skills = [catch_skill()];

    // Act
    let plan = capture::plan(&actor, &enemy("rabbit"), &skills);

    // Assert
    assert_eq!(plan, capture::Plan::Fight);
}

#[test]
fn plan_fights_a_target_the_catch_rules_reject() {
    // Arrange: e.g. above the player's level or not a pet item.
    let actor = capturing_player(&["other"], true);
    let skills = [catch_skill()];

    // Act
    let plan = capture::plan(&actor, &enemy("tiger"), &skills);

    // Assert
    assert_eq!(plan, capture::Plan::Fight);
}

#[test]
fn plan_fights_when_the_bag_has_no_room_for_the_pet() {
    // Arrange
    let actor = capturing_player(&["rabbit"], false);
    let skills = [catch_skill()];

    // Act
    let plan = capture::plan(&actor, &enemy("rabbit"), &skills);

    // Assert
    assert_eq!(plan, capture::Plan::Fight);
}

#[test]
fn plan_fights_when_the_catch_skill_is_not_learned() {
    // Arrange
    let mut actor = capturing_player(&["rabbit"], true);
    actor.capture.skill_id = None;
    let skills = [catch_skill()];

    // Act
    let plan = capture::plan(&actor, &enemy("rabbit"), &skills);

    // Assert
    assert_eq!(plan, capture::Plan::Fight);
}

#[test]
fn plan_waits_instead_of_attacking_while_catch_cools_down() {
    // Arrange
    let actor = capturing_player(&["rabbit"], true);
    let mut cooling = catch_skill();
    cooling.ready = false;

    // Act
    let plan = capture::plan(&actor, &enemy("rabbit"), std::slice::from_ref(&cooling));

    // Assert
    assert_eq!(plan, capture::Plan::Wait);
}

#[test]
fn combat_casts_catch_instead_of_the_attack_row_on_a_capturable_target() {
    // Arrange
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let actor = capturing_player(&["rabbit"], true);

    // Act
    let intents = runtime.tick(
        1,
        &actor,
        &[enemy("rabbit")],
        &[skill("fire", 100), catch_skill()],
    );

    // Assert
    assert_eq!(cast_skill(&intents), Some(("catch", "rabbit")));
}

#[test]
fn combat_attacks_a_capturable_target_when_the_bag_is_full() {
    // Arrange
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let actor = capturing_player(&["rabbit"], false);

    // Act
    let intents = runtime.tick(
        1,
        &actor,
        &[enemy("rabbit")],
        &[skill("fire", 100), catch_skill()],
    );

    // Assert
    assert_eq!(cast_skill(&intents), Some(("fire", "rabbit")));
}

#[test]
fn combat_attacks_a_target_too_strong_to_capture() {
    // Arrange: the observation leaves an over-level monster out.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let actor = capturing_player(&[], true);

    // Act
    let intents = runtime.tick(
        1,
        &actor,
        &[enemy("tiger")],
        &[skill("fire", 100), catch_skill()],
    );

    // Assert
    assert_eq!(cast_skill(&intents), Some(("fire", "tiger")));
}

#[test]
fn combat_does_not_attack_a_capturable_target_while_catch_cools_down() {
    // Arrange
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let actor = capturing_player(&["rabbit"], true);
    let mut cooling = catch_skill();
    cooling.ready = false;

    // Act
    let intents = runtime.tick(
        1,
        &actor,
        &[enemy("rabbit")],
        &[skill("fire", 100), cooling],
    );

    // Assert
    assert_eq!(cast_skill(&intents), None);
}

#[test]
fn auxiliary_row_never_self_casts_a_skill_that_needs_an_enemy() {
    // Arrange: the new-character F10 row (捕捉宠物) as an auxiliary slot.
    let mut configured = config(vec![]);
    let mut slot = configured.attack_skills.remove(0);
    slot.quick_slot = Some(9);
    configured.support_skills.push(slot);
    let mut runtime = running(configured);
    let mut actor = player();
    actor.quick_skill_ids[9] = "catch".into();

    // Act
    let intents = runtime.tick(1, &actor, &[], &[catch_skill()]);

    // Assert
    assert_eq!(cast_skill(&intents), None);
}

#[test]
fn auxiliary_row_still_self_casts_an_area_skill_without_an_enemy_requirement() {
    // Arrange: an offensive caster-area skill keeps the source behaviour.
    let mut configured = config(vec![]);
    let mut slot = configured.attack_skills.remove(0);
    slot.quick_slot = Some(9);
    configured.support_skills.push(slot);
    let mut runtime = running(configured);
    let mut actor = player();
    actor.quick_skill_ids[9] = "area".into();

    // Act
    let intents = runtime.tick(1, &actor, &[], &[skill("area", 100)]);

    // Assert
    assert_eq!(cast_skill(&intents), Some(("area", "player")));
}

fn companion_intent(intents: &[Intent]) -> Option<&Intent> {
    intents.iter().find(|intent| {
        matches!(
            intent,
            Intent::CoordinateCompanions { .. } | Intent::ReleaseCompanions { .. }
        )
    })
}

#[test]
fn companions_are_released_from_a_capture_target() {
    // Arrange
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let mut actor = capturing_player(&["rabbit"], true);
    actor.has_living_companions = true;

    // Act
    let intents = runtime.tick(
        1,
        &actor,
        &[enemy("rabbit")],
        &[skill("fire", 100), catch_skill()],
    );

    // Assert
    let Some(Intent::ReleaseCompanions { token }) = companion_intent(&intents) else {
        panic!("expected a companion release, got {intents:?}");
    };
    assert_eq!(token.target_entity_id, "rabbit");
    assert!(runtime.accepts_companion_release(token));
}

#[test]
fn companions_attack_a_target_that_is_no_longer_capturable() {
    // Arrange: the same target after the bag filled up.
    let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
    let mut actor = capturing_player(&["rabbit"], false);
    actor.has_living_companions = true;

    // Act
    let intents = runtime.tick(
        1,
        &actor,
        &[enemy("rabbit")],
        &[skill("fire", 100), catch_skill()],
    );

    // Assert
    let Some(Intent::CoordinateCompanions { token }) = companion_intent(&intents) else {
        panic!("expected companion coordination, got {intents:?}");
    };
    assert_eq!(token.target_entity_id, "rabbit");
    assert!(runtime.capture_hold_target.is_none());
}
