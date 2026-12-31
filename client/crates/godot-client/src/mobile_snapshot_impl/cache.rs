//! The last snapshot, and the fingerprints of its sections.

use serde_json::{json, Map, Value};

use super::delta::LAZY_SECTIONS;

#[derive(Default)]
pub struct SectionCache {
    pub(super) in_game: bool,
    pub(super) full: Map<String, Value>,
    pub(super) session_fp: u64,
    pub(super) hero_fp: u64,
    pub(super) cast_fp: u64,
    pub(super) target_fp: u64,
    pub(super) interact_fp: u64,
    pub(super) quick_fp: u64,
    pub(super) minimap_static_fp: u64,
    pub(super) minimap_dots: Vec<Value>,
    pub(super) minimap_dots_ms: u64,
    pub(super) minimap_dots_seq: u64,
    pub(super) minimap_fp: u64,
    pub(super) chat_fp: u64,
    pub(super) char_fp: u64,
    pub(super) equip_fp: u64,
    pub(super) bag_fp: u64,
    pub(super) skills_fp: u64,
    pub(super) tasks_fp: u64,
    pub(super) convo_fp: u64,
    pub(super) shop_fp: u64,
    pub(super) storage_fp: u64,
    pub(super) craft_fp: u64,
    pub(super) workshop_fp: u64,
    pub(super) recycle_fp: u64,
    pub(super) social_prompt_fp: u64,
    pub(super) vending_fp: u64,
    pub(super) assistant_fp: u64,
    pub(super) mailbox_fp: u64,
    pub(super) feedback_fp: u64,
    pub(super) activity_fp: u64,
    pub(super) ranking_fp: u64,
    pub(super) log_fp: u64,
    pub(super) settings_fp: u64,
    pub(super) hud: crate::hud_projection::HudState,
    pub(super) guide_fp: u64,
    pub(super) v3_state_fp: u64,
    pub(super) v3_page_fp: u64,
    pub(super) v3_hud_fp: u64,
}

impl SectionCache {
    pub fn full_map(&self) -> &Map<String, Value> {
        &self.full
    }

    /// The whole snapshot for a UI that missed a delta: the window sections
    /// not built yet are named, as in a delta.
    pub fn full_for_ui(&self) -> Map<String, Value> {
        let mut full = self.full.clone();
        if self.in_game {
            let missing = LAZY_SECTIONS
                .iter()
                .filter(|name| !full.contains_key(**name));
            let missing: Vec<_> = missing.copied().collect();
            full.insert("lazy".into(), json!(missing));
        }
        full
    }
}
