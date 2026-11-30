//! The level-up MessageTip (`KmGame::RecvSpcLevel` → `ShowTip`).
//!
//! The source client has one global `KmMessageTip`; a server-owned prompt
//! already occupying it keeps priority here. Either button closes the tip.

mod model;
#[cfg(test)]
mod tests;

use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::root::SourcePlane;

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    server_prompt_visible: bool,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    let tip = crate::runtime::inbox::LEVEL_UP_TIP.lock().unwrap().clone();
    let Some(message) = model::visible_message(&tip, server_prompt_visible) else {
        return;
    };
    let clicks =
        super::guild::show_message_tip(context, plane, &message, interactive_rects, events, trace);
    if model::closes(clicks) {
        crate::runtime::inbox::LEVEL_UP_TIP
            .lock()
            .unwrap()
            .dismiss();
    }
}
