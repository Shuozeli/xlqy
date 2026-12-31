use bevy_egui::egui;
use xlqy_core::ItemTooltip;

use crate::screen_ui::frame::ScreenFrame;

/// The original item hint, shared by every window that shows item slots.
///
/// Each original window runs the identical `OnMouseMove` rule — `Equip.cpp:328`,
/// `Shop.cpp:172`, `BuyItem.cpp:125`, `ItemShop.cpp:146`, `Store.cpp:122`,
/// `SeeItem.cpp:76`, `Trade.cpp:196`, `SaleItem.cpp:227`, `Combined.cpp:149`:
///
/// ```cpp
/// index = m_ItemList.GetItemIndex(X, Y);
/// if (index < 0) m_HintItem = NULL;
/// else           m_HintItem = m_ItemList.GetItem(X, Y);
/// ```
///
/// and then paints it *last*, in `Draw`: `if (m_HintItem) m_HintItem->DrawHint(...)`.
/// Only the hit-tested list differs between windows, which is why this lives in
/// one place: a window that paints item slots without it silently loses the
/// hover hint, the defect this type exists to make impossible to repeat.
///
/// Painting after every slot is part of the contract, not a detail. egui draws
/// in call order, so a hint emitted inside the slot loop would be overdrawn by
/// the slots after it.
#[derive(Default)]
pub(crate) struct ItemHint {
    hint: Option<((f32, f32, f32, f32), ItemTooltip)>,
}

impl ItemHint {
    /// One slot's contribution to `OnMouseMove`. `source` is the slot rectangle
    /// in 800x600 source space; `tooltip` is evaluated only when hovered, so a
    /// caller may pass a closure that looks the item up.
    pub(crate) fn observe(
        &mut self,
        hovered: bool,
        source: (f32, f32, f32, f32),
        tooltip: impl FnOnce() -> Option<ItemTooltip>,
    ) {
        if !hovered {
            return;
        }
        // A later hovered slot wins, matching the source order of the
        // `GetItemIndex` checks: the last list that reports a hit assigns
        // `m_HintItem`. Slots never overlap, so at most one can be hovered.
        if let Some(tooltip) = tooltip() {
            self.hint = Some((source, tooltip));
        }
    }

    /// `Draw`'s trailing `if (m_HintItem) m_HintItem->DrawHint(m_X, m_Y)`.
    pub(crate) fn paint(
        self,
        ui: &egui::Ui,
        frame: &mut ScreenFrame<'_>,
        domain: &str,
        parent: &str,
    ) {
        if let Some((anchor, tooltip)) = self.hint {
            super::paint_item_tooltip(ui, frame, anchor, &tooltip, domain, parent);
        }
    }
}

/// Occlusion-aware rectangle hover test for slots that do not allocate a
/// clicking widget (e.g. `.interactable(false)` `UserData` inspect slots or
/// painted hover highlights).
pub(crate) fn item_rect_hovered(ui: &egui::Ui, rect: egui::Rect) -> bool {
    // Extract hover_pos first so the egui Context input lock is released
    // before `pointer_covered_above` reads `ui.ctx().memory(...)`.
    let Some(position) = ui.input(|input| input.pointer.hover_pos()) else {
        return false;
    };
    rect.contains(position) && !crate::screen_ui::window_stack::pointer_covered_above(ui, position)
}

/// The unified occlusion-aware hover test. `Response::hovered` alone misses a
/// pointer that entered the rectangle without a fresh interaction this frame,
/// while a bare `hover_pos()` check ignores higher covering windows; both
/// branches are guarded by `window_stack::pointer_covered_above`.
pub(crate) fn item_hovered(ui: &egui::Ui, response: &egui::Response, rect: egui::Rect) -> bool {
    if item_rect_hovered(ui, rect) {
        return true;
    }
    if !response.hovered() {
        return false;
    }
    let position = response
        .hover_pos()
        .or_else(|| ui.input(|input| input.pointer.hover_pos()));
    position.is_none_or(|pos| !crate::screen_ui::window_stack::pointer_covered_above(ui, pos))
}
