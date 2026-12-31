//! FlatBuffers decoders for `v3.world_bosses` and `v3.pets_gacha`.

use std::collections::HashMap;

use super::config::*;
use super::world_tables_decode::{equip_tier, s, sv};
use crate::world_tables_fb as fb;

pub(super) fn decode_world_bosses(t: fb::V3WorldBossesTable<'_>) -> WorldBossesConfig {
    let pts = |v: Option<flatbuffers::Vector<'_, fb::PointI32>>| {
        v.map(|vec| vec.iter().map(|p| [p.x(), p.y()]).collect())
            .unwrap_or_default()
    };
    WorldBossesConfig {
        schema_version: t.schema_version(),
        ownership_mode: s(t.ownership_mode()),
        party_share: t.party_share(),
        chat_coord_click_mode: s(t.chat_coord_click_mode()),
        simultaneous_rare_wave: t.simultaneous_rare_wave(),
        rare_wave_interval_minutes: t.rare_wave_interval_minutes(),
        fixed_boss_life: t.fixed_boss_life(),
        rare_boss_life: t.rare_boss_life(),
        rare_mount_tier: equip_tier(t.rare_mount_tier()),
        fixed_bosses: t
            .fixed_bosses()
            .map(|v| {
                v.iter()
                    .map(|b| FixedBossDef {
                        id: s(b.id()),
                        name: s(b.name()),
                        map_name: s(b.map_name()),
                        spawn_points: pts(b.spawn_points()),
                        respawn_minutes: b.respawn_minutes(),
                        guaranteed_divine_equip: b.guaranteed_divine_equip(),
                        extra_immortal_equip: b.extra_immortal_equip(),
                        enhance_gems: [b.enhance_gems_min(), b.enhance_gems_max()],
                    })
                    .collect()
            })
            .unwrap_or_default(),
        rare_world_bosses: t
            .rare_world_bosses()
            .map(|v| {
                v.iter()
                    .map(|b| RareWorldBossDef {
                        id: s(b.id()),
                        name: s(b.name()),
                        map_name: s(b.map_name()),
                        spawn_points: pts(b.spawn_points()),
                        respawn_minutes: b.respawn_minutes(),
                        mount_drop_chance: b.mount_drop_chance(),
                        mount_double_affix_chance: b.mount_double_affix_chance(),
                        mount_pool: sv(b.mount_pool()),
                        guaranteed_beast_tokens: [
                            b.guaranteed_beast_tokens_min(),
                            b.guaranteed_beast_tokens_max(),
                        ],
                        guaranteed_enhance_gems: [
                            b.guaranteed_enhance_gems_min(),
                            b.guaranteed_enhance_gems_max(),
                        ],
                    })
                    .collect()
            })
            .unwrap_or_default(),
        mount_bosses: t
            .mount_bosses()
            .map(|v| {
                v.iter()
                    .map(|b| MountBossDef {
                        id: s(b.id()),
                        name: s(b.name()),
                        map_name: s(b.map_name()),
                        looks_like: s(b.looks_like()),
                        spawn_points: pts(b.spawn_points()),
                        respawn_minutes: b.respawn_minutes(),
                        first_minute: b.first_minute(),
                        life: b.life(),
                        mount_levels: b.mount_levels().map(|m| m.iter().collect()).unwrap_or_default(),
                        mount_tiers: b
                            .mount_tiers()
                            .map(|m| {
                                m.iter()
                                    .map(|c| MountTierChance {
                                        tier: equip_tier(c.tier()),
                                        weight: c.weight(),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                        mount_double_affix_chance: b.mount_double_affix_chance(),
                        feathers: [b.feathers_min(), b.feathers_max()],
                    })
                    .collect()
            })
            .unwrap_or_default(),
        mount_special_affixes: t
            .mount_special_affixes()
            .map(|v| {
                v.iter()
                    .map(|a| MountAffixDef {
                        id: s(a.id()),
                        label: s(a.label()),
                        min: a.min_val(),
                        max: a.max_val(),
                        unit: s(a.unit()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

pub(super) fn decode_pets_gacha(t: fb::V3PetsGachaTable<'_>) -> PetsGachaConfig {
    let mut mythic_passives = HashMap::new();
    if let Some(v) = t.mythic_passives() {
        for p in v.iter() {
            mythic_passives.insert(
                s(p.pet_name()),
                MythicPetPassiveConfig {
                    boss_damage_pct: p.boss_damage_pct(),
                    guaranteed_crit_every_n_hits: p.guaranteed_crit_every_n_hits(),
                    cleave_proc_chance: p.cleave_proc_chance(),
                    cleave_damage_pct: p.cleave_damage_pct(),
                    lifesteal_pct: p.lifesteal_pct(),
                    cheat_death_invuln_secs: p.cheat_death_invuln_secs(),
                    cheat_death_heal_pct: p.cheat_death_heal_pct(),
                    cheat_death_cd_secs: p.cheat_death_cd_secs(),
                    damage_reduce_pct: p.damage_reduce_pct(),
                    wuxing_atk_pct: p.wuxing_atk_pct(),
                    cooldown_reduce_pct: p.cooldown_reduce_pct(),
                    mp_regen_pct_per_sec: p.mp_regen_pct_per_sec(),
                    kill_money_bonus_pct: p.kill_money_bonus_pct(),
                    recycle_money_bonus_pct: p.recycle_money_bonus_pct(),
                    equip_drop_bonus_pct: p.equip_drop_bonus_pct(),
                    all_stats_pct: p.all_stats_pct(),
                    move_speed_pct: p.move_speed_pct(),
                    pity_step_speedup_pct: p.pity_step_speedup_pct(),
                },
            );
        }
    }
    PetsGachaConfig {
        schema_version: t.schema_version(),
        allow_wild_basic_capture: t.allow_wild_basic_capture(),
        gacha: GachaPoolConfig {
            token_item_name: s(t.token_item_name()),
            token_tradable: t.token_tradable(),
            mythic_chance: t.mythic_chance(),
            mythic_hard_pity: t.mythic_hard_pity(),
            rare_chance: t.rare_chance(),
            rare_hard_pity: t.rare_hard_pity(),
            mythic_pool: sv(t.mythic_pool()),
            rare_pool: sv(t.rare_pool()),
            growth_rewards: t
                .growth_rewards()
                .map(|v| {
                    v.iter()
                        .map(|g| GachaGrowthReward {
                            item_name: s(g.item_name()),
                            count: g.count(),
                            weight: g.weight(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        },
        cleave_area: CleaveArea {
            radius_px: t.cleave_radius_px(),
            max_targets: t.cleave_max_targets() as usize,
        },
        mythic_passives,
        extra_wild_pet_spawns: t
            .extra_wild_pet_spawns()
            .map(|v| {
                v.iter()
                    .map(|e| ExtraWildPetSpawnConfig {
                        pet_name: s(e.pet_name()),
                        map_name: s(e.map_name()),
                        level: e.level(),
                        count: e.count() as usize,
                        respawn_secs: e.respawn_secs(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}
