pub(crate) mod assets;
mod glyph;
mod keys;
mod state;
mod table;
mod view;

#[cfg(test)]
mod ime_tests;
#[cfg(test)]
mod keys_tests;
#[cfg(test)]
mod table_tests;
#[cfg(test)]
mod tests;

use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
pub use keys::pages_with_keyboard;
pub use state::DialogueState;
use xlqy_testkit::UiRenderTree;

/// The union of the dialogue, choice-table and input panels (all centred).
const DIALOGUE_BOUNDS: (f32, f32, f32, f32) = (175.0, 170.0, 450.0, 249.0);

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    convo: &crate::ui::Convo,
    state: &mut DialogueState,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(DIALOGUE_BOUNDS);
    let mut frame = ScreenFrame::new(plane, interactive, events, trace);
    egui::Area::new("xlqy.screen.dialogue".into())
        .order(egui::Order::Tooltip)
        .fixed_pos(plane.origin)
        .show(context, |ui| {
            ui.set_min_size(plane.rect.size());
            view::draw(ui, &mut frame, convo, state);
        });
}
