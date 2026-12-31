//! Buttons of the team, friend and nearby windows.

/// 周围玩家「交互快捷菜单」动作 (PopMenu.cpp: 组队/交易/好友/私聊)
#[derive(Clone, Copy, Debug)]
pub enum SocialAct {
    Team,
    Trade,
    Friend,
    Follow,
    Profile,
    Whisper,
    Attributes,
    Equipment,
    Guild,
    Stall,
}

/// 原版 `Team.cpp` 的八个组队窗按钮。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeamAct {
    New,
    Kick,
    Transfer,
    Leave,
    Invite,
    InspectAttributes,
    Locate,
    InspectEquipment,
}

impl TeamAct {
    /// The verb about the selected row; `None` for the questions that
    /// `player_sheet` sends by name.
    pub fn verb(self) -> Option<&'static str> {
        Some(match self {
            TeamAct::New => "newteam",
            TeamAct::Kick => "kick",
            TeamAct::Transfer => "transferleader",
            TeamAct::Leave => "leaveteam",
            TeamAct::Invite => "teaminvite",
            TeamAct::InspectAttributes | TeamAct::Locate | TeamAct::InspectEquipment => {
                return None
            }
        })
    }
    /// whether the action targets the selected member (else global)
    pub fn needs_target(self) -> bool {
        matches!(
            self,
            TeamAct::Kick
                | TeamAct::Transfer
                | TeamAct::InspectAttributes
                | TeamAct::Locate
                | TeamAct::InspectEquipment
        )
    }
    pub fn targets_nearby(self) -> bool {
        self == TeamAct::Invite
    }
    pub fn label(self) -> &'static str {
        match self {
            TeamAct::New => crate::tr!("新建队伍"),
            TeamAct::Kick => crate::tr!("踢出队伍"),
            TeamAct::Transfer => crate::tr!("移交队长"),
            TeamAct::Leave => crate::tr!("离开队伍"),
            TeamAct::Invite => crate::tr!("邀请加入"),
            TeamAct::InspectAttributes => crate::tr!("查看属性"),
            TeamAct::Locate => crate::tr!("查看座标"),
            TeamAct::InspectEquipment => crate::tr!("查看装备"),
        }
    }
}

/// 好友窗 3 个 tab (Friend.cpp m_ListIndex): 好友/仇人/屏蔽
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FriendTab {
    Friends,
    Enemies,
    Blocked,
}

impl FriendTab {
    pub fn from_idx(i: u8) -> FriendTab {
        match i {
            1 => FriendTab::Enemies,
            2 => FriendTab::Blocked,
            _ => FriendTab::Friends,
        }
    }
    pub fn idx(self) -> u8 {
        match self {
            FriendTab::Friends => 0,
            FriendTab::Enemies => 1,
            FriendTab::Blocked => 2,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            FriendTab::Friends => "好友",
            FriendTab::Enemies => crate::tr!("仇人"),
            FriendTab::Blocked => crate::tr!("屏蔽"),
        }
    }
    /// server verb to ADD to this list (添加 输入框确认后)
    pub fn add_verb(self) -> &'static str {
        match self {
            FriendTab::Friends => "friendadd",
            FriendTab::Enemies => "enemyadd",
            FriendTab::Blocked => "blockadd",
        }
    }
    /// server verb to DELETE the selected entry
    pub fn del_verb(self) -> &'static str {
        match self {
            FriendTab::Friends => "frienddel",
            FriendTab::Enemies => "enemydel",
            FriendTab::Blocked => "blockdel",
        }
    }
    /// 好友 tab 的删除要经确认框; 仇人/屏蔽 直接删
    pub fn del_confirms(self) -> bool {
        matches!(self, FriendTab::Friends)
    }
}

impl SocialAct {
    /// The verb about the selected row; `None` for 私聊, which the client does
    /// by itself, and for the questions that `player_sheet` sends by name.
    pub fn verb(self) -> Option<&'static str> {
        Some(match self {
            SocialAct::Team => "teaminvite",
            SocialAct::Trade => "tradereq",
            SocialAct::Friend => "friendadd",
            SocialAct::Follow => "follownearby",
            SocialAct::Whisper
            | SocialAct::Profile
            | SocialAct::Attributes
            | SocialAct::Equipment
            | SocialAct::Guild => return None,
            SocialAct::Stall => "vendingview",
        })
    }
    pub fn label(self) -> &'static str {
        match self {
            SocialAct::Team => "组队",
            SocialAct::Trade => "交易",
            SocialAct::Friend => "好友",
            SocialAct::Follow => "跟随",
            SocialAct::Profile => "资料",
            SocialAct::Whisper => "私聊",
            SocialAct::Attributes => "属性",
            SocialAct::Equipment => "装备",
            SocialAct::Guild => "帮派",
            SocialAct::Stall => "摆摊",
        }
    }
}
