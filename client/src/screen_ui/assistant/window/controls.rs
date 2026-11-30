use crate::screen_ui::frame::ScreenFrame;
use bevy_egui::egui;
use xlqy_core::{
    assistant::window::{WindowCommand, WindowEvent},
    UiEvent, WindowId,
};

pub(super) fn close_icon(painter: &egui::Painter, rect: egui::Rect, scale: f32) {
    let icon = rect.shrink(4.0 * scale);
    let stroke = egui::Stroke::new(1.5 * scale, egui::Color32::BLACK);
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
    let visuals = if !enabled {
        &ui.visuals().widgets.noninteractive
    } else if response.is_pointer_button_down_on() {
        &ui.visuals().widgets.active
    } else if response.hovered() {
        &ui.visuals().widgets.hovered
    } else {
        &ui.visuals().widgets.inactive
    };
    ui.painter().rect_filled(rect, 0.0, visuals.weak_bg_fill);
    ui.painter()
        .rect_stroke(rect, 0.0, visuals.bg_stroke, egui::StrokeKind::Inside);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        crate::screen_ui::fonts::source(frame.plane.scale),
        visuals.text_color(),
    );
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
    let can_apply = server.config_editor.initialized && !server.config_editor.saving;
    button(
        ui,
        frame,
        if conflict {
            "assistant.reload"
        } else {
            "assistant.save"
        },
        rect(270.0, 336.0, 75.0, 25.0),
        if server.config_editor.saving {
            xlqy_core::tr!("保存中…")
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
    button(
        ui,
        frame,
        "assistant.close",
        rect(350.0, 336.0, 75.0, 25.0),
        xlqy_core::tr!("关闭助手"),
        true,
        UiEvent::CloseWindow(WindowId::Assistant),
    );
    let mut running = server.run_checkbox_checked;
    let enabled = running || server.can_start();
    let running_rect = rect(8.0, 340.0, 225.0, 17.0);
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            super::super::source_controls::source_checkbox(
                ui,
                running_rect,
                "assistant.running.control",
                &mut running,
                xlqy_core::tr!("启动仙侣助手，游戏快捷键：CTRL＋K"),
                scale,
            )
        })
        .inner;
    let id = if server.can_stop() {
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
