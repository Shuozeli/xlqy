//! Second half of the zero-JSON `V3ConfigBundle` FlatBuffers decoder:
//! equipment rules, world bosses, pets gacha, dungeons/dailies, and titles.

use std::collections::HashMap;

use super::config::*;
use super::titles::*;
use super::world_tables_decode::{equip_tier, s, sv};
use crate::world_tables_fb as fb;

fn title_cat(c: fb::TitleCategoryKind) -> TitleCategory {
    match c {
        fb::TitleCategoryKind::LootBoss => TitleCategory::LootBoss,
        fb::TitleCategoryKind::DungeonRank => TitleCategory::DungeonRank,
        fb::TitleCategoryKind::PetMount => TitleCategory::PetMount,
        fb::TitleCategoryKind::EconomyLife => TitleCategory::EconomyLife,
        fb::TitleCategoryKind::GrowthSocial => TitleCategory::GrowthSocial,
        _ => TitleCategory::GrowthSocial,
    }
}

pub(super) fn decode_equip_rules(t: fb::V3EquipmentRulesTable<'_>) -> EquipmentRulesConfig {
    let mut monster_drop_tables = HashMap::new();
    if let Some(v) = t.monster_drop_tables() {
        for e in v.iter() {
            let mut tw = HashMap::new();
            if let Some(ws) = e.tier_weights() {
                for w in ws.iter() {
                    tw.insert(equip_tier(w.tier()), w.weight());
                }
            }
            monster_drop_tables.insert(
                s(e.key()),
                MonsterDropTable {
                    drop_chance: e.drop_chance(),
                    tier_weights: tw,
                },
            );
        }
    }
    let kv_f64 = |v: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<fb::StringF64Kv<'_>>>>| {
        v.map(|vec| vec.iter().map(|kv| (s(kv.key()), kv.value())).collect())
            .unwrap_or_default()
    };
    let mut tier_affix_rules = HashMap::new();
    if let Some(v) = t.tier_affix_rules() {
        for e in v.iter() {
            let cw = e
                .count_weights()
                .map(|c| c.iter().map(|p| [p.a(), p.b()]).collect())
                .unwrap_or_default();
            tier_affix_rules.insert(
                equip_tier(e.tier()),
                TierAffixRule {
                    count_weights: cw,
                    base_gold_chance: e.base_gold_chance(),
                    guaranteed_gold: e.guaranteed_gold(),
                },
            );
        }
    }
    let mut recycle_yields = HashMap::new();
    if let Some(v) = t.recycle_yields() {
        for e in v.iter() {
            recycle_yields.insert(
                equip_tier(e.tier()),
                RecycleYield {
                    money: e.money(),
                    numen: e.numen(),
                    gem_shard_chance: e.gem_shard_chance(),
                },
            );
        }
    }
    let mut tier_costs = HashMap::new();
    if let Some(v) = t.enchant_tier_costs() {
        for e in v.iter() {
            tier_costs.insert(
                equip_tier(e.tier()),
                EnchantTierCost {
                    mob_material_count: e.mob_material_count(),
                    gather_material_count: e.gather_material_count(),
                    money_cost: e.money_cost(),
                },
            );
        }
    }
    let directions = t
        .enchant_directions()
        .map(|v| {
            v.iter()
                .map(|d| {
                    let mut tv = [0i32; 5];
                    if let Some(vals) = d.tier_values() {
                        for (i, val) in vals.iter().take(5).enumerate() {
                            tv[i] = val;
                        }
                    }
                    EnchantDirectionDef {
                        id: s(d.id()),
                        label: s(d.label()),
                        mob_material: s(d.mob_material()),
                        gather_material: s(d.gather_material()),
                        tier_values: tv,
                        unit: s(d.unit()),
                        effects: d
                            .effects()
                            .map(|ef| {
                                ef.iter()
                                    .map(|e| EnchantEffect {
                                        id: s(e.id()),
                                        share: e.share(),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    EquipmentRulesConfig {
        schema_version: t.schema_version(),
        allow_permanent_refine: t.allow_permanent_refine(),
        allow_shard_direct_exchange: t.allow_shard_direct_exchange(),
        monster_drop_tables,
        central_rare_drops: CentralRareDropsConfig {
            enhance_gem_name: s(t.enhance_gem_name()),
            enhance_gem_rates: kv_f64(t.enhance_gem_rates()),
            rare_consumable_rates: kv_f64(t.rare_consumable_rates()),
            rare_consumable_pool: sv(t.rare_consumable_pool()),
        },
        tier_affix_rules,
        affix_pool: t
            .affix_pool()
            .map(|v| {
                v.iter()
                    .map(|a| AffixDef {
                        id: s(a.id()),
                        label: s(a.label()),
                        normal_range: [a.normal_min(), a.normal_max()],
                        gold_range: [a.gold_min(), a.gold_max()],
                        unit: s(a.unit()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        recycle_yields,
        perk_caps: PerkCaps {
            crit_rate: t.cap_crit_rate(),
            lifesteal: t.cap_lifesteal(),
            damage_reduce: t.cap_damage_reduce(),
            hp_regen: t.cap_hp_regen(),
            move_speed_steps_pct: t
                .cap_move_speed_steps_pct()
                .map(|v| v.iter().collect())
                .unwrap_or_default(),
        },
        temporary_enchant: TemporaryEnchantConfig {
            duration_seconds: t.enchant_duration_seconds(),
            pause_on_trade: t.enchant_pause_on_trade(),
            mob_material_chance: t.enchant_mob_material_chance(),
            tier_costs,
            directions,
        },
    }
}

pub(super) fn decode_dungeons_dailies(t: fb::V3DungeonsDailiesTable<'_>) -> DungeonsDailiesConfig {
    DungeonsDailiesConfig {
        schema_version: t.schema_version(),
        sky_tower: SkyTowerV3Config {
            max_floors: t.max_floors(),
            floor_clear_money_base: t.floor_clear_money_base(),
            floor_clear_money_per_floor: t.floor_clear_money_per_floor(),
            milestone_floors: t
                .milestone_floors()
                .map(|v| {
                    v.iter()
                        .map(|m| TowerMilestoneReward {
                            floor: m.floor(),
                            upgrade_gems: m.upgrade_gems(),
                            enhance_gems: m.enhance_gems(),
                            beast_tokens: m.beast_tokens(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            weekly_ranking: WeeklyRankingConfig {
                settle_weekday: s(t.settle_weekday()),
                settle_hour: t.settle_hour(),
                tiers: t
                    .ranking_tiers()
                    .map(|v| {
                        v.iter()
                            .map(|r| WeeklyRankingTier {
                                min_rank: r.min_rank(),
                                max_rank: r.max_rank(),
                                beast_tokens: r.beast_tokens(),
                                enhance_gems: r.enhance_gems(),
                                money: r.money(),
                                title_id: r.has_title_id().then(|| s(r.title_id())),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            },
        },
    }
}

fn decode_title_bonus(b: Option<&fb::TitleBonusRecord>) -> TitleBonus {
    let Some(b) = b else {
        return TitleBonus::default();
    };
    TitleBonus {
        attack_pct: b.attack_pct(),
        defense_pct: b.defense_pct(),
        hp_pct: b.hp_pct(),
        move_speed_pct: b.move_speed_pct(),
        drop_rate_pct: b.drop_rate_pct(),
        flat_hp: b.flat_hp(),
        flat_attack: b.flat_attack(),
        flat_defense: b.flat_defense(),
    }
}

pub(super) fn decode_titles(t: fb::V3TitlesTable<'_>) -> Result<TitlesConfig, String> {
    let c = t.caps().ok_or("missing v3.titles.caps")?;
    Ok(TitlesConfig {
        schema_version: t.schema_version(),
        allow_paid_renewal: t.allow_paid_renewal(),
        caps: TitleBonusCaps {
            max_attack_pct: c.attack_pct(),
            max_defense_pct: c.defense_pct(),
            max_hp_pct: c.hp_pct(),
            max_move_speed_pct: c.move_speed_pct(),
            max_drop_rate_pct: c.drop_rate_pct(),
            max_flat_hp: c.flat_hp(),
            max_flat_attack: c.flat_attack(),
            max_flat_defense: c.flat_defense(),
        },
        milestones: t
            .milestones()
            .map(|v| {
                v.iter()
                    .map(|m| TitleMilestone {
                        required_count: m.required_count(),
                        label: s(m.label()),
                        bonus: decode_title_bonus(m.bonus()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        titles: t
            .titles()
            .map(|v| {
                v.iter()
                    .map(|d| TitleDefinition {
                        id: s(d.id()),
                        name: s(d.name()),
                        category: title_cat(d.category()),
                        tier: equip_tier(d.tier()),
                        duration_seconds: d.has_duration_seconds().then_some(d.duration_seconds()),
                        description: s(d.description()),
                        condition_text: s(d.condition_text()),
                        bonus: decode_title_bonus(d.bonus()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}
