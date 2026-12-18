//! XLQY 3.0 World Boss contest (strictly individual highest-damage ownership),
//! config-driven fixed/rare Boss loot (guaranteed 神器 & random-special-affix
//! upgradable mounts), and walk-only clickable chat coordinate links.

use std::collections::BTreeMap;

use rand::Rng;
use serde::{Deserialize, Serialize};

use super::bag::V3StackItem;
use super::config::{
    DynamicRatesConfig, EquipTier, EquipmentRulesConfig, FixedBossDef, RareWorldBossDef,
    WorldBossesConfig,
};
use super::equipment::{roll_affixes_for_tier, V3Affix, V3EquipmentItem};

/// Pure individual highest-damage Boss ownership tracker (NO party share).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BossDamageLedger {
    pub damage_by_player: BTreeMap<String, u64>,
}

impl BossDamageLedger {
    pub fn record_damage(&mut self, player_name: &str, amount: u64) {
        if amount == 0 {
            return;
        }
        let entry = self
            .damage_by_player
            .entry(player_name.to_string())
            .or_insert(0);
        *entry = entry.saturating_add(amount);
    }

    /// Returns the single player with the highest total damage (`None` if empty).
    pub fn owner(&self) -> Option<(&str, u64)> {
        self.damage_by_player
            .iter()
            .max_by(|(name_a, dmg_a), (name_b, dmg_b)| dmg_a.cmp(dmg_b).then_with(|| name_b.cmp(name_a)))
            .map(|(name, dmg)| (name.as_str(), *dmg))
    }
}

/// Structured clickable coordinate token in chat (`[地图名 (x, y)]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatCoordLink {
    pub map_name: String,
    pub x: i32,
    pub y: i32,
}

impl ChatCoordLink {
    pub fn format_token(&self) -> String {
        format!("[{} ({}, {})]", self.map_name, self.x, self.y)
    }
}

/// Parse all `[地图名 (x, y)]` coordinate links out of a chat line.
pub fn parse_coord_links(text: &str) -> Vec<ChatCoordLink> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find(']') else { break };
        let inside = &rest[..close];
        if let (Some(lp), Some(rp)) = (inside.find('('), inside.rfind(')')) {
            if rp > lp {
                let map_name = inside[..lp].trim();
                let coords = &inside[lp + 1..rp];
                let mut parts = coords.split(',').map(|s| s.trim());
                if let (Some(xs), Some(ys)) = (parts.next(), parts.next()) {
                    if let (Ok(x), Ok(y)) = (xs.parse::<i32>(), ys.parse::<i32>()) {
                        if !map_name.is_empty() {
                            out.push(ChatCoordLink {
                                map_name: map_name.to_string(),
                                x,
                                y,
                            });
                        }
                    }
                }
            }
        }
        rest = &rest[close + 1..];
    }
    out
}

/// Action taken when a player clicks a chat coordinate link.
/// XLQY 3.0 rule: clicking a coordinate NEVER teleports directly to the Boss;
/// it walks there on the same map, or reminds the player to use `土地卷轴`
/// (which teleports only to the map entrance).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoordClickAction {
    AutoWalkTo { x: i32, y: i32 },
    NeedLandScrollToEntrance { target_map: String, hint: String },
}

pub fn resolve_coord_click(current_map: &str, link: &ChatCoordLink) -> CoordClickAction {
    if current_map == link.map_name {
        CoordClickAction::AutoWalkTo {
            x: link.x,
            y: link.y,
        }
    } else {
        CoordClickAction::NeedLandScrollToEntrance {
            target_map: link.map_name.clone(),
            hint: format!(
                "你当前不在「{}」，请先使用土地卷轴传送到该地图门口后再自动寻路",
                link.map_name
            ),
        }
    }
}

pub fn format_boss_spawn_announcement(boss_name: &str, map_name: &str, coord: [i32; 2], is_rare: bool) -> String {
    let link = ChatCoordLink {
        map_name: map_name.to_string(),
        x: coord[0],
        y: coord[1],
    };
    if is_rare {
        format!(
            "【全服稀有大Boss】「{}」已降临 {}！最高伤害独享归属（可爆特殊属性坐骑与天兽令）！",
            boss_name,
            link.format_token()
        )
    } else {
        format!(
            "【世界Boss】「{}」已刷新于 {}！最高伤害独享归属（必爆随机词条神器）！",
            boss_name,
            link.format_token()
        )
    }
}

pub fn effective_boss_respawn_ms(base_minutes: u64, boss_respawn_mult: f64) -> u64 {
    let base_ms = (base_minutes as f64) * 60_000.0;
    (base_ms * boss_respawn_mult.clamp(0.25, 2.0)).round() as u64
}

#[derive(Debug, Clone)]
pub struct FixedBossLoot {
    pub equipment: Vec<V3EquipmentItem>,
    pub enhance_gems: u32,
}

pub fn roll_fixed_boss_loot<R: Rng + ?Sized>(
    boss: &FixedBossDef,
    gold_affix_mult: f64,
    eq_cfg: &EquipmentRulesConfig,
    rate_cfg: &DynamicRatesConfig,
    next_uid: &mut u64,
    rng: &mut R,
) -> FixedBossLoot {
    let mut equipment = Vec::new();
    for i in 0..boss.guaranteed_divine_equip {
        *next_uid += 1;
        let affixes = roll_affixes_for_tier(EquipTier::Divine, gold_affix_mult, eq_cfg, rate_cfg, rng);
        equipment.push(V3EquipmentItem {
            item_uid: *next_uid,
            name: format!("{}·神器{}", boss.name, i + 1),
            slot_kind: rng.gen_range(0..8),
            tier: EquipTier::Divine,
            level: 80,
            enhance_stars: 0,
            identified: true,
            affixes,
            temp_enchant: None,
        });
    }
    for i in 0..boss.extra_immortal_equip {
        *next_uid += 1;
        let affixes = roll_affixes_for_tier(EquipTier::Immortal, gold_affix_mult, eq_cfg, rate_cfg, rng);
        equipment.push(V3EquipmentItem {
            item_uid: *next_uid,
            name: format!("{}·仙器{}", boss.name, i + 1),
            slot_kind: rng.gen_range(0..8),
            tier: EquipTier::Immortal,
            level: 70,
            enhance_stars: 0,
            identified: true,
            affixes,
            temp_enchant: None,
        });
    }
    let enhance_gems = if boss.enhance_gems[1] > boss.enhance_gems[0] {
        rng.gen_range(boss.enhance_gems[0]..=boss.enhance_gems[1])
    } else {
        boss.enhance_gems[0]
    };
    FixedBossLoot {
        equipment,
        enhance_gems,
    }
}

#[derive(Debug, Clone)]
pub struct RareWorldBossLoot {
    pub mount_drop: Option<(String, Vec<V3Affix>)>,
    pub beast_tokens: u32,
    pub divine_shards: u32,
    pub enhance_gems: u32,
}

pub fn roll_rare_world_boss_loot<R: Rng + ?Sized>(
    boss: &RareWorldBossDef,
    wb_cfg: &WorldBossesConfig,
    rng: &mut R,
) -> RareWorldBossLoot {
    let pick_range = |r: [u32; 2], rng: &mut R| -> u32 {
        if r[1] > r[0] {
            rng.gen_range(r[0]..=r[1])
        } else {
            r[0]
        }
    };
    let beast_tokens = pick_range(boss.guaranteed_beast_tokens, rng);
    let divine_shards = pick_range(boss.guaranteed_divine_shards, rng);
    let enhance_gems = pick_range(boss.guaranteed_enhance_gems, rng);

    let mount_drop = if !boss.mount_pool.is_empty() && rng.gen::<f64>() < boss.mount_drop_chance {
        let mount_name = boss.mount_pool[rng.gen_range(0..boss.mount_pool.len())].clone();
        let count = if rng.gen::<f64>() < boss.mount_double_affix_chance {
            2
        } else {
            1
        };
        let mut affixes = Vec::with_capacity(count);
        let pool = &wb_cfg.mount_special_affixes;
        if !pool.is_empty() {
            let mut used = Vec::new();
            for _ in 0..count {
                let mut idx = rng.gen_range(0..pool.len());
                if used.len() < pool.len() {
                    while used.contains(&idx) {
                        idx = rng.gen_range(0..pool.len());
                    }
                }
                used.push(idx);
                let def = &pool[idx];
                let val = if def.max > def.min {
                    rng.gen_range(def.min..=def.max)
                } else {
                    def.min
                };
                affixes.push(V3Affix {
                    id: def.id.clone(),
                    label: def.label.clone(),
                    value: val,
                    unit: def.unit.clone(),
                    is_gold: true,
                });
            }
        }
        Some((mount_name, affixes))
    } else {
        None
    };

    RareWorldBossLoot {
        mount_drop,
        beast_tokens,
        divine_shards,
        enhance_gems,
    }
}

/// Upgrade a Boss-dropped mount tier while preserving 100% of its innate special affixes.
pub fn upgrade_mount_preserve_affixes(mount: &mut V3StackItem, max_tier: u8) -> Result<u8, String> {
    if mount.mount_tier >= max_tier {
        return Err("坐骑已达最高阶".into());
    }
    mount.mount_tier += 1;
    Ok(mount.mount_tier)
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
    fn individual_highest_damage_wins_without_party_share() {
        let mut ledger = BossDamageLedger::default();
        ledger.record_damage("甲", 120_000);
        ledger.record_damage("乙", 95_000);
        ledger.record_damage("甲", 30_000);
        ledger.record_damage("丙", 149_999);
        assert_eq!(ledger.owner(), Some(("甲", 150_000)));
    }

    #[test]
    fn chat_coord_click_walks_on_same_map_and_never_teleports() {
        let msg = format_boss_spawn_announcement("武当魔尊", "武当山", [1280, 960], false);
        let links = parse_coord_links(&msg);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].map_name, "武当山");
        assert_eq!(
            resolve_coord_click("武当山", &links[0]),
            CoordClickAction::AutoWalkTo { x: 1280, y: 960 }
        );
        assert!(matches!(
            resolve_coord_click("杭州城", &links[0]),
            CoordClickAction::NeedLandScrollToEntrance { .. }
        ));
    }

    #[test]
    fn fixed_boss_guarantees_divine_and_rare_boss_drops_upgradable_affix_mount() {
        let cfg = load_cfg();
        let mut rng = SmallRng::seed_from_u64(2026);
        let mut uid = 1000u64;
        let fixed = roll_fixed_boss_loot(
            &cfg.world_bosses.fixed_bosses[0],
            1.4,
            &cfg.equipment_rules,
            &cfg.dynamic_rates,
            &mut uid,
            &mut rng,
        );
        assert!(fixed.equipment.iter().any(|e| e.tier == EquipTier::Divine));

        let mut mount_hits = 0usize;
        for _ in 0..100 {
            let rare = roll_rare_world_boss_loot(
                &cfg.world_bosses.rare_world_bosses[0],
                &cfg.world_bosses,
                &mut rng,
            );
            assert!(rare.beast_tokens >= 2);
            if let Some((name, affixes)) = rare.mount_drop {
                mount_hits += 1;
                assert!(!affixes.is_empty());
                let mut item = V3StackItem {
                    item_uid: 1,
                    name,
                    category: ItemCategory::PetsMounts,
                    quantity: 1,
                    bound: false,
                    expires_at_ms: 0,
                    pet_spring_expires_ms: 0,
                    mount_affixes: affixes.clone(),
                    mount_tier: 0,
                };
                assert_eq!(upgrade_mount_preserve_affixes(&mut item, 10).unwrap(), 1);
                assert_eq!(item.mount_affixes, affixes);
            }
        }
        assert!(mount_hits >= 10, "expected ~22% mount drops over 100 kills");
    }
}
