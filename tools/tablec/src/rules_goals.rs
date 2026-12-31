//! Compilers for `goals/weekly_season.json` and `goals/achievements.json`.

use crate::common::{build_reward_vec, InputLoader, RewardEntryJson};
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{bail, ensure, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WeeklyChestJson {
    points: u16,
    rewards: Vec<RewardEntryJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeasonSourcesJson {
    activity_point: u32,
    tower_first_clear: u32,
    trial_clear: u32,
    commission: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeasonDeclJson {
    id: u32,
    name: String,
    start: String,
    days: i32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeasonLevelJson {
    level: u8,
    major: bool,
    rewards: Vec<RewardEntryJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeasonTrackJson {
    points_per_level: u32,
    max_level: u8,
    sources: SeasonSourcesJson,
    seasons: Vec<SeasonDeclJson>,
    levels: Vec<SeasonLevelJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WeeklySeasonJson {
    format: String,
    version: u32,
    #[serde(rename = "provenance")]
    _provenance: String,
    weekly_chests: Vec<WeeklyChestJson>,
    season: SeasonTrackJson,
}

pub fn compile_weekly_season<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::WeeklySeasonTable<'a>>> {
    let src: WeeklySeasonJson = loader.read_json("goals/weekly_season.json")?;
    ensure!(
        src.format == "xlqy-weekly-season" && src.version == 1,
        "unsupported weekly_season format/version"
    );
    let ch_offs: Vec<_> = src
        .weekly_chests
        .iter()
        .map(|c| {
            let rewards = Some(build_reward_vec(b, &c.rewards));
            fb::WeeklyChestTable::create(
                b,
                &fb::WeeklyChestTableArgs {
                    points: c.points,
                    rewards,
                },
            )
        })
        .collect();
    let s_offs: Vec<_> = src
        .season
        .seasons
        .iter()
        .map(|s| {
            let name = Some(b.create_string(&s.name));
            let start = Some(b.create_string(&s.start));
            fb::DeclaredSeasonTable::create(
                b,
                &fb::DeclaredSeasonTableArgs {
                    id: s.id,
                    name,
                    start,
                    days: s.days,
                },
            )
        })
        .collect();
    let l_offs: Vec<_> = src
        .season
        .levels
        .iter()
        .map(|l| {
            let rewards = Some(build_reward_vec(b, &l.rewards));
            fb::SeasonLevelTable::create(
                b,
                &fb::SeasonLevelTableArgs {
                    level: l.level,
                    major: l.major,
                    rewards,
                },
            )
        })
        .collect();
    let format = Some(b.create_string(&src.format));
    let weekly_chests = Some(b.create_vector(&ch_offs));
    let seasons = Some(b.create_vector(&s_offs));
    let levels = Some(b.create_vector(&l_offs));
    Ok(fb::WeeklySeasonTable::create(
        b,
        &fb::WeeklySeasonTableArgs {
            format,
            version: src.version,
            weekly_chests,
            points_per_level: src.season.points_per_level,
            max_level: src.season.max_level,
            src_activity_point: src.season.sources.activity_point,
            src_tower_first_clear: src.season.sources.tower_first_clear,
            src_trial_clear: src.season.sources.trial_clear,
            src_commission: src.season.sources.commission,
            seasons,
            levels,
        },
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConditionJson {
    kind: String,
    target: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AchievementJson {
    id: String,
    name: String,
    category: String,
    description: String,
    condition: ConditionJson,
    rewards: Vec<RewardEntryJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AchievementsFileJson {
    format: String,
    version: u32,
    #[serde(rename = "provenance")]
    _provenance: String,
    achievements: Vec<AchievementJson>,
}

pub fn compile_achievements<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::AchievementsTable<'a>>> {
    let src: AchievementsFileJson = loader.read_json("goals/achievements.json")?;
    ensure!(
        src.format == "xlqy-achievements" && src.version == 1,
        "unsupported achievements format/version"
    );
    let mut offs = Vec::with_capacity(src.achievements.len());
    for a in &src.achievements {
        let condition_kind = match a.condition.kind.as_str() {
            "enhance_star" => fb::AchievementConditionKind::EnhanceStar,
            "equipment_level" => fb::AchievementConditionKind::EquipmentLevel,
            "ascension" => fb::AchievementConditionKind::Ascension,
            "tower_floor" => fb::AchievementConditionKind::TowerFloor,
            "cycle_tasks" => fb::AchievementConditionKind::CycleTasks,
            "ghost_king_kills" => fb::AchievementConditionKind::GhostKingKills,
            "maze_clears" => fb::AchievementConditionKind::MazeClears,
            "pet_aptitude" => fb::AchievementConditionKind::PetAptitude,
            "mount_tier" => fb::AchievementConditionKind::MountTier,
            other => bail!("unknown achievement condition kind '{other}'"),
        };
        let id = Some(b.create_string(&a.id));
        let name = Some(b.create_string(&a.name));
        let category = Some(b.create_string(&a.category));
        let description = Some(b.create_string(&a.description));
        let rewards = Some(build_reward_vec(b, &a.rewards));
        offs.push(fb::AchievementDeclTable::create(
            b,
            &fb::AchievementDeclTableArgs {
                id,
                name,
                category,
                description,
                condition_kind,
                condition_target: a.condition.target,
                rewards,
            },
        ));
    }
    let format = Some(b.create_string(&src.format));
    let achievements = Some(b.create_vector(&offs));
    Ok(fb::AchievementsTable::create(
        b,
        &fb::AchievementsTableArgs {
            format,
            version: src.version,
            achievements,
        },
    ))
}
