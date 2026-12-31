use bevy::prelude::*;

use crate::{game_ui::root::logical_scale, screen_ui::ScreenInputCapture, ui, Actions, Walker};

mod chat_keys;
mod companions;
mod dialogue;
mod hotkeys;
mod pickup;
mod pointer;
mod right_click;
mod skill_cursor;
#[cfg(test)]
mod source_key_tests;
#[cfg(test)]
mod tests;
mod touch;
use hotkeys::{intents as hotkey_intents, HotkeyIntent};
#[cfg(test)]
pub(crate) use pointer::{follow_centre, FollowGate};
pub use pointer::{follow_held_pointer, world_pointer, HeldRun};
pub use skill_cursor::skill_cursor;
pub use touch::FingerPlugin;

#[derive(Resource, Default, Clone, Debug, PartialEq, Eq)]
pub struct VendingSignHover {
    pub entity_id: Option<String>,
}

pub fn vending_sign_hover(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    screen_capture: Res<ScreenInputCapture>,
    model: Res<ui::UiRes>,
    walker: Res<Walker>,
    mut hover: ResMut<VendingSignHover>,
) {
    hover.entity_id = None;
    if !model.0.system_options[ui::SystemOption::StallAdvertisement.index()] {
        return;
    }
    let Ok(window) = windows.single() else { return };
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    if screen_capture.contains_point(cursor.x, cursor.y) {
        return;
    }
    let scale = logical_scale(window.width(), window.height());
    let screen = Vec2::new(
        cursor.x - window.width() * 0.5,
        cursor.y - window.height() * 0.5,
    );
    let Some(offset) = walker.view.screen_offset_to_world(scale, screen) else {
        return;
    };
    let target = walker.display_camera() + offset;
    // Read the shared snapshot in place: only sale-flagged players are
    // needed, so never clone the whole world under the lock every frame.
    let world = crate::FBS_WORLD.lock().unwrap();
    let Some(world) = world.as_ref() else {
        return;
    };
    hover.entity_id = world
        .entities
        .iter()
        .filter(|entity| entity.kind == "player" && entity.on_sale)
        .find(|entity| {
            super::actors::vending_sign_world_rect(
                Vec2::new(entity.x as f32, entity.y as f32),
                entity.sprite.as_ref(),
                entity.direction,
                Some("打坐"),
                super::actors::vending_sign_has_badge(
                    &entity.guild_name,
                    &entity.school,
                    &entity.active_title,
                ),
            )
            .contains(target)
        })
        .map(|entity| entity.id.clone());
}

/// Whether gameplay keys act: only in the game world (the session keeps it
/// current every frame). On the login, character list and character
/// creation screens they would send in-world commands the server does not
/// take there (and J would leave the 日志 request pending); those screens'
/// own keys are egui's.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GameplayKeys(pub bool);

/// The window that Escape closes before it means the exit or the target.
fn closed_by_escape(model: &ui::UiModel) -> Option<ui::WindowId> {
    let chat = model.is_open(ui::WindowId::Chat) && model.locked_target_id.is_none();
    let storage = model.is_open(ui::WindowId::Storage).then_some(ui::WindowId::Storage);
    storage.or(chat.then_some(ui::WindowId::Chat))
}

pub fn keyboard_actions(
    keys: Res<ButtonInput<KeyCode>>,
    screen_capture: Res<ScreenInputCapture>,
    mut actions: ResMut<Actions>,
    mut model: ResMut<ui::UiRes>,
    mut walker: ResMut<Walker>,
    mut held_run: Option<ResMut<HeldRun>>,
    gameplay: Option<Res<GameplayKeys>>,
    mut screen_ui: Option<ResMut<crate::screen_ui::root::ScreenUiRuntime>>,
) {
    if gameplay.is_some_and(|keys| !keys.0) {
        return;
    }
    // KmInputBox::OnKeyDown owns Return and Escape while the box is up
    // (InputBox.cpp:56-76): Escape cancels it even though its focused editor
    // captures the keyboard, and Return/Tab never reach the chat editors.
    // The box is modal (`ShowModal`), so it owns Escape before the 挂机助手
    // tool window: with the assistant open, Escape used to close the
    // assistant and leave a shop purchase prompt up.
    if model.0.modal.is_some() {
        if keys.just_pressed(KeyCode::Escape) {
            crate::apply_ui_event(&mut model.0, ui::UiEvent::ModalCancel, &mut actions);
            return;
        }
        if keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Tab]) {
            return;
        }
    }
    // The first Escape ends the writing in the chat popup, the next one is for
    // the windows.
    if keys.just_pressed(KeyCode::Escape) && model.0.chat_focus == ui::ChatFocus::Popup {
        let event = ui::UiEvent::ChatFocus(ui::ChatFocus::None);
        crate::apply_ui_event(&mut model.0, event, &mut actions);
        return;
    }
    // Escape closes the topmost open XLQY 3.0 modal sheet/context menu before
    // native ShowExit, even if an egui widget inside the sheet holds focus.
    if keys.just_pressed(KeyCode::Escape)
        && model.0.carried.is_none()
        && model.0.picked_skill.is_none()
        && !dialogue::owns_escape()
        && screen_ui
            .as_deref_mut()
            .is_some_and(|rt| rt.v3_hud.close_topmost_modal())
    {
        return;
    }
    if let Some(event) = hotkeys::assistant_cancel(&keys, model.0.is_open(ui::WindowId::Assistant))
    {
        crate::apply_ui_event(&mut model.0, event, &mut actions);
        return;
    }
    // Source Tab alternates the two HUD chat editors. Egui consumes Tab for
    // its own focus traversal, so this raw-key boundary is the only symmetric
    // owner of Draft -> Target and Target -> Draft. It intentionally precedes
    // the general keyboard-capture gate while remaining scoped to typed chat
    // focus; every other focused editor still suppresses global hotkeys.
    if keys.just_pressed(KeyCode::Tab) {
        let next = match model.0.chat_focus {
            ui::ChatFocus::Draft => Some(ui::ChatFocus::Target),
            ui::ChatFocus::Target => Some(ui::ChatFocus::Draft),
            ui::ChatFocus::None | ui::ChatFocus::Popup => None,
        };
        if let Some(next) = next {
            crate::apply_ui_event(&mut model.0, ui::UiEvent::ChatFocus(next), &mut actions);
            return;
        }
    }
    // Enter follows the original three-state HUD contract. Keep it beside Tab
    // at the raw-key boundary: focused egui editors consume Enter before the
    // screen renderer can reliably distinguish open, return-to-draft, and
    // submit. A different focused editor still owns Enter when chat is idle.
    if keys.just_pressed(KeyCode::Enter) {
        match model.0.chat_focus {
            ui::ChatFocus::Draft | ui::ChatFocus::Popup => {
                let submit = ui::UiEvent::ChatSubmit(model.0.chat_draft.clone());
                // 单行聊天 is about the line on the bottom bar; the popup goes on writing.
                let ends = model.0.chat_focus == ui::ChatFocus::Draft && model.0.system_options[ui::SystemOption::SingleLineChat.index()];
                let leave = ends.then_some(ui::UiEvent::ChatFocus(ui::ChatFocus::None));
                for event in std::iter::once(submit).chain(leave) {
                    crate::apply_ui_event(&mut model.0, event, &mut actions);
                }
                return;
            }
            ui::ChatFocus::Target => {
                crate::apply_ui_event(
                    &mut model.0,
                    ui::UiEvent::ChatFocus(ui::ChatFocus::Draft),
                    &mut actions,
                );
                return;
            }
            ui::ChatFocus::None if !screen_capture.keyboard => {
                crate::apply_ui_event(
                    &mut model.0,
                    ui::UiEvent::ChatFocus(ui::ChatFocus::Draft),
                    &mut actions,
                );
                return;
            }
            ui::ChatFocus::None => {}
        }
    }
    if let Some(event) = chat_keys::history_recall(&keys, model.0.chat_focus) {
        crate::apply_ui_event(&mut model.0, event, &mut actions);
        return;
    }
    // KmUiEditBox::OnKeyDown (blade2 KmUiEditBox.cpp:223) never consumes
    // VK_ESCAPE, so Escape still reaches KmGame::ShowExit while a HUD chat
    // editor has focus. Every other key stays with the focused editor.
    let chat_escape = model.0.chat_focus != ui::ChatFocus::None;
    let intents = hotkey_intents(&keys).into_iter().filter(|intent| {
        !screen_capture.keyboard || (chat_escape && *intent == HotkeyIntent::Escape)
    });
    for intent in intents.collect::<Vec<_>>() {
        match intent {
            HotkeyIntent::QuickItem(index) => {
                crate::apply_ui_event(&mut model.0, ui::UiEvent::QuickItem(index), &mut actions)
            }
            HotkeyIntent::QuickSkill(index) => {
                crate::apply_ui_event(&mut model.0, ui::UiEvent::QuickSkill(index), &mut actions)
            }
            HotkeyIntent::ToggleWindow(window) => crate::apply_ui_event(
                &mut model.0,
                ui::UiEvent::ToggleWindow(window),
                &mut actions,
            ),
            HotkeyIntent::OpenWindow(window) => {
                crate::apply_ui_event(&mut model.0, ui::UiEvent::OpenWindow(window), &mut actions)
            }
            HotkeyIntent::TogglePopup(popup) => crate::apply_ui_event(
                &mut model.0,
                ui::UiEvent::ToggleHudPopup(popup),
                &mut actions,
            ),
            HotkeyIntent::ToggleOption(option) => crate::apply_ui_event(
                &mut model.0,
                ui::UiEvent::ToggleSystemOption(option),
                &mut actions,
            ),
            HotkeyIntent::ChatChannel(channel) => crate::apply_ui_event(
                &mut model.0,
                ui::UiEvent::ChatChannel(channel),
                &mut actions,
            ),
            HotkeyIntent::ChatSystemChannel => {
                crate::apply_ui_event(&mut model.0, ui::UiEvent::ChatSystemChannel, &mut actions)
            }
            HotkeyIntent::Mount => {
                crate::apply_ui_event(&mut model.0, ui::UiEvent::Mount, &mut actions)
            }
            HotkeyIntent::Rest => {
                crate::apply_ui_event(&mut model.0, ui::UiEvent::Rest, &mut actions)
            }
            // An open KmDialog consumes Space/Escape before the global switch;
            // any open NPC dialogue (including ChoiceTable/Input) consumes Escape.
            HotkeyIntent::PickUpGround
                if model.0.modal.is_none() && dialogue::owns_page_keys() => {}
            HotkeyIntent::Escape
                if model.0.modal.is_none() && dialogue::owns_escape() => {}
            HotkeyIntent::PickUpGround => pickup::pick_up_ground(&walker, &mut actions),
            HotkeyIntent::OpenCashShop => {
                crate::apply_ui_event(&mut model.0, ui::UiEvent::OpenCashShopMenu, &mut actions)
            }
            HotkeyIntent::Escape if model.0.modal.is_some() => {
                crate::apply_ui_event(&mut model.0, ui::UiEvent::ModalCancel, &mut actions)
            }
            HotkeyIntent::Escape if model.0.carried.is_some() => {
                crate::apply_ui_event(&mut model.0, ui::UiEvent::CancelCarry, &mut actions)
            }
            HotkeyIntent::Escape if model.0.picked_skill.is_some() => {
                crate::apply_ui_event(&mut model.0, ui::UiEvent::DropPickedSkill, &mut actions)
            }
            HotkeyIntent::Escape => {
                if let Some(window) = closed_by_escape(&model.0) {
                    crate::apply_ui_event(&mut model.0, ui::UiEvent::CloseWindow(window), &mut actions);
                    continue;
                }
                // Source ShowExit: a target clears only while standing.
                let standing = !walker.moving
                    && walker.target.is_none()
                    && walker.jump.is_none()
                    && walker.server_motion.is_none();
                let had_target = model.0.locked_target_id.is_some();
                let show_exit = xlqy_core::pk_mode::PkUiEvent::ShowExit { standing };
                crate::apply_ui_event(&mut model.0, ui::UiEvent::Pk(show_exit), &mut actions);
                if had_target && model.0.locked_target_id.is_none() {
                    walker.pending = None;
                }
            }
            HotkeyIntent::ToggleAlwaysRun => {
                // Source X also clears the attack/interaction target.
                walker.pending = None;
                if let Some(held_run) = held_run.as_mut() {
                    held_run.toggle_always_run();
                }
            }
            HotkeyIntent::ToggleAssistantRunning => {
                crate::apply_ui_event(&mut model.0, ui::UiEvent::Autoplay, &mut actions)
            }
            HotkeyIntent::ResizeMinimap(delta) => crate::apply_ui_event(
                &mut model.0,
                ui::UiEvent::ResizeMinimap(delta),
                &mut actions,
            ),
        }
    }
}
