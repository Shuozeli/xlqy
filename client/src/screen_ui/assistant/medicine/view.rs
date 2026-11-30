use super::super::source_controls::{
    editable, observe, observe_composite_checkbox, source_checkbox,
};
use crate::screen_ui::frame::ScreenFrame;
use bevy_egui::egui;
use xlqy_core::{
    assistant::medicine::{Config, Edit, Resource},
    UiEvent,
};

pub(super) const ROWS: [(Resource, &str, &str); 4] = [
    (Resource::Life, "life", "生命"),
    (Resource::Thew, "thew", "体力"),
    (Resource::Mana, "mana", "法力"),
    (Resource::PetLife, "pet-life", "宠血"),
];

pub fn master(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, rect: egui::Rect, enabled: bool) {
    let mut checked = enabled;
    let response = source_checkbox(
        ui,
        rect,
        "assistant.medicine.master.control",
        &mut checked,
        xlqy_core::tr!("自动吃药"),
        frame.plane.scale,
    );
    observe(
        frame,
        "assistant.medicine.master",
        &response,
        if checked {
            xlqy_core::tr!("自动吃药：开")
        } else {
            xlqy_core::tr!("自动吃药：关")
        },
        ui.is_enabled(),
    );
    if response.changed() {
        frame
            .events
            .push(UiEvent::AssistantMedicine(Edit::Master(checked)));
    }
}

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    config: &Config,
    choices: &[Vec<String>; 4],
) {
    let origin = ui.max_rect().min;
    let scale = frame.plane.scale;
    let rect = |x, y, w, h| {
        egui::Rect::from_min_size(origin + egui::vec2(x, y) * scale, egui::vec2(w, h) * scale)
    };
    // Assistant.dfm GroupBox2 (8,8,409,129); children are group-relative.
    ui.painter().rect_stroke(
        rect(8.0, 8.0, 409.0, 129.0),
        0.0,
        egui::Stroke::new(scale, egui::Color32::GRAY),
        egui::StrokeKind::Inside,
    );
    ui.put(rect(20.0, 2.0, 64.0, 14.0), egui::Label::new(xlqy_core::tr!("自动吃药")));
    let thresholds = (1..10).map(|v| (v * 10).to_string()).collect::<Vec<_>>();
    let intervals = (2..=10).map(|v| v.to_string()).collect::<Vec<_>>();
    for (index, (resource, key, label)) in ROWS.into_iter().enumerate() {
        let rule = config.rule(resource);
        let y = 32.0 + index as f32 * 24.0;
        let mut checked = rule.enabled;
        let source_rect = rect(24.0, y, 377.0, 17.0);
        let target_rect = rect(24.0, y, 72.0, 17.0);
        let response = source_checkbox(
            ui,
            source_rect,
            &format!("assistant.medicine.{key}.enabled.control"),
            &mut checked,
            &xlqy_core::tr!(fmt "{label}少于"),
            scale,
        );
        observe_composite_checkbox(
            frame,
            &format!("assistant.medicine.{key}.enabled"),
            &response,
            target_rect,
            if checked { xlqy_core::tr!("开") } else { xlqy_core::tr!("关") },
            ui.is_enabled(),
        );
        if response.changed() {
            frame
                .events
                .push(UiEvent::AssistantMedicine(Edit::Enabled(resource, checked)));
        }
        // These Delphi labels sit inside the checkbox's 377 px source hit
        // region. Paint them without allocating an egui response so the
        // exposed caption area keeps toggling the parent checkbox.
        for (label_rect, label) in [
            (rect(145.0, y, 79.0, 20.0), xlqy_core::tr!("% 时自动使用")),
            (rect(299.0, y, 32.0, 20.0), xlqy_core::tr!("间隔")),
            (rect(377.0, y, 16.0, 20.0), xlqy_core::tr!("秒")),
        ] {
            ui.painter().text(
                label_rect.left_center(),
                egui::Align2::LEFT_CENTER,
                label,
                crate::screen_ui::fonts::source(scale),
                ui.visuals().text_color(),
            );
        }
        if let Some(value) = editable(
            ui,
            frame,
            &format!("assistant.medicine.{key}.threshold"),
            rect(96.0, y, 49.0, 20.0),
            &rule.threshold_percent.to_string(),
            &thresholds,
            Some(rule.threshold_percent),
        ) {
            if let Ok(value) = value.parse() {
                frame
                    .events
                    .push(UiEvent::AssistantMedicine(Edit::Threshold(resource, value)));
            }
        }
        if let Some(value) = editable(
            ui,
            frame,
            &format!("assistant.medicine.{key}.item"),
            rect(224.0, y, 73.0, 20.0),
            &rule.item_name,
            &choices[index],
            None,
        ) {
            frame
                .events
                .push(UiEvent::AssistantMedicine(Edit::ItemName(resource, value)));
        }
        if let Some(value) = editable(
            ui,
            frame,
            &format!("assistant.medicine.{key}.interval"),
            rect(333.0, y, 41.0, 20.0),
            &rule.interval_seconds.to_string(),
            &intervals,
            Some(rule.interval_seconds),
        ) {
            if let Ok(value) = value.parse() {
                frame
                    .events
                    .push(UiEvent::AssistantMedicine(Edit::Interval(resource, value)));
            }
        }
    }
}
