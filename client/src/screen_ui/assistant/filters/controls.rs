use super::super::source_controls::observe;
use crate::screen_ui::frame::ScreenFrame;
use bevy_egui::egui;
use xlqy_core::{
    assistant::filters::{Command, Edit, Kind, View},
    UiEvent,
};
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

pub(in crate::screen_ui::assistant) fn warning(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    view: &View,
    kind: Kind,
    rect: egui::Rect,
) -> bool {
    let grades = kind == Kind::Combat && view.combat_enabled && view.config.attacks_no_grade();
    let empty = view.config.get(kind).empty_allowlist();
    let text = match (grades, empty) {
        (true, true) => xlqy_core::tr!("品质未选、名单为空，无法打怪"),
        (true, false) => xlqy_core::tr!("未选品质，无法打怪！请恢复全选"),
        (false, true) => xlqy_core::tr!("名单为空！填全名或关闭名称过滤"),
        _ => return false,
    };
    let scale = frame.plane.scale;
    ui.painter()
        .rect_filled(rect, 3.0 * scale, egui::Color32::from_rgb(155, 37, 37));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        crate::screen_ui::fonts::modern(10.5 * scale),
        egui::Color32::WHITE,
    );
    frame.record(
        format!("assistant.filters.{}.warning", kind.activity()),
        "assistant.page",
        UiNodeKind::Text,
        frame.plane.source_rect(rect),
        vec![UiPaintTrace::Text {
            role: "warning".into(),
            value: text.into(),
            color: "#FFFFFF".into(),
            font_size_centi: 1050,
        }],
        None,
    );
    true
}

pub(in crate::screen_ui::assistant) fn select_all(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    rect: egui::Rect,
    restore: bool,
) {
    let text = if restore {
        xlqy_core::tr!("恢复全选")
    } else {
        xlqy_core::tr!("全选")
    };
    let label = egui::RichText::new(text).size(10.5 * frame.plane.scale);
    let response = ui.put(rect, egui::Button::new(label).small());
    observe(
        frame,
        "assistant.filters.4.all",
        &response,
        text,
        ui.is_enabled(),
    );
    if response.clicked() {
        frame
            .events
            .push(UiEvent::AssistantFilters(Command::Edit(Edit::AllGrades)));
    }
}
