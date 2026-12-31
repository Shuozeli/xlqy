//! What somebody says, above the head.

use std::collections::HashMap;

use crate::ui;

// ── 6. Overhead Chat Bubbles (`KmMpc::DrawChat`) ────────────────────────────

pub const BUBBLE_DURATION_SECONDS: f64 = 10.0;

#[derive(Clone, Debug)]
struct ChatBubble {
    text: String,
    started_at: f64,
}

#[derive(Default)]
pub struct OverheadChatState {
    seen_len: usize,
    bubbles: HashMap<String, ChatBubble>,
}

impl OverheadChatState {
    pub fn observe(&mut self, chat_log: &[ui::ChatLine], now_sec: f64) {
        if chat_log.len() < self.seen_len {
            self.seen_len = 0;
            self.bubbles.clear();
        }
        for line in &chat_log[self.seen_len..] {
            if line.channel <= ui::chat_channel::GUILD
                && !line.from.is_empty()
                && !line.text.trim().is_empty()
            {
                self.bubbles.insert(
                    line.from.clone(),
                    ChatBubble {
                        text: line.text.clone(),
                        started_at: now_sec,
                    },
                );
            }
        }
        self.seen_len = chat_log.len();
        self.bubbles.retain(|_, b| {
            now_sec >= b.started_at && now_sec - b.started_at < BUBBLE_DURATION_SECONDS
        });
    }

    pub fn active_text(&self, speaker: &str, now_sec: f64) -> Option<&str> {
        let b = self.bubbles.get(speaker)?;
        (now_sec >= b.started_at && now_sec - b.started_at < BUBBLE_DURATION_SECONDS)
            .then_some(b.text.as_str())
    }
}

pub fn bubble_world_y(overlay_top: f32, has_guild: bool, on_sale: bool) -> f32 {
    let mut y = overlay_top - 32.0;
    if has_guild {
        y -= 12.0;
    }
    if on_sale {
        y -= 20.0;
    }
    y
}
