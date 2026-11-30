use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use crate::ui;

use super::super::{assets, HudFrame};
use super::log;

pub fn draw_overlay(context: &egui::Context, frame: &mut HudFrame<'_>, model: &ui::UiModel) {
    if !model.chat_clear_confirmation {
        return;
    }
    let panel = frame.rect(super::MODAL_RECT.0, super::MODAL_RECT.1, super::MODAL_RECT.2, super::MODAL_RECT.3);
    egui::Area::new("xlqy.screen.hud.chat-clear-confirm".into())
        .order(egui::Order::Tooltip)
        .interactable(true)
        .fixed_pos(panel.min)
        .show(context, |ui| {
            ui.set_min_size(panel.size());
            ui.set_max_size(panel.size());
            draw(ui, frame);
        });
}

fn draw(ui: &mut egui::Ui, frame: &mut HudFrame<'_>) {
    let source = super::MODAL_RECT;
    let panel = frame.rect(source.0, source.1, source.2, source.3);
    let uri = assets::frame_uri("chat-message-box-panel", 0);
    let state = assets::paint(ui, uri.clone(), panel);
    frame.interactive_rects.push(panel);
    frame.record(
        "hud.chat.clear-confirm",
        "hud.chat",
        UiNodeKind::Window,
        source,
        vec![UiPaintTrace::Image {
            asset_id: "chat-message-box-panel".into(),
            mode: UiImageMode::Exact,
        }],
        Some("typed_ui_event"),
    );
    frame.observe_image("hud.chat.clear-confirm", uri, state);
    log::text(
        ui,
        frame,
        "hud.chat.clear-confirm.message",
        "hud.chat.clear-confirm",
        xlqy_core::tr!("确定要清空聊天记录和系统信息吗？"),
        280.0,
        230.0,
        240.0,
        42.0,
        egui::Color32::WHITE,
    );
    for (id, label, x, event) in [
        ("ok", xlqy_core::tr!("确定"), 300.0, ui::UiEvent::ChatClearConfirmed),
        ("cancel", xlqy_core::tr!("取消"), 426.0, ui::UiEvent::ChatClearCancelled),
    ] {
        let button_source = (x, 302.0, 74.0, 20.0);
        let rect = frame.rect(
            button_source.0,
            button_source.1,
            button_source.2,
            button_source.3,
        );
        let semantic = format!("hud.chat.clear-confirm.{id}");
        if frame.interact(ui, &semantic, rect).clicked() {
            frame.events.push(event);
        }
        let button_uri = assets::frame_uri("chat-message-box-button", usize::from(false));
        let button_state = assets::paint(ui, button_uri.clone(), rect);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            crate::screen_ui::fonts::source(frame.plane.scale),
            egui::Color32::WHITE,
        );
        frame.record(
            semantic.clone(),
            "hud.chat.clear-confirm",
            UiNodeKind::Button,
            button_source,
            vec![UiPaintTrace::Image {
                asset_id: "chat-message-box-button".into(),
                mode: UiImageMode::Exact,
            }],
            Some("typed_ui_event"),
        );
        frame.observe_image(&semantic, button_uri, button_state);
    }
}
