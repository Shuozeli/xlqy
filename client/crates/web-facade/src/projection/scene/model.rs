//! Typed scene views for the touch renderer and HUD (field names as the
//! phone/ and mobile/ clients read them). Strings, booleans and 32-bit
//! numbers only.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct ScenePlayerView {
    /// The hero's position as the local movement rules predict it (the
    /// touch walker's sub-tick point, else the 前往 navigator's).
    pub x: i32,
    pub y: i32,
    pub direction: u8,
    /// The hero is running (walker or navigator).
    pub moving: bool,
    pub life: i32,
    pub life_max: i32,
    pub mana: i32,
    pub mana_max: i32,
    pub thew: i32,
    pub thew_max: i32,
    pub dander: i32,
    pub dander_max: i32,
    pub exp_text: String,
    pub gold_text: String,
    pub item_gold_text: String,
    pub numen_text: String,
    pub level: u32,
    pub base_pts: u32,
    pub fight_pts: u32,
    pub live_pts: u32,
    pub dead: bool,
    pub mounted: bool,
    pub gender: u8,
    pub title: String,
    pub guild_name: String,
    pub map_pk_mode: u8,
    pub map_cols: u32,
    pub map_rows: u32,
    pub cell_width: f32,
    pub cell_height: f32,
    /// Site-relative compressed map backdrop (`art/m/<stem>.webp`), empty if absent.
    pub map_bg_asset: String,
    /// Site-relative full typed map frame (`static/maps/<stem>.fbs`), empty if absent.
    pub map_fbs_asset: String,
    /// Player sprite extra query (e.g. `cloth=2&weapon=1`).
    pub sprite_extra: String,
    /// Mount standing / running sheets (`static/mounts/sheets/...`), empty if none.
    pub mount_sheet: String,
    pub mount_run_sheet: String,
    pub mount_fw: u32,
    pub mount_fh: u32,
    pub mount_dirs: u8,
    pub mount_frames: u16,
    pub mount_cx: i32,
    pub mount_cy: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct SceneEntityView {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub x: i32,
    pub y: i32,
    pub direction: u8,
    pub hp: i32,
    pub hp_max: i32,
    pub level: u32,
    pub interaction: u8,
    pub monster_grade: u8,
    pub is_boss: bool,
    /// What a tap does (`attack`, `talk`, `pickup`; empty: nothing).
    pub tap: String,
    pub task_mark: String,
    pub owner_name: String,
    pub guild_name: String,
    pub on_sale: bool,
    pub sale_ad: String,
    pub icon_id: String,
    /// Single-frame mobile sprite (`art/e/<id>.webp`, `art/n/…`, `art/pet/…`).
    pub sprite_asset: String,
    /// Full multi-direction stand sheet (`static/enemies/sheets/<id>.png`, …).
    pub orig_sheet: String,
    pub orig_run_sheet: String,
    pub orig_atk_sheet: String,
    pub sprite_fw: u32,
    pub sprite_fh: u32,
    pub sprite_dirs: u8,
    pub sprite_frames: u16,
    pub sprite_cx: i32,
    pub sprite_cy: i32,
    pub sprite_frame_ms: u32,
    pub state: u8,
    pub profession: String,
    pub sprite_extra: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct ScenePortalView {
    pub name: String,
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct SceneSkillView {
    pub id: String,
    pub name: String,
    pub level: u32,
    /// Live remaining cooldown in whole seconds (rounded up).
    pub cooldown: u32,
    pub mana_cost: u32,
    pub offensive: bool,
    pub passive: bool,
    /// 1..10 when bound to F1..F10; 0 when unbound.
    pub quick_slot: u8,
    /// Why the skill cannot be picked up onto the quick bar (unlearned, a
    /// life skill, level zero, passive: the skill window's
    /// `KmMySkill::OnMouseDown` notice); empty when it can.
    pub pick_refusal: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct SceneQuickItemView {
    pub slot: u8,
    pub name: String,
    pub icon_id: String,
    pub quantity: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct SceneBuffView {
    pub name: String,
    pub level: u8,
    pub remaining_seconds: i32,
    pub hint: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct SceneFxView {
    pub seq: u32,
    pub kind: u8,
    pub actor_id: String,
    pub target_id: String,
    pub x: i32,
    pub y: i32,
    pub skill_id: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct SceneMapGridView {
    pub map: String,
    pub cols: u32,
    pub rows: u32,
    pub cell_width: f32,
    pub cell_height: f32,
    pub blocked_bits: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct SceneMapObjectView {
    pub sprite: String,
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
    pub sort_y: i32,
    pub frame_count: u16,
    pub frame_interval: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct SceneMapResourceView {
    pub map: String,
    pub world_w: f32,
    pub world_h: f32,
    pub tile_cols: u32,
    pub tile_rows: u32,
    pub tile_base: String,
    pub tile_names: Vec<String>,
    pub tile_indices: Vec<u32>,
    pub ground_objects: Vec<SceneMapObjectView>,
    pub scene_objects: Vec<SceneMapObjectView>,
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct SceneView {
    pub player: ScenePlayerView,
    pub entities: Vec<SceneEntityView>,
    pub portals: Vec<ScenePortalView>,
    pub skills: Vec<SceneSkillView>,
    pub quick_skills: Vec<String>,
    pub quick_items: Vec<SceneQuickItemView>,
    pub buffs: Vec<SceneBuffView>,
    pub fx: Vec<SceneFxView>,
    /// 合成栏 items (equipment windows take their item from slot 0).
    pub craft: Vec<crate::projection::ItemRowView>,
    pub inlay: SceneInlayView,
    pub recycle: SceneRecycleView,
    pub refine: SceneRefineView,
    pub upgrade: SceneUpgradeView,
}

/// One stat row of the 宝石镶嵌 window.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct SceneInlayRowView {
    pub stat_wire: u8,
    pub label: String,
    pub tier: u8,
    pub gem: String,
    pub stacks: u32,
    pub total_bonus: i32,
    pub next_bonus: i32,
    pub next_cost: u32,
    pub gems_available: u32,
}

/// 宝石镶嵌 (the item in the 合成栏).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct SceneInlayView {
    pub open: bool,
    pub pending: bool,
    pub item_name: String,
    pub item_class: u8,
    pub total_stacks: u32,
    pub message: String,
    pub rows: Vec<SceneInlayRowView>,
}

/// 装备回收: counts per class, the preview and today's caps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct SceneRecycleView {
    pub open: bool,
    pub pending: bool,
    pub class_mask: u8,
    pub count_class1: u32,
    pub count_class2: u32,
    pub count_class3: u32,
    pub count_class4: u32,
    pub preview_items: u32,
    pub preview_gold_text: String,
    pub preview_numen: u32,
    pub enhance_today: u32,
    pub enhance_cap: u32,
    pub refine_today: u32,
    pub refine_cap: u32,
    pub inlay_today: u32,
    pub inlay_cap: u32,
    pub message: String,
}

/// 装备洗练: current and candidate lines, locks, stones and pity counters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct SceneRefineView {
    pub open: bool,
    pub pending: bool,
    pub item_name: String,
    pub item_class: u8,
    pub line_slots: u8,
    pub lines: Vec<String>,
    pub candidate: Vec<String>,
    pub lock_mask: u8,
    pub stone: String,
    pub stone_cost: u32,
    pub stones_available: u32,
    pub rolls_since_purple: u32,
    pub purple_pity: u32,
    pub rolls_since_gold: u32,
    pub gold_pity: u32,
    pub message: String,
}

/// 装备升级 / 神器锻造 preview.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct SceneUpgradeView {
    pub open: bool,
    pub mode_title: String,
    /// The window shows 锻造神器 (else 装备升级).
    pub mode_is_forge: bool,
    /// Label of the 升级 ⇄ 锻造神器 switch: the other operation's title.
    pub switch_label: String,
    pub current_name: String,
    pub target_name: String,
    pub gem: String,
    pub gem_count: u32,
    /// The desktop window's cost lines (升级宝石 or 神器碎片, 坐骑灵羽 for a
    /// mount, 金钱, 元神), each with what the player has; empty without a plan.
    pub cost_lines: Vec<String>,
    /// 确定 is allowed: an upgradable plan and no confirm in flight.
    pub confirm_enabled: bool,
    pub message: String,
    pub stats: Vec<String>,
}
