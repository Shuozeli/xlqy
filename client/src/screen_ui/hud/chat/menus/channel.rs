use bevy_egui::egui;
use xlqy_testkit::UiNodeKind;

use crate::ui;

use super::super::super::HudFrame;

pub(crate) fn draw(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, model: &ui::UiModel) {
    let panel_source = (10.0, 401.0, 72.0, 176.0);
    let panel = frame.rect(
        panel_source.0,
        panel_source.1,
        panel_source.2,
        panel_source.3,
    );
    ui.painter()
        .rect_filled(panel, 0.0, egui::Color32::from_rgb(8, 20, 22));
    ui.painter().rect_stroke(
        panel,
        0.0,
        (1.0, egui::Color32::from_rgb(151, 127, 72)),
        egui::StrokeKind::Inside,
    );
    frame.interactive_rects.push(panel);
    frame.record(
        "hud.chat.channel-menu.panel",
        "hud.chat",
        UiNodeKind::Window,
        panel_source,
        Vec::new(),
        Some("typed_ui_event"),
    );
    for (index, channel) in [
        ui::ChatChannel::World,
        ui::ChatChannel::Map,
        ui::ChatChannel::Near,
        ui::ChatChannel::Team,
        ui::ChatChannel::Guild,
        ui::ChatChannel::Private,
    ]
    .into_iter()
    .enumerate()
    {
        let y = 446.0 + index as f32 * 22.0;
        // Keep the channel select hitbox strictly left of the filter checkbox
        // so toggling the filter never also changes the active send channel.
        let row = frame.rect(11.0, y, 54.0, 21.0);
        let semantic = format!("hud.chat.channel-menu.row.{index}");
        let response = frame.interact(ui, &semantic, row);
        if response.clicked() {
            frame.events.push(ui::UiEvent::ChatChannel(channel));
        }
        let filter = frame.rect(67.0, y + 4.0, 12.0, 12.0);
        let filter_id = format!("{semantic}.filter");
        if frame.interact(ui, &filter_id, filter).clicked() {
            frame
                .events
                .push(ui::UiEvent::ChatChannelSwitch(channel.source_id()));
        }
        let enabled = model.chat_channel_enabled[index];
        ui.painter().text(
            frame.rect(15.0, y, 48.0, 21.0).center(),
            egui::Align2::CENTER_CENTER,
            source_menu_label(channel),
            crate::screen_ui::fonts::source(frame.plane.scale),
            if channel == model.chat_channel {
                egui::Color32::YELLOW
            } else if enabled {
                egui::Color32::WHITE
            } else {
                egui::Color32::GRAY
            },
        );
        ui.painter().rect_stroke(
            filter,
            0.0,
            (1.0, egui::Color32::GRAY),
            egui::StrokeKind::Inside,
        );
        if enabled {
            ui.painter().line_segment(
                [filter.left_bottom(), filter.right_top()],
                (1.0, egui::Color32::LIGHT_GREEN),
            );
        }
        frame.record(
            semantic,
            "hud.chat.channel-menu.panel",
            UiNodeKind::Button,
            (11.0, y, 54.0, 21.0),
            Vec::new(),
            Some("typed_ui_event"),
        );
    }
    for (index, (label, event)) in [
        (xlqy_core::tr!("我的坐标"), ui::UiEvent::ChatInsertMyPlace),
        (xlqy_core::tr!("快捷短语"), ui::UiEvent::ChatPhraseMenu),
    ]
    .into_iter()
    .enumerate()
    {
        let source = (11.0, 402.0 + index as f32 * 22.0, 70.0, 21.0);
        let row = frame.rect(source.0, source.1, source.2, source.3);
        let semantic = format!("hud.chat.channel-menu.insert.{index}");
        let response = frame.interact(ui, &semantic, row);
        if response.clicked() {
            frame.events.push(event);
            frame.events.push(ui::UiEvent::ChatChannelMenu);
        }
        ui.painter().text(
            row.center(),
            egui::Align2::CENTER_CENTER,
            label,
            crate::screen_ui::fonts::source(frame.plane.scale),
            if response.hovered() { egui::Color32::YELLOW } else { egui::Color32::WHITE },
        );
        frame.record(
            semantic,
            "hud.chat.channel-menu.panel",
            UiNodeKind::Button,
            source,
            Vec::new(),
            Some("typed_ui_event"),
        );
    }
    let clicked_outside = ui.input(|input| {
        input.pointer.any_click()
            && input
                .pointer
                .latest_pos()
                .is_some_and(|position| !panel.contains(position))
    });
    if clicked_outside {
        frame.events.push(ui::UiEvent::ChatChannelMenu);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen_ui::root::SourcePlane;

    #[test]
    fn channel_filter_click_does_not_switch_channel_and_outside_click_dismisses() {
        let ctx = egui::Context::default();
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let plane = SourcePlane::from_viewport(viewport);
        let model = ui::UiModel::default();
        let render_once = |input: egui::RawInput| {
            let mut interactive = Vec::new();
            let mut events = Vec::new();
            let mut trace = xlqy_testkit::UiRenderTree::default();
            let _ = ctx.run_ui(input, |_ui| {
                egui::Area::new("test.hud.channel".into())
                    .fixed_pos(egui::Pos2::ZERO)
                    .show(&ctx, |ui| {
                        ui.set_min_size(viewport.size());
                        let mut frame =
                            HudFrame::new(plane, &mut interactive, &mut events, &mut trace);
                        draw(ui, &mut frame, &model);
                    });
            });
            events
        };

        // Initial layout frame so widget rects exist.
        let _ = render_once(egui::RawInput {
            screen_rect: Some(viewport),
            ..Default::default()
        });

        // Click the filter toggle on row 1 (Map channel): x=72 is inside filter [67..79]
        // and outside channel row [11..65]. Hover frame first so egui binds the widget.
        let filter_pos = egui::pos2(72.0, 446.0 + 22.0 + 10.0);
        let _ = render_once(egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![egui::Event::PointerMoved(filter_pos)],
            ..Default::default()
        });
        let _ = render_once(egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![egui::Event::PointerButton {
                pos: filter_pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        });
        let last_events = render_once(egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![egui::Event::PointerButton {
                pos: filter_pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        });
        assert!(matches!(
            last_events.as_slice(),
            [ui::UiEvent::ChatChannelSwitch(id)] if *id == ui::ChatChannel::Map.source_id()
        ));

        // Clicking outside the menu panel dismisses it.
        let outside = egui::pos2(300.0, 300.0);
        let _ = render_once(egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![egui::Event::PointerMoved(outside)],
            ..Default::default()
        });
        let _ = render_once(egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![egui::Event::PointerButton {
                pos: outside,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        });
        let last_events = render_once(egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![egui::Event::PointerButton {
                pos: outside,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        });
        assert!(matches!(
            last_events.as_slice(),
            [ui::UiEvent::ChatChannelMenu]
        ));
    }
}

/// Channel.cpp:30-35 menu captions. `ChatChannel::name` stays the identity
/// key that chat commands parse, so the menu has its own source labels.
fn source_menu_label(channel: ui::ChatChannel) -> String {
    match channel {
        ui::ChatChannel::World => xlqy_core::tr!("世界频道"),
        ui::ChatChannel::Map => xlqy_core::tr!("区域频道"),
        ui::ChatChannel::Near => xlqy_core::tr!("附近频道"),
        ui::ChatChannel::Team => xlqy_core::tr!("队伍频道"),
        ui::ChatChannel::Guild => xlqy_core::tr!("帮派频道"),
        ui::ChatChannel::Private => xlqy_core::tr!("私聊频道"),
    }
    .to_string()
}
