//! FlatBuffers decoders for activity tasks, daily commissions, and weekly/season/achievements.

use anyhow::{anyhow, bail, Result};
use xlqy3_shared::world_tables_fb as fb;

pub(crate) use super::gifts_calendar::{
    decode_event_calendar, decode_holiday_gifts, decode_old_player_gifts,
};
use super::{decode_rewards, opt_str, str_vec, verify};
use crate::afk::daily_declaration::{
    DailyCatalogue, KillTarget, Material, MaterialSkill, MaterialSource, Purchase, PurchaseBand,
    Stage,
};
use crate::afk::declaration::{ActivityCatalogue, ActivityDecl, ActivityEvent, ActivityPeriod};
use crate::goals::declaration::{
    Achievement, AchievementsFile, Condition, ConditionKind, DeclaredSeason, DeclaredSeasonTrack,
    SeasonLevel, SeasonSources, WeeklyChest, WeeklySeasonFile,
};

pub(crate) fn decode_activity_tasks(bytes: &[u8]) -> Result<ActivityCatalogue> {
    let root = verify(bytes)?;
    let t = root
        .activity_tasks()
        .ok_or_else(|| anyhow!("missing activity_tasks"))?;
    let mut tasks = Vec::new();
    if let Some(tv) = t.tasks() {
        for task in tv.iter() {
            let period = match task.period() {
                fb::ActivityPeriodKind::Daily => ActivityPeriod::Daily,
                fb::ActivityPeriodKind::Weekly => ActivityPeriod::Weekly,
                other => bail!("unknown ActivityPeriodKind {:?}", other),
            };
            let event = match task.event() {
                fb::ActivityEventKind::TowerFloorClear => ActivityEvent::TowerFloorClear,
                fb::ActivityEventKind::BeastValleyRun => ActivityEvent::BeastValleyRun,
                fb::ActivityEventKind::WindTerraceRun => ActivityEvent::WindTerraceRun,
                fb::ActivityEventKind::WeekActivity => ActivityEvent::WeekActivity,
                fb::ActivityEventKind::DungeonRun => ActivityEvent::DungeonRun,
                fb::ActivityEventKind::CentralEliteKill => ActivityEvent::CentralEliteKill,
                fb::ActivityEventKind::WorldBossKill => ActivityEvent::WorldBossKill,
                fb::ActivityEventKind::MaterialDelivery => ActivityEvent::MaterialDelivery,
                other => bail!("unknown ActivityEventKind {:?}", other),
            };
            tasks.push(ActivityDecl {
                id: opt_str(task.id()),
                period,
                event,
                item: task.has_item().then(|| opt_str(task.item())),
                count: task.count(),
                rewards: decode_rewards(task.rewards())?,
            });
        }
    }
    Ok(ActivityCatalogue {
        format: opt_str(t.format()),
        version: t.version(),
        tasks,
    })
}

fn decode_reward_lists(
    v: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<fb::RewardListTable<'_>>>>,
) -> Result<Vec<Vec<crate::reward_grant::RewardEntry>>> {
    let Some(vec) = v else {
        return Ok(Vec::new());
    };
    vec.iter().map(|rl| decode_rewards(rl.rewards())).collect()
}

pub(crate) fn decode_daily_commissions(bytes: &[u8]) -> Result<DailyCatalogue> {
    let root = verify(bytes)?;
    let t = root
        .daily_commissions()
        .ok_or_else(|| anyhow!("missing daily_commissions"))?;
    let mut stages = Vec::new();
    if let Some(sv) = t.stages() {
        for s in sv.iter() {
            stages.push(Stage {
                id: opt_str(s.id()),
                min_ascension: s.min_ascension(),
                max_ascension: s.max_ascension(),
                kill_count: s.kill_count(),
                rewards: decode_rewards(s.rewards())?,
            });
        }
    }
    let mut bands = Vec::new();
    if let Some(bv) = t.purchase_bands() {
        for b in bv.iter() {
            bands.push(PurchaseBand {
                min_rank: b.min_rank(),
                max_rank: b.max_rank(),
                rewards: decode_rewards(b.rewards())?,
                pet_rewards: decode_rewards(b.pet_rewards())?,
            });
        }
    }
    let mut materials = Vec::new();
    if let Some(mv) = t.materials() {
        for m in mv.iter() {
            let skill = match m.skill() {
                fb::MaterialSkillKind::Dig => MaterialSkill::Dig,
                fb::MaterialSkillKind::Gather => MaterialSkill::Gather,
                fb::MaterialSkillKind::Peel => MaterialSkill::Peel,
                other => bail!("unknown MaterialSkillKind {:?}", other),
            };
            materials.push(Material {
                name: opt_str(m.name()),
                skill,
                rank: m.rank(),
                sources: m
                    .sources()
                    .map(|sv| {
                        sv.iter()
                            .map(|src| MaterialSource {
                                map: opt_str(src.map()),
                                level: src.level(),
                                from: str_vec(src.from_names()),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            });
        }
    }
    Ok(DailyCatalogue {
        format: opt_str(t.format()),
        version: t.version(),
        stages,
        deliver_count: t.deliver_count(),
        kill_choices: decode_reward_lists(t.kill_choices())?,
        deliver_choices: decode_reward_lists(t.deliver_choices())?,
        purchase: Purchase {
            per_day: t.purchase_per_day(),
            count: t.purchase_count(),
            bands,
        },
        kills: t
            .kills()
            .map(|kv| {
                kv.iter()
                    .map(|k| KillTarget {
                        target: opt_str(k.target()),
                        map: opt_str(k.map()),
                        level: k.level(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        materials,
    })
}

pub(crate) fn decode_goals(bytes: &[u8]) -> Result<(WeeklySeasonFile, AchievementsFile)> {
    let root = verify(bytes)?;
    let ws = root
        .weekly_season()
        .ok_or_else(|| anyhow!("missing weekly_season"))?;
    let ac = root
        .achievements()
        .ok_or_else(|| anyhow!("missing achievements"))?;
    let mut weekly_chests = Vec::new();
    if let Some(wv) = ws.weekly_chests() {
        for w in wv.iter() {
            weekly_chests.push(WeeklyChest {
                points: w.points(),
                rewards: decode_rewards(w.rewards())?,
            });
        }
    }
    let mut levels = Vec::new();
    if let Some(lv) = ws.levels() {
        for l in lv.iter() {
            levels.push(SeasonLevel {
                level: l.level(),
                major: l.major(),
                rewards: decode_rewards(l.rewards())?,
            });
        }
    }
    let mut achievements = Vec::new();
    if let Some(av) = ac.achievements() {
        for a in av.iter() {
            let kind = match a.condition_kind() {
                fb::AchievementConditionKind::EnhanceStar => ConditionKind::EnhanceStar,
                fb::AchievementConditionKind::EquipmentLevel => ConditionKind::EquipmentLevel,
                fb::AchievementConditionKind::Ascension => ConditionKind::Ascension,
                fb::AchievementConditionKind::TowerFloor => ConditionKind::TowerFloor,
                fb::AchievementConditionKind::CycleTasks => ConditionKind::CycleTasks,
                fb::AchievementConditionKind::GhostKingKills => ConditionKind::GhostKingKills,
                fb::AchievementConditionKind::MazeClears => ConditionKind::MazeClears,
                fb::AchievementConditionKind::PetAptitude => ConditionKind::PetAptitude,
                fb::AchievementConditionKind::MountTier => ConditionKind::MountTier,
                other => bail!("unknown AchievementConditionKind {:?}", other),
            };
            achievements.push(Achievement {
                id: opt_str(a.id()),
                name: opt_str(a.name()),
                category: opt_str(a.category()),
                description: opt_str(a.description()),
                condition: Condition {
                    kind,
                    target: a.condition_target(),
                },
                rewards: decode_rewards(a.rewards())?,
            });
        }
    }
    Ok((
        WeeklySeasonFile {
            format: opt_str(ws.format()),
            version: ws.version(),
            provenance: String::new(),
            weekly_chests,
            season: DeclaredSeasonTrack {
                points_per_level: ws.points_per_level(),
                max_level: ws.max_level(),
                sources: SeasonSources {
                    activity_point: ws.src_activity_point(),
                    tower_first_clear: ws.src_tower_first_clear(),
                    trial_clear: ws.src_trial_clear(),
                    commission: ws.src_commission(),
                },
                seasons: ws
                    .seasons()
                    .map(|sv| {
                        sv.iter()
                            .map(|s| DeclaredSeason {
                                id: s.id(),
                                name: opt_str(s.name()),
                                start: opt_str(s.start()),
                                days: s.days(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                levels,
            },
        },
        AchievementsFile {
            format: opt_str(ac.format()),
            version: ac.version(),
            provenance: String::new(),
            achievements,
        },
    ))
}
