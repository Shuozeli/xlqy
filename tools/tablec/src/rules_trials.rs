//! Compiler for `dungeons/trials.json`.

use crate::common::{build_reward, build_reward_vec, InputLoader, RewardEntryJson};
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{bail, ensure, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PointU16Json { x: u16, y: u16 }

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AddDeclJson { monster: String, count: u8 }

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DifficultyJson {
    name: String,
    min_progress: u8,
    scale_pct: u32,
    reward_pct: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StageJson {
    spot: PointU16Json,
    radius: u16,
    monsters: Vec<AddDeclJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BossJson {
    monster: String,
    spot: PointU16Json,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GradeJson {
    grade: String,
    threshold: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GradeRewardsJson {
    grade: String,
    rewards: Vec<RewardEntryJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FirstFloorJson {
    min_aptitude: u8,
    floor: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HighFloorBonusJson {
    min_floor: u16,
    chance: f64,
    reward: RewardEntryJson,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FloorsDeclJson {
    scale_pct_per_floor: u32,
    reward_pct_per_floor: u32,
    reward_pct_max: u32,
    start_below_best: u16,
    lower_choices: Vec<u16>,
    first_floor_by_aptitude: Vec<FirstFloorJson>,
    daily_rewards: Vec<RewardEntryJson>,
    #[serde(default)]
    high_floor_bonus: Option<HighFloorBonusJson>,
    first_clear_rewards: Vec<RewardEntryJson>,
    milestone_every: u16,
    milestone_rewards: Vec<RewardEntryJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrialDeclJson {
    id: String,
    name: String,
    base_map: String,
    entry: PointU16Json,
    #[serde(default)]
    floors: Option<FloorsDeclJson>,
    #[serde(default)]
    difficulties: Vec<DifficultyJson>,
    waves: Vec<StageJson>,
    boss: Option<BossJson>,
    checkpoints: Vec<StageJson>,
    #[serde(default)]
    grades: Vec<GradeJson>,
    #[serde(default)]
    rewards: Vec<GradeRewardsJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrialsFileJson {
    format: String,
    version: u32,
    #[serde(rename = "provenance")]
    _provenance: String,
    time_limit_secs: u32,
    finish_grace_secs: u32,
    daily_reward_runs: u8,
    party_max: u8,
    boss_hp_bonus_pct_per_extra_member: u32,
    trials: Vec<TrialDeclJson>,
}

fn parse_grade(s: &str) -> Result<fb::TrialGrade> {
    Ok(match s {
        "S" => fb::TrialGrade::S,
        "A" => fb::TrialGrade::A,
        "B" => fb::TrialGrade::B,
        "C" => fb::TrialGrade::C,
        other => bail!("unknown trial grade '{other}'"),
    })
}

fn build_stages<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    stages: &[StageJson],
) -> flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<fb::TrialStageTable<'a>>>> {
    let offs: Vec<_> = stages
        .iter()
        .map(|s| {
            let spot = fb::PointU16::new(s.spot.x, s.spot.y);
            let m_offs: Vec<_> = s
                .monsters
                .iter()
                .map(|m| {
                    let monster = Some(b.create_string(&m.monster));
                    fb::TrialMonsterTable::create(
                        b,
                        &fb::TrialMonsterTableArgs {
                            monster,
                            count: m.count,
                        },
                    )
                })
                .collect();
            let monsters = Some(b.create_vector(&m_offs));
            fb::TrialStageTable::create(
                b,
                &fb::TrialStageTableArgs {
                    spot: Some(&spot),
                    radius: s.radius,
                    monsters,
                },
            )
        })
        .collect();
    b.create_vector(&offs)
}

pub fn compile_trials<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::TrialCatalogueTable<'a>>> {
    let src: TrialsFileJson = loader.read_json("dungeons/trials.json")?;
    ensure!(
        src.format == "xlqy-trials" && src.version == 2,
        "unsupported trials format/version"
    );
    let mut trial_offs = Vec::with_capacity(src.trials.len());
    for t in &src.trials {
        let floors = t.floors.as_ref().map(|fl| {
            let lower_choices = Some(b.create_vector(&fl.lower_choices));
            let ff_recs: Vec<_> = fl
                .first_floor_by_aptitude
                .iter()
                .map(|x| fb::TrialFirstFloorRecord::new(x.min_aptitude, x.floor))
                .collect();
            let first_floor_by_aptitude = Some(b.create_vector(&ff_recs));
            let daily_rewards = Some(build_reward_vec(b, &fl.daily_rewards));
            let high_floor_bonus = fl.high_floor_bonus.as_ref().map(|h| {
                let reward = Some(build_reward(b, &h.reward));
                fb::TrialHighFloorBonusTable::create(
                    b,
                    &fb::TrialHighFloorBonusTableArgs {
                        min_floor: h.min_floor,
                        chance: h.chance,
                        reward,
                    },
                )
            });
            let first_clear_rewards = Some(build_reward_vec(b, &fl.first_clear_rewards));
            let milestone_rewards = Some(build_reward_vec(b, &fl.milestone_rewards));
            fb::TrialFloorsTable::create(
                b,
                &fb::TrialFloorsTableArgs {
                    scale_pct_per_floor: fl.scale_pct_per_floor,
                    reward_pct_per_floor: fl.reward_pct_per_floor,
                    reward_pct_max: fl.reward_pct_max,
                    start_below_best: fl.start_below_best,
                    lower_choices,
                    first_floor_by_aptitude,
                    daily_rewards,
                    high_floor_bonus,
                    first_clear_rewards,
                    milestone_every: fl.milestone_every,
                    milestone_rewards,
                },
            )
        });
        let diff_offs: Vec<_> = t
            .difficulties
            .iter()
            .map(|d| {
                let name = Some(b.create_string(&d.name));
                fb::TrialDifficultyTable::create(
                    b,
                    &fb::TrialDifficultyTableArgs {
                        name,
                        min_progress: d.min_progress,
                        scale_pct: d.scale_pct,
                        reward_pct: d.reward_pct,
                    },
                )
            })
            .collect();
        let waves = Some(build_stages(b, &t.waves));
        let boss = t.boss.as_ref().map(|bo| {
            let monster = Some(b.create_string(&bo.monster));
            let spot = fb::PointU16::new(bo.spot.x, bo.spot.y);
            fb::TrialBossTable::create(
                b,
                &fb::TrialBossTableArgs {
                    monster,
                    spot: Some(&spot),
                },
            )
        });
        let checkpoints = Some(build_stages(b, &t.checkpoints));
        let mut grade_recs = Vec::with_capacity(t.grades.len());
        for g in &t.grades {
            grade_recs.push(fb::TrialGradeThresholdRecord::new(
                parse_grade(&g.grade)?,
                g.threshold,
            ));
        }
        let mut rew_offs = Vec::with_capacity(t.rewards.len());
        for r in &t.rewards {
            let rewards = Some(build_reward_vec(b, &r.rewards));
            rew_offs.push(fb::TrialGradeRewardsTable::create(
                b,
                &fb::TrialGradeRewardsTableArgs {
                    grade: parse_grade(&r.grade)?,
                    rewards,
                },
            ));
        }
        let id = Some(b.create_string(&t.id));
        let name = Some(b.create_string(&t.name));
        let base_map = Some(b.create_string(&t.base_map));
        let entry = fb::PointU16::new(t.entry.x, t.entry.y);
        let difficulties = Some(b.create_vector(&diff_offs));
        let grades = Some(b.create_vector(&grade_recs));
        let rewards = Some(b.create_vector(&rew_offs));
        trial_offs.push(fb::TrialDeclTable::create(
            b,
            &fb::TrialDeclTableArgs {
                id,
                name,
                base_map,
                entry: Some(&entry),
                floors,
                difficulties,
                waves,
                boss,
                checkpoints,
                grades,
                rewards,
            },
        ));
    }
    let format = Some(b.create_string(&src.format));
    let trials = Some(b.create_vector(&trial_offs));
    Ok(fb::TrialCatalogueTable::create(
        b,
        &fb::TrialCatalogueTableArgs {
            format,
            version: src.version,
            time_limit_secs: src.time_limit_secs,
            finish_grace_secs: src.finish_grace_secs,
            daily_reward_runs: src.daily_reward_runs,
            party_max: src.party_max,
            boss_hp_bonus_pct_per_extra_member: src.boss_hp_bonus_pct_per_extra_member,
            trials,
        },
    ))
}
