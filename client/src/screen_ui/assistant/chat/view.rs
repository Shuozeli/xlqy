use super::super::source_controls::{editable, observe, source_checkbox};
use crate::screen_ui::frame::ScreenFrame;
use bevy_egui::egui;
use xlqy_core::{
    assistant::chat::{Config, Edit},
    UiEvent,
};

pub fn master(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, rect: egui::Rect, enabled: bool) {
    let mut checked = enabled;
    let response = source_checkbox(
        ui,
        rect,
        "assistant.chat.master.control",
        &mut checked,
        xlqy_core::tr!("自动聊天"),
        frame.plane.scale,
    );
    observe(
        frame,
        "assistant.chat.master",
        &response,
        if checked { xlqy_core::tr!("开") } else { xlqy_core::tr!("关") },
        ui.is_enabled(),
    );
    if response.changed() {
        frame
            .events
            .push(UiEvent::AssistantChat(Edit::Enabled(checked)));
    }
}

pub fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, config: &Config) {
    let origin = ui.max_rect().min;
    let s = frame.plane.scale;
    let rect =
        |x, y, w, h| egui::Rect::from_min_size(origin + egui::vec2(x, y) * s, egui::vec2(w, h) * s);
    ui.painter().rect_stroke(
        rect(8.0, 8.0, 409.0, 281.0),
        0.0,
        egui::Stroke::new(s, egui::Color32::GRAY),
        egui::StrokeKind::Inside,
    );
    for (x, y, w, label) in [
        (20.0, 2.0, 64.0, xlqy_core::tr!("聊天设置")),
        (24.0, 34.0, 60.0, xlqy_core::tr!("发言频道：")),
        (192.0, 34.0, 84.0, xlqy_core::tr!("发言间隔时间：")),
        (368.0, 34.0, 20.0, xlqy_core::tr!("秒")),
        (
            24.0,
            64.0,
            370.0,
            xlqy_core::tr!("在下面填写发言内容，每行一句，循环发言："),
        ),
    ] {
        ui.put(rect(x, y, w, 14.0), egui::Label::new(label));
    }
    let names = [xlqy_core::tr!("公聊"), xlqy_core::tr!("区域"), "附近", "组队", "帮派"];
    let parent = ui.layer_id();
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(rect(96.0, 30.0, 81.0, 20.0)),
        |ui| {
            ui.spacing_mut().interact_size.y = 20.0 * s;
            let combo = egui::ComboBox::from_id_salt("assistant.chat.channel")
                .width(81.0 * s)
                .selected_text(
                    names
                        .get(config.channel as usize)
                        .copied()
                        .unwrap_or(xlqy_core::tr!("无效频道")),
                )
                .show_ui(ui, |ui| {
                    // egui only nests layers of the same order (debug assert otherwise).
                    if parent.order == ui.layer_id().order {
                        ui.ctx().set_sublayer(parent, ui.layer_id());
                    }
                    for (index, name) in names.iter().enumerate() {
                        let response = ui.selectable_label(config.channel as usize == index, *name);
                        observe(
                            frame,
                            &format!("assistant.chat.channel.{index}"),
                            &response,
                            name,
                            ui.is_enabled(),
                        );
                        if response.clicked() {
                            frame
                                .events
                                .push(UiEvent::AssistantChat(Edit::Channel(index as u8)));
                        }
                    }
                });
            observe(
                frame,
                "assistant.chat.channel",
                &combo.response,
                names
                    .get(config.channel as usize)
                    .copied()
                    .unwrap_or(xlqy_core::tr!("无效频道")),
                ui.is_enabled(),
            );
        },
    );
    let choices = [10, 20, 30, 40, 50, 60, 100, 200, 300, 500].map(|value| value.to_string());
    if let Some(text) = editable(
        ui,
        frame,
        "assistant.chat.interval",
        rect(280.0, 30.0, 81.0, 20.0),
        &config.interval_seconds.to_string(),
        &choices,
        None,
    ) {
        if let Ok(seconds) = text.parse() {
            frame
                .events
                .push(UiEvent::AssistantChat(Edit::Interval(seconds)));
        }
    }
    let mut text = config.lines.join("\n");
    let memo = rect(24.0, 80.0, 377.0, 193.0);
    ui.scope_builder(egui::UiBuilder::new().max_rect(memo), |ui| {
        egui::ScrollArea::both()
            .id_salt("assistant.chat.memo-scroll")
            .max_width(memo.width())
            .max_height(memo.height())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let response = ui.add_sized(
                    memo.size(),
                    egui::TextEdit::multiline(&mut text)
                        .id(egui::Id::new("assistant.chat.lines"))
                        .desired_width(f32::INFINITY),
                );
                observe(
                    frame,
                    "assistant.chat.lines",
                    &response,
                    &text,
                    ui.is_enabled(),
                );
                // World-input capture must not extend to offscreen Memo content.
                frame.interactive_rects.pop();
                frame
                    .interactive_rects
                    .push(response.rect.intersect(ui.clip_rect()));
                if response.changed() {
                    frame
                        .events
                        .push(UiEvent::AssistantChat(Edit::Lines(text.clone())));
                }
            });
    });
    ui.allocate_rect(rect(0.0, 0.0, 427.0, 297.0), egui::Sense::hover());
}
