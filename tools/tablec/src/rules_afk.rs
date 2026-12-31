//! Compilers for activity tasks, daily commissions, weekly/season track, and achievements.

use crate::common::{build_reward_vec, str_vec, InputLoader, RewardEntryJson};
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{bail, ensure, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActivityDeclJson {
    id: String,
    period: String,
    event: String,
    #[serde(default)]
    item: Option<String>,
    count: u32,
    rewards: Vec<RewardEntryJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActivityFileJson {
    format: String,
    version: u32,
    tasks: Vec<ActivityDeclJson>,
}

pub fn compile_activity_tasks<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::ActivityTasksTable<'a>>> {
    let src: ActivityFileJson = loader.read_json("afk/activity_tasks.json")?;
    ensure!(
        src.format == "xlqy-activity-tasks" && src.version == 1,
        "unsupported activity_tasks format/version"
    );
    let mut offs = Vec::with_capacity(src.tasks.len());
    for t in &src.tasks {
        let period = match t.period.as_str() {
            "daily" => fb::ActivityPeriodKind::Daily,
            "weekly" => fb::ActivityPeriodKind::Weekly,
            other => bail!("unknown activity period '{other}'"),
        };
        let event = match t.event.as_str() {
            "tower_floor_clear" => fb::ActivityEventKind::TowerFloorClear,
            "beast_valley_run" => fb::ActivityEventKind::BeastValleyRun,
            "wind_terrace_run" => fb::ActivityEventKind::WindTerraceRun,
            "week_activity" => fb::ActivityEventKind::WeekActivity,
            "dungeon_run" => fb::ActivityEventKind::DungeonRun,
            "central_elite_kill" => fb::ActivityEventKind::CentralEliteKill,
            "world_boss_kill" => fb::ActivityEventKind::WorldBossKill,
            "material_delivery" => fb::ActivityEventKind::MaterialDelivery,
            other => bail!("unknown activity event '{other}'"),
        };
        let id = Some(b.create_string(&t.id));
        let item = t.item.as_deref().map(|s| b.create_string(s));
        let rewards = Some(build_reward_vec(b, &t.rewards));
        offs.push(fb::ActivityTaskDeclTable::create(
            b,
            &fb::ActivityTaskDeclTableArgs {
                id,
                period,
                event,
                item,
                has_item: t.item.is_some(),
                count: t.count,
                rewards,
            },
        ));
    }
    let format = Some(b.create_string(&src.format));
    let tasks = Some(b.create_vector(&offs));
    Ok(fb::ActivityTasksTable::create(
        b,
        &fb::ActivityTasksTableArgs {
            format,
            version: src.version,
            tasks,
        },
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DailyStageJson {
    id: String,
    min_ascension: u8,
    max_ascension: u8,
    kill_count: u16,
    rewards: Vec<RewardEntryJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DailyKillJson {
    target: String,
    map: String,
    level: u8,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DailyMatSourceJson {
    map: String,
    level: u8,
    from: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DailyMaterialJson {
    name: String,
    skill: String,
    rank: u8,
    sources: Vec<DailyMatSourceJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DailyPurchaseBandJson {
    min_rank: u8,
    max_rank: u8,
    rewards: Vec<RewardEntryJson>,
    pet_rewards: Vec<RewardEntryJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DailyPurchaseJson {
    per_day: u8,
    count: u16,
    bands: Vec<DailyPurchaseBandJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DailyCommissionsJson {
    format: String,
    version: u32,
    stages: Vec<DailyStageJson>,
    deliver_count: u16,
    kill_choices: Vec<Vec<RewardEntryJson>>,
    deliver_choices: Vec<Vec<RewardEntryJson>>,
    purchase: DailyPurchaseJson,
    kills: Vec<DailyKillJson>,
    materials: Vec<DailyMaterialJson>,
}

fn build_reward_lists<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    lists: &[Vec<RewardEntryJson>],
) -> flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<fb::RewardListTable<'a>>>> {
    let offs: Vec<_> = lists
        .iter()
        .map(|l| {
            let rewards = Some(build_reward_vec(b, l));
            fb::RewardListTable::create(b, &fb::RewardListTableArgs { rewards })
        })
        .collect();
    b.create_vector(&offs)
}

pub fn compile_daily_commissions<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::DailyCommissionsTable<'a>>> {
    let src: DailyCommissionsJson = loader.read_json("afk/daily_commissions.json")?;
    ensure!(
        src.format == "xlqy-daily-commissions" && src.version == 2,
        "unsupported daily_commissions format/version"
    );
    let stage_offs: Vec<_> = src
        .stages
        .iter()
        .map(|s| {
            let id = Some(b.create_string(&s.id));
            let rewards = Some(build_reward_vec(b, &s.rewards));
            fb::DailyStageTable::create(
                b,
                &fb::DailyStageTableArgs {
                    id,
                    min_ascension: s.min_ascension,
                    max_ascension: s.max_ascension,
                    kill_count: s.kill_count,
                    rewards,
                },
            )
        })
        .collect();
    let band_offs: Vec<_> = src
        .purchase
        .bands
        .iter()
        .map(|band| {
            let rewards = Some(build_reward_vec(b, &band.rewards));
            let pet_rewards = Some(build_reward_vec(b, &band.pet_rewards));
            fb::DailyPurchaseBandTable::create(
                b,
                &fb::DailyPurchaseBandTableArgs {
                    min_rank: band.min_rank,
                    max_rank: band.max_rank,
                    rewards,
                    pet_rewards,
                },
            )
        })
        .collect();
    let kill_offs: Vec<_> = src
        .kills
        .iter()
        .map(|k| {
            let target = Some(b.create_string(&k.target));
            let map = Some(b.create_string(&k.map));
            fb::DailyKillTargetTable::create(
                b,
                &fb::DailyKillTargetTableArgs {
                    target,
                    map,
                    level: k.level,
                },
            )
        })
        .collect();
    let mut mat_offs = Vec::with_capacity(src.materials.len());
    for m in &src.materials {
        let skill = match m.skill.as_str() {
            "dig" => fb::MaterialSkillKind::Dig,
            "gather" => fb::MaterialSkillKind::Gather,
            "peel" => fb::MaterialSkillKind::Peel,
            other => bail!("unknown material skill '{other}'"),
        };
        let src_offs: Vec<_> = m
            .sources
            .iter()
            .map(|s| {
                let map = Some(b.create_string(&s.map));
                let from_names = Some(str_vec(b, &s.from));
                fb::DailyMaterialSourceTable::create(
                    b,
                    &fb::DailyMaterialSourceTableArgs {
                        map,
                        level: s.level,
                        from_names,
                    },
                )
            })
            .collect();
        let name = Some(b.create_string(&m.name));
        let sources = Some(b.create_vector(&src_offs));
        mat_offs.push(fb::DailyMaterialTable::create(
            b,
            &fb::DailyMaterialTableArgs {
                name,
                skill,
                rank: m.rank,
                sources,
            },
        ));
    }

    let format = Some(b.create_string(&src.format));
    let stages = Some(b.create_vector(&stage_offs));
    let kill_choices = Some(build_reward_lists(b, &src.kill_choices));
    let deliver_choices = Some(build_reward_lists(b, &src.deliver_choices));
    let purchase_bands = Some(b.create_vector(&band_offs));
    let kills = Some(b.create_vector(&kill_offs));
    let materials = Some(b.create_vector(&mat_offs));
    Ok(fb::DailyCommissionsTable::create(
        b,
        &fb::DailyCommissionsTableArgs {
            format,
            version: src.version,
            stages,
            deliver_count: src.deliver_count,
            kill_choices,
            deliver_choices,
            purchase_per_day: src.purchase.per_day,
            purchase_count: src.purchase.count,
            purchase_bands,
            kills,
            materials,
        },
    ))
}

