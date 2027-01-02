//! Which 3.0 windows are open and what is typed in them.

use super::*;

pub use xlqy_core::v3_ui::WorkshopTarget;

/// Shared UI state owned by `ScreenUiRuntime` for XLQY 3.0 modal sheets and
/// the unified single bag (`WindowId::Inventory`).
pub struct V3HudState {
    pub sky_board_open: bool,
    pub secret_realm_open: bool,
    pub gacha_open: bool,
    pub gacha_wheel: crate::screen_ui::gacha_wheel::GachaWheelState,
    pub tower_ranking_open: bool,
    pub titles_open: bool,
    pub wardrobe_open: bool,
    pub wardrobe_tab: u8,
    pub wardrobe_pet_filter: u8,
    pub wardrobe_pet_page: usize,
    pub wardrobe_draft: xlqy_core::v3_ui::WardrobePreviewDraft,
    pub wardrobe_last_preview_uri: Option<(String, String)>,
    pub wardrobe_hovered_pet: Option<String>,
    pub alchemy_open: bool,
    pub alchemy_tab: u8,
    pub alchemy_family: u8,
    pub alchemy_track: u8,
    pub workshop_equip_subtab: u8,
    pub workshop_selected_equip: Option<WorkshopTarget>,
    pub workshop_selected_pet_mount: Option<WorkshopTarget>,
    pub workshop_pet_filter: u8,
    pub workshop_inlay_only_owned: bool,
    pub forge: xlqy_core::v3_ui::Forge,
    pub map_guide_open: bool,
    pub map_guide_filter: u8,
    pub map_guide_page: usize,
    pub title_category_filter: u8,
    pub title_only_owned: bool,
    pub title_page: usize,
    pub selected_title_id: Option<String>,
    pub title_vfx: crate::screen_ui::title_vfx::TitleVfxRuntime,
    pub cp_surge: crate::screen_ui::cp_hud::CpSurgeRuntime,
    pub equip_filter_open: bool,
    pub inventory_sync_open: bool,
    pub item_category: V3ItemCategory,
    pub item_keyword: String,
    pub item_bag_page: usize,
    pub last_feedback: Option<String>,
    pub status_requested: bool,
    pub needs_status_refresh: bool,
    pub filter_min_tier: u8,
    pub filter_min_affixes: u8,
    pub filter_min_gold_affixes: u8,
    pub filter_synced: bool,
    pub filter_rule_draft: UiEquipFilterRule,
    pub last_handled_state_seq: u64,
    pub selected_timed_minutes: u32,
    pub timed_realm_map: String,
    pub timed_realm_base_secs: u64,
    pub timed_realm_sync_at: f64,
    pub front: super::front::Front,
}

impl Default for V3HudState {
    fn default() -> Self {
        Self {
            sky_board_open: false,
            secret_realm_open: false,
            gacha_open: false,
            gacha_wheel: crate::screen_ui::gacha_wheel::GachaWheelState::default(),
            tower_ranking_open: false,
            titles_open: false,
            wardrobe_open: false,
            wardrobe_tab: 0,
            wardrobe_pet_filter: 0,
            wardrobe_pet_page: 0,
            wardrobe_draft: xlqy_core::v3_ui::WardrobePreviewDraft::default(),
            wardrobe_last_preview_uri: None,
            wardrobe_hovered_pet: None,
            alchemy_open: false,
            alchemy_tab: 0,
            alchemy_family: 0,
            alchemy_track: 0,
            workshop_equip_subtab: 0,
            workshop_selected_equip: None,
            workshop_selected_pet_mount: None,
            workshop_pet_filter: 0,
            workshop_inlay_only_owned: false,
            forge: Default::default(),
            map_guide_open: false,
            map_guide_filter: 0,
            map_guide_page: 0,
            title_category_filter: 0,
            title_only_owned: false,
            title_page: 0,
            selected_title_id: None,
            title_vfx: crate::screen_ui::title_vfx::TitleVfxRuntime::default(),
            cp_surge: crate::screen_ui::cp_hud::CpSurgeRuntime::default(),
            equip_filter_open: false,
            inventory_sync_open: false,
            item_category: V3ItemCategory::All,
            item_keyword: String::new(),
            item_bag_page: 0,
            last_feedback: None,
            status_requested: false,
            needs_status_refresh: false,
            filter_min_tier: 3,
            filter_min_affixes: 2,
            filter_min_gold_affixes: 1,
            filter_synced: false,
            filter_rule_draft: UiEquipFilterRule::default(),
            last_handled_state_seq: 0,
            selected_timed_minutes: 30,
            timed_realm_map: String::new(),
            timed_realm_base_secs: 0,
            timed_realm_sync_at: 0.0,
            front: Default::default(),
        }
    }
}

impl V3HudState {
    pub fn any_modal_open(&self) -> bool {
        self.equip_filter_open
            || self.secret_realm_open
            || self.map_guide_open
            || self.gacha_open
            || self.titles_open
            || self.wardrobe_open
            || self.alchemy_open
            || self.sky_board_open
            || self.tower_ranking_open
    }

    /// Close the single topmost open 3.0 modal/menu on `Escape`.
    /// Returns `true` when Escape was consumed by a 3.0 surface.
    pub fn close_topmost_modal(&mut self) -> bool {
        for flag in [
            &mut self.equip_filter_open,
            &mut self.secret_realm_open,
            &mut self.map_guide_open,
            &mut self.gacha_open,
            &mut self.titles_open,
            &mut self.wardrobe_open,
            &mut self.alchemy_open,
            &mut self.sky_board_open,
            &mut self.tower_ranking_open,
        ] {
            if *flag {
                *flag = false;
                return true;
            }
        }
        false
    }

    pub fn open_farm_tab(&mut self, tab: u8) {
        self.map_guide_open = tab == 0;
        self.sky_board_open = tab == 1;
        self.tower_ranking_open = tab == 2;
        self.needs_status_refresh = true;
    }

    pub fn open_altar_tab(&mut self, tab: u8) {
        self.gacha_open = tab == 0;
        self.titles_open = tab == 1;
        self.wardrobe_open = tab == 2;
        self.needs_status_refresh = true;
    }

    pub fn open_workshop(&mut self, tab: u8) {
        self.alchemy_open = true;
        self.raise_workshop();
        self.alchemy_tab = tab;
        self.needs_status_refresh = true;
    }

    pub fn open_workshop_equip(&mut self, target: WorkshopTarget) {
        self.alchemy_open = true;
        self.raise_workshop();
        self.alchemy_tab = 3;
        self.workshop_selected_equip = Some(target);
        self.needs_status_refresh = true;
    }

    pub fn open_workshop_pet_mount(&mut self, target: WorkshopTarget) {
        self.alchemy_open = true;
        self.raise_workshop();
        self.alchemy_tab = 4;
        self.workshop_selected_pet_mount = Some(target);
        self.needs_status_refresh = true;
    }

    pub fn open_sky_board(&mut self) {
        self.open_farm_tab(1);
    }

    pub fn open_tower_ranking(&mut self) {
        self.open_farm_tab(2);
    }

    pub fn open_gacha(&mut self) {
        self.open_altar_tab(0);
    }

    pub fn open_secret_realm(&mut self) {
        self.secret_realm_open = true;
        self.needs_status_refresh = true;
    }

    pub fn sync_timed_realm(&mut self, map: &str, remaining_secs: u64, now_secs: f64) {
        self.timed_realm_map = map.to_string();
        self.timed_realm_base_secs = remaining_secs;
        self.timed_realm_sync_at = now_secs;
    }

    pub fn live_timed_realm_remaining(&self, now_secs: f64) -> u64 {
        let elapsed = (now_secs - self.timed_realm_sync_at).max(0.0).floor() as u64;
        self.timed_realm_base_secs.saturating_sub(elapsed)
    }
}
