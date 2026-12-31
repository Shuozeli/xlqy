//! Source `KmMpc::DrawChat` (`KmMpc.cpp:117-138`): translucent dark speech
//! bubble with yellow text (`0xfff0`) floating above speaking players for 10s
//! (`m_ChatTime = 250` ticks * 40 ms) when `SystemOption::OverheadChat` is on.

use bevy::platform::collections::HashMap;

use bevy::prelude::*;

use crate::game_render::WorldVisualRegistry;
use crate::ui;

/// Original `KmNpc`: `m_ChatTime = 250` activations at 25 Hz = 10 seconds.
pub(crate) const BUBBLE_DURATION_SECONDS: f64 = 10.0;
const BUBBLE_HEIGHT: f32 = 14.0;
const BUBBLE_PAD_X: f32 = 6.0;

#[derive(Clone, Debug, PartialEq)]
struct Bubble {
    text: String,
    started_at: f64,
}

#[derive(Default)]
pub(crate) struct OverheadChatState {
    seen_len: usize,
    bubbles: HashMap<String, Bubble>,
}

impl OverheadChatState {
    /// Live bubbles (resource probe).
    pub(crate) fn len(&self) -> usize {
        self.bubbles.len()
    }

    pub(crate) fn observe(&mut self, chat_log: &[ui::ChatLine], now: f64) {
        if chat_log.len() < self.seen_len {
            self.seen_len = 0;
            self.bubbles.clear();
        }
        for line in &chat_log[self.seen_len..] {
            // ChatLog.cpp:327-340: every non-private chat-window line
            // (世界/区域/近/队/帮, channels 0..=4) is also shown over the
            // speaker's head, the player's own lines included.
            if line.channel <= ui::chat_channel::GUILD
                && !line.from.is_empty()
                && !line.text.trim().is_empty()
            {
                self.bubbles.insert(
                    line.from.clone(),
                    Bubble {
                        text: line.text.clone(),
                        started_at: now,
                    },
                );
            }
        }
        self.seen_len = chat_log.len();
        self.bubbles
            .retain(|_, bubble| now >= bubble.started_at && now - bubble.started_at < BUBBLE_DURATION_SECONDS);
    }

    pub(crate) fn active_text(&self, speaker: &str, now: f64) -> Option<&str> {
        let bubble = self.bubbles.get(speaker)?;
        (now >= bubble.started_at && now - bubble.started_at < BUBBLE_DURATION_SECONDS)
            .then_some(bubble.text.as_str())
    }
}

/// Source `KmMpc::DrawChat` Y anchor (`KmMpc.cpp:131-135`):
/// `overlay_top - 32 - (12 if guild) - (20 if on_sale)`.
pub(crate) fn bubble_world_y(overlay_top: f32, has_guild: bool, on_sale: bool) -> f32 {
    let mut y = overlay_top - 32.0;
    if has_guild {
        y -= 12.0;
    }
    if on_sale {
        y -= 20.0;
    }
    y
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw(
    commands: &mut Commands,
    id: &str,
    text: &str,
    world_x: f32,
    overlay_top: f32,
    has_guild: bool,
    on_sale: bool,
    camera: Vec2,
    scale: f32,
    depth: f32,
    registry: &mut WorldVisualRegistry,
    font: &Handle<Font>,
) {
    let displayed = crate::game_ui::theme::display_text(text);
    let text_width = crate::source_font::text_width(&displayed).max(12.0);
    let width = (text_width + BUBBLE_PAD_X * 2.0) * scale;
    let height = BUBBLE_HEIGHT * scale;
    let world_y = bubble_world_y(overlay_top, has_guild, on_sale);
    let screen = Vec2::new(
        (world_x - camera.x) * scale,
        -(world_y - camera.y) * scale,
    );
    registry.upsert(
        commands,
        format!("actor.{id}.chat_bg"),
        (
            Sprite::from_color(
                Color::srgba(0.0, 0.0, 0.0, 15.0 / 32.0),
                Vec2::new(width, height),
            ),
            Transform::from_xyz(screen.x, screen.y, depth + 13.0),
        ),
    );
    registry.upsert(
        commands,
        format!("actor.{id}.chat_text"),
        (
            Text2d::new(displayed),
            TextFont {
                font: font.clone().into(),
                font_size: FontSize::Px(12.0 * scale),
                ..default()
            },
            // Original `KmMpc.cpp:137`: RGB565 `0xfff0` -> yellow `(255, 255, 132)`.
            TextColor(Color::srgb_u8(255, 255, 132)),
            Transform::from_xyz(screen.x, screen.y, depth + 13.5),
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(channel: u8, from: &str, text: &str) -> ui::ChatLine {
        ui::ChatLine {
            channel,
            from: from.into(),
            to: String::new(),
            text: text.into(),
            ..Default::default()
        }
    }

    #[test]
    fn public_channel_messages_create_ten_second_bubbles() {
        // Arrange: ChatLog.cpp:327-340 bubbles every channel but 私聊.
        let mut state = OverheadChatState::default();
        let log = vec![
            line(ui::chat_channel::NEAR, "少侠", "你好"),
            line(ui::chat_channel::WORLD, "江湖人", "世界喊话"),
            line(ui::chat_channel::GUILD, "帮众", "帮派喊话"),
        ];

        // Act
        state.observe(&log, 100.0);

        // Assert
        assert_eq!(state.active_text("少侠", 109.9), Some("你好"));
        assert_eq!(state.active_text("少侠", 110.0), None);
        assert_eq!(state.active_text("江湖人", 100.0), Some("世界喊话"));
        assert_eq!(state.active_text("帮众", 100.0), Some("帮派喊话"));
    }

    #[test]
    fn private_and_system_lines_create_no_bubble() {
        // Arrange
        let mut state = OverheadChatState::default();
        let log = vec![
            line(ui::chat_channel::PRIVATE, "密友", "悄悄话"),
            line(ui::chat_channel::SYSTEM, "系统", "公告"),
        ];

        // Act
        state.observe(&log, 100.0);

        // Assert
        assert_eq!(state.active_text("密友", 100.0), None);
        assert_eq!(state.active_text("系统", 100.0), None);
    }

    #[test]
    fn overhead_bubble_offsets_above_guild_and_vending_sign() {
        assert_eq!(bubble_world_y(200.0, false, false), 168.0);
        assert_eq!(bubble_world_y(200.0, true, false), 156.0);
        assert_eq!(bubble_world_y(200.0, true, true), 136.0);
    }
}
