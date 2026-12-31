/// Original `ChatMenu.cpp` actions opened from a chat sender name, plus
/// `Apply`: the source 组队 item opened `SeeTeam.cpp`, whose two choices were
/// 邀请加入 (our `Team`) and 申请加入 (our `Apply`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatPlayerAction {
    Whisper,
    Friend,
    Block,
    Team,
    Apply,
    /// 入帮: asks the player into my guild.
    Guild,
    /// Puts "@name" into the line being written.
    Mention,
}

impl ChatPlayerAction {
    /// Menu order, top to bottom.
    pub const ALL: [Self; 7] = [
        Self::Whisper,
        Self::Friend,
        Self::Block,
        Self::Team,
        Self::Apply,
        Self::Guild,
        Self::Mention,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Whisper => crate::tr!("私聊"),
            Self::Mention => crate::tr!("@TA"),
            Self::Friend => crate::tr!("好友"),
            Self::Block => crate::tr!("屏蔽"),
            Self::Team => crate::tr!("组队"),
            Self::Apply => crate::tr!("申请"),
            Self::Guild => crate::tr!("入帮"),
        }
    }

    /// Name-addressed server verb; `None` for what only this client does.
    pub fn verb(self) -> Option<&'static str> {
        match self {
            Self::Whisper | Self::Mention => None,
            Self::Friend => Some("friendadd"),
            Self::Block => Some("blockadd"),
            Self::Team => Some("teaminvite"),
            Self::Apply => Some("teamapply"),
            Self::Guild => Some("guild-invite"),
        }
    }
}
