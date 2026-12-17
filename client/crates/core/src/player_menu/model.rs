use crate::WorldSnapshot;

/// Where the menu was opened; carries the roster/list index the existing
/// index-addressed commands (踢出, 移交, 交易) resolve against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerMenuSource {
    /// Row `member_index` of the team list HUD.
    TeamHud { member_index: usize },
    /// A player under the cursor in the world; `nearby_index` is its row in
    /// the nearby-player list, needed for 交易. Only a friend's 资料 is
    /// answered with a profile, so `friend` decides whether it has a window.
    World {
        nearby_index: Option<usize>,
        friend: bool,
    },
}

/// One open menu: the player's name and the logical cursor anchor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerMenu {
    pub source: PlayerMenuSource,
    pub name: String,
    pub anchor: [i16; 2],
}

impl PlayerMenu {
    /// The menu of a player seen in the world; none on the local character.
    pub fn for_world_player(world: &WorldSnapshot, name: &str, anchor: [i16; 2]) -> Option<Self> {
        if name.trim().is_empty() || name == world.char.name {
            return None;
        }
        let nearby_index = crate::nearby_players(world)
            .iter()
            .position(|row| row.name == name);
        Some(Self {
            source: PlayerMenuSource::World {
                nearby_index,
                friend: world.friends.iter().any(|row| row.name == name),
            },
            name: name.into(),
            anchor,
        })
    }

    /// The menu of a team list row, found by the member's name.
    pub fn for_team_member(world: &WorldSnapshot, name: &str, anchor: [i16; 2]) -> Option<Self> {
        let member_index = world
            .team
            .members
            .iter()
            .position(|member| member.name == name)?;
        Some(Self {
            source: PlayerMenuSource::TeamHud { member_index },
            name: name.into(),
            anchor,
        })
    }

    /// The same menu with its list index looked up again by name: a menu that
    /// stays open while players come and go must not act on another row.
    pub fn refreshed(&self, world: &WorldSnapshot) -> Option<Self> {
        match self.source {
            PlayerMenuSource::World { .. } => {
                Self::for_world_player(world, &self.name, self.anchor)
            }
            PlayerMenuSource::TeamHud { .. } => {
                Self::for_team_member(world, &self.name, self.anchor)
            }
        }
    }
}

/// Menu items, addressed to the player the menu was opened on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerMenuAction {
    /// PopMenu 组队 (SeeTeam 邀请加入).
    Team,
    /// PopMenu 交易 (`SendTradeAsk`).
    Trade,
    /// PopMenu 好友 (`AddFriend`).
    Friend,
    /// PopMenu 私聊: NameBox + private channel.
    Whisper,
    /// PopMenu 属性 (`InspectAttributes`).
    Attributes,
    /// PopMenu 装备 (`InspectEquipment`).
    Equipment,
    /// PopMenu 帮派 (`GuildInspect`).
    Guild,
    /// PopMenu 资料 (`FriendInspect`).
    Profile,
    /// SeeTeam 申请加入.
    Apply,
    /// Team.cpp 踢出队伍, leader only.
    Kick,
    /// Team.cpp 移交队长, leader only.
    Transfer,
    /// Team.cpp 离开队伍.
    Leave,
}

impl PlayerMenuAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::Team => crate::tr!("组队"),
            Self::Trade => crate::tr!("交易"),
            Self::Friend => crate::tr!("好友"),
            Self::Whisper => crate::tr!("私聊"),
            Self::Attributes => crate::tr!("属性"),
            Self::Equipment => crate::tr!("装备"),
            Self::Guild => crate::tr!("帮派"),
            Self::Profile => crate::tr!("资料"),
            Self::Apply => crate::tr!("申请"),
            Self::Kick => crate::tr!("踢出"),
            Self::Transfer => crate::tr!("移交"),
            Self::Leave => crate::tr!("离开"),
        }
    }
}
