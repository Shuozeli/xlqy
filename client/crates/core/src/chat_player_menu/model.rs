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
}

impl ChatPlayerAction {
    /// Menu order, top to bottom.
    pub const ALL: [Self; 5] = [
        Self::Whisper,
        Self::Friend,
        Self::Block,
        Self::Team,
        Self::Apply,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Whisper => crate::tr!("私聊"),
            Self::Friend => crate::tr!("好友"),
            Self::Block => crate::tr!("屏蔽"),
            Self::Team => crate::tr!("组队"),
            Self::Apply => crate::tr!("申请"),
        }
    }

    /// Name-addressed server verb; `None` for the local whisper target.
    pub fn verb(self) -> Option<&'static str> {
        match self {
            Self::Whisper => None,
            Self::Friend => Some("friendadd"),
            Self::Block => Some("blockadd"),
            Self::Team => Some("teaminvite"),
            Self::Apply => Some("teamapply"),
        }
    }
}
