use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use crate::ui;

use super::super::{assets, tooltip, HudFrame};
use super::BOTTOM_Y;

pub(super) fn draw_channels(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, model: &ui::UiModel) {
    image_control(
        ui,
        frame,
        "channel-menu",
        "chat-channel-icon",
        (3.0, 42.0, 12.0, 13.0),
        Some(ui::UiEvent::ChatChannelMenu),
    );
    for (channel, id, label, x) in [
        (ui::ChatChannel::World, "world", xlqy_core::tr!("公"), 18.0),
        (ui::ChatChannel::Map, "map", xlqy_core::tr!("区"), 33.0),
        (ui::ChatChannel::Near, "near", xlqy_core::tr!("近"), 48.0),
        (ui::ChatChannel::Team, "team", xlqy_core::tr!("队"), 63.0),
        (ui::ChatChannel::Guild, "guild", xlqy_core::tr!("帮"), 78.0),
        (ui::ChatChannel::Private, "private", xlqy_core::tr!("私"), 93.0),
    ] {
        channel_control(ui, frame, id, x, channel);
        let rect = frame.rect(x, BOTTOM_Y + 42.0, 12.0, 14.0);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            crate::screen_ui::fonts::source(frame.plane.scale),
            if !model.chat_channel_enabled[usize::from(channel.source_id())] {
                egui::Color32::GRAY
            } else if channel == model.chat_channel {
                egui::Color32::YELLOW
            } else {
                egui::Color32::WHITE
            },
        );
    }
}

pub(super) fn draw_actions(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, model: &ui::UiModel) {
    for (id, asset, rect) in [
        ("enter", "chat-enter", (508.0, 41.0, 14.0, 15.0)),
        ("color", "chat-control", (524.0, 42.0, 12.0, 14.0)),
        ("clear", "chat-control", (539.0, 42.0, 12.0, 14.0)),
    ] {
        let event = match id {
            "enter" => Some(ui::UiEvent::ChatSubmit(model.chat_draft.clone())),
            "color" => Some(ui::UiEvent::ChatColorMenu),
            "clear" => Some(ui::UiEvent::ChatClearRequested),
            _ => None,
        };
        image_control(ui, frame, id, asset, rect, event);
    }
}

fn channel_control(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    id: &str,
    x: f32,
    channel: ui::ChatChannel,
) {
    let source = (x, BOTTOM_Y + 42.0, 12.0, 14.0);
    let semantic = format!("hud.chat.channel.{id}");
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, &semantic, rect);
    let uri = assets::frame_uri(
        "chat-control",
        usize::from(response.is_pointer_button_down_on()),
    );
    let state = assets::paint(ui, uri.clone(), rect);
    if response.clicked() {
        frame.events.push(ui::UiEvent::ChatChannel(channel));
    }
    if response.secondary_clicked() {
        frame
            .events
            .push(ui::UiEvent::ChatChannelFilter(channel.source_id()));
    }
    frame.record(
        semantic.clone(),
        "hud.chat",
        UiNodeKind::Button,
        source,
        vec![UiPaintTrace::Image {
            asset_id: "chat-control".into(),
            mode: UiImageMode::Exact,
        }],
        Some("typed_ui_event"),
    );
    frame.observe_image(&semantic, uri, state);
    frame.observe_interaction(
        &semantic,
        response.hovered(),
        response.is_pointer_button_down_on(),
    );
    tooltip::show(
        ui,
        frame,
        &semantic,
        "hud.chat",
        channel_hint(channel),
        &response,
        true,
    );
}

fn image_control(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    id: &str,
    asset: &str,
    local: (f32, f32, f32, f32),
    event: Option<ui::UiEvent>,
) {
    let source = (local.0, BOTTOM_Y + local.1, local.2, local.3);
    let semantic_id = format!("hud.chat.{id}");
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, &semantic_id, rect);
    let uri = assets::frame_uri(asset, usize::from(response.is_pointer_button_down_on()));
    let state = assets::paint(ui, uri.clone(), rect);
    if response.clicked() {
        if let Some(event) = event.clone() {
            frame.events.push(event);
        }
    }
    frame.record(
        semantic_id.clone(),
        "hud.chat",
        UiNodeKind::Button,
        source,
        vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: UiImageMode::Exact,
        }],
        Some(if event.is_some() {
            "typed_ui_event"
        } else {
            "pending_source_action"
        }),
    );
    frame.observe_image(&semantic_id, uri, state);
    frame.observe_interaction(
        &semantic_id,
        response.hovered(),
        response.is_pointer_button_down_on(),
    );
    tooltip::show(
        ui,
        frame,
        &semantic_id,
        "hud.chat",
        chat_control_hint(id),
        &response,
        true,
    );
}

fn channel_hint(channel: ui::ChatChannel) -> &'static str {
    match channel {
        ui::ChatChannel::World => xlqy_core::tr!("世界频道[ALT+1]"),
        ui::ChatChannel::Map => xlqy_core::tr!("区域频道[ALT+2]"),
        ui::ChatChannel::Near => xlqy_core::tr!("附近频道[ALT+3]"),
        ui::ChatChannel::Team => xlqy_core::tr!("组队频道[ALT+4]"),
        ui::ChatChannel::Guild => xlqy_core::tr!("帮派频道[ALT+5]"),
        ui::ChatChannel::Private => xlqy_core::tr!("私聊频道[ALT+6]"),
    }
}

fn chat_control_hint(id: &str) -> &'static str {
    match id {
        "channel-menu" => xlqy_core::tr!("频道开关"),
        "enter" => xlqy_core::tr!("回车"),
        "color" => xlqy_core::tr!("字体颜色"),
        // Status.cpp:285 gives m_Button[16] the text 删 but no SetHint.
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_source_chat_controls_expose_their_original_hover_text() {
        // Arrange
        let controls = [
            ("channel-menu", "频道开关"),
            ("enter", "回车"),
            ("color", "字体颜色"),
            ("clear", ""),
        ];
        let channels = [
            (ui::ChatChannel::World, "世界频道[ALT+1]"),
            (ui::ChatChannel::Map, "区域频道[ALT+2]"),
            (ui::ChatChannel::Near, "附近频道[ALT+3]"),
            (ui::ChatChannel::Team, "组队频道[ALT+4]"),
            (ui::ChatChannel::Guild, "帮派频道[ALT+5]"),
            (ui::ChatChannel::Private, "私聊频道[ALT+6]"),
        ];

        // Act + Assert
        for (id, expected) in controls {
            assert_eq!(chat_control_hint(id), expected);
        }
        for (channel, expected) in channels {
            assert_eq!(channel_hint(channel), expected);
        }
    }
}
