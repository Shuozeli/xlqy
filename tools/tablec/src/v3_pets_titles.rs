//! Compilers for `v3/pets_gacha.json` and `v3/titles.json`.

use crate::common::{str_vec, InputLoader};
use crate::enums::parse_equip_tier;
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{bail, Result};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
struct GachaGrowthJson {
    item_name: String,
    count: u32,
    weight: u32,
}

#[derive(Debug, Deserialize)]
struct GachaPoolJson {
    token_item_name: String,
    token_tradable: bool,
    mythic_chance: f64,
    mythic_hard_pity: u32,
    rare_chance: f64,
    rare_hard_pity: u32,
    mythic_pool: Vec<String>,
    rare_pool: Vec<String>,
    growth_rewards: Vec<GachaGrowthJson>,
}

#[derive(Debug, Deserialize)]
struct CleaveJson {
    radius_px: u16,
    max_targets: u32,
}

#[derive(Debug, Default, Deserialize)]
struct MythicPassiveJson {
    #[serde(default)]
    boss_damage_pct: i32,
    #[serde(default)]
    guaranteed_crit_every_n_hits: u32,
    #[serde(default)]
    cleave_proc_chance: f64,
    #[serde(default)]
    cleave_damage_pct: i32,
    #[serde(default)]
    lifesteal_pct: i32,
    #[serde(default)]
    cheat_death_invuln_secs: u64,
    #[serde(default)]
    cheat_death_heal_pct: i32,
    #[serde(default)]
    cheat_death_cd_secs: u64,
    #[serde(default)]
    damage_reduce_pct: i32,
    #[serde(default)]
    wuxing_atk_pct: i32,
    #[serde(default)]
    cooldown_reduce_pct: i32,
    #[serde(default)]
    mp_regen_pct_per_sec: i32,
    #[serde(default)]
    kill_money_bonus_pct: i32,
    #[serde(default)]
    recycle_money_bonus_pct: i32,
    #[serde(default)]
    equip_drop_bonus_pct: i32,
    #[serde(default)]
    all_stats_pct: i32,
    #[serde(default)]
    move_speed_pct: i32,
    #[serde(default)]
    pity_step_speedup_pct: i32,
}

fn default_wild_respawn() -> u64 {
    30
}

#[derive(Debug, Deserialize)]
struct ExtraWildPetJson {
    pet_name: String,
    map_name: String,
    level: u16,
    count: u32,
    #[serde(default = "default_wild_respawn")]
    respawn_secs: u64,
}

#[derive(Debug, Deserialize)]
struct PetsGachaJson {
    schema_version: u32,
    allow_wild_basic_capture: bool,
    gacha: GachaPoolJson,
    cleave_area: CleaveJson,
    mythic_passives: BTreeMap<String, MythicPassiveJson>,
    #[serde(default)]
    extra_wild_pet_spawns: Vec<ExtraWildPetJson>,
}

pub fn compile_v3_pets_gacha<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::V3PetsGachaTable<'a>>> {
    let src: PetsGachaJson = loader.read_json("v3/pets_gacha.json")?;
    let gr_offs: Vec<_> = src
        .gacha
        .growth_rewards
        .iter()
        .map(|g| {
            let item_name = Some(b.create_string(&g.item_name));
            fb::GachaGrowthRewardTable::create(
                b,
                &fb::GachaGrowthRewardTableArgs {
                    item_name,
                    count: g.count,
                    weight: g.weight,
                },
            )
        })
        .collect();
    let mp_offs: Vec<_> = src
        .mythic_passives
        .iter()
        .map(|(name, p)| {
            let pet_name = Some(b.create_string(name));
            fb::MythicPetPassiveTable::create(
                b,
                &fb::MythicPetPassiveTableArgs {
                    pet_name,
                    boss_damage_pct: p.boss_damage_pct,
                    guaranteed_crit_every_n_hits: p.guaranteed_crit_every_n_hits,
                    cleave_proc_chance: p.cleave_proc_chance,
                    cleave_damage_pct: p.cleave_damage_pct,
                    lifesteal_pct: p.lifesteal_pct,
                    cheat_death_invuln_secs: p.cheat_death_invuln_secs,
                    cheat_death_heal_pct: p.cheat_death_heal_pct,
                    cheat_death_cd_secs: p.cheat_death_cd_secs,
                    damage_reduce_pct: p.damage_reduce_pct,
                    wuxing_atk_pct: p.wuxing_atk_pct,
                    cooldown_reduce_pct: p.cooldown_reduce_pct,
                    mp_regen_pct_per_sec: p.mp_regen_pct_per_sec,
                    kill_money_bonus_pct: p.kill_money_bonus_pct,
                    recycle_money_bonus_pct: p.recycle_money_bonus_pct,
                    equip_drop_bonus_pct: p.equip_drop_bonus_pct,
                    all_stats_pct: p.all_stats_pct,
                    move_speed_pct: p.move_speed_pct,
                    pity_step_speedup_pct: p.pity_step_speedup_pct,
                },
            )
        })
        .collect();
    let ew_offs: Vec<_> = src
        .extra_wild_pet_spawns
        .iter()
        .map(|e| {
            let pet_name = Some(b.create_string(&e.pet_name));
            let map_name = Some(b.create_string(&e.map_name));
            fb::ExtraWildPetSpawnTable::create(
                b,
                &fb::ExtraWildPetSpawnTableArgs {
                    pet_name,
                    map_name,
                    level: e.level,
                    count: e.count,
                    respawn_secs: e.respawn_secs,
                },
            )
        })
        .collect();
    let token_item_name = Some(b.create_string(&src.gacha.token_item_name));
    let mythic_pool = Some(str_vec(b, &src.gacha.mythic_pool));
    let rare_pool = Some(str_vec(b, &src.gacha.rare_pool));
    let growth_rewards = Some(b.create_vector(&gr_offs));
    let mythic_passives = Some(b.create_vector(&mp_offs));
    let extra_wild_pet_spawns = Some(b.create_vector(&ew_offs));
    Ok(fb::V3PetsGachaTable::create(
        b,
        &fb::V3PetsGachaTableArgs {
            schema_version: src.schema_version,
            allow_wild_basic_capture: src.allow_wild_basic_capture,
            token_item_name,
            token_tradable: src.gacha.token_tradable,
            mythic_chance: src.gacha.mythic_chance,
            mythic_hard_pity: src.gacha.mythic_hard_pity,
            rare_chance: src.gacha.rare_chance,
            rare_hard_pity: src.gacha.rare_hard_pity,
            mythic_pool,
            rare_pool,
            growth_rewards,
            cleave_radius_px: src.cleave_area.radius_px,
            cleave_max_targets: src.cleave_area.max_targets,
            mythic_passives,
            extra_wild_pet_spawns,
        },
    ))
}

#[derive(Debug, Default, Deserialize)]
struct TitleBonusJson {
    #[serde(default)]
    attack_pct: f64,
    #[serde(default)]
    defense_pct: f64,
    #[serde(default)]
    hp_pct: f64,
    #[serde(default)]
    move_speed_pct: f64,
    #[serde(default)]
    drop_rate_pct: f64,
    #[serde(default)]
    flat_hp: i32,
    #[serde(default)]
    flat_attack: i32,
    #[serde(default)]
    flat_defense: i32,
}

#[derive(Debug, Deserialize)]
struct TitleCapsJson {
    max_attack_pct: f64,
    max_defense_pct: f64,
    max_hp_pct: f64,
    max_move_speed_pct: f64,
    max_drop_rate_pct: f64,
    max_flat_hp: i32,
    max_flat_attack: i32,
    max_flat_defense: i32,
}

#[derive(Debug, Deserialize)]
struct TitleMilestoneJson {
    required_count: u32,
    label: String,
    bonus: TitleBonusJson,
}

#[derive(Debug, Deserialize)]
struct TitleDefJson {
    id: String,
    name: String,
    category: String,
    tier: String,
    #[serde(default)]
    duration_seconds: Option<u64>,
    description: String,
    condition_text: String,
    bonus: TitleBonusJson,
}

#[derive(Debug, Deserialize)]
struct TitlesFileJson {
    schema_version: u32,
    allow_paid_renewal: bool,
    caps: TitleCapsJson,
    milestones: Vec<TitleMilestoneJson>,
    titles: Vec<TitleDefJson>,
}

fn bonus_rec(x: &TitleBonusJson) -> fb::TitleBonusRecord {
    fb::TitleBonusRecord::new(
        x.attack_pct,
        x.defense_pct,
        x.hp_pct,
        x.move_speed_pct,
        x.drop_rate_pct,
        x.flat_hp,
        x.flat_attack,
        x.flat_defense,
    )
}

pub fn compile_v3_titles<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::V3TitlesTable<'a>>> {
    let src: TitlesFileJson = loader.read_json("v3/titles.json")?;
    let caps = fb::TitleBonusRecord::new(
        src.caps.max_attack_pct,
        src.caps.max_defense_pct,
        src.caps.max_hp_pct,
        src.caps.max_move_speed_pct,
        src.caps.max_drop_rate_pct,
        src.caps.max_flat_hp,
        src.caps.max_flat_attack,
        src.caps.max_flat_defense,
    );
    let ms_offs: Vec<_> = src
        .milestones
        .iter()
        .map(|m| {
            let label = Some(b.create_string(&m.label));
            let bonus = bonus_rec(&m.bonus);
            fb::TitleMilestoneTable::create(
                b,
                &fb::TitleMilestoneTableArgs {
                    required_count: m.required_count,
                    label,
                    bonus: Some(&bonus),
                },
            )
        })
        .collect();
    let mut t_offs = Vec::with_capacity(src.titles.len());
    for t in &src.titles {
        let category = match t.category.as_str() {
            "loot_boss" => fb::TitleCategoryKind::LootBoss,
            "dungeon_rank" => fb::TitleCategoryKind::DungeonRank,
            "pet_mount" => fb::TitleCategoryKind::PetMount,
            "economy_life" => fb::TitleCategoryKind::EconomyLife,
            "growth_social" => fb::TitleCategoryKind::GrowthSocial,
            other => bail!("unknown title category '{other}'"),
        };
        let id = Some(b.create_string(&t.id));
        let name = Some(b.create_string(&t.name));
        let description = Some(b.create_string(&t.description));
        let condition_text = Some(b.create_string(&t.condition_text));
        let bonus = bonus_rec(&t.bonus);
        t_offs.push(fb::TitleDefinitionTable::create(
            b,
            &fb::TitleDefinitionTableArgs {
                id,
                name,
                category,
                tier: parse_equip_tier(&t.tier)?,
                duration_seconds: t.duration_seconds.unwrap_or(0),
                has_duration_seconds: t.duration_seconds.is_some(),
                description,
                condition_text,
                bonus: Some(&bonus),
            },
        ));
    }
    let milestones = Some(b.create_vector(&ms_offs));
    let titles = Some(b.create_vector(&t_offs));
    Ok(fb::V3TitlesTable::create(
        b,
        &fb::V3TitlesTableArgs {
            schema_version: src.schema_version,
            allow_paid_renewal: src.allow_paid_renewal,
            caps: Some(&caps),
            milestones,
            titles,
        },
    ))
}
