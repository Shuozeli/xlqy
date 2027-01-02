//! Typed views of the in-world gameplay screens (导航, 对话, 商店, 仓库,
//! 挂机, 消息, 聊天). Strings, booleans and 32-bit numbers only.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

/// One 前往 destination.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct NavTargetView {
    pub name: String,
    /// Source display cell `X/128, Y/64`.
    pub where_text: String,
    /// Task mark over the NPC on this map: `!`, `?` or empty.
    pub mark: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct NavigationView {
    /// 正在前往 … / 已到达 … / 无法到达 … (empty when idle).
    pub status: String,
    /// Planning or walking: show 停止.
    pub active: bool,
    pub map: String,
    /// The current map's NPC table is loaded (地图NPC list available).
    pub map_loaded: bool,
    pub map_npcs: Vec<NavTargetView>,
    pub nearby: Vec<NavTargetView>,
    pub portals: Vec<NavTargetView>,
    pub guide: Vec<super::map_guide::GuideMapView>,
    /// 其他地图: maps the route planner knows (with an NPC table).
    pub maps: Vec<String>,
    /// The browsed map (empty when none) and its NPCs once loaded.
    pub browse_map: String,
    pub browse_loaded: bool,
    pub browse_npcs: Vec<NavTargetView>,
    /// Remaining portal chain of the active cross-map 前往 (map names).
    pub route: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct DialogueView {
    pub speaker: String,
    pub text: String,
    /// Numbered choices; empty means 继续.
    pub choices: Vec<String>,
    /// The server waits for a reply (otherwise the text is informational).
    pub awaiting_reply: bool,
    pub wants_input: bool,
    pub can_cancel: bool,
    /// The server-resolved bust portrait (`head/.../*.img`), empty if none.
    pub portrait: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct ShopRowView {
    pub name: String,
    pub price: String,
    pub icon_id: String,
    pub available: bool,
    /// Largest quantity one purchase may ask for: 1 means buy exactly one
    /// (no quantity input); stackable merchandise allows a full stack.
    pub max_quantity: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct ShopView {
    pub title: String,
    pub rows: Vec<ShopRowView>,
    /// The 藏珍阁's remaining balance in 钱 (3.0 single currency), e.g. "100000钱";
    /// empty for an NPC shop, which shows no balance.
    pub balance: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct AssistantView {
    /// The server state arrived (controls are usable).
    pub synchronized: bool,
    pub running: bool,
    /// 运行状态 text, with the stop reason when stopped.
    pub status: String,
    pub statistics: Vec<super::StatRowView>,
    /// 挂机设置 form (shared editor draft).
    pub config: super::AssistantConfigView,
}

/// Everything in-world beside the character sheet (`PartialEq` only: the
/// 邮箱 view carries mail ids and times as JS numbers).
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct PlayView {
    pub navigation: NavigationView,
    pub dialogue: Option<DialogueView>,
    pub shop: Option<ShopView>,
    pub warehouse_open: bool,
    pub assistant: AssistantView,
    /// Facade notices (newest last).
    pub notices: Vec<String>,
    /// Chat and system lines (newest last).
    pub chat: Vec<String>,
    /// 0 ordinary, 1 system, 2 incoming whisper, 3 outgoing whisper.
    /// 4 hidden by Important, 5 hidden by Compact and Important,
    /// 6 merged detail and 7 summable gain (also hidden by both).
    pub chat_kinds: Vec<u8>,
    /// Nonempty only on the final row of a merged gain run.
    pub chat_summaries: Vec<String>,
    pub chat_sequence: u32,
    pub learned: Vec<super::scene::SceneSkillView>,
    pub bindings: Vec<String>,
    /// 队伍 / 帮派 / 交易 / 附近玩家.
    pub social: super::SocialView,
    /// `nav/<hash>.fbs` (navigation file) the page should fetch; empty if none.
    pub map_asset: String,
    /// 日志 (server event log of this character).
    pub log: super::LogView,
    /// 福利 (活跃度, 宝箱, 签到).
    pub welfare: super::WelfareView,
    /// 每日委托, 离线挂机.
    pub afk: super::AfkView,
    /// 邮箱 (HUD button state and the mail list).
    pub mailbox: super::MailboxView,
    /// 过关特效: the last stage clear (`seq` 0 = none yet).
    pub celebration: super::CelebrationView,
    /// 任务 log and 任务查询.
    pub tasks: super::TaskLogView,
}
