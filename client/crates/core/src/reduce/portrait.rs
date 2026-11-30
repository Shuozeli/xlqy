//! Reducer gates that need the UI clock or the shared message modal.

use crate::event::{ServerAction, UiEvent};
use crate::model::{Modal, ModalOwner, UiModel};
use crate::world::WorldSnapshot;

/// State.cpp:56-58, 67-69: OnButton6Click/OnButton7Click each keep a
/// `static KmTimer`, so each portrait arrow (`UiModel::portrait_click_ms`)
/// ignores clicks until 1000 ms after its last accepted one. A direct index (not one step) is ungated.
pub(super) fn click_passed(model: &mut UiModel, current: i64, ev: &UiEvent) -> bool {
    const PORTRAIT_CLICK_INTERVAL_MS: u64 = 1_000;
    let UiEvent::SetPortrait(index) = ev else {
        return true;
    };
    let button = if *index == (current + 1).rem_euclid(51) {
        0
    } else if *index == (current - 1).rem_euclid(51) {
        1
    } else {
        return true;
    };
    let now = model.clock_ms;
    let passed = model.portrait_click_ms[button]
        .is_none_or(|last| now.saturating_sub(last) >= PORTRAIT_CLICK_INTERVAL_MS);
    if passed {
        model.portrait_click_ms[button] = Some(now);
    }
    passed
}

/// Assistant item-page events; a KmShop::SaleItem refusal (Shop.cpp:218-227)
/// opens the shared message modal like `ShowMessage`.
pub(super) fn update_items(
    model: &mut UiModel,
    world: &WorldSnapshot,
    event: crate::assistant::items::ItemListEvent,
) -> Vec<ServerAction> {
    let out = crate::assistant::items::update_items(&mut model.assistant.items, world, event);
    if let Some(msg) = model.assistant.items.notice.take() {
        model.modal = Some(Modal::Notice {
            owner: ModalOwner::Shared,
            msg,
        });
    }
    out
}
