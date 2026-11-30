use super::{assets, layout, model};
use crate::{
    screen_ui::{frame::ScreenFrame, root::SourcePlane, source_text},
    ui,
};
use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace, UiRenderTree};

pub fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, prompt: &ui::ServerPromptView) {
    let (message, accept, reject) = model::prompt(prompt);
    let (accepted, rejected) = draw_tip(ui, frame, &message);
    if accepted {
        frame.events.push(accept);
    }
    if rejected {
        frame.events.push(reject);
    }
}

/// Paint the source `KmMessageTip` window in its own egui area and report
/// which of its 接受/拒绝 buttons was clicked. Used by client-local tips
/// such as the level-up hint, whose buttons only close the tip.
pub fn show(
    context: &egui::Context,
    plane: SourcePlane,
    message: &str,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<ui::UiEvent>,
    trace: &mut UiRenderTree,
) -> (bool, bool) {
    // 界面缩放: the tip keeps the bottom-right corner it docks to (decision 37).
    let plane = plane.place_window(layout::MESSAGE_TIP);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let rect = frame.rect(
        layout::MESSAGE_TIP.0,
        layout::MESSAGE_TIP.1,
        layout::MESSAGE_TIP.2,
        layout::MESSAGE_TIP.3,
    );
    egui::Area::new("xlqy.screen.message_tip.local".into())
        .order(egui::Order::Tooltip)
        .interactable(true)
        .fixed_pos(rect.min)
        .show(context, |ui| {
            ui.set_min_size(rect.size());
            ui.set_max_size(rect.size());
            draw_tip(ui, &mut frame, message)
        })
        .inner
}

/// The MessageTip window, its text and both buttons; returns the clicks.
fn draw_tip(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, message: &str) -> (bool, bool) {
    frame.record(
        "message-tip",
        "ui.screen-tree",
        UiNodeKind::Window,
        layout::MESSAGE_TIP,
        vec![UiPaintTrace::Image {
            asset_id: "message-tip-panel".into(),
            mode: UiImageMode::Exact,
        }],
        Some("screen_input_capture"),
    );
    frame.resolve_geometry(
        "message-tip",
        Some((layout::MESSAGE_TIP.0, layout::MESSAGE_TIP.1, 296.0, 73.0)),
        Some(layout::MESSAGE_TIP),
    );
    let uri = assets::shared_uri("message-tip-panel", 0);
    let state = assets::paint(
        ui,
        uri.clone(),
        frame.rect(layout::MESSAGE_TIP.0, layout::MESSAGE_TIP.1, 296.0, 73.0),
    );
    frame.observe_image("message-tip", uri, state);
    frame.observe_image_size("message-tip", [296, 73]);
    frame.interactive_rects.push(frame.rect(
        layout::MESSAGE_TIP.0,
        layout::MESSAGE_TIP.1,
        layout::MESSAGE_TIP.2,
        layout::MESSAGE_TIP.3,
    ));
    let value = source_text::ellipsize(message, layout::MESSAGE_TEXT.2);
    let size = source_text::paint(
        ui,
        frame.plane,
        frame
            .rect(layout::MESSAGE_TEXT.0, layout::MESSAGE_TEXT.1, 1.0, 1.0)
            .min,
        &[(&value, egui::Color32::YELLOW)],
    );
    frame.record(
        "message-tip.prompt",
        "message-tip",
        UiNodeKind::Text,
        layout::MESSAGE_TEXT,
        vec![UiPaintTrace::Text {
            value: value.clone(),
            role: "message-tip.prompt".into(),
            font_size_centi: 1200,
            color: "#ffff00".into(),
        }],
        None,
    );
    frame.observe_text("message-tip.prompt", &value, 12.0, size);
    frame.resolve_geometry("message-tip.prompt", Some(layout::MESSAGE_TEXT), None);
    let accepted = button(ui, frame, "message-tip.accept", layout::MESSAGE_ACCEPT, xlqy_core::tr!("接受"));
    let rejected = button(ui, frame, "message-tip.reject", layout::MESSAGE_REJECT, xlqy_core::tr!("拒绝"));
    (accepted, rejected)
}

fn button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    hit: (f32, f32, f32, f32),
    label: &str,
) -> bool {
    let response = frame.interact(ui, id, frame.rect(hit.0, hit.1, hit.2, hit.3));
    let uri = assets::shared_uri(
        "message-button",
        usize::from(response.is_pointer_button_down_on()),
    );
    let paint = (hit.0, hit.1, 72.0, 19.0);
    let state = assets::paint(
        ui,
        uri.clone(),
        frame.rect(paint.0, paint.1, paint.2, paint.3),
    );
    let clicked = response.clicked();
    frame.record(
        id,
        "message-tip",
        UiNodeKind::Button,
        hit,
        vec![UiPaintTrace::Image {
            asset_id: "message-button".into(),
            mode: UiImageMode::Exact,
        }],
        Some("typed_ui_event"),
    );
    frame.observe_image(id, uri, state);
    frame.observe_image_size(id, [72, 19]);
    frame.resolve_geometry(id, Some(paint), Some(hit));
    let x = hit.0 + (hit.2 - source_text::width(label)) * 0.5;
    let y = hit.1 + 4.0;
    source_text::paint(
        ui,
        frame.plane,
        frame.rect(x, y, 1.0, 1.0).min,
        &[(label, egui::Color32::from_rgb(229, 221, 188))],
    );
    for (index, glyph) in source_text::glyph_rects(label, x, y)
        .into_iter()
        .enumerate()
    {
        let glyph_id = format!("{id}.glyph.{index}");
        frame.record(&glyph_id, id, UiNodeKind::Text, glyph, Vec::new(), None);
        frame.resolve_geometry(&glyph_id, Some(glyph), None);
    }
    clicked
}
