//! Compiler for `v3/world_bosses.json`.

use crate::common::{str_vec, InputLoader};
use crate::enums::parse_equip_tier;
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::Result;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct FixedBossJson {
    id: String,
    name: String,
    map_name: String,
    spawn_points: Vec<[i32; 2]>,
    respawn_minutes: u64,
    guaranteed_divine_equip: u32,
    extra_immortal_equip: u32,
    enhance_gems: [u32; 2],
}

#[derive(Debug, Deserialize)]
struct RareBossJson {
    id: String,
    name: String,
    map_name: String,
    spawn_points: Vec<[i32; 2]>,
    respawn_minutes: u64,
    mount_drop_chance: f64,
    mount_double_affix_chance: f64,
    mount_pool: Vec<String>,
    guaranteed_beast_tokens: [u32; 2],
    guaranteed_enhance_gems: [u32; 2],
}

#[derive(Debug, Deserialize)]
struct MountTierChanceJson {
    tier: String,
    weight: u32,
}

#[derive(Debug, Deserialize)]
struct MountBossJson {
    id: String,
    name: String,
    map_name: String,
    looks_like: String,
    spawn_points: Vec<[i32; 2]>,
    respawn_minutes: u64,
    first_minute: u64,
    life: i32,
    mount_levels: Vec<u8>,
    mount_tiers: Vec<MountTierChanceJson>,
    mount_double_affix_chance: f64,
    feathers: [u32; 2],
}

#[derive(Debug, Deserialize)]
struct MountAffixJson {
    id: String,
    label: String,
    min: i32,
    max: i32,
    unit: String,
}

#[derive(Debug, Deserialize)]
struct WorldBossesJson {
    schema_version: u32,
    ownership_mode: String,
    party_share: bool,
    chat_coord_click_mode: String,
    #[serde(default)]
    simultaneous_rare_wave: bool,
    #[serde(default)]
    rare_wave_interval_minutes: u64,
    fixed_boss_life: i32,
    rare_boss_life: i32,
    rare_mount_tier: String,
    fixed_bosses: Vec<FixedBossJson>,
    rare_world_bosses: Vec<RareBossJson>,
    #[serde(default)]
    mount_bosses: Vec<MountBossJson>,
    mount_special_affixes: Vec<MountAffixJson>,
}

fn pt_vec<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    pts: &[[i32; 2]],
) -> flatbuffers::WIPOffset<flatbuffers::Vector<'a, fb::PointI32>> {
    let v: Vec<_> = pts.iter().map(|p| fb::PointI32::new(p[0], p[1])).collect();
    b.create_vector(&v)
}

pub fn compile_v3_world_bosses<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::V3WorldBossesTable<'a>>> {
    let src: WorldBossesJson = loader.read_json("v3/world_bosses.json")?;
    let fb_offs: Vec<_> = src
        .fixed_bosses
        .iter()
        .map(|f| {
            let id = Some(b.create_string(&f.id));
            let name = Some(b.create_string(&f.name));
            let map_name = Some(b.create_string(&f.map_name));
            let spawn_points = Some(pt_vec(b, &f.spawn_points));
            fb::FixedBossDefTable::create(
                b,
                &fb::FixedBossDefTableArgs {
                    id,
                    name,
                    map_name,
                    spawn_points,
                    respawn_minutes: f.respawn_minutes,
                    guaranteed_divine_equip: f.guaranteed_divine_equip,
                    extra_immortal_equip: f.extra_immortal_equip,
                    enhance_gems_min: f.enhance_gems[0],
                    enhance_gems_max: f.enhance_gems[1],
                },
            )
        })
        .collect();
    let rb_offs: Vec<_> = src
        .rare_world_bosses
        .iter()
        .map(|r| {
            let id = Some(b.create_string(&r.id));
            let name = Some(b.create_string(&r.name));
            let map_name = Some(b.create_string(&r.map_name));
            let spawn_points = Some(pt_vec(b, &r.spawn_points));
            let mount_pool = Some(str_vec(b, &r.mount_pool));
            fb::RareWorldBossDefTable::create(
                b,
                &fb::RareWorldBossDefTableArgs {
                    id,
                    name,
                    map_name,
                    spawn_points,
                    respawn_minutes: r.respawn_minutes,
                    mount_drop_chance: r.mount_drop_chance,
                    mount_double_affix_chance: r.mount_double_affix_chance,
                    mount_pool,
                    guaranteed_beast_tokens_min: r.guaranteed_beast_tokens[0],
                    guaranteed_beast_tokens_max: r.guaranteed_beast_tokens[1],
                    guaranteed_enhance_gems_min: r.guaranteed_enhance_gems[0],
                    guaranteed_enhance_gems_max: r.guaranteed_enhance_gems[1],
                },
            )
        })
        .collect();
    let mut mb_offs = Vec::with_capacity(src.mount_bosses.len());
    for m in &src.mount_bosses {
        let id = Some(b.create_string(&m.id));
        let name = Some(b.create_string(&m.name));
        let map_name = Some(b.create_string(&m.map_name));
        let looks_like = Some(b.create_string(&m.looks_like));
        let spawn_points = Some(pt_vec(b, &m.spawn_points));
        let mount_levels = Some(b.create_vector(&m.mount_levels));
        let mut tw = Vec::with_capacity(m.mount_tiers.len());
        for t in &m.mount_tiers {
            tw.push(fb::TierWeightRecord::new(parse_equip_tier(&t.tier)?, t.weight));
        }
        let mount_tiers = Some(b.create_vector(&tw));
        mb_offs.push(fb::MountBossDefTable::create(
            b,
            &fb::MountBossDefTableArgs {
                id,
                name,
                map_name,
                looks_like,
                spawn_points,
                respawn_minutes: m.respawn_minutes,
                first_minute: m.first_minute,
                life: m.life,
                mount_levels,
                mount_tiers,
                mount_double_affix_chance: m.mount_double_affix_chance,
                feathers_min: m.feathers[0],
                feathers_max: m.feathers[1],
            },
        ));
    }
    let af_offs: Vec<_> = src
        .mount_special_affixes
        .iter()
        .map(|a| {
            let id = Some(b.create_string(&a.id));
            let label = Some(b.create_string(&a.label));
            let unit = Some(b.create_string(&a.unit));
            fb::MountAffixDefTable::create(
                b,
                &fb::MountAffixDefTableArgs {
                    id,
                    label,
                    min_val: a.min,
                    max_val: a.max,
                    unit,
                },
            )
        })
        .collect();
    let ownership_mode = Some(b.create_string(&src.ownership_mode));
    let chat_coord_click_mode = Some(b.create_string(&src.chat_coord_click_mode));
    let fixed_bosses = Some(b.create_vector(&fb_offs));
    let rare_world_bosses = Some(b.create_vector(&rb_offs));
    let mount_bosses = Some(b.create_vector(&mb_offs));
    let mount_special_affixes = Some(b.create_vector(&af_offs));
    Ok(fb::V3WorldBossesTable::create(
        b,
        &fb::V3WorldBossesTableArgs {
            schema_version: src.schema_version,
            ownership_mode,
            party_share: src.party_share,
            chat_coord_click_mode,
            simultaneous_rare_wave: src.simultaneous_rare_wave,
            rare_wave_interval_minutes: src.rare_wave_interval_minutes,
            fixed_boss_life: src.fixed_boss_life,
            rare_boss_life: src.rare_boss_life,
            rare_mount_tier: parse_equip_tier(&src.rare_mount_tier)?,
            fixed_bosses,
            rare_world_bosses,
            mount_bosses,
            mount_special_affixes,
        },
    ))
}
