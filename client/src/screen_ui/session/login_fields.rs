//! The input fields, check boxes and the account-page link of the login
//! screen's card.

use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::frame::SessionFrame;

const PANEL: &str = "session.login.panel";

/// One labelled input line.
pub(super) struct Field<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub hint: &'a str,
    pub y: f32,
    /// Where the label and the input box start.
    pub label_x: f32,
    pub box_x: f32,
    pub secret: bool,
    pub limit: usize,
    pub enabled: bool,
    /// The name of the interaction in the render tree.
    pub interaction: Option<&'a str>,
}

/// Paint the line; returns the new text when the player changed it.
pub(super) fn text_field(
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    field: Field<'_>,
    mut value: String,
) -> Option<String> {
    ui.painter().text(
        frame
            .rect((field.label_x, field.y, 64.0, 26.0))
            .left_center(),
        egui::Align2::LEFT_CENTER,
        field.label,
        crate::screen_ui::fonts::source(frame.plane.scale),
        egui::Color32::from_rgb(232, 214, 166),
    );
    paint_input_box(ui, frame, (field.box_x, field.y, 250.0, 26.0));
    let rect = (field.box_x + 6.0, field.y + 3.0, 238.0, 20.0);
    let screen_rect = frame.rect(rect);
    frame.interactive.push(screen_rect);
    let response = ui.put(
        screen_rect,
        egui::TextEdit::singleline(&mut value)
            .interactive(field.enabled)
            .frame(egui::Frame::NONE)
            .password(field.secret)
            .char_limit(field.limit)
            .hint_text(field.hint)
            .text_color(if field.enabled {
                egui::Color32::WHITE
            } else {
                egui::Color32::from_gray(190)
            }),
    );
    frame.record(
        field.id,
        PANEL,
        UiNodeKind::Container,
        rect,
        Vec::new(),
        field.interaction.filter(|_| field.enabled),
    );
    (field.enabled && response.changed()).then_some(value)
}

/// One check box with its label.
pub(super) struct CheckBox<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub rect: (f32, f32, f32, f32),
    pub checked: bool,
    pub enabled: bool,
    pub event: xlqy_app::SessionEvent,
    /// What the render tree says about it.
    pub value: String,
    pub role: &'a str,
    pub interaction: &'a str,
}

pub(super) fn check_box(ui: &mut egui::Ui, frame: &mut SessionFrame<'_>, item: CheckBox<'_>) {
    let (x, y, width, height) = item.rect;
    let screen_rect = frame.rect(item.rect);
    frame.interactive.push(screen_rect);
    let response = ui.interact(screen_rect, egui::Id::new(item.id), egui::Sense::click());
    if item.enabled && response.clicked() {
        frame.events.push(item.event);
    }
    let gray = egui::Color32::from_gray(170);
    let (text_color, mark_color) = if item.enabled {
        (egui::Color32::from_rgb(240, 214, 151), egui::Color32::GOLD)
    } else {
        (gray, gray)
    };
    let mark = frame.rect((x + 2.0, y + 3.0, 11.0, 11.0));
    ui.painter().rect_stroke(
        mark,
        1.0,
        egui::Stroke::new(1.0, text_color),
        egui::StrokeKind::Inside,
    );
    if item.checked {
        ui.painter().text(
            mark.center(),
            egui::Align2::CENTER_CENTER,
            "✓",
            crate::screen_ui::fonts::source(frame.plane.scale),
            mark_color,
        );
    }
    ui.painter().text(
        frame
            .rect((x + 17.0, y, width - 20.0, height))
            .left_center(),
        egui::Align2::LEFT_CENTER,
        item.label,
        crate::screen_ui::fonts::source(frame.plane.scale),
        text_color,
    );
    frame.record(
        item.id,
        PANEL,
        UiNodeKind::Button,
        item.rect,
        vec![UiPaintTrace::Text {
            value: item.value,
            role: item.role.into(),
            font_size_centi: 1200,
            color: if item.enabled {
                "ui.text"
            } else {
                "ui.disabled"
            }
            .into(),
        }],
        item.enabled.then_some(item.interaction),
    );
}

fn paint_input_box(ui: &mut egui::Ui, frame: &SessionFrame<'_>, rect: (f32, f32, f32, f32)) {
    let box_rect = frame.rect(rect);
    ui.painter().rect_filled(
        box_rect,
        5.0 * frame.plane.scale,
        egui::Color32::from_rgba_unmultiplied(6, 12, 18, 225),
    );
    ui.painter().rect_stroke(
        box_rect,
        5.0 * frame.plane.scale,
        egui::Stroke::new(
            1.0 * frame.plane.scale,
            egui::Color32::from_rgba_unmultiplied(166, 186, 198, 120),
        ),
        egui::StrokeKind::Inside,
    );
}

/// Registering on the website. The offline game has accounts of its own.
pub(super) fn account_page_link(
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    state: &xlqy_app::SessionState,
    y: f32,
    busy: bool,
) {
    if state.play_mode == Some(xlqy_app::PlayMode::Offline) {
        return;
    }
    let rect = (234.0, y, 332.0, 22.0);
    let screen_rect = frame.rect(rect);
    frame.interactive.push(screen_rect);
    let response = ui.interact(
        screen_rect,
        egui::Id::new("session.login.portal-link"),
        egui::Sense::click(),
    );
    if !busy && response.clicked() {
        crate::runtime::guide_page::open_account_page();
    }
    let hovered = response.hovered();
    let label = xlqy_core::tr!("在官网注册账号 ↗");
    ui.painter().text(
        screen_rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        crate::screen_ui::fonts::source(frame.plane.scale),
        if hovered {
            egui::Color32::from_rgb(138, 242, 210)
        } else {
            egui::Color32::from_rgb(90, 210, 178)
        },
    );
    frame.record(
        "session.login.portal-link",
        "session.login.panel",
        UiNodeKind::Button,
        rect,
        vec![UiPaintTrace::Text {
            value: label.into(),
            role: "session.portal-link".into(),
            font_size_centi: 1200,
            color: "ui.link".into(),
        }],
        (!busy).then_some("open_portal_register"),
    );
}
