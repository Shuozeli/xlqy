/// A text-UI intent from the web page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebUiEvent {
    EditAccount(String),
    EditPassword(String),
    ToggleRemember,
    /// 记住登录状态 checkbox.
    ToggleRememberLogin,
    SubmitLogin,
    /// 注册: create the account (`C2sRegister`), then continue like a login.
    SubmitRegistration,
    SelectCharacter(u32),
    EnterGame,
    /// 返回登录: leave the world; the server saves when the socket closes.
    Logout,
    /// 创建角色 (character select → create screen; at most four characters).
    OpenCharacterCreate,
    /// 门派 by source value: 0 释家(武士), 1 儒家(法师), 2 道家(道士).
    ChooseProfession(u16),
    /// 性别 by source value: 0 男, 1 女.
    ChooseGender(u16),
    EditCharacterName(String),
    SubmitCharacterCreate,
    /// 取消 on the create screen.
    BackToCharacterSelect,
    /// In-world gameplay.
    Game(GameEvent),
}

/// In-world text-client intents (phases 2–5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameEvent {
    /// 前往 the `index`-th 地图NPC; `talk` continues with 对话 on arrival.
    TravelToMapNpc { index: u32, talk: bool },
    /// 对话 with the `index`-th 附近NPC (walks into talk range first).
    TalkToNearby { index: u32 },
    /// 前往 the `index`-th 传送点.
    TravelToPortal { index: u32 },
    StopTravel,
    /// 其他地图: show `name`'s NPC table (empty closes it).
    BrowseMap { name: String },
    /// 前往 the `index`-th NPC of the browsed map through portals.
    TravelToBrowseNpc { index: u32, talk: bool },
    Item(crate::game::ItemAction),
    Dialogue(crate::game::DialogueAction),
    AssistantStart,
    AssistantStop,
    AssistantConfig(crate::game::AssistantConfigAction),
    Chat { channel: u8, text: String, to: String },
    Social(crate::game::SocialAction),
    /// 日志 view.
    Log(crate::game::LogAction),
    /// 福利 page.
    Welfare(crate::game::WelfareIntent),
    /// 邮箱 (查看, 已读, 领取, 一键领取, 删除已读).
    Mailbox(xlqy_core::mailbox::MailboxAction),
    /// 挂机 page (每日委托 / 离线挂机).
    Afk(crate::game::AfkIntent),
    /// HUD PK menu: 0 和平, 1 切磋, 2 仇杀 (`C2sSetPkMode` after the client checks).
    SetPkMode(u8),
    /// Stop a pending PK-mode exit countdown.
    CancelLogout,
}

/// What the page must do with its WebSocket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub enum TransportAction {
    /// Open a new connection to the game server (closing any old one).
    Open = 0,
    /// Close the connection.
    Close = 1,
}
