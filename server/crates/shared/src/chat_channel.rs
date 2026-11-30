//! Named chat channel ids shared by every server path that emits
//! `S2cMsg::Chat`, derived from the generated FlatBuffers `Channel` enum
//! (schema/protocol/common.fbs), which carries the original
//! GameClient/Src/Channel.h numbers.
//!
//! Original routing (GameServer GameMain.cpp, GameClient ChatLog.cpp):
//! - `SendMsgToSpc`/`SendMsgToLink`/`SendMsgToMap`/`SendMsgToNear`/
//!   `SendMsgToWorld`/`SendFriendMsg` all tag `CH_SYSTEM` with an empty
//!   `From`; the client shows them only in the 【系】 system log.
//! - `SendGmMessage` tags `CH_GM`; the client shows the top 【GM】 line.
//! - `SendTeamMsg` tags `CH_TEAM` from "组队消息"; `SendGroupMsg` tags
//!   `CH_GROUP` from "帮派消息".
//! - `CH_PRIVATE` is only ever a player (or the GM command) talking to one
//!   named recipient. Server notices must never use it.

use crate::models::S2cMsg;
use crate::proto::wrapper::xlqy3::proto::Channel;

pub const WORLD: u8 = Channel::World.0;
pub const MAP: u8 = Channel::Map.0;
pub const NEAR: u8 = Channel::Near.0;
pub const TEAM: u8 = Channel::Team.0;
pub const GUILD: u8 = Channel::Guild.0;
pub const PRIVATE: u8 = Channel::Private.0;
pub const SYSTEM: u8 = Channel::System.0;
pub const GM: u8 = Channel::Gm.0;

/// Sender label of original `SendTeamMsg` notices.
pub const TEAM_NOTICE_SENDER: &str = "组队消息";
/// Sender label of original `SendGroupMsg` notices.
pub const GUILD_NOTICE_SENDER: &str = "帮派消息";

/// Channels a player may speak on (`RecvChat` world..private). System and
/// GM ids are server-only on the selected client wire.
pub const fn is_player_channel(channel: u8) -> bool {
    channel <= PRIVATE
}

/// One original `SendMsgToSpc`-style line: system channel, no sender, no
/// recipient. Kill rewards, item/exp gains, script `SendMsgToSpc`, activity
/// notices and every rejection reason use this.
pub fn system_text(text: impl Into<String>) -> S2cMsg {
    S2cMsg::Chat {
        channel: SYSTEM,
        from: String::new(),
        to: String::new(),
        text: text.into(),
    }
}

/// One original `SendTeamMsg` line: CH_TEAM from "组队消息".
pub fn team_notice(text: impl Into<String>) -> S2cMsg {
    S2cMsg::Chat {
        channel: TEAM,
        from: TEAM_NOTICE_SENDER.into(),
        to: String::new(),
        text: text.into(),
    }
}

/// One original `SendGroupMsg` line.
pub fn guild_notice(guild: &str, text: impl Into<String>) -> S2cMsg {
    S2cMsg::Chat {
        channel: GUILD,
        from: GUILD_NOTICE_SENDER.into(),
        to: guild.into(),
        text: text.into(),
    }
}

/// The tagged RecvSpcGetItem line 「你得到了%s，数量：%d」 (GameClient
/// GameMain.cpp:2347-2352) for an item that entered the bag.
pub fn item_received(item_name: &str, quantity: impl std::fmt::Display) -> S2cMsg {
    S2cMsg::ItemReceived {
        text: crate::tr!("你得到了{}，数量：{}", item_name, quantity),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_received_round_trips_with_its_receipt_tag() {
        // Arrange
        let message = item_received("金创药", 3);

        // Act
        let decoded = crate::encode::decode_s2c(&crate::encode::encode_s2c(&message));

        // Assert
        assert!(matches!(
            decoded,
            Ok(S2cMsg::ItemReceived { ref text }) if text == "你得到了金创药，数量：3"
        ));
    }

    #[test]
    fn channel_ids_match_original_channel_header() {
        // Arrange
        let expected = [0, 1, 2, 3, 4, 5, 6, 7];

        // Act
        let actual = [WORLD, MAP, NEAR, TEAM, GUILD, PRIVATE, SYSTEM, GM];

        // Assert: GameClient/Src/Channel.h CH_WORLD..CH_GM.
        assert_eq!(actual, expected);
    }

    #[test]
    fn system_text_is_an_unaddressed_system_line() {
        // Arrange
        let text = "你得到了100经验";

        // Act
        let message = system_text(text);

        // Assert
        assert!(matches!(
            message,
            S2cMsg::Chat { channel: SYSTEM, ref from, ref to, text: ref line }
                if from.is_empty() && to.is_empty() && line == text
        ));
    }

    #[test]
    fn system_text_round_trips_through_flatbuffers_as_system() {
        // Arrange
        let message = system_text("恭喜『甲』升到了10级");

        // Act
        let decoded = crate::encode::decode_s2c(&crate::encode::encode_s2c(&message));

        // Assert
        assert!(matches!(
            decoded,
            Ok(S2cMsg::Chat { channel: SYSTEM, ref from, ref to, .. })
                if from.is_empty() && to.is_empty()
        ));
    }

    #[test]
    fn guild_notice_uses_source_group_sender() {
        // Arrange
        let guild = "青龙帮";

        // Act
        let message = guild_notice(guild, "恭喜甲加入了『青龙帮』");

        // Assert
        assert!(matches!(
            message,
            S2cMsg::Chat { channel: GUILD, ref from, ref to, .. }
                if from == GUILD_NOTICE_SENDER && to == guild
        ));
    }

    #[test]
    fn only_world_through_private_are_player_channels() {
        // Arrange
        let channels = [WORLD, PRIVATE, SYSTEM, GM];

        // Act
        let allowed = channels.map(is_player_channel);

        // Assert
        assert_eq!(allowed, [true, true, false, false]);
    }
}
