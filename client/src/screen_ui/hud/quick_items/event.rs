use crate::ui::{ItemRef, SlotRef, UiEvent};

/// Status.cpp ItemMouseDown: the left button picks up, places or swaps the
/// slot's item; the right button uses it.
pub(crate) fn click_event(index: u32, secondary: bool, occupant: Option<ItemRef>) -> UiEvent {
    if secondary {
        UiEvent::QuickItem(index)
    } else {
        UiEvent::SlotClicked {
            slot: SlotRef::QuickItem(index),
            occupant,
        }
    }
}

/// Status.cpp SkillMouseDown: the left button picks up, places or swaps the
/// slot's skill; the right button selects an occupied slot as current skill.
pub(crate) fn skill_click_event(
    index: u32,
    secondary: bool,
    occupant: Option<String>,
) -> Option<UiEvent> {
    if secondary {
        occupant.map(|_| UiEvent::SelectQuickSkill(index))
    } else {
        Some(UiEvent::QuickSkillSlotClicked {
            slot: index,
            occupant,
        })
    }
}
