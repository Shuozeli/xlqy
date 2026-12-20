//! XLQY 3.0 Pets: pet-bound 宠物灵泉 (transfers on trade), config-driven
//! `天兽令` gacha wheel with transparent 120/25 hard pity, 6 传世神兽 passives,
//! and normal-map wild basic pet capture gating.

use rand::Rng;
use serde::{Deserialize, Serialize};

use super::bag::V3StackItem;
use super::config::{MapPolicyEntry, MythicPetPassiveConfig, PetBoundSpringConfig, PetsGachaConfig};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GachaPityState {
    pub mythic_pity: u32,
    pub rare_pity: u32,
    pub total_pulls: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GachaRewardTier {
    Mythic,
    Rare,
    Growth,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GachaPullOutcome {
    pub tier: GachaRewardTier,
    pub item_name: String,
    pub count: u32,
    pub triggered_hard_pity: bool,
    pub broadcast: Option<String>,
    pub mythic_pity_after: u32,
    pub rare_pity_after: u32,
}

/// Execute one `天兽令` gacha pull using `data/v3/pets_gacha.json`.
pub fn pull_beast_token<R: Rng + ?Sized>(
    player_name: &str,
    pity: &mut GachaPityState,
    cfg: &PetsGachaConfig,
    rng: &mut R,
) -> GachaPullOutcome {
    let g = &cfg.gacha;
    pity.total_pulls = pity.total_pulls.saturating_add(1);
    pity.mythic_pity = pity.mythic_pity.saturating_add(1);
    pity.rare_pity = pity.rare_pity.saturating_add(1);

    let hit_mythic_pity = pity.mythic_pity >= g.mythic_hard_pity;
    let roll = rng.gen::<f64>();
    if hit_mythic_pity || roll < g.mythic_chance {
        pity.mythic_pity = 0;
        pity.rare_pity = 0;
        let name = g.mythic_pool[rng.gen_range(0..g.mythic_pool.len())].clone();
        let broadcast = Some(format!(
            "【天兽轮盘】恭喜「{player_name}」喜获传世神兽「{name}」！"
        ));
        return GachaPullOutcome {
            tier: GachaRewardTier::Mythic,
            item_name: name,
            count: 1,
            triggered_hard_pity: hit_mythic_pity,
            broadcast,
            mythic_pity_after: pity.mythic_pity,
            rare_pity_after: pity.rare_pity,
        };
    }

    let hit_rare_pity = pity.rare_pity >= g.rare_hard_pity;
    if hit_rare_pity || roll < (g.mythic_chance + g.rare_chance) {
        pity.rare_pity = 0;
        let name = g.rare_pool[rng.gen_range(0..g.rare_pool.len())].clone();
        let broadcast = Some(format!(
            "【天兽轮盘】恭喜「{player_name}」抽中珍稀灵兽「{name}」！"
        ));
        return GachaPullOutcome {
            tier: GachaRewardTier::Rare,
            item_name: name,
            count: 1,
            triggered_hard_pity: hit_rare_pity,
            broadcast,
            mythic_pity_after: pity.mythic_pity,
            rare_pity_after: pity.rare_pity,
        };
    }

    // Weighted growth reward.
    let total_w: u32 = g.growth_rewards.iter().map(|r| r.weight).sum();
    let mut chosen = &g.growth_rewards[0];
    if total_w > 0 {
        let mut r = rng.gen_range(0..total_w);
        for item in &g.growth_rewards {
            if r < item.weight {
                chosen = item;
                break;
            }
            r -= item.weight;
        }
    }
    GachaPullOutcome {
        tier: GachaRewardTier::Growth,
        item_name: chosen.item_name.clone(),
        count: chosen.count,
        triggered_hard_pity: false,
        broadcast: None,
        mythic_pity_after: pity.mythic_pity,
        rare_pity_after: pity.rare_pity,
    }
}

/// Apply a `单宠灵泉露` directly to an individual pet item (transfers on trade).
pub fn apply_pet_bound_spring(
    pet_item: &mut V3StackItem,
    now_ms: u64,
    cfg: &PetBoundSpringConfig,
) -> u64 {
    let base = pet_item.pet_spring_expires_ms.max(now_ms);
    let next = base.saturating_add(cfg.dew_duration_seconds.saturating_mul(1_000));
    pet_item.pet_spring_expires_ms = next;
    next
}

pub fn is_pet_spring_active(pet_item: &V3StackItem, now_ms: u64) -> bool {
    pet_item.pet_spring_expires_ms > now_ms
}

/// Look up the config-parameterized passive for one of the 6 传世神兽.
pub fn active_mythic_passive<'a>(
    pet_name: &str,
    cfg: &'a PetsGachaConfig,
) -> Option<&'a MythicPetPassiveConfig> {
    cfg.mythic_passives.get(pet_name)
}

/// Wild basic pet capture is allowed on normal maps when both config flags permit.
pub fn can_capture_wild_pet(policy: &MapPolicyEntry, cfg: &PetsGachaConfig) -> bool {
    cfg.allow_wild_basic_capture && policy.allow_wild_pet_capture
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v3::bag::ItemCategory;
    use crate::v3::config::V3ConfigBundle;
    use rand::rngs::SmallRng;
    use rand::SeedableRng;
    use std::path::PathBuf;

    fn load_cfg() -> V3ConfigBundle {
        V3ConfigBundle::load_from_dir(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3"),
        )
        .unwrap()
    }

    #[test]
    fn hard_pity_guarantees_rare_at_25_and_mythic_at_120() {
        let cfg = load_cfg();
        let mut rng = SmallRng::seed_from_u64(55);
        let mut pity = GachaPityState::default();
        let mut saw_rare_or_better_within_25 = false;
        let mut saw_mythic_within_120 = false;
        for i in 1..=120 {
            let out = pull_beast_token("测试侠客", &mut pity, &cfg.pets_gacha, &mut rng);
            if i <= 25 && matches!(out.tier, GachaRewardTier::Rare | GachaRewardTier::Mythic) {
                saw_rare_or_better_within_25 = true;
            }
            if out.tier == GachaRewardTier::Mythic {
                saw_mythic_within_120 = true;
                assert!(out.broadcast.as_deref().unwrap().contains("传世神兽"));
                assert_eq!(out.mythic_pity_after, 0);
            }
        }
        assert!(saw_rare_or_better_within_25);
        assert!(saw_mythic_within_120);
    }

    #[test]
    fn pet_bound_spring_sticks_to_pet_and_all_six_mythic_passives_load() {
        let cfg = load_cfg();
        let now_ms = 1_700_000_000_000_u64;
        let mut pet = V3StackItem {
            item_uid: 88,
            name: "齐天大圣".into(),
            category: ItemCategory::PetsMounts,
            quantity: 1,
            bound: false,
            expires_at_ms: 0,
            pet_spring_expires_ms: 0,
            mount_affixes: vec![],
            mount_tier: 0,
        };
        let exp = apply_pet_bound_spring(&mut pet, now_ms, &cfg.pets_gacha.pet_bound_spring);
        assert_eq!(exp, now_ms + 86_400 * 1_000);
        assert!(is_pet_spring_active(&pet, now_ms + 1_000));
        assert!(!is_pet_spring_active(&pet, exp));

        for name in [
            "红斗篷",
            "极品红斗篷",
            "冬之仙子",
            "启娴仙子",
            "冬之幻灵",
            "启娴幻灵",
            "雪刃虎",
            "噬炎鸟",
            "冥光狼",
            "从从",
            "金猪",
            "齐天大圣",
            "高乐",
            "极品高乐",
        ] {
            assert!(
                active_mythic_passive(name, &cfg.pets_gacha).is_some(),
                "missing passive config for {name}"
            );
        }
        assert_eq!(
            active_mythic_passive("红斗篷", &cfg.pets_gacha)
                .unwrap()
                .boss_damage_pct,
            12
        );
        assert_eq!(
            active_mythic_passive("极品红斗篷", &cfg.pets_gacha)
                .unwrap()
                .boss_damage_pct,
            16
        );
        assert_eq!(
            active_mythic_passive("齐天大圣", &cfg.pets_gacha)
                .unwrap()
                .boss_damage_pct,
            15
        );
        assert_eq!(
            active_mythic_passive("金猪", &cfg.pets_gacha)
                .unwrap()
                .equip_drop_bonus_pct,
            10
        );
    }

    #[test]
    fn all_138_playable_original_pets_are_obtainable_in_v3() {
        use std::collections::HashSet;

        let cfg = load_cfg();
        let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let cat_raw = std::fs::read_to_string(data_dir.join("pets/catalogue.json")).unwrap();
        let cat: serde_json::Value = serde_json::from_str(&cat_raw).unwrap();
        let pop_raw =
            std::fs::read_to_string(data_dir.join("monsters/population_by_map.json")).unwrap();
        let pop: serde_json::Value = serde_json::from_str(&pop_raw).unwrap();

        // Collect all 138 playable original XLQY2 pets (kind == 8 && equip_id > 0).
        let mut playable: HashSet<String> = HashSet::new();
        for entry in cat["pets"].as_array().unwrap() {
            let kind = entry["source_item"]["kind"]["source_id"].as_u64().unwrap_or(0);
            let eq = entry["source_item"]["equip_id"].as_i64().unwrap_or(0);
            if kind == 8 && eq > 0 {
                playable.insert(entry["name"].as_str().unwrap().to_string());
            }
        }
        assert_eq!(
            playable.len(),
            138,
            "original XLQY2 catalogue must have exactly 138 playable pets"
        );

        // Collect all wild monsters already spawning on original public maps.
        let mut wild_original: HashSet<String> = HashSet::new();
        if let Some(maps) = pop.as_object() {
            for (_map, list) in maps {
                if let Some(arr) = list.as_array() {
                    for row in arr {
                        if let Some(n) = row
                            .get("name")
                            .or_else(|| row.get("monster"))
                            .or_else(|| row.get("template"))
                            .and_then(|v| v.as_str())
                        {
                            wild_original.insert(n.to_string());
                        }
                    }
                }
            }
        }

        // Verify every gacha & restored wild pet entry is a real playable original pet.
        let mythic_set: HashSet<String> = cfg.pets_gacha.gacha.mythic_pool.iter().cloned().collect();
        let rare_set: HashSet<String> = cfg.pets_gacha.gacha.rare_pool.iter().cloned().collect();
        let mut restored_wild: HashSet<String> = HashSet::new();
        for sp in &cfg.pets_gacha.extra_wild_pet_spawns {
            assert!(
                playable.contains(&sp.pet_name),
                "extra_wild_pet_spawns pet '{}' is not a playable original pet",
                sp.pet_name
            );
            let policy = cfg.policy_for_map(&sp.map_name);
            assert!(
                can_capture_wild_pet(&policy, &cfg.pets_gacha),
                "restored wild pet '{}' map '{}' must allow wild capture",
                sp.pet_name,
                sp.map_name
            );
            restored_wild.insert(sp.pet_name.clone());
        }
        for name in mythic_set.iter().chain(rare_set.iter()) {
            assert!(
                playable.contains(name),
                "gacha pool pet '{name}' is not a playable original pet"
            );
        }
        assert!(mythic_set.contains("红斗篷"));
        assert!(mythic_set.contains("极品红斗篷"));
        assert!(mythic_set.contains("从从"));
        assert!(mythic_set.contains("冬之幻灵"));
        assert!(mythic_set.contains("启娴幻灵"));

        // Prove 138 / 138 = 100.0% coverage (zero unobtainable original pets).
        let mut unobtainable: Vec<String> = playable
            .iter()
            .filter(|n| {
                !wild_original.contains(*n)
                    && !restored_wild.contains(*n)
                    && !mythic_set.contains(*n)
                    && !rare_set.contains(*n)
            })
            .cloned()
            .collect();
        unobtainable.sort();
        assert!(
            unobtainable.is_empty(),
            "unobtainable original XLQY2 pets remain: {unobtainable:?}"
        );
    }
}
