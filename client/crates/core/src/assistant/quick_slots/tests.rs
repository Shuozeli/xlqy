use super::*;
use crate::{assistant::AssistantSkillLoadoutObservation, SkillEntry};

fn skill(id: &str) -> SkillEntry {
    SkillEntry {
        skill_id: id.into(),
        name: format!("name-{id}"),
        level: 1,
        cooldown: 0,
        exp: 0,
    }
}

#[test]
fn quick_slot_indices_are_exactly_zero_through_nine() {
    // Arrange
    let indices = 0..=u8::MAX;
    // Act
    let slots: Vec<_> = indices.filter_map(AssistantQuickSlot::from_index).collect();
    // Assert
    assert_eq!(slots, AssistantQuickSlot::ALL);
    for (index, slot) in slots.iter().enumerate() {
        assert_eq!(slot.index(), index);
        assert_eq!(slot.label(), format!("F{}", index + 1));
    }
}

#[test]
fn empty_loadout_still_offers_all_ten_source_keys() {
    // Arrange
    let loadout = AssistantSkillLoadoutObservation::default();
    // Act
    let choices = loadout.assistant_quick_choices();
    // Assert
    assert_eq!(
        choices.map(|choice| (choice.slot.index(), choice.skill.is_none())),
        std::array::from_fn(|index| (index, true))
    );
}

#[test]
fn source_defaults_are_six_attack_and_four_support_key_references() {
    // Arrange
    let expected_keys = ["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10"];
    // Act
    let attack = AssistantQuickSkillRule::source_attack_defaults();
    let support = AssistantQuickSkillRule::source_support_defaults();
    // Assert
    assert_eq!(attack.len(), 6);
    assert_eq!(support.len(), 4);
    for (index, rule) in attack.iter().chain(support.iter()).enumerate() {
        assert!(rule.enabled);
        assert_eq!(rule.quick_slot.label(), expected_keys[index]);
        assert_eq!(rule.interval_seconds, if index < 6 { 3 } else { 30 });
    }
}

#[test]
fn key_reference_resolves_the_current_binding_not_an_earlier_skill_id() {
    // Arrange
    let slot = AssistantQuickSlot::ALL[0];
    let mut loadout = AssistantSkillLoadoutObservation {
        skills: vec![skill("first"), skill("replacement")],
        ..Default::default()
    };
    loadout.quick_skill_ids[0] = "first".into();
    assert_eq!(
        loadout.resolve_assistant_quick_slot(slot).unwrap().skill_id,
        "first"
    );
    // Act
    loadout.quick_skill_ids[0] = "replacement".into();
    // Assert
    assert_eq!(
        loadout.resolve_assistant_quick_slot(slot).unwrap().skill_id,
        "replacement"
    );
}

#[test]
fn removing_a_binding_cannot_reuse_the_previous_skill() {
    // Arrange
    let slot = AssistantQuickSlot::ALL[9];
    let mut loadout = AssistantSkillLoadoutObservation {
        skills: vec![skill("old")],
        ..Default::default()
    };
    loadout.quick_skill_ids[9] = "old".into();
    // Act
    loadout.quick_skill_ids[9].clear();
    // Assert
    assert_eq!(loadout.resolve_assistant_quick_slot(slot), None);
}

#[test]
fn a_quick_binding_missing_from_learned_skills_is_not_resolved() {
    // Arrange
    let mut loadout = AssistantSkillLoadoutObservation {
        skills: vec![skill("other")],
        ..Default::default()
    };
    loadout.quick_skill_ids[0] = "missing".into();
    // Act
    let result = loadout.resolve_assistant_quick_slot(AssistantQuickSlot::ALL[0]);
    // Assert
    assert_eq!(result, None);
}

#[test]
fn two_keys_can_reference_the_same_skill_without_collapsing_slots() {
    // Arrange
    let mut loadout = AssistantSkillLoadoutObservation {
        skills: vec![skill("same")],
        ..Default::default()
    };
    loadout.quick_skill_ids[0] = "same".into();
    loadout.quick_skill_ids[9] = "same".into();
    // Act
    let choices = loadout.assistant_quick_choices();
    // Assert
    assert_eq!(choices[0].skill, choices[9].skill);
    assert!(choices[0].skill.is_some());
    assert_ne!(choices[0].slot, choices[9].slot);
    assert!(choices[1..9].iter().all(|choice| choice.skill.is_none()));
}

#[test]
fn resolving_identity_does_not_skip_normal_cast_validation() {
    // Arrange
    let mut learned = skill("cooling-down");
    learned.cooldown = 99;
    learned.level = 0;
    let mut loadout = AssistantSkillLoadoutObservation {
        skills: vec![learned.clone()],
        ..Default::default()
    };
    loadout.quick_skill_ids[0] = learned.skill_id.clone();
    // Act
    let result = loadout.resolve_assistant_quick_slot(AssistantQuickSlot::ALL[0]);
    // Assert
    assert_eq!(result, Some(&learned)); // Resolution is not permission to cast.
}
