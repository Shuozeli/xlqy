//! Compilers for `v3/dungeons_dailies.json` and `v3/team.json`.

use crate::common::InputLoader;
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::Result;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct TowerMilestoneJson {
    floor: u32,
    upgrade_gems: u32,
    enhance_gems: u32,
    beast_tokens: u32,
}

#[derive(Debug, Deserialize)]
struct WeeklyTierJson {
    min_rank: u32,
    max_rank: u32,
    beast_tokens: u32,
    enhance_gems: u32,
    money: u64,
    title_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WeeklyRankJson {
    settle_weekday: String,
    settle_hour: u32,
    tiers: Vec<WeeklyTierJson>,
}

#[derive(Debug, Deserialize)]
struct SkyTowerV3Json {
    max_floors: u32,
    floor_clear_money_base: u64,
    floor_clear_money_per_floor: u64,
    milestone_floors: Vec<TowerMilestoneJson>,
    weekly_ranking: WeeklyRankJson,
}

#[derive(Debug, Deserialize)]
struct DungeonsDailiesJson {
    schema_version: u32,
    sky_tower: SkyTowerV3Json,
}

pub fn compile_v3_dungeons_dailies<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::V3DungeonsDailiesTable<'a>>> {
    let src: DungeonsDailiesJson = loader.read_json("v3/dungeons_dailies.json")?;
    let ms_recs: Vec<_> = src
        .sky_tower
        .milestone_floors
        .iter()
        .map(|m| {
            fb::TowerMilestoneRewardRecord::new(
                m.floor,
                m.upgrade_gems,
                m.enhance_gems,
                m.beast_tokens,
            )
        })
        .collect();
    let t_offs: Vec<_> = src
        .sky_tower
        .weekly_ranking
        .tiers
        .iter()
        .map(|t| {
            let title_id = t.title_id.as_deref().map(|s| b.create_string(s));
            fb::WeeklyRankingTierTable::create(
                b,
                &fb::WeeklyRankingTierTableArgs {
                    min_rank: t.min_rank,
                    max_rank: t.max_rank,
                    beast_tokens: t.beast_tokens,
                    enhance_gems: t.enhance_gems,
                    money: t.money,
                    title_id,
                    has_title_id: t.title_id.is_some(),
                },
            )
        })
        .collect();
    let milestone_floors = Some(b.create_vector(&ms_recs));
    let settle_weekday = Some(b.create_string(&src.sky_tower.weekly_ranking.settle_weekday));
    let ranking_tiers = Some(b.create_vector(&t_offs));
    Ok(fb::V3DungeonsDailiesTable::create(
        b,
        &fb::V3DungeonsDailiesTableArgs {
            schema_version: src.schema_version,
            max_floors: src.sky_tower.max_floors,
            floor_clear_money_base: src.sky_tower.floor_clear_money_base,
            floor_clear_money_per_floor: src.sky_tower.floor_clear_money_per_floor,
            milestone_floors,
            settle_weekday,
            settle_hour: src.sky_tower.weekly_ranking.settle_hour,
            ranking_tiers,
        },
    ))
}

#[derive(Debug, Deserialize)]
struct TeamJson {
    schema_version: u32,
    leader_away_secs: u64,
    leader_away_restart_secs: u64,
    empty_team_days: u64,
}

pub fn compile_v3_team<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::V3TeamTable<'a>>> {
    let src: TeamJson = loader.read_json("v3/team.json")?;
    Ok(fb::V3TeamTable::create(
        b,
        &fb::V3TeamTableArgs {
            schema_version: src.schema_version,
            leader_away_secs: src.leader_away_secs,
            leader_away_restart_secs: src.leader_away_restart_secs,
            empty_team_days: src.empty_team_days,
        },
    ))
}

#[derive(Debug, Deserialize)]
struct WardrobePricesJson {
    cloth_apply: u64,
    weapon_apply: u64,
    mount_apply: u64,
    cloth_aura_apply: u64,
    weapon_glow_apply: u64,
    aura_tint_apply: u64,
    pet_standard_apply: u64,
    pet_mythic_apply: u64,
}

#[derive(Debug, Deserialize)]
struct WardrobeExclusiveJson {
    id: String,
    name: String,
    description: String,
    price_money: u64,
    aura_tint_id: u8,
    cloth_aura_class: u8,
}

#[derive(Debug, Deserialize)]
struct WardrobeJson {
    schema_version: u32,
    prices: WardrobePricesJson,
    exclusives: Vec<WardrobeExclusiveJson>,
}

pub fn compile_v3_wardrobe<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::V3WardrobeTable<'a>>> {
    let src: WardrobeJson = loader.read_json("v3/wardrobe.json")?;
    let excl_offs: Vec<_> = src
        .exclusives
        .iter()
        .map(|e| {
            let id = Some(b.create_string(&e.id));
            let name = Some(b.create_string(&e.name));
            let description = Some(b.create_string(&e.description));
            fb::V3WardrobeExclusiveTable::create(
                b,
                &fb::V3WardrobeExclusiveTableArgs {
                    id,
                    name,
                    description,
                    price_money: e.price_money,
                    aura_tint_id: e.aura_tint_id,
                    cloth_aura_class: e.cloth_aura_class,
                },
            )
        })
        .collect();
    let exclusives = Some(b.create_vector(&excl_offs));
    Ok(fb::V3WardrobeTable::create(
        b,
        &fb::V3WardrobeTableArgs {
            schema_version: src.schema_version,
            cloth_apply: src.prices.cloth_apply,
            weapon_apply: src.prices.weapon_apply,
            mount_apply: src.prices.mount_apply,
            cloth_aura_apply: src.prices.cloth_aura_apply,
            weapon_glow_apply: src.prices.weapon_glow_apply,
            aura_tint_apply: src.prices.aura_tint_apply,
            pet_standard_apply: src.prices.pet_standard_apply,
            pet_mythic_apply: src.prices.pet_mythic_apply,
            exclusives,
        },
    ))
}
