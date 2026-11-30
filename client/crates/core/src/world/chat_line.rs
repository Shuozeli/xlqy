//! One chat or system-log line (`S2cChat`).

#[derive(Clone, PartialEq, Debug, Default)]
pub struct ChatLine {
    pub channel: u8,
    pub from: String,
    pub to: String,
    pub text: String,
    /// The server-tagged RecvSpcGetItem line 「你得到了%s，数量：%d」, which
    /// the 物品提示 option hides (GameClient GameMain.cpp:2347-2352).
    pub item_receipt: bool,
}
