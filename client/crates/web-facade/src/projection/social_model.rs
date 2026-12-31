//! Typed views of 队伍 / 帮派 / 交易 / 附近玩家 (strings, booleans, u32).

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

use super::ItemRowView;

/// A player row: 队员, 帮众 or 附近玩家.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct PersonRowView {
    pub name: String,
    pub level: u32,
    /// 客户端在线 / 网页端在线 / 离线 (empty for 附近玩家).
    pub presence: String,
    /// 队长, or a guild member's 职位·称号.
    pub note: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct TeamView {
    pub in_team: bool,
    pub is_leader: bool,
    pub members: Vec<PersonRowView>,
    /// Leaders whose invitations wait for an answer, oldest first.
    pub invitations: Vec<String>,
    /// Players who want to join (leader only), oldest first.
    pub applications: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct GuildView {
    pub joined: bool,
    pub name: String,
    /// 帮主, 等级, 帮费, 人数 as label/value rows.
    pub info: Vec<super::StatRowView>,
    pub members: Vec<PersonRowView>,
    pub notices: Vec<String>,
    /// Guilds whose invitations wait for an answer, oldest first.
    pub invitations: Vec<String>,
    /// Pending applications (applicant names).
    pub applications: Vec<String>,
    /// Last command outcome from the server (permissions are server-side).
    pub result: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct TradeSideView {
    pub gold: String,
    pub locked: bool,
    pub confirmed: bool,
    pub items: Vec<ItemRowView>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct TradeView {
    /// A trade window is open with `partner`.
    pub active: bool,
    pub partner: String,
    pub mine: TradeSideView,
    pub theirs: TradeSideView,
    pub reason: String,
    /// Players who ask for a trade, oldest first.
    pub invitations: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct SocialView {
    /// Players who ask to be friends, oldest first.
    pub friend_requests: Vec<String>,
    pub team: TeamView,
    pub guild: GuildView,
    pub trade: TradeView,
    pub nearby_players: Vec<PersonRowView>,
}
