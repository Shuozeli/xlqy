use crate::chat_route::chat_channel;
use crate::{ChatChannel, ChatLine};

/// One tab of the chat window, in the order they stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatTab {
    /// Every kind of line the player left switched on.
    #[default]
    Overview,
    World,
    Map,
    Near,
    Team,
    Guild,
    Private,
    System,
    Loot,
}

impl ChatTab {
    pub const ALL: [Self; 9] = [
        Self::Overview,
        Self::World,
        Self::Map,
        Self::Near,
        Self::Team,
        Self::Guild,
        Self::Private,
        Self::System,
        Self::Loot,
    ];
    /// The kinds of line the overview can show or leave out.
    pub const KINDS: [Self; 8] = [
        Self::World,
        Self::Map,
        Self::Near,
        Self::Team,
        Self::Guild,
        Self::Private,
        Self::System,
        Self::Loot,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Overview => crate::tr!("综合"),
            Self::World => crate::tr!("世界"),
            Self::Map => crate::tr!("本图"),
            Self::Near => crate::tr!("附近"),
            Self::Team => crate::tr!("队伍"),
            Self::Guild => crate::tr!("帮派"),
            Self::Private => crate::tr!("私聊"),
            Self::System => crate::tr!("系统"),
            Self::Loot => crate::tr!("掉落"),
        }
    }

    /// The place of a kind of line in [`Self::KINDS`]; the overview is none.
    pub fn kind_index(self) -> Option<usize> {
        Self::KINDS.iter().position(|kind| *kind == self)
    }

    /// The channel a line typed on this tab goes to. The overview, the system
    /// and the loot tab go back to the channel the player chose himself.
    pub fn send_channel(self) -> Option<ChatChannel> {
        match self {
            Self::World => Some(ChatChannel::World),
            Self::Map => Some(ChatChannel::Map),
            Self::Near => Some(ChatChannel::Near),
            Self::Team => Some(ChatChannel::Team),
            Self::Guild => Some(ChatChannel::Guild),
            Self::Private => Some(ChatChannel::Private),
            Self::Overview | Self::System | Self::Loot => None,
        }
    }
}

/// The one tab, besides the overview, a line stands in. An unknown channel
/// is shown nowhere. GM lines are pinned above the log and count as system
/// lines here, so they can be read again later.
pub fn tab_of(line: &ChatLine) -> Option<ChatTab> {
    Some(match line.channel {
        chat_channel::WORLD => ChatTab::World,
        chat_channel::MAP => ChatTab::Map,
        chat_channel::NEAR => ChatTab::Near,
        chat_channel::TEAM => ChatTab::Team,
        chat_channel::GUILD => ChatTab::Guild,
        chat_channel::PRIVATE => ChatTab::Private,
        chat_channel::SYSTEM if line.item_receipt => ChatTab::Loot,
        chat_channel::SYSTEM | chat_channel::GM => ChatTab::System,
        _ => return None,
    })
}
