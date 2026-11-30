use crate::screen_ui::frame::ScreenFrame;
use bevy_egui::egui;
use xlqy_core::{
    assistant::tasks::{TaskPageEvent, TaskPageView},
    UiEvent,
};

pub(in crate::screen_ui::assistant) fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    view: &TaskPageView,
) {
    let origin = ui.max_rect().min;
    let s = frame.plane.scale;
    let rect =
        |x, y, w, h| egui::Rect::from_min_size(origin + egui::vec2(x, y) * s, egui::vec2(w, h) * s);
    // Assistant.dfm TabSheet9: both lists scroll independently in source bounds.
    for (x, w, title) in [(8.0, 265.0, xlqy_core::tr!("任务列表")), (280.0, 137.0, xlqy_core::tr!("NPC列表"))] {
        ui.painter().rect_stroke(
            rect(x, 8.0, w, 281.0),
            0.0,
            egui::Stroke::new(s, egui::Color32::GRAY),
            egui::StrokeKind::Inside,
        );
        ui.put(rect(x + 8.0, 2.0, 70.0, 16.0), egui::Label::new(title));
    }
    // The task table ends level with the NPC list, above 刷新/寻路.
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(rect(16.0, 24.0, 249.0, 225.0)),
        |ui| {
            ui.set_clip_rect(rect(16.0, 24.0, 249.0, 225.0));
            egui::ScrollArea::both()
                .id_salt("assistant.tasks.table")
                .max_width(249.0 * s)
                .max_height(225.0 * s)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Grid::new("assistant.tasks.rows")
                        .striped(true)
                        .show(ui, |ui| {
                            for title in [xlqy_core::tr!("任务名称"), xlqy_core::tr!("等级"), "NPC", xlqy_core::tr!("完成")] {
                                ui.label(title);
                            }
                            ui.end_row();
                            for (index, row) in view.rows.iter().enumerate() {
                                let values = [
                                    row.name.clone(),
                                    row.level.to_string(),
                                    row.npc.clone(),
                                    row.completed
                                        .map(|n| n.to_string())
                                        .unwrap_or_else(|| xlqy_core::tr!("待同步").into()),
                                ];
                                for (column, value) in values.iter().enumerate() {
                                    let response = ui.label(value);
                                    observe(
                                        ui,
                                        frame,
                                        &format!("assistant.tasks.row.{index}.{column}"),
                                        &response,
                                        value,
                                        false,
                                    );
                                }
                                ui.end_row();
                            }
                        });
                });
        },
    );
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(rect(288.0, 24.0, 121.0, 225.0)),
        |ui| {
            ui.set_clip_rect(rect(288.0, 24.0, 121.0, 225.0));
            egui::ScrollArea::both()
                .id_salt(("assistant.tasks.npcs", view.list_revision))
                .max_width(121.0 * s)
                .max_height(225.0 * s)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (index, name) in view.npc_names.iter().enumerate() {
                        let response =
                            ui.selectable_label(view.selected.as_ref() == Some(name), name);
                        observe(
                            ui,
                            frame,
                            &format!("assistant.tasks.npc.{index}"),
                            &response,
                            name,
                            true,
                        );
                        if response.clicked() {
                            frame
                                .events
                                .push(UiEvent::AssistantTasks(TaskPageEvent::Select {
                                    map: view.listed_map.clone(),
                                    name: name.clone(),
                                }));
                        }
                    }
                });
        },
    );
    for (x, id, title, enabled) in [
        (288.0, "refresh", xlqy_core::tr!("刷新"), view.can_refresh),
        (352.0, "navigate", xlqy_core::tr!("寻路"), view.selected.is_some()),
    ] {
        let response = ui
            .scope_builder(
                egui::UiBuilder::new().max_rect(rect(x, 256.0, 57.0, 25.0)),
                |ui| {
                    ui.add_enabled(
                        enabled,
                        egui::Button::new(title).min_size(egui::vec2(57.0, 25.0) * s),
                    )
                },
            )
            .inner;
        observe(
            ui,
            frame,
            &format!("assistant.tasks.{id}"),
            &response,
            title,
            enabled,
        );
        if response.clicked() {
            let event = if id == "refresh" {
                TaskPageEvent::Refresh
            } else {
                TaskPageEvent::Navigate {
                    map: view.listed_map.clone(),
                    name: view.selected.clone().unwrap(),
                }
            };
            frame.events.push(UiEvent::AssistantTasks(event));
        }
        if !view.feedback.is_empty() {
            response.on_hover_text(&view.feedback);
        }
    }
    if !view.feedback.is_empty() {
        let response = ui.put(
            rect(8.0, 286.0, 409.0, 15.0),
            egui::Label::new(&view.feedback).truncate(),
        );
        observe(
            ui,
            frame,
            "assistant.tasks.feedback",
            &response,
            &view.feedback,
            false,
        );
        response.on_hover_text(&view.feedback);
    }
}

pub(super) fn observe(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    response: &egui::Response,
    text: &str,
    enabled: bool,
) {
    super::super::source_controls::observe(frame, id, response, text, enabled);
    // The generic source observer records the full control rectangle. Rows
    // outside either scroll viewport must not capture clicks on the world.
    frame.interactive_rects.pop();
    if enabled && ui.is_rect_visible(response.rect) {
        frame
            .interactive_rects
            .push(response.rect.intersect(ui.clip_rect()));
    }
    let clip = frame.plane.source_rect(ui.clip_rect());
    let node = frame.trace.nodes.last_mut().unwrap();
    node.clip_rect = Some(xlqy_testkit::LogicalRect::from_f32(
        clip.0, clip.1, clip.2, clip.3,
    ));
    node.visible = ui.is_rect_visible(response.rect);
}
