//! Source `SendMsgToNear` (GameServer/Src/GameMain.cpp:6561-6569): one
//! `CH_SYSTEM` line, no sender, to every player on the map within the
//! `SendMapMsg` `NEAR_WIDTH x NEAR_HEIGHT` rectangle of a point, the actor
//! included.

use super::{World, SOURCE_PLAYER_BROADCAST_HEIGHT, SOURCE_PLAYER_BROADCAST_WIDTH};

impl World {
    /// Names of the connected players `SendMapMsg` reaches from `(x, y)`.
    pub(crate) fn source_near_recipients(&self, map: &str, x: u16, y: u16) -> Vec<String> {
        let mut names: Vec<String> = self
            .online
            .values()
            .filter(|player| {
                player.map == map
                    && player.x.abs_diff(x) < SOURCE_PLAYER_BROADCAST_WIDTH
                    && player.y.abs_diff(y) < SOURCE_PLAYER_BROADCAST_HEIGHT
                    && self.session_message_senders.contains_key(&player.name)
            })
            .map(|player| player.name.clone())
            .collect();
        names.sort();
        names
    }

    /// Send one source `SendMsgToNear` system line.
    pub(crate) fn send_system_near(&self, map: &str, x: u16, y: u16, text: &str) {
        let message = xlqy3_shared::chat_channel::system_text(text);
        for name in self.source_near_recipients(map, x, y) {
            if let Some(sender) = self.session_message_senders.get(&name) {
                let _ = sender.send(message.clone());
            }
        }
    }
}

#[cfg(test)]
#[path = "near_notice_tests.rs"]
mod tests;
