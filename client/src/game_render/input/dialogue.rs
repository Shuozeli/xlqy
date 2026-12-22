/// Dialog.cpp `KmDialog::OnKeyDown` runs from `m_UiList.OnKeyDown` before
/// the global KmGame switch and zeroes Space/Escape. The screen dialogue view
/// performs the page turn; the world keyboard only has to stand aside.
pub(super) fn owns_page_keys() -> bool {
    crate::FBS_WORLD
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|world| world.convo.as_ref())
        .is_some_and(|convo| crate::screen_ui::dialogue::pages_with_keyboard(convo.kind))
}

/// Any open NPC dialogue (including `ChoiceTable` and `Input`) consumes Escape
/// to cancel/advance the dialogue instead of popping the global Exit menu.
pub(super) fn owns_escape() -> bool {
    crate::FBS_WORLD
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|world| world.convo.is_some())
}
