mod assets;
mod layout;
pub(crate) mod message_box;
#[cfg(test)]
mod message_box_tests;
mod message_tip;
mod modal;
#[cfg(test)]
mod modal_tests;
#[cfg(test)]
mod presence_tests;
pub mod model;
pub(crate) mod see_group;
#[cfg(test)]
mod see_group_tests;
mod view;
mod widgets;

pub use message_tip::show as show_message_tip;
use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    guild: Option<&crate::ui::GuildView>,
    prompt: Option<&crate::ui::ServerPromptView>,
    modal_view: Option<&crate::ui::ModalView>,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    if guild.is_none() && prompt.is_none() && modal_view.is_none() {
        return;
    }
    // 界面缩放 (design doc decision 37): the guild window, the 留言 tip and
    // the modal boxes each place themselves.
    let mut frame = ScreenFrame::new(plane.place_window(layout::WINDOW), interactive_rects, events, trace);
    if let Some(data) = guild {
        let window_rect = frame.rect(
            layout::WINDOW.0,
            layout::WINDOW.1,
            layout::WINDOW.2,
            layout::WINDOW.3,
        );
        egui::Area::new("xlqy.screen.guild.window".into())
            .order(egui::Order::Foreground)
            .interactable(false)
            .fixed_pos(window_rect.min)
            .show(context, |ui| {
                ui.set_min_size(window_rect.size());
                ui.set_max_size(window_rect.size());
                view::draw(ui, &mut frame, data);
            });
    }
    if let Some(prompt) = prompt {
        frame.plane = plane.place_window(layout::MESSAGE_TIP);
        let rect = frame.rect(
            layout::MESSAGE_TIP.0,
            layout::MESSAGE_TIP.1,
            layout::MESSAGE_TIP.2,
            layout::MESSAGE_TIP.3,
        );
        egui::Area::new("xlqy.screen.guild.prompt".into())
            .order(egui::Order::Tooltip)
            .interactable(true)
            .fixed_pos(rect.min)
            .show(context, |ui| {
                ui.set_min_size(rect.size());
                ui.set_max_size(rect.size());
                message_tip::draw(ui, &mut frame, prompt);
            });
    }
    // ShowMessage confirms/notices use KmMessageBox; only prompts that take
    // text or a number use the smaller KmInputBox.
    if let Some(crate::ui::ModalView::Confirm { msg, .. }) = modal_view {
        let source = message_box::panel_rect(msg);
        frame.plane = plane.place_window(source);
        let rect = frame.rect(source.0, source.1, source.2, source.3);
        egui::Area::new("xlqy.screen.message_box".into())
            .order(egui::Order::Tooltip)
            .interactable(true)
            .fixed_pos(rect.min)
            .show(context, |ui| {
                ui.set_min_size(rect.size());
                ui.set_max_size(rect.size());
                message_box::draw_modal(ui, &mut frame, msg);
            });
    } else if let Some(modal_view) = modal_view {
        frame.plane = plane.place_window(layout::MODAL);
        let rect = frame.rect(
            layout::MODAL.0,
            layout::MODAL.1,
            layout::MODAL.2,
            layout::MODAL.3,
        );
        egui::Area::new("xlqy.screen.guild.modal".into())
            .order(egui::Order::Tooltip)
            .interactable(true)
            .fixed_pos(rect.min)
            .show(context, |ui| {
                ui.set_min_size(rect.size());
                ui.set_max_size(rect.size());
                modal::draw(ui, &mut frame, modal_view);
            });
    }
}
