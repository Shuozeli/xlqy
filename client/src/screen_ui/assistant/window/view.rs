use crate::screen_ui::frame::ScreenFrame;
use bevy_egui::egui;
use xlqy_core::{assistant::window::WindowEvent, AssistantView, UiEvent, WindowId, WorldSnapshot};
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

pub(crate) fn draw(
    context: &egui::Context,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    data: &AssistantView,
    server: &crate::assistant::AssistantServerStatus,
) {
    let [x, y] = data.window.position.map(|v| v as f32);
    let outer = frame.rect(x - 3.0, y - 21.0, 441.0, 390.0);
    let client = frame.rect(x, y, 435.0, 366.0);
    frame.record(
        "window.Assistant",
        "ui.screen-tree",
        UiNodeKind::Window,
        (x - 3.0, y - 21.0, 441.0, 390.0),
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame.resolve_geometry(
        "window.Assistant",
        None,
        Some((x - 3.0, y - 21.0, 441.0, 390.0)),
    );
    frame.record(
        "assistant.client",
        "window.Assistant",
        UiNodeKind::Window,
        (x, y, 435.0, 366.0),
        Vec::new(),
        None,
    );
    egui::Area::new("xlqy.screen.assistant".into())
        .order(egui::Order::Foreground)
        // ScrollArea resolves wheel input through the containing Area's
        // layer hit-test. A click-through Area allowed explicit buttons but
        // discarded list wheel input. Position/drag still belongs to UiModel.
        .interactable(true)
        .movable(false)
        .fixed_pos(outer.min)
        .show(context, |ui| {
            ui.set_min_size(outer.size());
            ui.set_clip_rect(frame.plane.rect);
            ui.style_mut().visuals =
                crate::screen_ui::local_images::without_spinners(egui::Visuals::light());
            for font in ui.style_mut().text_styles.values_mut() {
                font.size = 12.0 * frame.plane.scale;
            }
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 3.0) * frame.plane.scale;
            ui.spacing_mut().button_padding = egui::vec2(2.0, 1.0) * frame.plane.scale;
            frame.claim_surface(ui, "window.Assistant", outer);
            ui.painter()
                .rect_filled(outer, 0.0, egui::Color32::from_gray(212));
            ui.painter().rect_stroke(
                outer,
                0.0,
                egui::Stroke::new(frame.plane.scale, egui::Color32::WHITE),
                egui::StrokeKind::Inside,
            );
            title(ui, frame, data);
            for (index, (tab, label)) in data.tabs.iter().enumerate() {
                let r = frame.rect(x + 4.0 + index as f32 * 53.0, y + 2.0, 53.0, 20.0);
                let response = ui.put(
                    r,
                    egui::Button::selectable(*tab == data.selected_tab, *label),
                );
                super::super::view::record_control(
                    frame,
                    &format!("assistant.tab.{}", tab.title()),
                    response.rect,
                    true,
                );
                if response.clicked() {
                    frame.events.push(UiEvent::AssistantTab(*tab));
                }
            }
            let page = frame.rect(x + 4.0, y + 24.0, 427.0, 301.0);
            frame.record(
                "assistant.page",
                "window.Assistant",
                UiNodeKind::Window,
                (x + 4.0, y + 24.0, 427.0, 301.0),
                Vec::new(),
                None,
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(page), |ui| {
                ui.set_clip_rect(page);
                ui.set_min_size(page.size());
                super::super::view::draw_body(ui, frame, world, data, server);
            });
            super::controls::footer(ui, frame, client.min, server);
        });
}

fn title(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, data: &AssistantView) {
    let [x, y] = data.window.position.map(|v| v as f32);
    let title = frame.rect(x, y - 18.0, 435.0, 18.0);
    ui.painter()
        .rect_filled(title, 0.0, egui::Color32::from_rgb(0, 0, 128));
    ui.painter().text(
        title.min + egui::vec2(4.0, 2.0) * frame.plane.scale,
        egui::Align2::LEFT_TOP,
        xlqy_core::tr!("仙侣助手"),
        crate::screen_ui::fonts::source(frame.plane.scale),
        egui::Color32::WHITE,
    );
    let drag = frame.rect(x, y - 18.0, 415.0, 18.0);
    let response = ui.interact(drag, egui::Id::new("assistant.title"), egui::Sense::drag());
    frame.interactive_rects.push(drag);
    frame.record(
        "assistant.title",
        "window.Assistant",
        UiNodeKind::Button,
        (x, y - 18.0, 415.0, 18.0),
        vec![UiPaintTrace::Text {
            role: "assistant.title".into(),
            value: xlqy_core::tr!("仙侣助手").into(),
            color: "#ffffff".into(),
            font_size_centi: 1200,
        }],
        Some("typed_drag_event"),
    );
    if response.dragged() {
        // In plane pixels: the window is placed about its own centre, so a
        // plane-pixel move keeps it under the pointer at every 界面缩放 step.
        let delta = response.drag_delta() / frame.plane.base().scale;
        frame
            .events
            .push(UiEvent::AssistantWindow(WindowEvent::MoveTo {
                x: (x + delta.x).round() as i32,
                y: (y + delta.y).round() as i32,
            }));
    }
    let close = super::controls::button(
        ui,
        frame,
        "assistant.title.close",
        frame.rect(x + 418.0, y - 16.0, 15.0, 14.0),
        "",
        true,
        UiEvent::CloseWindow(WindowId::Assistant),
    );
    // Native tool-window decoration must not depend on the game's glyph atlas
    // (which has no multiplication-sign glyph and rendered this button as '?').
    super::controls::close_icon(ui.painter(), close.rect, frame.plane.scale);
}
