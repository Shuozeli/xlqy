use xlqy_core::{reduce, ServerAction, UiEvent, UiModel};

#[test]
fn accepted_quick_skill_becomes_the_source_right_click_slot() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    let actions = reduce(&mut model, UiEvent::QuickSkill(6));

    // Assert
    assert_eq!(model.current_quick_skill, 6);
    assert_eq!(
        actions,
        vec![ServerAction::Act {
            verb: "quickskill".into(),
            arg: String::new(),
            idx: 6,
        }]
    );
}

#[test]
fn invalid_quick_skill_slot_does_not_replace_or_dispatch() {
    // Arrange
    let mut model = UiModel::default();
    model.current_quick_skill = 4;

    // Act
    let actions = reduce(&mut model, UiEvent::QuickSkill(10));

    // Assert
    assert_eq!(model.current_quick_skill, 4);
    assert!(actions.is_empty());
}

#[test]
fn left_click_with_an_empty_hand_picks_the_quick_skill_up() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    let actions = reduce(
        &mut model,
        UiEvent::QuickSkillSlotClicked {
            slot: 3,
            occupant: Some("dao/jian".into()),
        },
    );

    // Assert
    assert!(actions.is_empty());
    assert_eq!(model.picked_skill.as_deref(), Some("dao/jian"));
}

#[test]
fn left_click_with_a_held_skill_places_it_and_holds_the_displaced_one() {
    // Arrange
    let mut model = UiModel::default();
    model.picked_skill = Some("fa/huo".into());

    // Act
    let actions = reduce(
        &mut model,
        UiEvent::QuickSkillSlotClicked {
            slot: 3,
            occupant: Some("dao/jian".into()),
        },
    );

    // Assert
    assert_eq!(
        actions,
        vec![ServerAction::Act {
            verb: "assignskill".into(),
            arg: "fa/huo".into(),
            idx: 3,
        }]
    );
    assert_eq!(model.picked_skill.as_deref(), Some("dao/jian"));
}

#[test]
fn right_click_selects_the_current_skill_without_casting() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    let actions = reduce(&mut model, UiEvent::SelectQuickSkill(7));

    // Assert
    assert!(actions.is_empty());
    assert_eq!(model.current_quick_skill, 7);
}
