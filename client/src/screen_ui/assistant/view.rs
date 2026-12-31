use crate::{
    assistant,
    screen_ui::frame::ScreenFrame,
    ui::{AssistantTab, AssistantView, WorldSnapshot},
};
use bevy_egui::egui;
use xlqy_testkit::UiNodeKind;

pub fn draw(
    context: &egui::Context,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    data: &AssistantView,
) {
    let server = crate::ASSISTANT_SERVER_VIEW.lock().unwrap().clone();
    super::window::draw(context, frame, world, data, &server);
}

/// Tabs not yet migrated retain their functional controls inside a bounded,
/// independently scrollable page. They must not enlarge the source tool window.
pub(super) fn draw_body(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    _world: &WorldSnapshot,
    data: &AssistantView,
    server: &assistant::AssistantServerStatus,
) {
    if data.selected_tab == AssistantTab::Statistics {
        let clearing = (server.statistics_change == xlqy_app::StatisticsChange::Clear)
            .then_some(server.notes.statistics)
            .flatten();
        super::statistics::draw(ui, frame, &server.statistics_view(), clearing);
        return;
    }
    if data.selected_tab == AssistantTab::Items {
        super::items::draw(ui, frame, &data.items);
        return;
    }
    if data.selected_tab == AssistantTab::Tasks {
        super::tasks::draw(ui, frame, &data.tasks);
        return;
    }
    if data.selected_tab == AssistantTab::Filters {
        ui.add_enabled_ui(
            server.config_editor.editable()
                && server.config_editor.config_version
                    == xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
            |ui| {
                super::filters::draw(ui, frame, &server.config_editor.filter_view());
            },
        );
        return;
    }
    if data.selected_tab == AssistantTab::Chat {
        ui.add_enabled_ui(server.config_editor.editable(), |ui| {
            super::chat::draw(ui, frame, &server.config_editor.draft.chat);
        });
        return;
    }
    if data.selected_tab == AssistantTab::Protection {
        ui.add_enabled_ui(server.config_editor.editable(), |ui| {
            super::medicine::draw(
                ui,
                frame,
                &server.config_editor.draft.medicine,
                &data.medicine_choices,
            );
            super::protection::draw(ui, frame, &server.config_editor.draft);
        });
        return;
    }
    if data.selected_tab == AssistantTab::Skills {
        ui.add_enabled_ui(server.config_editor.editable(), |ui| {
            super::skills::draw(ui, frame, &server.config_editor.draft);
        });
        return;
    }
    egui::ScrollArea::both()
        .id_salt("assistant.page.contents")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // While it waits, the ring says so (`loading_ring`).
            let waits = server.config_editor.saving || server.config_editor.syncing;
            if !waits && !server.config_editor.feedback.is_empty() {
                ui.label(&server.config_editor.feedback);
            }
            match data.selected_tab {
                AssistantTab::Basic => super::basic::draw(
                    ui,
                    frame,
                    server,
                    data.show_life,
                    data.learning_discipline,
                    data.exchange_kind,
                ),
                _ => {
                    ui.label(xlqy_core::tr!(
                        "{} 使用服务端 typed 配置。",
                        data.selected_tab.title()
                    ));
                }
            }
        });
}

pub(super) fn record_control(
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: egui::Rect,
    enabled: bool,
) {
    frame.interactive_rects.push(rect);
    frame.record(
        id,
        "window.Assistant",
        UiNodeKind::Button,
        frame.plane.source_rect(rect),
        Vec::new(),
        Some(if enabled {
            "typed_ui_event"
        } else {
            "disabled"
        }),
    );
}
