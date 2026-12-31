//! Original chat-line routing (GameClient ChatLog.cpp `ChatText`,
//! SystemLog.cpp `AddLog`). Channel ids are the GameClient/Src/Channel.h
//! numbers carried by the FlatBuffers `Channel` enum; xlqy-wire asserts the
//! constants below equal the generated schema values.

use crate::ChatLine;

/// Named source channel ids. Never compare chat lines against bare numbers.
pub mod chat_channel {
    pub const WORLD: u8 = 0;
    pub const MAP: u8 = 1;
    pub const NEAR: u8 = 2;
    pub const TEAM: u8 = 3;
    pub const GUILD: u8 = 4;
    pub const PRIVATE: u8 = 5;
    pub const SYSTEM: u8 = 6;
    pub const GM: u8 = 7;
}

/// ChatLog.cpp `szChannel` prefixes for the chat-window channels 0..=5.
pub const CHAT_WINDOW_TAGS: [&str; 6] = ["公", "区", "近", "队", "派", "私"];

/// Which original window paints one received line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatRoute {
    /// KmChatLog list (公/区/近/队/派/私), filtered by the channel switches.
    ChatWindow,
    /// KmSystemLog 【系】 feed: every server `SendMsgTo*` notice and every
    /// local `GM_SYS_MSG`.
    SystemLog,
    /// The single 【GM】 banner line above the chat window (`m_GmLog`).
    GmBanner,
}

/// ChatText: CH_GM -> banner, CH_SYSTEM -> system log, 0..=5 -> chat window.
/// Unknown ids are not painted anywhere (fail closed).
pub const fn chat_route(channel: u8) -> Option<ChatRoute> {
    match channel {
        chat_channel::GM => Some(ChatRoute::GmBanner),
        chat_channel::SYSTEM => Some(ChatRoute::SystemLog),
        chat_channel::WORLD..=chat_channel::PRIVATE => Some(ChatRoute::ChatWindow),
        _ => None,
    }
}

pub fn routes_to(line: &ChatLine, route: ChatRoute) -> bool {
    chat_route(line.channel) == Some(route)
}

/// ChatText label for a chat-window line: the speaker's own private line is
/// "你对X说", everything else is "【频】发言者：内容".
///
/// Intentional divergence: chat emotes are removed. The source drew `#` plus
/// two hex digits (KmImgEmote::GetImgIndex, e.g. `#1E`) as a face image and
/// swallowed other `#` bytes; without a palette nothing can produce a face
/// code, so every byte the speaker typed is shown verbatim as plain text.
pub fn chat_window_label(line: &ChatLine, me: &str) -> String {
    let tag = CHAT_WINDOW_TAGS
        .get(usize::from(line.channel))
        .copied()
        .unwrap_or("?");
    let text = &line.text;
    if line.channel == chat_channel::PRIVATE && line.from == me {
        crate::tr!("【{tag}】你对{}说：{text}", line.to)
    } else {
        format!("【{tag}】{}：{text}", line.from)
    }
}

/// SystemLog.cpp AddLog prefix.
pub fn system_log_label(line: &ChatLine) -> String {
    crate::tr!("【系】{}", line.text)
}

/// ChatLog.cpp CH_GM prefix.
pub fn gm_banner_label(line: &ChatLine) -> String {
    format!("【GM】{}", line.text)
}

/// The 28 palette colours a chat channel can be given (`UiModel::chat_colors`).
const CHAT_COLORS: [(u8, u8, u8); 28] = [
    (158, 11, 14),
    (171, 160, 0),
    (0, 166, 81),
    (0, 174, 239),
    (255, 0, 0),
    (255, 255, 0),
    (0, 255, 0),
    (0, 255, 255),
    (50, 150, 255),
    (236, 0, 146),
    (246, 150, 121),
    (196, 223, 155),
    (125, 167, 217),
    (255, 0, 255),
    (242, 108, 79),
    (163, 211, 156),
    (122, 204, 200),
    (242, 101, 34),
    (199, 178, 154),
    (255, 255, 255),
    (0, 191, 243),
    (247, 148, 29),
    (198, 156, 109),
    (205, 205, 205),
    (135, 129, 189),
    (189, 140, 191),
    (244, 154, 193),
    (242, 109, 125),
];

/// One palette colour as RGB; an unknown index is white.
pub fn chat_color(index: u8) -> (u8, u8, u8) {
    CHAT_COLORS
        .get(usize::from(index))
        .copied()
        .unwrap_or((255, 255, 255))
}

/// Each tip option gates exactly one source line (CHAT-10):
/// 好友上下线提示 gates 「好友『%s』上线了/下线了」 (GameMain.cpp:1435-1447),
/// matched by its whole template; 物品提示 gates the RecvSpcGetItem line
/// 「你得到了%s，数量：%d」 (GameMain.cpp:2347-2352), which the server tags
/// as `item_receipt` (WORLD-11), never the 你得到了N仙币/经验/元神 stat lines.
/// 金钱提示 (m_GoldTip) is stored but never read, so it gates nothing.
pub fn system_log_option_allows(options: &[bool; 26], line: &ChatLine) -> bool {
    let off = |option: crate::SystemOption| !options[option.index()];
    let hidden = (off(crate::SystemOption::FriendPresenceTip) && is_friend_presence(&line.text))
        || (off(crate::SystemOption::ItemAcquisitionTip) && line.item_receipt);
    !hidden
}

/// The options that hide single lines of the 【系】 box let this one through.
/// They are about system lines only, whatever a player may write.
pub fn options_allow(options: &[bool; 26], line: &ChatLine) -> bool {
    !routes_to(line, ChatRoute::SystemLog) || system_log_option_allows(options, line)
}

/// Whether `text` is the 上线了/下线了 line of some friend, as the client
/// writes it in the language of the interface.
fn is_friend_presence(text: &str) -> bool {
    const NAME: char = '\0';
    let templates = [
        crate::tr!("好友『{}』上线了", NAME),
        crate::tr!("好友『{}』下线了", NAME),
    ];
    templates.iter().any(|template| {
        template
            .split_once(NAME)
            .is_some_and(|(head, tail)| text.starts_with(head) && text.ends_with(tail))
    })
}

/// Lines each original list keeps (ChatLog.cpp:301-305, SystemLog.cpp:208-212).
pub const LOG_LINE_CAP: usize = 1000;

/// Append one received line, numbered after the last one. KmChatLog and KmSystemLog each cap their own
/// list at 1000, so only the oldest lines of the new line's route are evicted.
pub fn push_capped_line(log: &mut Vec<ChatLine>, mut line: ChatLine) {
    let route = chat_route(line.channel);
    line.serial = log.last().map_or(0, |last| last.serial) + 1;
    log.push(line);
    let same_route = log
        .iter()
        .filter(|line| chat_route(line.channel) == route)
        .count();
    let mut excess = same_route.saturating_sub(LOG_LINE_CAP);
    if excess > 0 {
        log.retain(|line| {
            let evict = excess > 0 && chat_route(line.channel) == route;
            excess -= usize::from(evict);
            !evict
        });
    }
}

/// Status.cpp:22-26 OnClearChatClick clears the chat and system lists only;
/// the 【GM】 banner (`m_GmLog`) keeps its latest line.
pub fn clear_chat_and_system_lines(log: &mut Vec<ChatLine>) {
    let banner = log
        .iter()
        .rev()
        .find(|line| routes_to(line, ChatRoute::GmBanner))
        .cloned();
    log.clear();
    log.extend(banner);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_lines_beyond_the_cap_never_evict_chat_history() {
        // Arrange
        let mut log = vec![line(chat_channel::WORLD, "甲", "", "早")];
        for index in 0..LOG_LINE_CAP {
            log.push(line(chat_channel::SYSTEM, "", "", &index.to_string()));
        }

        // Act
        push_capped_line(&mut log, line(chat_channel::SYSTEM, "", "", "新"));

        // Assert
        assert_eq!(log.len(), LOG_LINE_CAP + 1);
        assert_eq!(log[0].text, "早");
        assert_eq!(log[1].text, "1");
        assert_eq!(log.last().unwrap().text, "新");
    }

    #[test]
    fn each_line_gets_the_number_after_the_last_one() {
        // Arrange
        let mut log = Vec::new();

        // Act
        for text in ["一", "一", "二"] {
            push_capped_line(&mut log, line(chat_channel::SYSTEM, "", "", text));
        }

        // Assert
        let numbers: Vec<_> = log.iter().map(|line| line.serial).collect();
        assert_eq!(numbers, [1, 2, 3]);
    }

    #[test]
    fn clearing_the_chat_keeps_the_latest_gm_banner_line() {
        // Arrange
        let mut log = vec![
            line(chat_channel::GM, "", "", "旧公告"),
            line(chat_channel::WORLD, "甲", "", "早"),
            line(chat_channel::GM, "", "", "新公告"),
            line(chat_channel::SYSTEM, "", "", "你得到了30经验"),
        ];

        // Act
        clear_chat_and_system_lines(&mut log);

        // Assert
        assert_eq!(log, vec![line(chat_channel::GM, "", "", "新公告")]);
    }

    fn line(channel: u8, from: &str, to: &str, text: &str) -> ChatLine {
        ChatLine {
            channel,
            from: from.into(),
            to: to.into(),
            text: text.into(),
            ..Default::default()
        }
    }

    #[test]
    fn the_friend_tip_option_hides_its_lines_in_both_languages() {
        // Arrange
        use crate::i18n::{with_ui_locale, Locale};
        let mut options = [true; 26];
        options[crate::SystemOption::FriendPresenceTip.index()] = false;
        let chinese = line(chat_channel::SYSTEM, "", "", "好友『小明』上线了");
        let english = with_ui_locale(Locale::En, || {
            line(
                chat_channel::SYSTEM,
                "",
                "",
                &crate::tr!("好友『{}』下线了", "小明"),
            )
        });
        let other = line(chat_channel::SYSTEM, "", "", "你得到了30经验");

        // Act
        let shown = [
            system_log_option_allows(&options, &chinese),
            with_ui_locale(Locale::En, || system_log_option_allows(&options, &english)),
            system_log_option_allows(&options, &other),
        ];

        // Assert
        assert_ne!(english.text, "好友『小明』下线了");
        assert_eq!(shown, [false, false, true]);
    }

    #[test]
    fn system_channel_routes_to_system_log_not_chat_window() {
        // Arrange
        let reward = line(chat_channel::SYSTEM, "", "", "你得到了30经验");

        // Act
        let route = chat_route(reward.channel);

        // Assert
        assert_eq!(route, Some(ChatRoute::SystemLog));
        assert!(!routes_to(&reward, ChatRoute::ChatWindow));
    }

    #[test]
    fn gm_channel_routes_to_banner() {
        // Arrange
        let channel = chat_channel::GM;

        // Act
        let route = chat_route(channel);

        // Assert
        assert_eq!(route, Some(ChatRoute::GmBanner));
    }

    #[test]
    fn player_channels_route_to_chat_window() {
        // Arrange
        let channels = [
            chat_channel::WORLD,
            chat_channel::MAP,
            chat_channel::NEAR,
            chat_channel::TEAM,
            chat_channel::GUILD,
            chat_channel::PRIVATE,
        ];

        // Act
        let routes = channels.map(chat_route);

        // Assert
        assert!(routes
            .iter()
            .all(|route| *route == Some(ChatRoute::ChatWindow)));
    }

    #[test]
    fn unknown_channel_is_not_painted() {
        // Arrange
        let channel = 8;

        // Act
        let route = chat_route(channel);

        // Assert
        assert_eq!(route, None);
    }

    #[test]
    fn own_private_line_is_labelled_as_said_to_target() {
        // Arrange
        let sent = line(chat_channel::PRIVATE, "甲", "乙", "你好");

        // Act
        let label = chat_window_label(&sent, "甲");

        // Assert
        assert_eq!(label, "【私】你对乙说：你好");
    }

    #[test]
    fn received_private_line_is_labelled_with_sender() {
        // Arrange
        let received = line(chat_channel::PRIVATE, "乙", "甲", "你好");

        // Act
        let label = chat_window_label(&received, "甲");

        // Assert
        assert_eq!(label, "【私】乙：你好");
    }

    #[test]
    fn system_line_is_labelled_with_system_prefix() {
        // Arrange
        let notice = line(chat_channel::SYSTEM, "", "", "恭喜『甲』升到了10级");

        // Act
        let label = system_log_label(&notice);

        // Assert
        assert_eq!(label, "【系】恭喜『甲』升到了10级");
    }

    #[test]
    fn chat_window_label_shows_source_emote_codes_as_plain_text() {
        // Arrange
        let received = line(
            chat_channel::WORLD,
            "乙",
            "",
            "你好#1E世界#ef 第#1名 #G1 结尾#",
        );

        // Act
        let label = chat_window_label(&received, "甲");

        // Assert
        assert_eq!(label, "【公】乙：你好#1E世界#ef 第#1名 #G1 结尾#");
    }
}
