mod assets;
mod character_animation;
mod character_create;
mod character_select;
mod delete_prompt;
mod frame;
mod login;
mod login_fields;
mod play_mode;
#[cfg(test)]
mod play_mode_tests;
mod register_form;
#[cfg(test)]
mod register_form_tests;
mod wait;

use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

use super::root::SourcePlane;

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    state: &xlqy_app::SessionState,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<xlqy_app::SessionEvent>,
    trace: &mut UiRenderTree,
) {
    match state.screen {
        xlqy_app::SessionScreen::Login | xlqy_app::SessionScreen::Connecting => {
            login::draw(context, plane, state, interactive_rects, events, trace)
        }
        xlqy_app::SessionScreen::EnteringGame if state.auto_login => {
            login::draw(context, plane, state, interactive_rects, events, trace)
        }
        xlqy_app::SessionScreen::CharacterSelect => {
            character_select::draw(context, plane, state, interactive_rects, events, trace)
        }
        xlqy_app::SessionScreen::CharacterCreate => {
            character_create::draw(context, plane, state, interactive_rects, events, trace)
        }
        xlqy_app::SessionScreen::EnteringGame => {
            wait::draw(context, plane, state, interactive_rects, events, trace)
        }
        xlqy_app::SessionScreen::Game => {}
    }
}
