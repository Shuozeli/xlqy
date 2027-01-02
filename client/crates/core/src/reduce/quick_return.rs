//! Putting a quick-bar item back into the bag.

use super::*;

/// If the player lifts an item from QuickItem and clicks a Bag cell occupied
/// by a non-quick item (e.g. equipment/material), redirect to the first free
/// bag slot so returning a QuickItem to the bag always succeeds smoothly.
pub(super) fn quick_item_to_free_slot(model: &UiModel, ev: UiEvent, world: &WorldSnapshot) -> UiEvent {
    match ev {
        UiEvent::SlotClicked {
            slot: SlotRef::Bag(target_slot),
            occupant: Some(ref target_item),
        } if model
            .carried
            .as_ref()
            .is_some_and(|c| matches!(c.source, SlotRef::QuickItem(_))) =>
        {
            let target_quick_ok = world
                .bag
                .iter()
                .find(|it| it.i == i64::from(target_slot))
                .and_then(|it| crate::item_catalogue::definition_by_id(&world.item_defs, &it.definition_id))
                .is_some_and(|def| {
                    matches!(
                        def.kind,
                        crate::ItemKind::Food
                            | crate::ItemKind::PetFood
                            | crate::ItemKind::Charm
                            | crate::ItemKind::Task
                            | crate::ItemKind::Obj
                    )
                });
            if !target_quick_ok {
                if let Some(free) = (0..crate::BAG_SLOT_COUNT)
                    .find(|i| !world.bag.iter().any(|it| it.i == i64::from(*i)))
                {
                    UiEvent::SlotClicked {
                        slot: SlotRef::Bag(free),
                        occupant: None,
                    }
                } else {
                    UiEvent::SlotClicked {
                        slot: SlotRef::Bag(target_slot),
                        occupant: Some(target_item.clone()),
                    }
                }
            } else {
                UiEvent::SlotClicked {
                    slot: SlotRef::Bag(target_slot),
                    occupant: Some(target_item.clone()),
                }
            }
        }
        other => other,
    }
}
