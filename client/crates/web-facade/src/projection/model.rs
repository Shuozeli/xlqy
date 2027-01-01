#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

/// Which text screen the page shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub enum ScreenView {
    Login = 0,
    Connecting = 1,
    CharacterSelect = 2,
    EnteringGame = 3,
    InWorld = 4,
    /// 创建角色.
    CharacterCreate = 5,
}

/// Everything the page renders.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct AppView {
    pub screen: ScreenView,
    /// Session status or refusal text (Chinese, from the shared reducer).
    pub status: String,
    pub account: String,
    pub remember_account: bool,
    /// 记住登录状态 (checked by default).
    pub remember_login: bool,
    pub characters: Vec<CharacterRowView>,
    pub selected: u32,
    /// 创建角色 is allowed (fewer than four characters).
    pub can_create_character: bool,
    /// Present on the 创建角色 screen.
    pub create: Option<super::CharacterCreateView>,
    /// Present once the character is in the world.
    pub sheet: Option<SheetView>,
    /// In-world gameplay screens; present with the sheet.
    pub play: Option<super::PlayView>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct CharacterRowView {
    pub name: String,
    pub level: u32,
    /// 武士男 / 法师女 / … (source archetype label).
    pub archetype: String,
    pub map: String,
}

/// One labelled value of the character sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct StatRowView {
    pub label: String,
    pub value: String,
}

/// One occupied equipment, bag or warehouse slot.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct ItemRowView {
    pub discard_guard: String,
    pub slot: u32,
    /// Equipment slot name (头戴/武器/…) or 第N格.
    pub slot_label: String,
    pub name: String,
    /// 16-hex content id for `/icons/i/<id>.png`; empty when unknown.
    pub icon_id: String,
    pub quantity: u32,
    /// 品质 0..3 (also shown as text, never colour only).
    pub quality: u32,
    pub usable: bool,
    pub equippable: bool,
    /// 物品说明: requirements, stats and flags as text lines.
    pub detail: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct FriendRowView {
    pub name: String,
    /// 客户端在线 / 网页端在线 / 在线 / 离线.
    pub presence: String,
}

/// The in-world text home: character sheet, equipment, bag, warehouse.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct SheetView {
    pub name: String,
    pub level: u32,
    pub profession: String,
    pub map: String,
    /// This session's own indicator: 网页端在线 on the web client.
    pub presence: String,
    pub attributes: Vec<StatRowView>,
    pub equipment: Vec<ItemRowView>,
    pub bag: Vec<ItemRowView>,
    /// Separate from ordinary slots. Absent until the first Treasure Bag snapshot.
    pub vault_equipment_count: Option<u32>,
    pub warehouse: Vec<ItemRowView>,
    pub friends: Vec<FriendRowView>,
    /// PK 模式 0 和平 / 1 切磋 / 2 仇杀 and its label.
    pub pk_mode: u8,
    pub pk_mode_label: String,
    /// PK 值 (`m_Honor`) and its name tier (白名 / 浅红名 / 红名 / 深红名).
    pub pk_value: i32,
    pub pk_tier: String,
    /// Seconds left of a pending PK-mode exit countdown (0: none).
    pub logout_countdown: u32,
}
