use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::{frame::ScreenFrame, loading_ring};
use bevy_egui::egui;
use xlqy_app::AssistantAsked;
use xlqy_core::{
    assistant::window::{WindowCommand, WindowEvent},
    UiEvent, WindowId,
};

pub(super) fn close_icon(painter: &egui::Painter, rect: egui::Rect, scale: f32) {
    let icon = rect.shrink(4.0 * scale);
    let stroke = egui::Stroke::new(1.5 * scale, theme::LABEL);
    painter.line_segment([icon.left_top(), icon.right_bottom()], stroke);
    painter.line_segment([icon.right_top(), icon.left_bottom()], stroke);
}

pub(super) fn button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: egui::Rect,
    label: &str,
    enabled: bool,
    event: UiEvent,
) -> egui::Response {
    // Footer and title buttons use absolute Delphi coordinates. Egui's
    // cursor-advancing widget placement can clamp a late footer control
    // against the cursor left by the page body (the 75 px Apply button became
    // a 4 px hit target on the first frame), so keep interaction and painting
    // directly on the declared source rectangle.
    let response = ui.interact(
        rect,
        egui::Id::new(("assistant.source-button", id)),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    let s = frame.plane.scale;
    let is_cta = matches!(id, "assistant.save" | "assistant.reload");
    let radius = (rect.height() * 0.44).min(12.0 * s);
    let (bg, edge, ink) = if !enabled {
        (theme::CARD_BG, theme::CARD_EDGE, theme::LABEL_3)
    } else if is_cta {
        let fill = if response.is_pointer_button_down_on() {
            egui::Color32::from_rgb(200, 202, 208)
        } else if response.hovered() {
            egui::Color32::WHITE
        } else {
            theme::CTA_BG
        };
        (fill, theme::GLASS_SPECULAR, theme::CTA_TEXT)
    } else if response.is_pointer_button_down_on() {
        (theme::THUMB_BG, theme::GLASS_SPECULAR, egui::Color32::WHITE)
    } else if response.hovered() {
        (theme::HUD_GLASS_HOVER, theme::GLASS_SPECULAR, egui::Color32::WHITE)
    } else {
        (theme::PILL_NEUTRAL, theme::GLASS_EDGE, theme::LABEL)
    };
    fx::paint_glass_surface(
        ui.painter(),
        rect,
        radius,
        bg,
        edge,
        theme::CARD_SPECULAR,
        0.9,
    );
    if !label.is_empty() {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            crate::screen_ui::fonts::modern((10.8 * s).max(9.0)),
            ink,
        );
    }
    super::super::view::record_control(frame, id, response.rect, enabled);
    if enabled && response.clicked() {
        frame.events.push(event);
    }
    response
}

pub(super) fn footer(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    origin: egui::Pos2,
    server: &crate::assistant::AssistantServerStatus,
) {
    let scale = frame.plane.scale;
    let rect = |x, y, w, h| {
        egui::Rect::from_min_size(origin + egui::vec2(x, y) * scale, egui::vec2(w, h) * scale)
    };
    let error = server
        .config_editor
        .validation_error()
        .map(str::to_owned)
        .or_else(|| {
            server
                .control_error()
                .map(xlqy_core::action_feedback::rejection_message)
        })
        .unwrap_or_default();
    let conflict = server.config_editor.conflict;
    let syncing = server.config_editor.syncing;
    let can_apply = server.config_editor.initialized && !server.config_editor.saving && !syncing;
    let settings_wait = server.notes.saving.or(server.notes.loading);
    let save_rect = rect(270.0, 336.0, 75.0, 25.0);
    button(
        ui,
        frame,
        if conflict {
            "assistant.reload"
        } else {
            "assistant.save"
        },
        save_rect,
        if settings_wait.is_some() {
            ""
        } else if conflict {
            xlqy_core::tr!("重新载入")
        } else {
            xlqy_core::tr!("应用设置")
        },
        can_apply,
        UiEvent::AssistantWindow(WindowEvent::Command(if conflict {
            WindowCommand::Reload
        } else {
            WindowCommand::Apply
        })),
    )
    .on_hover_text(if server.config_editor.feedback.is_empty() {
        &error
    } else {
        &server.config_editor.feedback
    });
    if let Some(note) = settings_wait {
        loading_ring::notice(ui, save_rect, egui::Align::Center, note.doing, 10.0 * scale);
    }
    button(
        ui,
        frame,
        "assistant.close",
        rect(350.0, 336.0, 75.0, 25.0),
        xlqy_core::tr!("关闭助手"),
        true,
        UiEvent::CloseWindow(WindowId::Assistant),
    );
    let asked = server.asked;
    let mut running = match asked {
        AssistantAsked::Nothing => server.run_checkbox_checked,
        asked => asked == AssistantAsked::Start,
    };
    let enabled = asked != AssistantAsked::Nothing || running || server.can_start();
    let running_rect = rect(8.0, 340.0, 225.0, 17.0);
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            super::super::source_controls::source_checkbox(
                ui,
                running_rect,
                "assistant.running.control",
                &mut running,
                match server.notes.run {
                    None => xlqy_core::tr!("启动仙侣助手，游戏快捷键：CTRL＋K"),
                    Some(_) => "",
                },
                scale,
            )
        })
        .inner;
    if let Some(note) = server.notes.run {
        let beside_box = running_rect.with_min_x(running_rect.min.x + 19.0 * scale);
        loading_ring::notice(ui, beside_box, egui::Align::Min, note.text, 10.5 * scale);
    }
    let id = if server.shown_running() {
        "assistant.stop"
    } else {
        "assistant.start"
    };
    super::super::view::record_control(frame, id, response.rect, enabled);
    if response.changed() {
        frame
            .events
            .push(UiEvent::AssistantWindow(WindowEvent::Command(
                WindowCommand::Run(running),
            )));
    }
    response.on_hover_text(error);
}
