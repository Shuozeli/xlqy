use crate::screen_ui::{frame::ScreenFrame, loading_ring};
use bevy_egui::egui;
use xlqy_core::{
    assistant::statistics::{Action, View},
    UiEvent,
};
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

/// Assistant.dfm GroupBox17/Memo6/Button12/Button13, in its source-sized page.
/// `clearing` is shown on 重置 until the server answered it.
pub(crate) fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    data: &View,
    clearing: Option<xlqy_app::WaitNote>,
) {
    let origin = ui.max_rect().min;
    let scale = frame.plane.scale;
    let rect = |x, y, w, h| {
        egui::Rect::from_min_size(origin + egui::vec2(x, y) * scale, egui::vec2(w, h) * scale)
    };
    super::super::source_controls::glass_group_box(ui, rect(8.0, 8.0, 409.0, 281.0), scale);
    ui.put(rect(16.0, 7.0, 70.0, 14.0), egui::Label::new(xlqy_core::tr!("统计记录")));
    let memo = rect(24.0, 24.0, 377.0, 225.0);
    ui.painter().rect_filled(memo, 6.0 * scale, crate::screen_ui::activity_hub::theme::WELL_BG);
    ui.painter().rect_stroke(
        memo,
        6.0 * scale,
        egui::Stroke::new(0.8, crate::screen_ui::activity_hub::theme::CARD_EDGE),
        egui::StrokeKind::Inside,
    );
    frame.record(
        "assistant.statistics.memo",
        "assistant.page",
        UiNodeKind::Window,
        frame.plane.source_rect(memo),
        Vec::new(),
        Some("readonly_scroll"),
    );
    frame.interactive_rects.push(memo);
    ui.scope_builder(egui::UiBuilder::new().max_rect(memo), |ui| {
        ui.set_clip_rect(memo);
        egui::ScrollArea::both()
            .id_salt("assistant.statistics.memo.scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for line in &data.lines {
                    let response =
                        ui.add(egui::Label::new(&line.text).wrap_mode(egui::TextWrapMode::Extend));
                    let id = format!("assistant.statistics.{}", line.id);
                    frame.record(
                        &id,
                        "assistant.statistics.memo",
                        UiNodeKind::Text,
                        frame.plane.source_rect(response.rect),
                        vec![UiPaintTrace::Text {
                            role: id.clone(),
                            value: line.text.clone(),
                            color: "ui.text".into(),
                            font_size_centi: 1200,
                        }],
                        None,
                    );
                    if let Some(node) = frame.trace.nodes.last_mut() {
                        node.visible = response.rect.intersects(memo);
                        node.clip_rect = Some(xlqy_testkit::LogicalRect::from_f32(
                            frame.plane.source_rect(memo).0,
                            frame.plane.source_rect(memo).1,
                            frame.plane.source_rect(memo).2,
                            frame.plane.source_rect(memo).3,
                        ));
                    }
                }
            });
    });
    // CheckBox39 (Assistant.dfm:1805-1812) is an ordinary enabled checkbox
    // with no reader, writer or event: it toggles locally and does nothing.
    let autosave_rect = rect(24.0, 256.0, 137.0, 17.0);
    let autosave_id = egui::Id::new("assistant.statistics.autosave.checked");
    let mut autosave = ui.ctx().data(|data| data.get_temp(autosave_id).unwrap_or(false));
    ui.scope_builder(egui::UiBuilder::new().max_rect(autosave_rect), |ui| {
        let response = super::super::source_controls::source_checkbox(
            ui,
            autosave_rect,
            "assistant.statistics.autosave.control",
            &mut autosave,
            xlqy_core::tr!("自动保存助手统计记录"),
            scale,
        );
        super::super::source_controls::observe(
            frame,
            "assistant.statistics.autosave",
            &response,
            xlqy_core::tr!("自动保存助手统计记录"),
            true,
        );
    });
    ui.ctx().data_mut(|data| data.insert_temp(autosave_id, autosave));
    for (id, label, x, action) in [
        ("refresh", xlqy_core::tr!("刷新"), 248.0, Action::Refresh),
        ("clear", xlqy_core::tr!("重置"), 328.0, Action::Clear),
    ] {
        let button = rect(x, 256.0, 75.0, 25.0);
        let wait = clearing.filter(|_| action == Action::Clear);
        let shown = if wait.is_some() { "" } else { label };
        let response = ui
            .add_enabled_ui(data.controls_enabled, |ui| ui.put(button, egui::Button::new(shown)))
            .inner;
        if let Some(note) = wait {
            loading_ring::notice(ui, button, egui::Align::Center, note.doing, 10.0 * scale);
        }
        super::super::source_controls::observe(
            frame,
            &format!("assistant.statistics.{id}"),
            &response,
            label,
            data.controls_enabled,
        );
        if data.controls_enabled && response.clicked() {
            frame.events.push(UiEvent::AssistantStatistics(action));
        }
    }
    if !data.feedback.is_empty() {
        ui.put(
            rect(24.0, 282.0, 377.0, 16.0),
            egui::Label::new(&data.feedback),
        );
    }
}
