use crate::screen_ui::frame::ScreenFrame;
use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

pub(in crate::screen_ui::assistant) fn observe(
    frame: &mut ScreenFrame<'_>,
    id: &str,
    response: &egui::Response,
    text: &str,
    enabled: bool,
) {
    observe_at(frame, id, response.rect, text, enabled);
}

pub(in crate::screen_ui::assistant) fn observe_at(
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: egui::Rect,
    text: &str,
    enabled: bool,
) {
    frame.interactive_rects.push(rect);
    frame.record(
        id,
        "window.Assistant",
        UiNodeKind::Text,
        frame.plane.source_rect(rect),
        vec![UiPaintTrace::Text {
            role: id.into(),
            value: text.into(),
            color: "ui.text".into(),
            font_size_centi: 1200,
        }],
        Some(if enabled {
            "typed_input_event"
        } else {
            "disabled"
        }),
    );
}

/// Record a Delphi checkbox whose source hit region spans behind sibling
/// editors, while retaining a small unobstructed semantic target for browser
/// automation and accessibility clients.
pub(in crate::screen_ui::assistant) fn observe_composite_checkbox(
    frame: &mut ScreenFrame<'_>,
    id: &str,
    response: &egui::Response,
    target_rect: egui::Rect,
    text: &str,
    enabled: bool,
) {
    frame.interactive_rects.push(response.rect);
    frame.record(
        id,
        "window.Assistant",
        UiNodeKind::Text,
        frame.plane.source_rect(target_rect),
        vec![UiPaintTrace::Text {
            role: id.into(),
            value: text.into(),
            color: "ui.text".into(),
            font_size_centi: 1200,
        }],
        Some(if enabled {
            "typed_input_event"
        } else {
            "disabled"
        }),
    );
    frame.record(
        format!("{id}.source"),
        id,
        UiNodeKind::Window,
        frame.plane.source_rect(response.rect),
        Vec::new(),
        Some("fixed_source_checkbox"),
    );
}

/// Paint a fixed-size Delphi checkbox without allowing egui label wrapping to
/// grow the pointer response beyond the source control's rectangle.
pub(in crate::screen_ui::assistant) fn source_checkbox(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    id: &str,
    checked: &mut bool,
    label: &str,
    scale: f32,
) -> egui::Response {
    let mut response = ui.interact(rect, egui::Id::new(id), egui::Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }

    let square = egui::Rect::from_min_size(
        rect.min + egui::vec2(2.0, 2.0) * scale,
        egui::vec2(13.0, 13.0) * scale,
    );
    let stroke_color = if ui.is_enabled() {
        egui::Color32::from_gray(72)
    } else {
        egui::Color32::from_gray(144)
    };
    ui.painter().rect_filled(square, 0.0, egui::Color32::WHITE);
    ui.painter().rect_stroke(
        square,
        0.0,
        egui::Stroke::new(scale, stroke_color),
        egui::StrokeKind::Inside,
    );
    if *checked {
        ui.painter().line_segment(
            [
                egui::pos2(square.left() + 2.5 * scale, square.center().y),
                egui::pos2(square.left() + 5.5 * scale, square.bottom() - 2.5 * scale),
            ],
            egui::Stroke::new(1.5 * scale, stroke_color),
        );
        ui.painter().line_segment(
            [
                egui::pos2(square.left() + 5.5 * scale, square.bottom() - 2.5 * scale),
                egui::pos2(square.right() - 2.0 * scale, square.top() + 2.5 * scale),
            ],
            egui::Stroke::new(1.5 * scale, stroke_color),
        );
    }
    ui.painter().text(
        egui::pos2(square.right() + 3.0 * scale, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        crate::screen_ui::fonts::source(scale),
        if ui.is_enabled() {
            ui.visuals().text_color()
        } else {
            ui.visuals().weak_text_color()
        },
    );
    response
}

/// A source editable combobox: suggestions are conveniences, never a whitelist.
pub(in crate::screen_ui::assistant) fn editable(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: egui::Rect,
    current: &str,
    choices: &[String],
    numeric: Option<i32>,
) -> Option<String> {
    let mut selected = None;
    let parent_layer = ui.layer_id();
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.spacing_mut().combo_width = rect.width();
        // `ComboBox` otherwise keeps egui's intrinsic height (about 18 px),
        // leaving the bottom edge of the original 20 px Delphi control inert
        // even though the semantic arrow rectangle covers the full source
        // geometry. Match the real pointer response to that source rectangle.
        ui.spacing_mut().interact_size.y = rect.height();
        egui::ComboBox::from_id_salt((id, "choices"))
            .selected_text("")
            .width(rect.width())
            .show_ui(ui, |ui| {
                // egui only nests layers of the same order (debug assert otherwise).
                if parent_layer.order == ui.layer_id().order {
                    ui.ctx().set_sublayer(parent_layer, ui.layer_id());
                }
                for (index, value) in choices.iter().enumerate() {
                    let response = ui.selectable_label(current == value, value);
                    observe(
                        frame,
                        &format!("{id}.choice.{index}"),
                        &response,
                        value,
                        ui.is_enabled(),
                    );
                    if response.clicked() {
                        selected = Some(value.clone());
                    }
                }
            });
        // The editable text field is painted above the combobox everywhere
        // except the source-sized arrow strip. Expose that unobstructed strip
        // as the semantic pointer target; the full combo response rectangle
        // would put automation (and accessibility clients) onto the editor.
        let choices_rect = egui::Rect::from_min_max(
            egui::pos2(rect.max.x - 16.0 * frame.plane.scale, rect.min.y),
            rect.max,
        );
        observe_at(
            frame,
            &format!("{id}.choices"),
            choices_rect,
            current,
            ui.is_enabled(),
        );
    });
    let edit_rect = egui::Rect::from_min_max(
        rect.min,
        egui::pos2(rect.max.x - 16.0 * frame.plane.scale, rect.max.y),
    );
    // The source control is an editable combo even when its current value is
    // numeric. `DragValue` has a 40 px minimum width and silently grows across
    // the source-sized arrow strip for the 41/49 px controls. A constrained
    // text editor preserves the original editable behavior and exact geometry.
    let mut value = numeric
        .map(|value| value.to_string())
        .unwrap_or_else(|| current.to_owned());
    let response = ui.put(
        edit_rect,
        egui::TextEdit::singleline(&mut value)
            .id(egui::Id::new(id))
            .desired_width(edit_rect.width())
            .margin(egui::vec2(1.0, 2.0)),
    );
    observe(frame, id, &response, &value, ui.is_enabled());
    if response.changed() {
        selected = Some(value);
    }
    selected
}
