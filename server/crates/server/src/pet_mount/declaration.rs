//! Versioned pet/mount declarations, validated fail-closed at startup:
//!
//! * `data/items/pet_mount_progression.json` (`xlqy-pet-mount-progression`
//!   v2): the timed 灵泉 heal and its exchanges, 宠物资质, 坐骑升阶, and the 坐骑升级
//!   lines with their 坐骑灵羽 cost.
//! * `data/dungeons/trials.json` (`xlqy-trials` v1): 灵兽谷 and 御风台.
//!
//! Unknown versions or fields, unknown items or monsters, and out-of-order
//! tables refuse to start the server. The typed rules never leave the
//! server as JSON: item values reach clients inside FlatBuffers item slots.
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use xlqy3_shared::models::NpcTemplate;
use xlqy3_shared::pet_mount::{Trial, PROGRESSION_MAX_LEVEL};

use crate::dungeon::{check_enemy_template, Point};
use crate::items::ItemCatalogue;
use crate::reward_grant::RewardEntry;

pub(crate) const PROGRESSION_PATH: &str = "items/pet_mount_progression.json";
const PROGRESSION_FORMAT: &str = "xlqy-pet-mount-progression";
/// v2 (2026-11-19): 灵泉 is a timed buff with a flat heal, not a point pool.
const PROGRESSION_VERSION: u32 = 2;
pub(crate) const TRIALS_PATH: &str = "dungeons/trials.json";
const TRIALS_FORMAT: &str = "xlqy-trials";
const TRIALS_VERSION: u32 = 1;
/// Mount upgrade steps (60→70→80→90, decision 18).
pub(crate) const MOUNT_UPGRADE_FROM_TIERS: [u8; 3] = [60, 70, 80];

// ── Progression ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum ExchangeCost {
    Item { name: String, count: u16 },
    Numen { amount: i32 },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SpringExchange {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) cost: ExchangeCost,
    /// Days of 灵泉 one exchange adds.
    pub(crate) days: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SpringRules {
    /// Flat life healed per tick (clamped to the pet's maximum life).
    pub(crate) heal: i32,
    /// Seconds between two heals.
    pub(crate) interval_secs: u16,
    /// Most days of 灵泉 a pet may have left after an exchange.
    pub(crate) max_days: i32,
    pub(crate) exchanges: Vec<SpringExchange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AptitudeLevel {
    pub(crate) level: u8,
    /// 兽魂石 to reach this level from the one below.
    pub(crate) count: u16,
    /// Total stat bonus at this level, in percent.
    pub(crate) bonus_pct: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AptitudeRules {
    pub(crate) material: String,
    pub(crate) levels: Vec<AptitudeLevel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MountTierLevel {
    pub(crate) tier: u8,
    /// 坐骑灵羽 to reach this tier from the one below.
    pub(crate) count: u16,
    /// Total flat bonus at this tier.
    pub(crate) life: i32,
    /// Physical and magic attack.
    pub(crate) attack: i32,
    /// Physical and magic defense.
    pub(crate) defend: i32,
    pub(crate) accuracy: i32,
    pub(crate) dodge: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MountTierRules {
    pub(crate) material: String,
    /// From this tier on the mount carries the (later) visual effect flag.
    pub(crate) visual_effect_tier: u8,
    pub(crate) levels: Vec<MountTierLevel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MountUpgradeStep {
    pub(crate) from_tier: u8,
    pub(crate) count: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MountLineDecl {
    pub(crate) id: String,
    pub(crate) profession: i32,
    /// Item names in tier order (60, 70, 80, 90).
    pub(crate) members: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MountUpgradeRules {
    pub(crate) material: String,
    pub(crate) steps: Vec<MountUpgradeStep>,
    pub(crate) lines: Vec<MountLineDecl>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PetMountRules {
    format: String,
    schema_version: u32,
    #[allow(dead_code)] // provenance for reviewers
    provenance: String,
    pub(crate) spring: SpringRules,
    pub(crate) pet_aptitude: AptitudeRules,
    pub(crate) mount_tier: MountTierRules,
    pub(crate) mount_upgrade: MountUpgradeRules,
}

fn check_material(items: &ItemCatalogue, name: &str) -> Result<()> {
    let definition = items
        .definition(name)
        .with_context(|| format!("unknown material '{name}'"))?;
    ensure!(
        !definition.kind.equipment && definition.behavior.stack.enabled,
        "material '{name}' must be a stackable non-equipment item"
    );
    Ok(())
}

impl PetMountRules {
    pub(crate) fn load(data_root: &Path, items: &ItemCatalogue) -> Result<Self> {
        let path = data_root.join(PROGRESSION_PATH);
        let raw = std::fs::read_to_string(&path)
            .with_context(|| format!("read pet/mount progression {}", path.display()))?;
        Self::parse(&raw, items)
            .with_context(|| format!("validate pet/mount progression {}", path.display()))
    }

    pub(crate) fn parse(raw: &str, items: &ItemCatalogue) -> Result<Self> {
        let rules: Self = serde_json::from_str(raw)?;
        ensure!(
            rules.format == PROGRESSION_FORMAT && rules.schema_version == PROGRESSION_VERSION,
            "unsupported pet/mount progression {} v{}",
            rules.format,
            rules.schema_version
        );
        rules.validate(items)?;
        Ok(rules)
    }

    fn validate(&self, items: &ItemCatalogue) -> Result<()> {
        let spring = &self.spring;
        ensure!(
            (1..=1_000_000).contains(&spring.heal)
                && (1..=3_600).contains(&spring.interval_secs)
                && (1..=365).contains(&spring.max_days),
            "invalid 灵泉 heal rules"
        );
        ensure!(!spring.exchanges.is_empty(), "no 灵泉 exchanges");
        let mut ids = HashSet::new();
        for exchange in &spring.exchanges {
            ensure!(
                !exchange.id.is_empty()
                    && !exchange.id.contains(':')
                    && ids.insert(exchange.id.as_str())
                    && !exchange.label.is_empty(),
                "duplicate or unnamed 灵泉 exchange '{}'",
                exchange.id
            );
            ensure!(
                exchange.days > 0 && exchange.days <= spring.max_days,
                "灵泉 exchange '{}' grants an invalid amount",
                exchange.id
            );
            match &exchange.cost {
                ExchangeCost::Item { name, count } => {
                    ensure!(*count > 0, "灵泉 exchange '{}' costs nothing", exchange.id);
                    if items.len() > 0 {
                        check_material(items, name)?;
                    }
                }
                ExchangeCost::Numen { amount } => {
                    ensure!(*amount > 0, "灵泉 exchange '{}' costs nothing", exchange.id)
                }
            }
        }

        let aptitude = &self.pet_aptitude;
        if items.len() > 0 {
            check_material(items, &aptitude.material)?;
        }
        ensure!(
            aptitude.levels.len() == usize::from(PROGRESSION_MAX_LEVEL),
            "宠物资质 needs exactly {PROGRESSION_MAX_LEVEL} levels"
        );
        let mut previous = 0;
        for (index, level) in aptitude.levels.iter().enumerate() {
            ensure!(
                usize::from(level.level) == index + 1
                    && level.count > 0
                    && level.bonus_pct > previous
                    && level.bonus_pct <= 200,
                "宠物资质 level {} is out of order or invalid",
                level.level
            );
            previous = level.bonus_pct;
        }

        let mount = &self.mount_tier;
        if items.len() > 0 {
            check_material(items, &mount.material)?;
        }
        ensure!(
            mount.levels.len() == usize::from(PROGRESSION_MAX_LEVEL)
                && (1..=PROGRESSION_MAX_LEVEL).contains(&mount.visual_effect_tier),
            "坐骑升阶 needs exactly {PROGRESSION_MAX_LEVEL} tiers and a valid effect tier"
        );
        let mut before = MountTierLevel {
            tier: 0,
            count: 0,
            life: 0,
            attack: 0,
            defend: 0,
            accuracy: 0,
            dodge: 0,
        };
        for (index, level) in mount.levels.iter().enumerate() {
            let values = [
                level.life,
                level.attack,
                level.defend,
                level.accuracy,
                level.dodge,
            ];
            let previous = [
                before.life,
                before.attack,
                before.defend,
                before.accuracy,
                before.dodge,
            ];
            ensure!(
                usize::from(level.tier) == index + 1
                    && level.count > 0
                    && values.iter().all(|value| (0..=100_000).contains(value))
                    && values
                        .iter()
                        .zip(previous)
                        .all(|(value, previous)| *value >= previous)
                    && values != previous,
                "坐骑升阶 tier {} is out of order or invalid",
                level.tier
            );
            before = *level;
        }

        let upgrade = &self.mount_upgrade;
        if items.len() > 0 {
            check_material(items, &upgrade.material)?;
        }
        let mut steps: Vec<u8> = upgrade.steps.iter().map(|step| step.from_tier).collect();
        steps.sort_unstable();
        ensure!(
            steps == MOUNT_UPGRADE_FROM_TIERS && upgrade.steps.iter().all(|step| step.count > 0),
            "坐骑升级 needs one positive step for each of 60, 70 and 80"
        );
        ensure!(!upgrade.lines.is_empty(), "no 坐骑升级 lines");
        Ok(())
    }

    /// Total bonus percent of 宠物资质 `level` (0 for none).
    pub(crate) fn aptitude_bonus_pct(&self, level: u8) -> u32 {
        level
            .checked_sub(1)
            .and_then(|index| self.pet_aptitude.levels.get(usize::from(index)))
            .map_or(0, |level| level.bonus_pct)
    }

    /// Flat bonus of 坐骑升阶 `tier` (`None` for tier 0).
    pub(crate) fn mount_tier_bonus(&self, tier: u8) -> Option<&MountTierLevel> {
        tier.checked_sub(1)
            .and_then(|index| self.mount_tier.levels.get(usize::from(index)))
    }
}

// ── Trials (灵兽谷 / 御风台) ─────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DifficultyDecl {
    pub(crate) name: String,
    /// Required 宠物资质 (灵兽谷) or 坐骑升阶 (御风台).
    pub(crate) min_progress: u8,
    /// Monster stat scale, percent.
    pub(crate) scale_pct: u32,
    /// Reward scale, percent (item counts and currency).
    pub(crate) reward_pct: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MonsterDecl {
    pub(crate) monster: String,
    pub(crate) count: u8,
}

/// A wave (灵兽谷) or a checkpoint with guards (御风台).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StageDecl {
    pub(crate) spot: Point,
    /// Ring radius of the spawns; for a checkpoint also the reach radius.
    pub(crate) radius: u16,
    pub(crate) monsters: Vec<MonsterDecl>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BossDecl {
    pub(crate) monster: String,
    pub(crate) spot: Point,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
pub(crate) enum Grade {
    S,
    A,
    B,
    C,
}

impl Grade {
    pub(crate) const ALL: [Self; 4] = [Self::S, Self::A, Self::B, Self::C];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::S => "S",
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GradeDecl {
    pub(crate) grade: Grade,
    /// 灵兽谷: minimum pet damage share (percent). 御风台: maximum seconds.
    pub(crate) threshold: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GradeRewards {
    pub(crate) grade: Grade,
    pub(crate) rewards: Vec<RewardEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TrialDecl {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) base_map: String,
    pub(crate) entry: Point,
    pub(crate) difficulties: Vec<DifficultyDecl>,
    pub(crate) waves: Vec<StageDecl>,
    pub(crate) boss: Option<BossDecl>,
    pub(crate) checkpoints: Vec<StageDecl>,
    pub(crate) grades: Vec<GradeDecl>,
    pub(crate) rewards: Vec<GradeRewards>,
    #[serde(skip)]
    pub(crate) trial: Option<Trial>,
}

impl TrialDecl {
    pub(crate) fn kind(&self) -> Trial {
        self.trial.expect("validated trial id")
    }

    /// Number of stages: waves plus the boss, or checkpoints.
    pub(crate) fn stage_count(&self) -> usize {
        match self.kind() {
            Trial::BeastValley => self.waves.len() + 1,
            Trial::WindTerrace => self.checkpoints.len(),
        }
    }

    /// Grade of a finished run. 灵兽谷: `value` is the pet damage share in
    /// percent (higher is better); 御风台: elapsed seconds (lower is better).
    pub(crate) fn grade_for(&self, value: u32) -> Grade {
        let found = match self.kind() {
            Trial::BeastValley => self.grades.iter().find(|grade| value >= grade.threshold),
            Trial::WindTerrace => self.grades.iter().find(|grade| value <= grade.threshold),
        };
        found.map_or(Grade::C, |grade| grade.grade)
    }

    /// Rewards of `grade` on difficulty `difficulty`, scaled by its
    /// `reward_pct` (counts and currency; at least one of each).
    pub(crate) fn rewards_for(&self, difficulty: usize, grade: Grade) -> Vec<RewardEntry> {
        let pct = self
            .difficulties
            .get(difficulty)
            .map_or(100, |difficulty| difficulty.reward_pct);
        let scale = |value: u64| (value.saturating_mul(u64::from(pct)) / 100).max(1);
        self.rewards
            .iter()
            .find(|rewards| rewards.grade == grade)
            .map(|rewards| {
                rewards
                    .rewards
                    .iter()
                    .map(|reward| match reward {
                        RewardEntry::Numen { amount } => RewardEntry::Numen {
                            amount: i32::try_from(scale(u64::try_from(*amount).unwrap_or(0)))
                                .unwrap_or(i32::MAX),
                        },
                        RewardEntry::Gold { amount } => RewardEntry::Gold {
                            amount: scale(*amount),
                        },
                        RewardEntry::Yuanbao { amount } => RewardEntry::Yuanbao {
                            amount: scale(*amount),
                        },
                        RewardEntry::Item { name, count } => RewardEntry::Item {
                            name: name.clone(),
                            count: u32::try_from(scale(u64::from(*count))).unwrap_or(u32::MAX),
                        },
                        RewardEntry::RandomInlayGem { count } => RewardEntry::RandomInlayGem {
                            count: u32::try_from(scale(u64::from(*count))).unwrap_or(u32::MAX),
                        },
                        RewardEntry::Title { title } => RewardEntry::Title {
                            title: title.clone(),
                        },
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TrialCatalogue {
    format: String,
    version: u32,
    #[allow(dead_code)] // provenance for reviewers
    provenance: String,
    pub(crate) time_limit_secs: u32,
    /// Seconds a finished run stays open before everyone is sent home.
    pub(crate) finish_grace_secs: u32,
    pub(crate) daily_reward_runs: u8,
    pub(crate) party_max: u8,
    pub(crate) boss_hp_bonus_pct_per_extra_member: u32,
    pub(crate) trials: Vec<TrialDecl>,
}

impl TrialCatalogue {
    pub(crate) fn load(
        data_root: &Path,
        templates: &HashMap<String, Arc<NpcTemplate>>,
        items: &ItemCatalogue,
    ) -> Result<Self> {
        let path = data_root.join(TRIALS_PATH);
        let raw = std::fs::read_to_string(&path)
            .with_context(|| format!("read trial declaration {}", path.display()))?;
        Self::parse(&raw, templates, items)
            .with_context(|| format!("validate trial declaration {}", path.display()))
    }

    pub(crate) fn parse(
        raw: &str,
        templates: &HashMap<String, Arc<NpcTemplate>>,
        items: &ItemCatalogue,
    ) -> Result<Self> {
        let mut catalogue: Self = serde_json::from_str(raw)?;
        ensure!(
            catalogue.format == TRIALS_FORMAT && catalogue.version == TRIALS_VERSION,
            "unsupported trial declaration {} v{}",
            catalogue.format,
            catalogue.version
        );
        ensure!(
            catalogue.time_limit_secs > 0
                && catalogue.daily_reward_runs > 0
                && catalogue.daily_reward_runs <= xlqy3_shared::pet_mount::MAX_DAILY_RUNS
                && (1..=5).contains(&catalogue.party_max),
            "invalid trial limits"
        );
        let time_limit = catalogue.time_limit_secs;
        let mut seen = HashSet::new();
        for decl in &mut catalogue.trials {
            let trial =
                Trial::from_id(&decl.id).with_context(|| format!("unknown trial '{}'", decl.id))?;
            ensure!(seen.insert(trial), "duplicate trial '{}'", decl.id);
            decl.trial = Some(trial);
            validate_trial(decl, trial, time_limit, templates, items)
                .with_context(|| format!("trial '{}'", decl.id))?;
        }
        ensure!(
            seen.len() == Trial::ALL.len(),
            "both 灵兽谷 and 御风台 must be declared"
        );
        Ok(catalogue)
    }

    pub(crate) fn trial(&self, trial: Trial) -> Option<&TrialDecl> {
        self.trials.iter().find(|decl| decl.trial == Some(trial))
    }
}

fn validate_trial(
    decl: &TrialDecl,
    trial: Trial,
    time_limit: u32,
    templates: &HashMap<String, Arc<NpcTemplate>>,
    items: &ItemCatalogue,
) -> Result<()> {
    ensure!(
        !decl.name.is_empty()
            && !decl.base_map.is_empty()
            && !xlqy3_shared::map_key::is_instance_key(&decl.base_map),
        "trial needs a name and a public base map"
    );
    ensure!(!decl.difficulties.is_empty(), "no difficulties");
    let mut previous = None;
    for difficulty in &decl.difficulties {
        ensure!(
            !difficulty.name.is_empty()
                && difficulty.min_progress <= PROGRESSION_MAX_LEVEL
                && difficulty.scale_pct > 0
                && difficulty.reward_pct > 0
                && previous.is_none_or(|previous| difficulty.min_progress >= previous),
            "difficulty '{}' is invalid or out of order",
            difficulty.name
        );
        previous = Some(difficulty.min_progress);
    }
    let check_stage = |stage: &StageDecl| -> Result<()> {
        ensure!(!stage.monsters.is_empty(), "a stage has no monsters");
        for monster in &stage.monsters {
            ensure!(
                (1..=8).contains(&monster.count),
                "monster count of '{}' must be 1–8",
                monster.monster
            );
            if !templates.is_empty() {
                check_enemy_template(templates, &monster.monster)?;
            }
        }
        Ok(())
    };
    match trial {
        Trial::BeastValley => {
            ensure!(
                !decl.waves.is_empty() && decl.checkpoints.is_empty(),
                "灵兽谷 needs waves and no checkpoints"
            );
            let boss = decl.boss.as_ref().context("灵兽谷 needs a 兽王")?;
            if !templates.is_empty() {
                check_enemy_template(templates, &boss.monster)?;
            }
            decl.waves.iter().try_for_each(check_stage)?;
        }
        Trial::WindTerrace => {
            ensure!(
                decl.waves.is_empty() && decl.boss.is_none() && !decl.checkpoints.is_empty(),
                "御风台 needs checkpoints and no waves or boss"
            );
            decl.checkpoints.iter().try_for_each(check_stage)?;
            ensure!(
                decl.checkpoints.iter().all(|stage| stage.radius > 0),
                "a checkpoint needs a reach radius"
            );
        }
    }
    let grades: Vec<Grade> = decl.grades.iter().map(|grade| grade.grade).collect();
    ensure!(grades == Grade::ALL, "grades must be S, A, B, C in order");
    let thresholds: Vec<u32> = decl.grades.iter().map(|grade| grade.threshold).collect();
    match trial {
        Trial::BeastValley => ensure!(
            thresholds.windows(2).all(|pair| pair[0] > pair[1])
                && thresholds[0] <= 100
                && thresholds[3] == 0,
            "灵兽谷 grade shares must fall from S to C, ending at 0"
        ),
        Trial::WindTerrace => ensure!(
            thresholds.windows(2).all(|pair| pair[0] < pair[1]) && thresholds[3] == time_limit,
            "御风台 grade times must rise from S to C, ending at the time limit"
        ),
    }
    let reward_grades: Vec<Grade> = decl.rewards.iter().map(|rewards| rewards.grade).collect();
    ensure!(
        reward_grades == Grade::ALL,
        "rewards must list S, A, B, C in order"
    );
    for rewards in &decl.rewards {
        if rewards.rewards.is_empty() {
            bail!("grade {} has no rewards", rewards.grade.label());
        }
        for reward in &rewards.rewards {
            reward.validate(items)?;
        }
    }
    Ok(())
}
