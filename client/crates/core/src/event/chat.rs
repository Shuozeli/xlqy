//! Which chat channel, box and list an event means.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatChannel {
    World,
    Map,
    #[default]
    Near,
    Team,
    Guild,
    Private,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatFocus {
    #[default]
    None,
    Draft,
    Target,
    /// The input of the chat popup, which writes the same line.
    Popup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatHistoryKind {
    Target,
    Draft,
}

impl ChatChannel {
    pub fn name(self) -> &'static str {
        match self {
            ChatChannel::World => "世界",
            ChatChannel::Map => "本图",
            ChatChannel::Near => "附近",
            ChatChannel::Team => "组队",
            ChatChannel::Guild => "帮派",
            ChatChannel::Private => "私聊",
        }
    }

    pub const fn source_id(self) -> u8 {
        match self {
            ChatChannel::World => crate::chat_channel::WORLD,
            ChatChannel::Map => crate::chat_channel::MAP,
            ChatChannel::Near => crate::chat_channel::NEAR,
            ChatChannel::Team => crate::chat_channel::TEAM,
            ChatChannel::Guild => crate::chat_channel::GUILD,
            ChatChannel::Private => crate::chat_channel::PRIVATE,
        }
    }
}
