use bevy_egui::egui;

/// Dialog.cpp `KmDialog::OnKeyDown`: while the source dialogue is visible,
/// Escape and Space both call `NextPage()` and consume the key (`Key = 0`), so
/// neither reaches the global Escape (exit menu) or Space (pick up) hotkeys.
/// A focused text editor owns the keyboard instead, as `KmUiEditBox` does.
pub(super) fn next_page_pressed(ui: &egui::Ui) -> bool {
    ui.ctx().memory(|memory| memory.focused().is_none())
        && ui.input(|input| {
            input.key_pressed(egui::Key::Space) || input.key_pressed(egui::Key::Escape)
        })
}
