//! Compilers for Sky Tower (`dungeons/tower.json`), Trials (`dungeons/trials.json`),
//! and Pet/Mount progression (`items/pet_mount_progression.json`).

use crate::common::{build_reward_vec, InputLoader, RewardEntryJson};
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{ensure, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PointU16Json {
    x: u16,
    y: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReturnPointJson {
    map: String,
    x: u16,
    y: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PartyRulesJson {
    min: u8,
    max: u8,
    boss_hp_bonus_pct_per_extra_member: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PortalDeclJson {
    template_id: String,
    name: String,
    anchor_x: u16,
    anchor_y: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SweepRulesJson {
    below_last_week_best: u8,
    daily_floor_cap: u8,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AddDeclJson {
    monster: String,
    count: u8,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FloorStrengthJson {
    floor: u8,
    level: u8,
    life: i32,
    attack: i32,
    defence: i32,
    accuracy: i32,
    dodge: i32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BossTimesJson {
    life_pct: u32,
    attack_pct: u32,
    defence_pct: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TowerStrengthJson {
    boss: BossTimesJson,
    gatekeeper_life_pct: u32,
    element_attack_pct: u32,
    floors: Vec<FloorStrengthJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TowerFloorJson {
    floor: u8,
    boss: String,
    #[serde(default)]
    gatekeeper: bool,
    adds: Vec<AddDeclJson>,
    first_clear: Vec<RewardEntryJson>,
    #[serde(default)]
    all_time: Vec<RewardEntryJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TowerWeeklyChestJson {
    min_floor: u8,
    rewards: Vec<RewardEntryJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LeaderboardDeclJson {
    size: u8,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TowerFileJson {
    format: String,
    version: u32,
    base_map: String,
    time_limit_secs: u32,
    empty_grace_secs: u32,
    strength: TowerStrengthJson,
    gatekeeper_every: u8,
    party: PartyRulesJson,
    entry: PointU16Json,
    boss_spot: PointU16Json,
    add_radius: u16,
    return_point: ReturnPointJson,
    portal: PortalDeclJson,
    sweep: SweepRulesJson,
    floors: Vec<TowerFloorJson>,
    weekly_chests: Vec<TowerWeeklyChestJson>,
    leaderboard: LeaderboardDeclJson,
}

pub fn compile_tower<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::TowerCatalogueTable<'a>>> {
    let src: TowerFileJson = loader.read_json("dungeons/tower.json")?;
    ensure!(
        src.format == "xlqy-tower" && src.version == 2,
        "unsupported tower format/version"
    );

    let sf_recs: Vec<_> = src
        .strength
        .floors
        .iter()
        .map(|f| {
            fb::TowerFloorStrengthRecord::new(
                f.floor, f.level, f.life, f.attack, f.defence, f.accuracy, f.dodge,
            )
        })
        .collect();
    let fl_offs: Vec<_> = src
        .floors
        .iter()
        .map(|f| {
            let boss = Some(b.create_string(&f.boss));
            let add_offs: Vec<_> = f
                .adds
                .iter()
                .map(|a| {
                    let monster = Some(b.create_string(&a.monster));
                    fb::TowerAddTable::create(
                        b,
                        &fb::TowerAddTableArgs {
                            monster,
                            count: a.count,
                        },
                    )
                })
                .collect();
            let adds = Some(b.create_vector(&add_offs));
            let first_clear = Some(build_reward_vec(b, &f.first_clear));
            let all_time = Some(build_reward_vec(b, &f.all_time));
            fb::TowerFloorTable::create(
                b,
                &fb::TowerFloorTableArgs {
                    floor: f.floor,
                    boss,
                    gatekeeper: f.gatekeeper,
                    adds,
                    first_clear,
                    all_time,
                },
            )
        })
        .collect();
    let chest_offs: Vec<_> = src
        .weekly_chests
        .iter()
        .map(|c| {
            let rewards = Some(build_reward_vec(b, &c.rewards));
            fb::TowerWeeklyChestTable::create(
                b,
                &fb::TowerWeeklyChestTableArgs {
                    min_floor: c.min_floor,
                    rewards,
                },
            )
        })
        .collect();

    let format = Some(b.create_string(&src.format));
    let base_map = Some(b.create_string(&src.base_map));
    let strength_floors = Some(b.create_vector(&sf_recs));
    let entry = fb::PointU16::new(src.entry.x, src.entry.y);
    let boss_spot = fb::PointU16::new(src.boss_spot.x, src.boss_spot.y);
    let return_map = Some(b.create_string(&src.return_point.map));
    let portal_template_id = Some(b.create_string(&src.portal.template_id));
    let portal_name = Some(b.create_string(&src.portal.name));
    let floors = Some(b.create_vector(&fl_offs));
    let weekly_chests = Some(b.create_vector(&chest_offs));
    Ok(fb::TowerCatalogueTable::create(
        b,
        &fb::TowerCatalogueTableArgs {
            format,
            version: src.version,
            base_map,
            time_limit_secs: src.time_limit_secs,
            empty_grace_secs: src.empty_grace_secs,
            boss_life_pct: src.strength.boss.life_pct,
            boss_attack_pct: src.strength.boss.attack_pct,
            boss_defence_pct: src.strength.boss.defence_pct,
            gatekeeper_life_pct: src.strength.gatekeeper_life_pct,
            element_attack_pct: src.strength.element_attack_pct,
            strength_floors,
            gatekeeper_every: src.gatekeeper_every,
            party_min: src.party.min,
            party_max: src.party.max,
            boss_hp_bonus_pct_per_extra_member: src.party.boss_hp_bonus_pct_per_extra_member,
            entry: Some(&entry),
            boss_spot: Some(&boss_spot),
            add_radius: src.add_radius,
            return_map,
            return_x: src.return_point.x,
            return_y: src.return_point.y,
            portal_template_id,
            portal_name,
            portal_anchor_x: src.portal.anchor_x,
            portal_anchor_y: src.portal.anchor_y,
            sweep_below_last_week_best: src.sweep.below_last_week_best,
            sweep_daily_floor_cap: src.sweep.daily_floor_cap,
            floors,
            weekly_chests,
            leaderboard_size: src.leaderboard.size,
        },
    ))
}

