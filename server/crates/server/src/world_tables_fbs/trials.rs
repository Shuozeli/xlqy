//! FlatBuffers decoders for pet/mount progression and trials.

use anyhow::{anyhow, bail, Result};
use xlqy3_shared::world_tables_fb as fb;

use super::declarations::decode_point;
use super::{decode_reward, decode_rewards, opt_str, str_vec, verify};
use crate::pet_mount::declaration::{
    AptitudeLevel, AptitudeRules, BossDecl, DifficultyDecl, ExchangeCost, FirstFloor, FloorsDecl,
    Grade, GradeDecl, GradeRewards, HighFloorBonus, MonsterDecl, MountLineDecl, MountTierLevel,
    MountTierRules, MountUpgradeRules, MountUpgradeStep, PetMountRules, SpringExchange,
    SpringRules, StageDecl, TrialCatalogue, TrialDecl,
};

pub(crate) fn decode_pet_mount_progression(bytes: &[u8]) -> Result<PetMountRules> {
    let root = verify(bytes)?;
    let t = root
        .pet_mount_progression()
        .ok_or_else(|| anyhow!("missing pet_mount_progression"))?;
    let mut exchanges = Vec::new();
    if let Some(ev) = t.spring_exchanges() {
        for e in ev.iter() {
            let cost = match e.cost_kind() {
                fb::ExchangeCostKind::Item => ExchangeCost::Item {
                    name: opt_str(e.cost_item_name()),
                    count: e.cost_item_count(),
                },
                fb::ExchangeCostKind::Numen => ExchangeCost::Numen {
                    amount: e.cost_numen(),
                },
                other => bail!("unknown ExchangeCostKind {:?}", other),
            };
            exchanges.push(SpringExchange {
                id: opt_str(e.id()),
                label: opt_str(e.label()),
                cost,
                days: e.days(),
            });
        }
    }
    Ok(PetMountRules {
        format: opt_str(t.format()),
        schema_version: t.schema_version(),
        provenance: String::new(),
        spring: SpringRules {
            heal: t.spring_heal(),
            interval_secs: t.spring_interval_secs(),
            max_days: t.spring_max_days(),
            exchanges,
        },
        pet_aptitude: AptitudeRules {
            material: opt_str(t.aptitude_material()),
            levels: t
                .aptitude_levels()
                .map(|v| {
                    v.iter()
                        .map(|a| AptitudeLevel {
                            level: a.level(),
                            count: a.count(),
                            bonus_pct: a.bonus_pct(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        },
        mount_tier: MountTierRules {
            material: opt_str(t.mount_tier_material()),
            visual_effect_tier: t.mount_tier_visual_effect_tier(),
            levels: t
                .mount_tier_levels()
                .map(|v| {
                    v.iter()
                        .map(|m| MountTierLevel {
                            tier: m.tier(),
                            count: m.count(),
                            life: m.life(),
                            attack: m.attack(),
                            defend: m.defend(),
                            accuracy: m.accuracy(),
                            dodge: m.dodge(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        },
        mount_upgrade: MountUpgradeRules {
            material: opt_str(t.mount_upgrade_material()),
            steps: t
                .mount_upgrade_steps()
                .map(|v| {
                    v.iter()
                        .map(|s| MountUpgradeStep {
                            from_tier: s.from_tier(),
                            count: s.count(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            lines: t
                .mount_upgrade_lines()
                .map(|v| {
                    v.iter()
                        .map(|l| MountLineDecl {
                            id: opt_str(l.id()),
                            profession: l.profession(),
                            members: str_vec(l.members()),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        },
    })
}

fn decode_grade(g: fb::TrialGrade) -> Result<Grade> {
    match g {
        fb::TrialGrade::S => Ok(Grade::S),
        fb::TrialGrade::A => Ok(Grade::A),
        fb::TrialGrade::B => Ok(Grade::B),
        fb::TrialGrade::C => Ok(Grade::C),
        other => bail!("unknown TrialGrade {:?}", other),
    }
}

fn decode_stages(
    v: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<fb::TrialStageTable<'_>>>>,
) -> Vec<StageDecl> {
    v.map(|vec| {
        vec.iter()
            .map(|s| StageDecl {
                spot: decode_point(s.spot()),
                radius: s.radius(),
                monsters: s
                    .monsters()
                    .map(|mv| {
                        mv.iter()
                            .map(|m| MonsterDecl {
                                monster: opt_str(m.monster()),
                                count: m.count(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            })
            .collect()
    })
    .unwrap_or_default()
}

pub(crate) fn decode_trials(bytes: &[u8]) -> Result<TrialCatalogue> {
    let root = verify(bytes)?;
    let t = root.trials().ok_or_else(|| anyhow!("missing trials"))?;
    let mut trials = Vec::new();
    if let Some(tv) = t.trials() {
        for tr in tv.iter() {
            let floors = match tr.floors() {
                Some(fl) => {
                    let high_floor_bonus = match fl.high_floor_bonus() {
                        Some(hb) => Some(HighFloorBonus {
                            min_floor: hb.min_floor(),
                            chance: hb.chance(),
                            reward: decode_reward(
                                hb.reward()
                                    .ok_or_else(|| anyhow!("missing high_floor_bonus.reward"))?,
                            )?,
                        }),
                        None => None,
                    };
                    Some(FloorsDecl {
                        scale_pct_per_floor: fl.scale_pct_per_floor(),
                        reward_pct_per_floor: fl.reward_pct_per_floor(),
                        reward_pct_max: fl.reward_pct_max(),
                        start_below_best: fl.start_below_best(),
                        lower_choices: fl
                            .lower_choices()
                            .map(|v| v.iter().collect())
                            .unwrap_or_default(),
                        first_floor_by_aptitude: fl
                            .first_floor_by_aptitude()
                            .map(|v| {
                                v.iter()
                                    .map(|f| FirstFloor {
                                        min_aptitude: f.min_aptitude(),
                                        floor: f.floor(),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                        daily_rewards: decode_rewards(fl.daily_rewards())?,
                        high_floor_bonus,
                        first_clear_rewards: decode_rewards(fl.first_clear_rewards())?,
                        milestone_every: fl.milestone_every(),
                        milestone_rewards: decode_rewards(fl.milestone_rewards())?,
                    })
                }
                None => None,
            };
            let mut grades = Vec::new();
            if let Some(gv) = tr.grades() {
                for g in gv.iter() {
                    grades.push(GradeDecl {
                        grade: decode_grade(g.grade())?,
                        threshold: g.threshold(),
                    });
                }
            }
            let mut rewards = Vec::new();
            if let Some(rv) = tr.rewards() {
                for r in rv.iter() {
                    rewards.push(GradeRewards {
                        grade: decode_grade(r.grade())?,
                        rewards: decode_rewards(r.rewards())?,
                    });
                }
            }
            trials.push(TrialDecl {
                id: opt_str(tr.id()),
                name: opt_str(tr.name()),
                base_map: opt_str(tr.base_map()),
                entry: decode_point(tr.entry()),
                floors,
                difficulties: tr
                    .difficulties()
                    .map(|dv| {
                        dv.iter()
                            .map(|d| DifficultyDecl {
                                name: opt_str(d.name()),
                                min_progress: d.min_progress(),
                                scale_pct: d.scale_pct(),
                                reward_pct: d.reward_pct(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                waves: decode_stages(tr.waves()),
                boss: tr.boss().map(|b| BossDecl {
                    monster: opt_str(b.monster()),
                    spot: decode_point(b.spot()),
                }),
                checkpoints: decode_stages(tr.checkpoints()),
                grades,
                rewards,
                trial: None,
            });
        }
    }
    Ok(TrialCatalogue {
        format: opt_str(t.format()),
        version: t.version(),
        provenance: String::new(),
        time_limit_secs: t.time_limit_secs(),
        finish_grace_secs: t.finish_grace_secs(),
        daily_reward_runs: t.daily_reward_runs(),
        party_max: t.party_max(),
        boss_hp_bonus_pct_per_extra_member: t.boss_hp_bonus_pct_per_extra_member(),
        trials,
    })
}
