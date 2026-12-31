//! One chat or system-log line (`S2cChat`).

/// What a system line is about, so that the player can hide the kinds he does
/// not want. The server tells it (`SystemKind`), and the client for the lines
/// it writes itself; the text is never read for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SystemLineKind {
    /// Not told, as from an older server. Always shown.
    #[default]
    Other,
    /// To everybody. Always shown.
    Announcement,
    /// Why something did not happen.
    Refusal,
    /// An item that came in (`ChatLine::item_receipt`).
    Loot,
    /// Experience, money and the like.
    Gain,
    Assistant,
    /// Friends, partner, team, guild.
    Social,
    /// Non-urgent other-player lucky/achievement broadcasts (他人喜报).
    Celebration,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct ChatLine {
    pub channel: u8,
    pub from: String,
    pub to: String,
    pub text: String,
    /// The server-tagged RecvSpcGetItem line 「你得到了%s，数量：%d」, which
    /// the 物品提示 option hides (GameClient GameMain.cpp:2347-2352).
    pub item_receipt: bool,
    /// What a system line is about; [`ChatLine::kind`] is the one to read.
    pub system_kind: SystemLineKind,
    /// What the speaker shows; the text names it as "[name]".
    pub shown: Option<std::sync::Arc<super::ItemInstance>>,
    /// Grows along the log from 1, set by `chat_route::push_capped_line`. A refusal
    /// that repeats the last line adds no line but raises that line's number,
    /// so a surface that shows only news (the phone's window strip) sees it.
    pub serial: u64,
}

impl ChatLine {
    pub fn kind(&self) -> SystemLineKind {
        if self.item_receipt {
            SystemLineKind::Loot
        } else {
            self.system_kind
        }
    }
}
