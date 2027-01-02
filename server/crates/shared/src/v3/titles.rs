//! XLQY 3.0 Title & Gallery System (`称号系统`, inspired by classic QQ华夏).
//!
//! Design invariants (100% config-driven via `data/v3/titles.json`):
//! 1. **Cosmetic & Stats Separated**: unlocking a title immediately activates its
//!    small passive attribute bonuses regardless of which title is worn overhead.
//!    Equipping/unequipping only changes the visible colored overhead title plate.
//! 2. **Collection Gallery Milestones**: owning `3 / 6 / 10 / 15 / 20` active titles
//!    automatically unlocks cumulative milestone bonuses.
//! 3. **Restrained Hard Caps**: every aggregated stat (`attack_pct`, `defense_pct`,
//!    `hp_pct`, `move_speed_pct`, `drop_rate_pct`, flat stats) is clamped by
//!    `titles.json::caps` (`<= 12%` atk/def/hp, `<= 8%` move speed, `<= 5%` drop
//!    rate) so adding future titles can never cause power creep.
//! 4. **Competitive Timed Titles (Zero Paid Renewal)**: weekly Sky Tower rankings
//!    and World Boss titles expire cleanly after 7 days (`expires_at_ms`), auto-
//!    clearing overhead display and bonuses until re-won in gameplay.

use serde::{Deserialize, Serialize};

use super::config::EquipTier;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TitleCategory {
    LootBoss,
    DungeonRank,
    PetMount,
    EconomyLife,
    GrowthSocial,
}

impl TitleCategory {
    pub const fn wire_code(self) -> u8 {
        match self {
            Self::LootBoss => 1,
            Self::DungeonRank => 2,
            Self::PetMount => 3,
            Self::EconomyLife => 4,
            Self::GrowthSocial => 5,
        }
    }

    pub const fn from_wire_code(code: u8) -> Self {
        match code {
            1 => Self::LootBoss,
            2 => Self::DungeonRank,
            3 => Self::PetMount,
            4 => Self::EconomyLife,
            _ => Self::GrowthSocial,
        }
    }
}

/// Additive attribute bonuses granted by one title, one milestone, or the
/// capped character total.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct TitleBonus {
    #[serde(default)]
    pub attack_pct: f64,
    #[serde(default)]
    pub defense_pct: f64,
    #[serde(default)]
    pub hp_pct: f64,
    #[serde(default)]
    pub move_speed_pct: f64,
    #[serde(default)]
    pub drop_rate_pct: f64,
    #[serde(default)]
    pub flat_hp: i32,
    #[serde(default)]
    pub flat_attack: i32,
    #[serde(default)]
    pub flat_defense: i32,
}

impl TitleBonus {
    pub fn add_assign(&mut self, other: &TitleBonus) {
        self.attack_pct += other.attack_pct;
        self.defense_pct += other.defense_pct;
        self.hp_pct += other.hp_pct;
        self.move_speed_pct += other.move_speed_pct;
        self.drop_rate_pct += other.drop_rate_pct;
        self.flat_hp = self.flat_hp.saturating_add(other.flat_hp);
        self.flat_attack = self.flat_attack.saturating_add(other.flat_attack);
        self.flat_defense = self.flat_defense.saturating_add(other.flat_defense);
    }

    pub fn clamp_to(&mut self, caps: &TitleBonusCaps) {
        self.attack_pct = self.attack_pct.clamp(0.0, caps.max_attack_pct);
        self.defense_pct = self.defense_pct.clamp(0.0, caps.max_defense_pct);
        self.hp_pct = self.hp_pct.clamp(0.0, caps.max_hp_pct);
        self.move_speed_pct = self.move_speed_pct.clamp(0.0, caps.max_move_speed_pct);
        self.drop_rate_pct = self.drop_rate_pct.clamp(0.0, caps.max_drop_rate_pct);
        self.flat_hp = self.flat_hp.clamp(0, caps.max_flat_hp);
        self.flat_attack = self.flat_attack.clamp(0, caps.max_flat_attack);
        self.flat_defense = self.flat_defense.clamp(0, caps.max_flat_defense);
    }

    pub fn format_zh(&self) -> String {
        let mut parts = Vec::new();
        if self.attack_pct > 0.0 {
            parts.push(crate::tr!("攻击+{}%", format_pct(self.attack_pct)));
        }
        if self.defense_pct > 0.0 {
            parts.push(crate::tr!("防御+{}%", format_pct(self.defense_pct)));
        }
        if self.hp_pct > 0.0 {
            parts.push(crate::tr!("气血+{}%", format_pct(self.hp_pct)));
        }
        if self.flat_hp > 0 {
            parts.push(crate::tr!("气血+{}", self.flat_hp));
        }
        if self.flat_attack > 0 {
            parts.push(crate::tr!("攻击+{}", self.flat_attack));
        }
        if self.flat_defense > 0 {
            parts.push(crate::tr!("防御+{}", self.flat_defense));
        }
        if self.move_speed_pct > 0.0 {
            parts.push(crate::tr!("移速+{}%", format_pct(self.move_speed_pct)));
        }
        if self.drop_rate_pct > 0.0 {
            parts.push(crate::tr!("爆率+{}%", format_pct(self.drop_rate_pct)));
        }
        if parts.is_empty() {
            crate::tr!("暂无加成").to_string()
        } else {
            parts.join(" · ")
        }
    }
}

fn format_pct(v: f64) -> String {
    let rounded = (v * 10.0).round() / 10.0;
    if (rounded.fract()).abs() < 0.05 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded:.1}")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TitleBonusCaps {
    pub max_attack_pct: f64,
    pub max_defense_pct: f64,
    pub max_hp_pct: f64,
    pub max_move_speed_pct: f64,
    pub max_drop_rate_pct: f64,
    pub max_flat_hp: i32,
    pub max_flat_attack: i32,
    pub max_flat_defense: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TitleMilestone {
    pub required_count: u32,
    pub label: String,
    pub bonus: TitleBonus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TitleDefinition {
    pub id: String,
    pub name: String,
    pub category: TitleCategory,
    pub tier: EquipTier,
    /// `None` = permanent; `Some(secs)` = competitive timed title (no paid renewal).
    #[serde(default)]
    pub duration_seconds: Option<u64>,
    pub description: String,
    pub condition_text: String,
    pub bonus: TitleBonus,
}

impl TitleDefinition {
    pub const fn is_timed(&self) -> bool {
        self.duration_seconds.is_some()
    }

    pub const fn tier_wire_code(&self) -> u8 {
        match self.tier {
            EquipTier::Mortal => 0,
            EquipTier::Spirit => 1,
            EquipTier::Treasure => 2,
            EquipTier::Immortal => 3,
            EquipTier::Divine => 4,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TitlesConfig {
    pub schema_version: u32,
    pub allow_paid_renewal: bool,
    pub caps: TitleBonusCaps,
    pub milestones: Vec<TitleMilestone>,
    pub titles: Vec<TitleDefinition>,
}

impl TitlesConfig {
    pub fn find(&self, id: &str) -> Option<&TitleDefinition> {
        self.titles.iter().find(|t| t.id == id)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.allow_paid_renewal {
            return Err("titles.allow_paid_renewal must be false in XLQY 3.0".into());
        }
        if self.titles.is_empty() {
            return Err("titles.titles must not be empty".into());
        }
        if self.caps.max_attack_pct <= 0.0
            || self.caps.max_attack_pct > 25.0
            || self.caps.max_defense_pct <= 0.0
            || self.caps.max_hp_pct <= 0.0
        {
            return Err("titles.caps must be restrained positive bounds".into());
        }
        let mut seen = std::collections::HashSet::new();
        for t in &self.titles {
            if t.id.trim().is_empty() || t.name.trim().is_empty() {
                return Err("title definition id/name cannot be empty".into());
            }
            if !seen.insert(t.id.as_str()) {
                return Err(format!("duplicate title id '{}'", t.id));
            }
            if let Some(secs) = t.duration_seconds {
                if secs == 0 {
                    return Err(format!("timed title '{}' duration_seconds must be > 0", t.id));
                }
            }
        }
        let mut prev_req = 0u32;
        for m in &self.milestones {
            if m.required_count <= prev_req {
                return Err("titles.milestones required_count must strictly increase".into());
            }
            prev_req = m.required_count;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnedTitle {
    pub id: String,
    pub unlocked_at_ms: u64,
    /// `0` = permanent; `> 0` = exact Unix ms expiry (auto-pruned when `now_ms >= expires_at_ms`).
    pub expires_at_ms: u64,
}

impl OwnedTitle {
    pub fn is_active_at(&self, now_ms: u64) -> bool {
        self.expires_at_ms == 0 || now_ms < self.expires_at_ms
    }

    pub fn remaining_secs(&self, now_ms: u64) -> u64 {
        if self.expires_at_ms == 0 {
            0
        } else {
            self.expires_at_ms.saturating_sub(now_ms).div_ceil(1_000)
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TitleProgressCounters {
    #[serde(default)]
    pub stall_sales_total: u64,
    #[serde(default)]
    pub recycled_equips_total: u64,
    #[serde(default)]
    pub enchants_applied: u64,
    #[serde(default)]
    pub mythic_pets_seen: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerTitleState {
    #[serde(default)]
    pub equipped_title_id: Option<String>,
    #[serde(default)]
    pub owned: Vec<OwnedTitle>,
    #[serde(default)]
    pub progress: TitleProgressCounters,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TitleUnlockOutcome {
    pub title_id: String,
    pub title_name: String,
    pub newly_unlocked: bool,
    pub refreshed_timed: bool,
    pub expires_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EffectiveTitleSummary {
    pub owned_count: u32,
    pub reached_milestones: usize,
    pub active_overhead_id: String,
    pub active_overhead_name: String,
    pub active_overhead_tier: u8,
    pub total_bonus: TitleBonus,
}

/// Remove expired timed titles and auto-clear overhead display if the worn title expired.
/// Returns the IDs of titles that just expired.
pub fn prune_expired_titles(state: &mut PlayerTitleState, now_ms: u64) -> Vec<String> {
    let mut expired = Vec::new();
    state.owned.retain(|o| {
        if o.is_active_at(now_ms) {
            true
        } else {
            expired.push(o.id.clone());
            false
        }
    });
    if let Some(ref eq_id) = state.equipped_title_id {
        if !state.owned.iter().any(|o| &o.id == eq_id) {
            state.equipped_title_id = None;
        }
    }
    expired
}

/// Revoke a title (e.g., when a ranking #1 crown is overtaken or the holder becomes red-named).
/// Removes `title_id` from `state.owned` and clears `equipped_title_id` if it matches.
/// Returns `true` if the player's title state changed.
pub fn revoke_title(state: &mut PlayerTitleState, title_id: &str) -> bool {
    let before_len = state.owned.len();
    state.owned.retain(|o| o.id != title_id);
    let mut changed = state.owned.len() != before_len;
    if state.equipped_title_id.as_deref() == Some(title_id) {
        state.equipped_title_id = None;
        changed = true;
    }
    changed
}

/// Grant a title by config ID.
/// - Permanent titles are idempotent (never duplicated).
/// - Timed competitive titles refresh their `duration_seconds` window when re-won in gameplay.
pub fn unlock_title(
    state: &mut PlayerTitleState,
    cfg: &TitlesConfig,
    title_id: &str,
    now_ms: u64,
) -> Result<TitleUnlockOutcome, String> {
    prune_expired_titles(state, now_ms);
    let def = cfg
        .find(title_id)
        .ok_or_else(|| format!("unknown title id '{title_id}'"))?;
    let expires_at_ms = def
        .duration_seconds
        .map(|s| now_ms.saturating_add(s.saturating_mul(1_000)))
        .unwrap_or(0);

    if let Some(existing) = state.owned.iter_mut().find(|o| o.id == title_id) {
        if expires_at_ms > 0 {
            existing.unlocked_at_ms = now_ms;
            existing.expires_at_ms = expires_at_ms;
            return Ok(TitleUnlockOutcome {
                title_id: def.id.clone(),
                title_name: def.name.clone(),
                newly_unlocked: false,
                refreshed_timed: true,
                expires_at_ms,
            });
        }
        return Ok(TitleUnlockOutcome {
            title_id: def.id.clone(),
            title_name: def.name.clone(),
            newly_unlocked: false,
            refreshed_timed: false,
            expires_at_ms: existing.expires_at_ms,
        });
    }

    state.owned.push(OwnedTitle {
        id: def.id.clone(),
        unlocked_at_ms: now_ms,
        expires_at_ms,
    });
    // Auto-wear the player's very first unlocked title if nothing is worn yet.
    if state.equipped_title_id.is_none() {
        state.equipped_title_id = Some(def.id.clone());
    }
    Ok(TitleUnlockOutcome {
        title_id: def.id.clone(),
        title_name: def.name.clone(),
        newly_unlocked: true,
        refreshed_timed: false,
        expires_at_ms,
    })
}

/// Equip an owned, non-expired title for overhead display, or pass `None` / `""` to hide.
/// Does NOT affect passive attribute bonuses (cosmetic & stats are strictly separated).
pub fn equip_title(
    state: &mut PlayerTitleState,
    cfg: &TitlesConfig,
    title_id: Option<&str>,
    now_ms: u64,
) -> Result<Option<String>, String> {
    prune_expired_titles(state, now_ms);
    let Some(id) = title_id.map(str::trim).filter(|s| !s.is_empty()) else {
        state.equipped_title_id = None;
        return Ok(None);
    };
    let def = cfg
        .find(id)
        .ok_or_else(|| crate::tr!("称号不存在").to_string())?;
    if !state.owned.iter().any(|o| o.id == id && o.is_active_at(now_ms)) {
        return Err(crate::tr!("尚未解锁该称号，无法佩戴").to_string());
    }
    state.equipped_title_id = Some(def.id.clone());
    Ok(Some(def.name.clone()))
}

/// Recompute the character's total active title bonuses (all owned active titles
/// + reached collection gallery milestones), clamped to `cfg.caps`.
pub fn compute_effective_titles(
    state: &PlayerTitleState,
    cfg: &TitlesConfig,
    now_ms: u64,
) -> EffectiveTitleSummary {
    let mut owned_count = 0u32;
    let mut total = TitleBonus::default();

    for owned in &state.owned {
        if !owned.is_active_at(now_ms) {
            continue;
        }
        if let Some(def) = cfg.find(&owned.id) {
            owned_count += 1;
            total.add_assign(&def.bonus);
        }
    }

    let mut reached_milestones = 0usize;
    for ms in &cfg.milestones {
        if owned_count >= ms.required_count {
            reached_milestones += 1;
            total.add_assign(&ms.bonus);
        }
    }

    total.clamp_to(&cfg.caps);

    let (active_overhead_id, active_overhead_name, active_overhead_tier) = state
        .equipped_title_id
        .as_deref()
        .and_then(|id| {
            let active = state.owned.iter().any(|o| o.id == id && o.is_active_at(now_ms));
            active.then(|| cfg.find(id)).flatten()
        })
        .map(|def| (def.id.clone(), def.name.clone(), def.tier_wire_code()))
        .unwrap_or_else(|| (String::new(), String::new(), 0));

    EffectiveTitleSummary {
        owned_count,
        reached_milestones,
        active_overhead_id,
        active_overhead_name,
        active_overhead_tier,
        total_bonus: total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn load_repo_titles() -> TitlesConfig {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3/titles.json");
        let raw = std::fs::read_to_string(dir).expect("read data/v3/titles.json");
        let cfg: TitlesConfig = serde_json::from_str(&raw).expect("parse titles.json");
        cfg.validate().expect("validate titles.json");
        cfg
    }

    #[test]
    fn repo_titles_config_validates_and_separates_cosmetic_from_passive_stats() {
        let cfg = load_repo_titles();
        assert!(!cfg.allow_paid_renewal);
        assert!(cfg.titles.len() >= 20);

        let now = 1_760_000_000_000u64;
        let mut st = PlayerTitleState::default();

        // Unlock 3 permanent titles -> triggers 3-title milestone automatically!
        unlock_title(&mut st, &cfg, "starter_welcome", now).unwrap();
        unlock_title(&mut st, &cfg, "tower_floor_10", now).unwrap();
        unlock_title(&mut st, &cfg, "first_rare_pet", now).unwrap();

        let sum_worn = compute_effective_titles(&st, &cfg, now);
        assert_eq!(sum_worn.owned_count, 3);
        assert_eq!(sum_worn.reached_milestones, 1);
        assert_eq!(sum_worn.active_overhead_name, "初入仙途");
        // flat_hp: 60 + 100 + 90 + 150(milestone 3) = 400
        assert_eq!(sum_worn.total_bonus.flat_hp, 400);
        assert!((sum_worn.total_bonus.move_speed_pct - 2.0).abs() < 1e-6);

        // Unequip overhead display -> bonuses MUST stay 100% unchanged!
        equip_title(&mut st, &cfg, None, now).unwrap();
        let sum_hidden = compute_effective_titles(&st, &cfg, now);
        assert!(sum_hidden.active_overhead_name.is_empty());
        assert_eq!(sum_hidden.total_bonus, sum_worn.total_bonus);

        // Equipping a locked title MUST fail.
        assert!(equip_title(&mut st, &cfg, Some("tower_weekly_rank1"), now).is_err());
    }

    #[test]
    fn timed_competitive_title_expires_cleanly_and_caps_prevent_power_creep() {
        let cfg = load_repo_titles();
        let t0 = 1_760_000_000_000u64;
        let mut st = PlayerTitleState::default();

        // Unlock ALL titles simultaneously -> hard caps MUST clamp stats!
        for def in &cfg.titles {
            unlock_title(&mut st, &cfg, &def.id, t0).unwrap();
        }
        equip_title(&mut st, &cfg, Some("tower_weekly_rank1"), t0).unwrap();

        let maxed = compute_effective_titles(&st, &cfg, t0);
        assert_eq!(maxed.active_overhead_name, "通天剑圣");
        assert_eq!(maxed.active_overhead_tier, 4);
        assert!(maxed.total_bonus.attack_pct <= cfg.caps.max_attack_pct + 1e-9);
        assert!(maxed.total_bonus.defense_pct <= cfg.caps.max_defense_pct + 1e-9);
        assert!(maxed.total_bonus.hp_pct <= cfg.caps.max_hp_pct + 1e-9);
        assert!(maxed.total_bonus.move_speed_pct <= cfg.caps.max_move_speed_pct + 1e-9);
        assert!(maxed.total_bonus.drop_rate_pct <= cfg.caps.max_drop_rate_pct + 1e-9);
        assert!(maxed.total_bonus.flat_hp <= cfg.caps.max_flat_hp);

        // Advance 7 days + 1s -> timed competitive titles expire & overhead clears!
        let t_after_7d = t0 + 604_801_000;
        let expired = prune_expired_titles(&mut st, t_after_7d);
        assert!(expired.iter().any(|id| id == "tower_weekly_rank1"));
        assert!(expired.iter().any(|id| id == "boss_slayer_rare"));
        assert!(st.equipped_title_id.is_none());

        let post = compute_effective_titles(&st, &cfg, t_after_7d);
        assert!(post.active_overhead_name.is_empty());
        assert!(post.owned_count < maxed.owned_count);
    }

    #[test]
    fn revoke_title_removes_owned_clears_equipped_and_preserves_other_titles() {
        let cfg = load_repo_titles();
        let t0 = 1_760_000_000_000u64;
        let mut st = PlayerTitleState::default();

        for (id, expected_name) in [
            ("rank1_huazhong_kills", "绝域战神"),
            ("rank1_equip_collection", "神兵天尊"),
            ("rank1_level", "九州第一仙"),
            ("rank1_numen", "元神至尊"),
            ("rank1_favor", "倾世知音"),
            ("rank1_guild_master", "天下第一帮主"),
            ("full_divine_gear", "万器归宗"),
            ("quad_gold_artisan", "四象天成"),
        ] {
            let def = cfg.find(id).expect("new title exists in data/v3/titles.json");
            assert_eq!(def.name, expected_name);
        }
        // 杀手榜 crown MUST NOT exist.
        assert!(cfg.find("rank1_killer").is_none());

        unlock_title(&mut st, &cfg, "starter_welcome", t0).unwrap();
        unlock_title(&mut st, &cfg, "rank1_huazhong_kills", t0).unwrap();
        equip_title(&mut st, &cfg, Some("rank1_huazhong_kills"), t0).unwrap();

        let before = compute_effective_titles(&st, &cfg, t0);
        assert_eq!(before.active_overhead_name, "绝域战神");
        assert_eq!(before.owned_count, 2);

        // Revoking a non-owned title is a no-op.
        assert!(!revoke_title(&mut st, "rank1_level"));

        // Revoking the worn crown clears overhead and strips its passive bonus.
        assert!(revoke_title(&mut st, "rank1_huazhong_kills"));
        assert!(!revoke_title(&mut st, "rank1_huazhong_kills"));
        assert!(st.equipped_title_id.is_none());

        let after = compute_effective_titles(&st, &cfg, t0);
        assert!(after.active_overhead_name.is_empty());
        assert_eq!(after.owned_count, 1);
        assert!(after.total_bonus.attack_pct < before.total_bonus.attack_pct);

        // Revoking an unworn crown leaves another equipped title intact.
        equip_title(&mut st, &cfg, Some("starter_welcome"), t0).unwrap();
        unlock_title(&mut st, &cfg, "rank1_equip_collection", t0).unwrap();
        assert!(revoke_title(&mut st, "rank1_equip_collection"));
        assert_eq!(st.equipped_title_id.as_deref(), Some("starter_welcome"));
    }
}
