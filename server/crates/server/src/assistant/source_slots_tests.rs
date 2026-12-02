use super::*;

#[test]
fn disabled_skills_and_empty_fixed_slots_do_not_execute() {
    // Arrange: the first skill is ready, but explicitly disabled; gaps are
    // valid only while disabled, and the sixth slot remains executable.
    let mut configured = source_config(6, 0);
    for slot in &mut configured.attack_skills[..5] {
        slot.disabled = true;
    }
    configured.attack_skills[1].quick_slot = None;
    let mut runtime = running(configured);
    let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
    let skills = [skill("attack-0", 100), skill("attack-5", 100)];
    // Act
    let intents = runtime.tick(1, &player(), &targets, &skills);
    // Assert
    assert!(
        matches!(intents.as_slice(), [Intent::UseSkill { skill_id, .. }] if skill_id == "attack-5")
    );
}

#[test]
fn enabled_empty_slot_is_rejected() {
    // Arrange
    let mut configured = source_config(6, 0);
    configured.attack_skills[5].quick_slot = None;
    // Act
    let result = configured.validate();
    // Assert
    assert_eq!(result, Err(ConfigError::InvalidQuickSlot));
}

#[test]
fn source_six_slot_config_is_saved_and_broadcast_without_truncation() {
    use xlqy3_shared::models::StoredAssistantSkillSlot;
    // Arrange
    let mut expected = stored_combat_config();
    let slots = |count, start| {
        (0..count)
            .map(|index| StoredAssistantSkillSlot {
                quick_slot: Some(start + index as u8),
                min_interval_ms: (index as u32 + 1) * 1_000,
                ..Default::default()
            })
            .collect()
    };
    expected.attack_skills = slots(6, 0);
    expected.support_skills = slots(4, 6);
    expected.attack_skills[1].disabled = true;
    expected.attack_skills[2].disabled = true;
    expected.attack_skills[2].quick_slot = None;
    expected.support_skills[3].disabled = true;
    let command = C2sMsg::AssistantUpdateConfig {
        client_request_id: 10,
        run_id: 0,
        expected_runtime_revision: 0,
        expected_config_revision: 0,
        config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
        config: expected.clone(),
    };
    let mut profile = AssistantProfile::default();
    let mut runtime = Runtime::default();
    let mut next_run = 0;
    // Act
    let result =
        handle_control_command(&command, &mut profile, &mut runtime, &mut next_run, 100).unwrap();
    // Assert: this proves in-memory save/broadcast, not durable storage or reconnect.
    assert_eq!(profile.config, expected);
    assert_eq!(profile.config_revision, 1);
    assert!(matches!(result.as_slice(), [
        S2cMsg::AssistantControlResult { kind: AssistantControlResultKind::Accepted, .. },
        S2cMsg::AssistantConfigChanged { validated_config, .. }
    ] if validated_config == &expected));
    let executable = Config::try_from(&profile.config).unwrap();
    assert_eq!(executable.attack_skills.len(), 6);
    assert_eq!(executable.support_skills.len(), 4);
    assert_eq!(executable.attack_skills[5].quick_slot, Some(5));
    assert_eq!(executable.attack_skills[5].min_interval_ms, 6_000);
}

fn source_config(attacks: usize, support: usize) -> Config {
    let mut value = config(vec![activity(ActivityKind::Combat)]);
    let prototype = value.attack_skills[0].clone();
    let slots = |count, start| {
        (0..count)
            .map(|index| SkillSlot {
                quick_slot: Some(start + index as u8),
                ..prototype.clone()
            })
            .collect()
    };
    value.attack_skills = slots(attacks, 0);
    value.support_skills = slots(support, 6);
    value
}

#[test]
fn source_six_attack_four_support_config_is_accepted() {
    // Arrange: Assistant.cpp AutoUseSkill loops 1..6; AutoSkill loops 1..4.
    let value = source_config(6, 4);
    // Act
    let result = value.validate();
    // Assert
    assert_eq!(result, Ok(()));
}

#[test]
fn source_slot_overflows_are_rejected() {
    for (attacks, support) in [(7, 4), (6, 5)] {
        // Arrange
        let value = source_config(attacks, support);
        // Act
        let result = value.validate();
        // Assert
        assert_eq!(result, Err(ConfigError::TooManySkillSlots));
    }
}

#[test]
fn source_fifth_and_sixth_attack_slots_reach_the_executor() {
    for index in [4, 5] {
        // Arrange: earlier slots have no usable skill; the last valid slot
        // must still reach the normal typed skill intent, not disappear.
        let mut runtime = running(source_config(6, 0));
        let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
        let id = format!("attack-{index}");
        let skills = [skill(&id, 100)];
        // Act
        let intents = runtime.tick(1, &player(), &targets, &skills);
        // Assert
        assert!(
            matches!(intents.as_slice(), [Intent::UseSkill { skill_id, .. }] if skill_id == &id)
        );
    }
}

fn player() -> PlayerObservation {
    let mut actor = super::player();
    actor.quick_skill_ids = std::array::from_fn(|i| {
        if i < 6 {
            format!("attack-{i}")
        } else {
            format!("support-{}", i - 6)
        }
    });
    actor
}
