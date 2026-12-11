//! Selected-server world/map chat admission (GameMain.cpp `RecvWorldChat`
//! 3390-3445 and `RecvMapChat` 3447-3490).
//!
//! The selected `GameServer.ini` does not override `公聊收取费用`,
//! `世界频道间隔` or `地图频道间隔`, so the compiled defaults apply: 100 gold
//! per world line and a one-minute repeated-text window on both channels.
//! Near, team, guild and private chat have no admission gate besides
//! `FLAG_FORBID`, which the delivery path already handles.

use xlqy3_shared::chat_channel::{MAP, WORLD};
use xlqy3_shared::models::PlayerState;

/// `m_ChatCost` default (`公聊收取费用`, GameMain.cpp:240).
pub const SOURCE_WORLD_CHAT_COST: u64 = 100;
/// `m_WorldChatTime` default (`世界频道间隔`, GameMain.cpp:242), minutes.
pub const SOURCE_WORLD_CHAT_MINUTES: i32 = 1;
/// `m_MapChatTime` default (`地图频道间隔`, GameMain.cpp:243), minutes.
pub const SOURCE_MAP_CHAT_MINUTES: i32 = 1;
/// Carrying this item waives the world-chat fee; it is never consumed.
pub const SOURCE_WORLD_CHAT_TOKEN: &str = "公聊令牌";

/// Admit one world or map line, applying the source side effects in order:
/// level, repeated text (then recorded), fee, free-line counter.
/// Intentional divergence: the source also refused lines on its abuse list
/// ("请不要使用系统敏感词语发言！谢谢！"); the user removed sensitive-word
/// filtering from every chat channel.
/// Other channels are admitted unchanged.
pub fn admit(player: &mut PlayerState, channel: u8, text: &str) -> Result<(), String> {
    let (minutes, label) = match channel {
        WORLD => {
            if player.progress.level < 20 {
                return Err("20级以下不能使用公聊频道".into());
            }
            (SOURCE_WORLD_CHAT_MINUTES, xlqy3_shared::tr!("世界"))
        }
        MAP => {
            if player.progress.level < 10 {
                return Err("10级以下不能使用区域频道".into());
            }
            (SOURCE_MAP_CHAT_MINUTES, xlqy3_shared::tr!("区域"))
        }
        _ => return Ok(()),
    };
    if repeats_recent_line(&player.conn.source_chat_history, text) {
        return Err(xlqy3_shared::tr!(fmt "{label}频道禁止在{minutes}分钟内重复发言"));
    }
    player
        .conn
        .source_chat_history
        .insert(0, (text.to_string(), minutes));
    if channel == WORLD {
        if player.conn.source_free_world_chat == 0 && !carries_token(player) {
            if player.wallet.gold < SOURCE_WORLD_CHAT_COST {
                return Err("金钱不足，无法进行公聊".into());
            }
            player.wallet.gold -= SOURCE_WORLD_CHAT_COST;
        }
        if player.conn.source_free_world_chat > 0 {
            player.conn.source_free_world_chat -= 1;
        }
    }
    Ok(())
}

/// Source `ClearChatList` once per online minute.
pub fn tick_minute(player: &mut PlayerState) {
    for (_, minutes) in &mut player.conn.source_chat_history {
        if *minutes > 0 {
            *minutes -= 1;
        }
    }
    player
        .conn
        .source_chat_history
        .retain(|(_, minutes)| *minutes != 0);
}

/// Source ten-minute boundary: `m_Check[10]++` (one more free world line).
pub fn grant_free_world_line(player: &mut PlayerState) {
    player.conn.source_free_world_chat = player.conn.source_free_world_chat.saturating_add(1);
}

fn carries_token(player: &PlayerState) -> bool {
    player.inventory.bag.iter().flatten().any(|item| {
        // FindCarryItem skips `IsOutOfDate()` items (GameServer
        // GameMain.cpp:3425, 19621-19633): an expired token is no token.
        item.name == SOURCE_WORLD_CHAT_TOKEN
            && item.quantity >= 1
            && !crate::inventory::is_expired(item, crate::inventory::source_local_day())
    })
}

/// Source `TmNetChat::Text[80]`: the server forces `Text[79] = 0`
/// (GameMain.cpp:3402, 3459) before any check. Cut at the last whole
/// character that fits in `max_bytes` GBK bytes.
pub fn truncate_gbk(text: &str, max_bytes: usize) -> String {
    let mut used = 0;
    let mut end = 0;
    for (index, ch) in text.char_indices() {
        let mut buf = [0u8; 4];
        used += gbk_len(ch.encode_utf8(&mut buf));
        if used > max_bytes {
            return text[..end].to_owned();
        }
        end = index + ch.len_utf8();
    }
    text.to_owned()
}

/// Longest chat text the source wire struct carried (`Text[80]`, NUL ended).
pub const SOURCE_CHAT_TEXT_BYTES: usize = 79;
/// Longest private-chat target (`TmNetChat::To[20]`, NUL ended).
pub const SOURCE_CHAT_TARGET_BYTES: usize = 19;

/// Source `CheckChatText` (GameMain.cpp:18397): a line repeats when more than
/// half of its GBK bytes are characters found in one remembered line. An
/// empty line always counts as a repeat.
fn repeats_recent_line(history: &[(String, i32)], text: &str) -> bool {
    let size = gbk_len(text);
    if size == 0 {
        return true;
    }
    history.iter().any(|(previous, _)| {
        let same: usize = text
            .chars()
            .filter(|character| previous.contains(*character))
            .map(|character| gbk_len(character.encode_utf8(&mut [0; 4])))
            .sum();
        same * 100 / size > 50
    })
}

fn gbk_len(text: &str) -> usize {
    encoding_rs::GBK.encode(text).0.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use xlqy3_shared::models::ItemSlot;

    fn speaker(level: u8, gold: u64) -> PlayerState {
        PlayerState {
            name: "说话者".into(),
            progress: xlqy3_shared::models::PlayerProgress {
                level: level,
                ..Default::default()
            },
            wallet: xlqy3_shared::models::PlayerWallet {
                gold: gold,
                ..Default::default()
            },
            ..PlayerState::default()
        }
    }

    #[test]
    fn world_line_charges_the_source_fee() {
        // Arrange
        let mut player = speaker(20, 150);

        // Act
        let result = admit(&mut player, WORLD, "大家好");

        // Assert
        assert_eq!(result, Ok(()));
        assert_eq!(player.wallet.gold, 50);
    }

    #[test]
    fn world_line_without_fee_is_rejected_after_being_remembered() {
        // Arrange
        let mut player = speaker(20, 99);

        // Act
        let result = admit(&mut player, WORLD, "大家好");

        // Assert
        assert_eq!(result, Err("金钱不足，无法进行公聊".into()));
        assert_eq!(player.wallet.gold, 99);
        assert_eq!(player.conn.source_chat_history.len(), 1);
    }

    #[test]
    fn carried_token_waives_the_fee_without_being_consumed() {
        // Arrange
        let mut player = speaker(20, 0);
        player.inventory.bag[3] = Some(ItemSlot {
            name: SOURCE_WORLD_CHAT_TOKEN.into(),
            quantity: 1,
            ..ItemSlot::default()
        });

        // Act
        let result = admit(&mut player, WORLD, "大家好");

        // Assert
        assert_eq!(result, Ok(()));
        assert_eq!(
            player.inventory.bag[3].as_ref().map(|item| item.quantity),
            Some(1)
        );
    }

    #[test]
    fn expired_token_does_not_waive_the_fee() {
        // Arrange
        let mut player = speaker(20, 150);
        player.inventory.bag[3] = Some(ItemSlot {
            name: SOURCE_WORLD_CHAT_TOKEN.into(),
            quantity: 1,
            expires_at_day: 1,
            ..ItemSlot::default()
        });

        // Act
        let result = admit(&mut player, WORLD, "大家好");

        // Assert
        assert_eq!(result, Ok(()));
        assert_eq!(player.wallet.gold, 50);
    }

    #[test]
    fn chat_text_is_cut_to_79_gbk_bytes_on_a_character_boundary() {
        // Arrange: 40 hanzi are 80 GBK bytes; one ASCII byte leads.
        let text = format!("a{}", "好".repeat(40));

        // Act
        let cut = truncate_gbk(&text, SOURCE_CHAT_TEXT_BYTES);

        // Assert
        assert_eq!(cut, format!("a{}", "好".repeat(39)));
        assert_eq!(gbk_len(&cut), 79);
        assert_eq!(truncate_gbk("short", SOURCE_CHAT_TEXT_BYTES), "short");
    }

    #[test]
    fn free_line_is_spent_before_gold() {
        // Arrange
        let mut player = speaker(20, 500);
        grant_free_world_line(&mut player);

        // Act
        let result = admit(&mut player, WORLD, "大家好");

        // Assert
        assert_eq!(result, Ok(()));
        assert_eq!(player.wallet.gold, 500);
        assert_eq!(player.conn.source_free_world_chat, 0);
    }

    #[test]
    fn repeated_text_is_rejected_until_the_next_minute_boundary() {
        // Arrange
        let mut player = speaker(30, 1_000);
        admit(&mut player, MAP, "收购宝石").unwrap();

        // Act
        let repeated = admit(&mut player, WORLD, "收购宝石啊");
        tick_minute(&mut player);
        let after_minute = admit(&mut player, WORLD, "收购宝石啊");

        // Assert
        assert_eq!(repeated, Err("世界频道禁止在1分钟内重复发言".into()));
        assert_eq!(after_minute, Ok(()));
    }

    #[test]
    fn mostly_different_text_is_not_a_repeat() {
        // Arrange
        let mut player = speaker(30, 0);
        admit(&mut player, MAP, "收购宝石").unwrap();

        // Act
        let result = admit(&mut player, MAP, "出售坐骑");

        // Assert
        assert_eq!(result, Ok(()));
    }

    #[test]
    fn level_gate_precedes_charges() {
        // Arrange
        let mut low = speaker(9, 1_000);

        // Act
        let low_map = admit(&mut low, MAP, "你好");

        // Assert
        assert_eq!(low_map, Err("10级以下不能使用区域频道".into()));
        assert_eq!(low.wallet.gold, 1_000);
        assert!(low.conn.source_chat_history.is_empty());
    }

    #[test]
    fn former_abuse_terms_are_admitted_and_charged() {
        // Arrange
        let mut player = speaker(30, 1_000);

        // Act
        let result = admit(&mut player, WORLD, "卖外挂");

        // Assert
        assert_eq!(result, Ok(()));
        assert_eq!(player.wallet.gold, 1_000 - SOURCE_WORLD_CHAT_COST);
    }

    #[test]
    fn empty_world_line_counts_as_a_repeat() {
        // Arrange
        let mut player = speaker(30, 1_000);

        // Act
        let result = admit(&mut player, WORLD, "");

        // Assert
        assert_eq!(result, Err("世界频道禁止在1分钟内重复发言".into()));
    }

    #[test]
    fn team_guild_and_private_lines_are_not_gated() {
        // Arrange
        let mut player = speaker(1, 0);

        // Act
        let results = [
            xlqy3_shared::chat_channel::TEAM,
            xlqy3_shared::chat_channel::GUILD,
            xlqy3_shared::chat_channel::PRIVATE,
        ]
        .map(|channel| admit(&mut player, channel, ""));

        // Assert
        assert!(results.iter().all(Result::is_ok));
        assert!(player.conn.source_chat_history.is_empty());
    }
}
