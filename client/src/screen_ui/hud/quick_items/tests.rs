use super::{click_event, skill_click_event};
use crate::ui::{ItemRef, SlotRef, UiEvent};

#[test]
fn primary_click_while_holding_an_item_places_it_in_the_slot() {
    // Arrange
    let occupant = Some(ItemRef::default());

    // Act
    let event = click_event(3, false, occupant);

    // Assert
    assert!(matches!(
        event,
        UiEvent::SlotClicked {
            slot: SlotRef::QuickItem(3),
            occupant: Some(_)
        }
    ));
}

#[test]
fn empty_hand_primary_click_picks_the_quick_item_up() {
    // Arrange
    let occupant = Some(ItemRef::default());

    // Act
    let event = click_event(3, false, occupant);

    // Assert
    assert!(matches!(
        event,
        UiEvent::SlotClicked {
            slot: SlotRef::QuickItem(3),
            ..
        }
    ));
}

#[test]
fn secondary_click_uses_the_quick_item() {
    // Arrange
    let occupant = Some(ItemRef::default());

    // Act
    let event = click_event(3, true, occupant);

    // Assert
    assert!(matches!(event, UiEvent::QuickItem(3)));
}

#[test]
fn primary_click_on_a_quick_skill_picks_or_swaps_it() {
    // Arrange
    let occupant = Some("dao/jian".to_owned());

    // Act
    let event = skill_click_event(2, false, occupant);

    // Assert
    assert!(matches!(
        event,
        Some(UiEvent::QuickSkillSlotClicked {
            slot: 2,
            occupant: Some(_)
        })
    ));
}

#[test]
fn secondary_click_on_a_quick_skill_selects_it_without_casting() {
    // Arrange
    let occupant = Some("dao/jian".to_owned());

    // Act
    let event = skill_click_event(2, true, occupant);

    // Assert
    assert!(matches!(event, Some(UiEvent::SelectQuickSkill(2))));
}

#[test]
fn secondary_click_on_an_empty_quick_skill_does_nothing() {
    // Arrange / Act
    let event = skill_click_event(2, true, None);

    // Assert
    assert!(event.is_none());
}
