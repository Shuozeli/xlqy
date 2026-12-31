//! XLQY 3.0 World Boss contest (strictly individual highest-damage ownership),
//! config-driven fixed/rare Boss loot (guaranteed 神器 & random-special-affix
//! upgradable mounts), and walk-only clickable chat coordinate links.

use std::collections::BTreeMap;

use rand::seq::SliceRandom;
use rand::Rng;
use serde::{Deserialize, Serialize};

use super::config::{
    DynamicRatesConfig, EquipTier, EquipmentRulesConfig, FixedBossDef, MountAffixDef, MountBossDef,
    RareWorldBossDef, WorldBossesConfig,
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
            hint: crate::tr!(
                "你当前不在「{}」，请先使用土地卷轴传送到该地图门口后再自动寻路",
                link.map_name
            ),
        }
    }
}

/// Says where a boss stands. The link holds world points, which clients walk
/// to when it is clicked; `小地图` is the same place as the minimap shows it
/// under the cursor (`SmallMap.cpp`: 128 x 64 points per step).
pub fn format_boss_spawn_announcement(boss_name: &str, map_name: &str, coord: [i32; 2], is_rare: bool) -> String {
    let link = ChatCoordLink {
        map_name: map_name.to_string(),
        x: coord[0],
        y: coord[1],
    };
    let minimap = format!("{},{}", coord[0] / 128, coord[1] / 64);
    if is_rare {
        crate::tr!(
            "【全服稀有大Boss】「{}」已降临 {}，小地图 {}！最高伤害独享归属（可爆特殊属性坐骑与天兽令）！",
            boss_name,
            link.format_token(),
            minimap
        )
    } else {
        crate::tr!(
            "【世界Boss】「{}」已刷新于 {}，小地图 {}！最高伤害独享归属（必爆随机词条神器）！",
            boss_name,
            link.format_token(),
            minimap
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

/// Which piece of the game's equipment it is depends on who gets it, which
/// the server decides; until then it is the first sword.
const UNCHOSEN_PIECE: &str = "青锋剑";

pub fn roll_fixed_boss_loot<R: Rng + ?Sized>(
    boss: &FixedBossDef,
    gold_affix_mult: f64,
    eq_cfg: &EquipmentRulesConfig,
    rate_cfg: &DynamicRatesConfig,
    next_uid: &mut u64,
    rng: &mut R,
) -> FixedBossLoot {
    let mut equipment = Vec::new();
    for _ in 0..boss.guaranteed_divine_equip {
        *next_uid += 1;
        let affixes = roll_affixes_for_tier(EquipTier::Divine, gold_affix_mult, eq_cfg, rate_cfg, rng);
        equipment.push(V3EquipmentItem {
            item_uid: *next_uid,
            name: UNCHOSEN_PIECE.into(),
            slot_kind: 0,
            tier: EquipTier::Divine,
            level: 0,
            enhance_stars: 0,
            affixes,
            temp_enchant: None,
        });
    }
    for _ in 0..boss.extra_immortal_equip {
        *next_uid += 1;
        let affixes = roll_affixes_for_tier(EquipTier::Immortal, gold_affix_mult, eq_cfg, rate_cfg, rng);
        equipment.push(V3EquipmentItem {
            item_uid: *next_uid,
            name: UNCHOSEN_PIECE.into(),
            slot_kind: 0,
            tier: EquipTier::Immortal,
            level: 0,
            enhance_stars: 0,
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

fn pick_range<R: Rng + ?Sized>(range: [u32; 2], rng: &mut R) -> u32 {
    if range[1] > range[0] {
        rng.gen_range(range[0]..=range[1])
    } else {
        range[0]
    }
}

/// One special attribute of a mount, or two different ones with
/// `double_chance`.
fn roll_mount_affixes<R: Rng + ?Sized>(
    pool: &[MountAffixDef],
    double_chance: f64,
    rng: &mut R,
) -> Vec<V3Affix> {
    let count = if rng.gen::<f64>() < double_chance { 2 } else { 1 };
    let chosen: Vec<_> = pool.choose_multiple(rng, count).collect();
    let affixes = chosen.into_iter().map(|def| V3Affix {
        id: def.id.clone(),
        label: def.label.clone(),
        value: rng.gen_range(def.min..=def.max.max(def.min)),
        unit: def.unit.clone(),
        is_gold: true,
    });
    affixes.collect()
}

#[derive(Debug, Clone)]
pub struct RareWorldBossLoot {
    pub mount_drop: Option<(String, Vec<V3Affix>)>,
    pub beast_tokens: u32,
    pub enhance_gems: u32,
}

pub fn roll_rare_world_boss_loot<R: Rng + ?Sized>(
    boss: &RareWorldBossDef,
    wb_cfg: &WorldBossesConfig,
    rng: &mut R,
) -> RareWorldBossLoot {
    let beast_tokens = pick_range(boss.guaranteed_beast_tokens, rng);
    let enhance_gems = pick_range(boss.guaranteed_enhance_gems, rng);

    let mount_drop = if !boss.mount_pool.is_empty() && rng.gen::<f64>() < boss.mount_drop_chance {
        let mount_name = boss.mount_pool[rng.gen_range(0..boss.mount_pool.len())].clone();
        let affixes = roll_mount_affixes(&wb_cfg.mount_special_affixes, boss.mount_double_affix_chance, rng);
        Some((mount_name, affixes))
    } else {
        None
    };

    RareWorldBossLoot {
        mount_drop,
        beast_tokens,
        enhance_gems,
    }
}

#[derive(Debug, Clone)]
pub struct MountBossLoot {
    pub tier: EquipTier,
    pub affixes: Vec<V3Affix>,
    pub feathers: u32,
}

pub fn roll_mount_boss_loot<R: Rng + ?Sized>(
    boss: &MountBossDef,
    cfg: &WorldBossesConfig,
    rng: &mut R,
) -> MountBossLoot {
    let chosen = boss.mount_tiers.choose_weighted(rng, |chance| chance.weight);
    MountBossLoot {
        // `validate` lets no declaration through without a weight.
        tier: chosen.map_or(EquipTier::Treasure, |chance| chance.tier),
        affixes: roll_mount_affixes(&cfg.mount_special_affixes, boss.mount_double_affix_chance, rng),
        feathers: pick_range(boss.feathers, rng),
    }
}

/// When a mount boss appears after `now_ms`. It keeps to the clock, not to its
/// last death, so that the three of them stay hours apart.
pub fn next_mount_boss_ms(boss: &MountBossDef, now_ms: u64, timezone_offset_hours: i32) -> u64 {
    const MINUTE_MS: i64 = 60_000;
    let period = boss.respawn_minutes.max(1) as i64 * MINUTE_MS;
    let since_midnight = now_ms as i64 + i64::from(timezone_offset_hours) * 60 * MINUTE_MS;
    let since_last = (since_midnight - boss.first_minute as i64 * MINUTE_MS).rem_euclid(period);
    now_ms + (period - since_last) as u64
}

pub fn format_mount_boss_announcement(boss_name: &str, map_name: &str, coord: [i32; 2]) -> String {
    let link = ChatCoordLink {
        map_name: map_name.to_string(),
        x: coord[0],
        y: coord[1],
    };
    let minimap = format!("{},{}", coord[0] / 128, coord[1] / 64);
    crate::tr!(
        "【坐骑首领】「{}」已降临 {}，小地图 {}！最高伤害独享归属（必掉一只宝器或仙器坐骑）！",
        boss_name,
        link.format_token(),
        minimap
    )
}

#[cfg(test)]
mod tests {
    use super::*;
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
            if let Some((_, affixes)) = rare.mount_drop {
                mount_hits += 1;
                assert!(!affixes.is_empty());
            }
        }
        assert!(mount_hits >= 10, "expected ~22% mount drops over 100 kills");
    }
}
