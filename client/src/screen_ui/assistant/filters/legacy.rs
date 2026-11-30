use super::super::source_controls::observe;
use crate::screen_ui::frame::ScreenFrame;
use bevy_egui::egui;
use xlqy_core::{
    assistant::filters::{Command, LegacyGroup},
    UiEvent,
};

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, groups: &[LegacyGroup]) {
    egui::ScrollArea::vertical()
        .id_salt("assistant.filters.legacy-scroll")
        .max_height(297.0 * frame.plane.scale)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.label(xlqy_core::tr!("旧过滤规则无法等价转换，已原样保留。请逐组核对："));
            ui.label(xlqy_core::tr!("清除只修改草稿，应用设置后才保存；重新载入可撤销。"));
            for group in groups {
                ui.separator();
                ui.label(format!("{}：", group.title));
                for detail in &group.details {
                    ui.label(detail);
                }
                let response = ui.button(xlqy_core::tr!("清除此组旧规则：{}", group.title));
                observe(
                    frame,
                    &format!("assistant.filters.legacy.{}.discard", group.activity),
                    &response,
                    xlqy_core::tr!("清除此组旧规则"),
                    ui.is_enabled(),
                );
                if response.clicked() {
                    frame
                        .events
                        .push(UiEvent::AssistantFilters(Command::DiscardLegacy {
                            activity: group.activity,
                        }));
                }
            }
        });
}
