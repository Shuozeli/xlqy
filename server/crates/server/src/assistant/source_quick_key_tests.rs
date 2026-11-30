use super::*;

#[test]
fn a_running_assistant_follows_rebinding_without_config_update() {
    // Arrange
    let configured = config(vec![activity(ActivityKind::Combat)]);
    let mut runtime = running(configured.clone());
    let mut actor = player();
    let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
    let skills = [skill("fire", 100), skill("ice", 100)];
    let first = runtime.tick(1, &actor, &targets, &skills);
    assert!(matches!(first.as_slice(), [Intent::UseSkill { skill_id, .. }] if skill_id == "fire"));
    runtime.action_resolved(runtime.pending_action_id.unwrap(), true, true, 1);
    // Act
    actor.quick_skill_ids[0] = "ice".into();
    let second = runtime.tick(1_001, &actor, &targets, &skills);
    // Assert
    assert_eq!(runtime.config.as_ref(), Some(&configured));
    assert!(matches!(second.as_slice(), [Intent::UseSkill { skill_id, .. }] if skill_id == "ice"));
}

#[test]
fn clearing_or_staling_the_key_never_reuses_an_old_skill() {
    for binding in ["", "not-learned"] {
        // Arrange
        let mut runtime = running(config(vec![activity(ActivityKind::Combat)]));
        let mut actor = player();
        let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
        let skills = [skill("fire", 100)];
        // Act
        actor.quick_skill_ids[0] = binding.into();
        let intents = runtime.tick(1, &actor, &targets, &skills);
        // Assert
        assert!(!intents
            .iter()
            .any(|intent| matches!(intent, Intent::UseSkill { .. })));
        assert!(!runtime
            .slot_timers
            .ready(TimerIndex::for_slot(false, 0), 1_000));
    }
}

#[test]
fn neither_group_filters_keys_by_offensive_classification() {
    for support in [false, true] {
        // Arrange
        let mut configured = config(vec![activity(ActivityKind::Combat)]);
        if support {
            configured.support_skills = std::mem::take(&mut configured.attack_skills);
        }
        let mut runtime = running(configured);
        let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
        let mut bound = skill("fire", 100);
        bound.offensive = support; // opposite of the removed catalogue filter
                                   // Act
        let intents = runtime.tick(1, &player(), &targets, &[bound]);
        // Assert: normal cast adapter still validates the requested target.
        assert!(
            matches!(intents.as_slice(), [Intent::UseSkill { target_entity_id, .. }]
            if target_entity_id == if support { "player" } else { "enemy" })
        );
    }
}

#[test]
fn legacy_id_cannot_be_started_even_with_a_valid_quick_key() {
    use xlqy3_shared::models::StoredAssistantSkillSlot;
    for quick_slot in [None, Some(0)] {
        // Arrange
        let mut stored = stored_combat_config();
        stored.attack_skills.push(StoredAssistantSkillSlot {
            quick_slot,
            skill_id: "old-fixed-skill".into(),
            ..Default::default()
        });
        // Act
        let result = Config::try_from(&stored);
        // Assert
        assert_eq!(result, Err(ConfigError::LegacySkillBinding));
    }
}

#[test]
fn out_of_range_quick_key_is_rejected_even_in_a_disabled_slot() {
    for index in 10..=u8::MAX {
        // Arrange
        let mut configured = config(vec![activity(ActivityKind::Combat)]);
        configured.attack_skills[0].disabled = true;
        configured.attack_skills[0].quick_slot = Some(index);
        // Act
        let result = configured.validate();
        // Assert
        assert_eq!(result, Err(ConfigError::InvalidQuickSlot));
    }
}
