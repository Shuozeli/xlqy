//! Client-side try-on preview state machine for 「外观衣橱」 & dual-identity
//! pet transmog formatting helpers shared across Desktop/Web and Mobile.

use crate::i18n::display_name;
use crate::tr;

use super::actions::V3ActionRequest;
use super::money::format_money_zh;
use super::wardrobe::{
    aura_tint_label, cloth_tier_label, effect_class_label, wardrobe_pets, weapon_tier_label,
    WardrobeExclusiveUiView, WardrobeUiState, COSMETIC_HIDE,
};

/// Second-line overhead nameplate tag for a transmogged pet:
/// - Default-named (`name == pet_species`): `[幻·{transmog_skin}]`
/// - Custom-renamed (`name != pet_species`): `[本体:{pet_species} · 幻:{transmog_skin}]`
pub fn pet_transmog_nameplate_tag(
    name: &str,
    pet_species: &str,
    transmog_skin: &str,
) -> Option<String> {
    if transmog_skin.is_empty() {
        return None;
    }
    let skin = display_name(transmog_skin);
    if !pet_species.is_empty() && name != pet_species {
        Some(tr!("[本体:{} · 幻:{}]", display_name(pet_species), skin))
    } else {
        Some(tr!("[幻·{}]", skin))
    }
}

/// Target HUD sub-line for any transmogged pet (own or another player's):
/// `本体：{pet_species} · 幻化：{transmog_skin}`.
pub fn pet_transmog_target_subline(pet_species: &str, transmog_skin: &str) -> Option<String> {
    if transmog_skin.is_empty() {
        return None;
    }
    let skin = display_name(transmog_skin);
    if !pet_species.is_empty() {
        Some(tr!("本体：{} · 幻化：{}", display_name(pet_species), skin))
    } else {
        Some(tr!("幻化：{}", skin))
    }
}

/// Compact tag for the owner's own pet HUD status strip (`幻化：{transmog_skin}`).
pub fn pet_transmog_strip_tag(transmog_skin: &str) -> Option<String> {
    if transmog_skin.is_empty() {
        return None;
    }
    Some(tr!("幻化：{}", display_name(transmog_skin)))
}

/// Effective diff between a client-side [`WardrobePreviewDraft`] and the
/// authoritative equipped [`WardrobeUiState`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WardrobePreviewDiff {
    pub actions: Vec<V3ActionRequest>,
    pub total_cost: u64,
    pub has_unlock: bool,
    pub changes: Vec<String>,
}

impl WardrobePreviewDiff {
    pub fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }
}

/// Client-side try-on draft state for 「外观衣橱」.
///
/// Clicking any option in any tab mutates ONLY this draft (zero gold spent,
/// zero network requests) until the player explicitly clicks Confirm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WardrobePreviewDraft {
    pub cloth_override: u8,
    pub weapon_override: u8,
    pub mount_override: u8,
    pub cloth_class_override: u8,
    pub weapon_class_override: u8,
    pub aura_tint: u8,
    pub pet_skin_override: String,
    pub selected_exclusive_id: Option<String>,
    /// 8-direction preview facing (`0..8`; `4` = facing camera).
    pub direction: u8,
    /// Whether idle sprite animation is playing.
    pub playing: bool,
    last_synced: Option<WardrobeUiState>,
}

impl Default for WardrobePreviewDraft {
    fn default() -> Self {
        Self {
            cloth_override: 0,
            weapon_override: 0,
            mount_override: 0,
            cloth_class_override: 0,
            weapon_class_override: 0,
            aura_tint: 0,
            pet_skin_override: String::new(),
            selected_exclusive_id: None,
            direction: 4,
            playing: true,
            last_synced: None,
        }
    }
}

impl WardrobePreviewDraft {
    /// Initialize from `equipped` on first open, or re-sync whenever the server
    /// reports an updated wardrobe state (e.g., right after confirming an apply).
    pub fn sync_from_equipped(&mut self, equipped: &WardrobeUiState) {
        if self.last_synced.as_ref() != Some(equipped) {
            self.reset_to(equipped);
        }
    }

    /// Discard all unsaved try-on changes and match `equipped` (keeps facing).
    pub fn reset_to(&mut self, equipped: &WardrobeUiState) {
        self.cloth_override = equipped.cloth_override;
        self.weapon_override = equipped.weapon_override;
        self.mount_override = equipped.mount_override;
        self.cloth_class_override = equipped.cloth_class_override;
        self.weapon_class_override = equipped.weapon_class_override;
        self.aura_tint = equipped.aura_tint;
        self.pet_skin_override.clone_from(&equipped.pet_skin_override);
        self.selected_exclusive_id = None;
        self.last_synced = Some(equipped.clone());
    }

    /// Reset transient draft state when the Wardrobe panel closes so reopening
    /// starts fresh from the player's currently equipped cosmetics.
    pub fn on_close(&mut self) {
        self.last_synced = None;
        self.selected_exclusive_id = None;
        self.direction = 4;
        self.playing = true;
    }

    /// Rotate the 8-direction preview stage (`-1` counter-clockwise, `+1` clockwise).
    pub fn rotate(&mut self, delta: i8) {
        self.direction = (i16::from(self.direction) + i16::from(delta)).rem_euclid(8) as u8;
    }

    pub fn select_exclusive(&mut self, excl: &WardrobeExclusiveUiView) {
        self.selected_exclusive_id = Some(excl.id.clone());
        if excl.aura_tint_id > 0 {
            self.aura_tint = excl.aura_tint_id;
        }
        if (1..=4).contains(&excl.cloth_aura_class) {
            self.cloth_class_override = excl.cloth_aura_class;
        }
    }

    /// Update the local preview draft from a canonical wardrobe option key
    /// (`cloth:7`, `weapon:hide`, `mount:3`, `cloth_aura:4`, `weapon_glow:2`,
    /// `aura_tint:5`, `pet:冬之仙子`, `pet:`, `exclusive:<id>`). Never spends gold.
    pub fn select_preview_key(&mut self, key: &str, equipped: &WardrobeUiState) {
        self.sync_from_equipped(equipped);
        let Some((kind, val)) = key.split_once(':') else {
            return;
        };
        match kind {
            "cloth" => {
                if let Ok(v) = val.parse::<u8>() {
                    self.cloth_override = v;
                }
            }
            "weapon" => {
                if val == "hide" {
                    self.weapon_override = COSMETIC_HIDE;
                } else if let Ok(v) = val.parse::<u8>() {
                    self.weapon_override = v;
                }
            }
            "mount" => {
                if let Ok(v) = val.parse::<u8>() {
                    self.mount_override = v;
                }
            }
            "cloth_aura" => {
                self.selected_exclusive_id = None;
                if val == "hide" {
                    self.cloth_class_override = COSMETIC_HIDE;
                } else if let Ok(v) = val.parse::<u8>() {
                    self.cloth_class_override = v;
                }
            }
            "weapon_glow" => {
                if val == "hide" {
                    self.weapon_class_override = COSMETIC_HIDE;
                } else if let Ok(v) = val.parse::<u8>() {
                    self.weapon_class_override = v;
                }
            }
            "aura_tint" => {
                self.selected_exclusive_id = None;
                if let Ok(v) = val.parse::<u8>() {
                    self.aura_tint = v;
                }
            }
            "pet" => {
                self.pet_skin_override = val.to_owned();
            }
            "exclusive" => {
                if let Some(excl) = equipped.exclusives.iter().find(|e| e.id == val) {
                    self.select_exclusive(excl);
                }
            }
            _ => {}
        }
    }

    /// Compute the exact list of server actions and total `钱` cost needed to
    /// commit this try-on draft relative to `equipped`.
    pub fn diff(&self, equipped: &WardrobeUiState) -> WardrobePreviewDiff {
        let mut out = WardrobePreviewDiff::default();
        let mut covered_tint = false;
        let mut covered_cloth_aura = false;

        if let Some(excl_id) = self.selected_exclusive_id.as_deref() {
            if let Some(excl) = equipped.exclusives.iter().find(|e| e.id == excl_id) {
                let matches_tint = excl.aura_tint_id == 0 || self.aura_tint == excl.aura_tint_id;
                let matches_class = excl.cloth_aura_class == 0
                    || self.cloth_class_override == excl.cloth_aura_class;
                if matches_tint && matches_class {
                    covered_tint = excl.aura_tint_id > 0;
                    covered_cloth_aura = excl.cloth_aura_class > 0;
                    if !excl.owned {
                        out.has_unlock = true;
                        out.total_cost = out.total_cost.saturating_add(excl.price_money);
                        out.actions
                            .push(V3ActionRequest::UnlockCosmetic(excl.id.clone()));
                        out.changes.push(excl.name.clone());
                    } else if equipped.aura_tint != excl.aura_tint_id
                        || (excl.cloth_aura_class > 0
                            && equipped.cloth_class_override != excl.cloth_aura_class)
                    {
                        out.actions.push(V3ActionRequest::ApplyCosmetic(format!(
                            "exclusive:{}",
                            excl.id
                        )));
                        out.changes.push(excl.name.clone());
                    }
                }
            }
        }

        if self.cloth_override != equipped.cloth_override {
            if self.cloth_override > 0 {
                out.total_cost = out.total_cost.saturating_add(equipped.cloth_price);
            }
            out.actions.push(V3ActionRequest::ApplyCosmetic(format!(
                "cloth:{}",
                self.cloth_override
            )));
            out.changes.push(cloth_tier_label(self.cloth_override));
        }

        if self.weapon_override != equipped.weapon_override {
            if self.weapon_override > 0 {
                out.total_cost = out.total_cost.saturating_add(equipped.weapon_price);
            }
            let key = if self.weapon_override == COSMETIC_HIDE {
                "weapon:hide".to_owned()
            } else {
                format!("weapon:{}", self.weapon_override)
            };
            out.actions.push(V3ActionRequest::ApplyCosmetic(key));
            out.changes.push(weapon_tier_label(self.weapon_override));
        }

        if self.mount_override != equipped.mount_override {
            if self.mount_override > 0 {
                out.total_cost = out.total_cost.saturating_add(equipped.mount_price);
            }
            out.actions.push(V3ActionRequest::ApplyCosmetic(format!(
                "mount:{}",
                self.mount_override
            )));
            let label = if self.mount_override == 0 {
                tr!("恢复跟随坐骑").to_owned()
            } else {
                tr!("{}号坐骑", self.mount_override)
            };
            out.changes.push(label);
        }

        if !covered_cloth_aura && self.cloth_class_override != equipped.cloth_class_override {
            if self.cloth_class_override > 0 {
                out.total_cost = out.total_cost.saturating_add(equipped.cloth_aura_price);
            }
            let suf = if self.cloth_class_override == COSMETIC_HIDE {
                "hide".to_owned()
            } else {
                self.cloth_class_override.to_string()
            };
            out.actions
                .push(V3ActionRequest::ApplyCosmetic(format!("cloth_aura:{suf}")));
            out.changes
                .push(effect_class_label(self.cloth_class_override).to_owned());
        }

        if self.weapon_class_override != equipped.weapon_class_override {
            if self.weapon_class_override > 0 {
                out.total_cost = out.total_cost.saturating_add(equipped.weapon_glow_price);
            }
            let suf = if self.weapon_class_override == COSMETIC_HIDE {
                "hide".to_owned()
            } else {
                self.weapon_class_override.to_string()
            };
            out.actions
                .push(V3ActionRequest::ApplyCosmetic(format!("weapon_glow:{suf}")));
            out.changes
                .push(effect_class_label(self.weapon_class_override).to_owned());
        }

        if !covered_tint && self.aura_tint != equipped.aura_tint {
            if self.aura_tint == 0 {
                out.actions
                    .push(V3ActionRequest::ApplyCosmetic("aura_tint:0".into()));
                out.changes.push(aura_tint_label(0).to_owned());
            } else if self.aura_tint <= 10 {
                out.total_cost = out.total_cost.saturating_add(equipped.aura_tint_price);
                out.actions.push(V3ActionRequest::ApplyCosmetic(format!(
                    "aura_tint:{}",
                    self.aura_tint
                )));
                out.changes.push(aura_tint_label(self.aura_tint).to_owned());
            } else if let Some(excl) = equipped
                .exclusives
                .iter()
                .find(|e| e.aura_tint_id == self.aura_tint)
            {
                if excl.owned {
                    out.actions.push(V3ActionRequest::ApplyCosmetic(format!(
                        "aura_tint:{}",
                        self.aura_tint
                    )));
                    out.changes.push(excl.name.clone());
                } else {
                    out.has_unlock = true;
                    out.total_cost = out.total_cost.saturating_add(excl.price_money);
                    out.actions
                        .push(V3ActionRequest::UnlockCosmetic(excl.id.clone()));
                    out.changes.push(excl.name.clone());
                }
            }
        }

        if self.pet_skin_override != equipped.pet_skin_override {
            if self.pet_skin_override.is_empty() {
                out.actions
                    .push(V3ActionRequest::ApplyCosmetic("pet:".into()));
                out.changes.push(tr!("恢复原貌").to_owned());
            } else {
                let is_mythic = wardrobe_pets()
                    .iter()
                    .find(|p| p.name == self.pet_skin_override)
                    .is_some_and(|p| p.tier == 2);
                let fee = if is_mythic {
                    equipped.pet_mythic_price
                } else {
                    equipped.pet_standard_price
                };
                out.total_cost = out.total_cost.saturating_add(fee);
                out.actions.push(V3ActionRequest::ApplyCosmetic(format!(
                    "pet:{}",
                    self.pet_skin_override
                )));
                out.changes
                    .push(display_name(&self.pet_skin_override).to_owned());
            }
        }

        out
    }

    /// Primary Confirm button label for the live preview stage.
    pub fn confirm_button_label(&self, equipped: &WardrobeUiState) -> String {
        let diff = self.diff(equipped);
        if diff.is_empty() {
            tr!("当前已穿戴").to_owned()
        } else if diff.has_unlock {
            tr!("确认解锁并装备（{}钱）", format_money_zh(diff.total_cost))
        } else if diff.total_cost == 0 {
            tr!("免费恢复默认").to_owned()
        } else {
            tr!("确认应用（花费{}钱）", format_money_zh(diff.total_cost))
        }
    }
}

#[cfg(test)]
#[path = "wardrobe_preview_tests.rs"]
mod tests;
