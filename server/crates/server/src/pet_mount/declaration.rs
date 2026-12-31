//! Versioned pet/mount declarations, validated fail-closed at startup:
//!
//! * `data/items/pet_mount_progression.json` (`xlqy-pet-mount-progression`
//!   v2): the timed 灵泉 heal and its exchanges, 宠物资质, 坐骑升阶, and the 坐骑升级
//!   lines with their 坐骑灵羽 cost.
//! * `data/dungeons/trials.json` (`xlqy-trials` v2): 灵兽谷 and 御风台.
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

const PROGRESSION_FORMAT: &str = "xlqy-pet-mount-progression";
/// v2 (2026-11-19): 灵泉 is a timed buff with a flat heal, not a point pool.
const PROGRESSION_VERSION: u32 = 2;
const TRIALS_FORMAT: &str = "xlqy-trials";
/// v2 (2026-12-16): 灵兽谷 climbs floors instead of difficulties and grades.
const TRIALS_VERSION: u32 = 2;
/// Mount upgrade steps (50→60→70→80→90, decision 18; 50 since the starter
/// mount is a level-50 one).
pub(crate) const MOUNT_UPGRADE_FROM_TIERS: [u8; 4] = [50, 60, 70, 80];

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
    /// Item names in tier order (50, 60, 70, 80, 90).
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
    pub(crate) format: String,
    pub(crate) schema_version: u32,
    #[allow(dead_code)] // provenance for reviewers
    pub(crate) provenance: String,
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
        let path = data_root.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read pet/mount progression {}", path.display()))?;
        let rules = crate::world_tables_fbs::declarations::decode_pet_mount_progression(&raw)
            .with_context(|| format!("decode pet/mount progression {}", path.display()))?;
        Self::check(rules, items)
            .with_context(|| format!("validate pet/mount progression {}", path.display()))
    }

    fn check(rules: Self, items: &ItemCatalogue) -> Result<Self> {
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
            "坐骑升级 needs one positive step for each of 50, 60, 70 and 80"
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
    /// Required 坐骑升阶.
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
    /// Maximum seconds.
    pub(crate) threshold: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GradeRewards {
    pub(crate) grade: Grade,
    pub(crate) rewards: Vec<RewardEntry>,
}

/// First 灵兽谷 floor of a character who never cleared one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FirstFloor {
    pub(crate) min_aptitude: u8,
    pub(crate) floor: u16,
}

/// 灵兽谷 floors (docs/pet-mount-progression.md): no last floor, the best one
/// is kept for good and decides where the next day starts.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FloorsDecl {
    /// Monster stats grow by this much per floor, compounding.
    pub(crate) scale_pct_per_floor: u32,
    /// Daily rewards grow by this much per floor (simple) up to the maximum.
    pub(crate) reward_pct_per_floor: u32,
    pub(crate) reward_pct_max: u32,
    /// A day starts this many floors below the best one.
    pub(crate) start_below_best: u16,
    /// Easier entries: so many floors below today's floor.
    pub(crate) lower_choices: Vec<u16>,
    /// Highest 资质 first.
    pub(crate) first_floor_by_aptitude: Vec<FirstFloor>,
    pub(crate) daily_rewards: Vec<RewardEntry>,
    /// More for a reward run on a high floor, with some luck.
    #[serde(default)]
    pub(crate) high_floor_bonus: Option<HighFloorBonus>,
    pub(crate) first_clear_rewards: Vec<RewardEntry>,
    /// Every so many floors the first clear pays `milestone_rewards` instead.
    pub(crate) milestone_every: u16,
    pub(crate) milestone_rewards: Vec<RewardEntry>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HighFloorBonus {
    pub(crate) min_floor: u16,
    pub(crate) chance: f64,
    pub(crate) reward: RewardEntry,
}

impl Eq for HighFloorBonus {}

/// Largest stat scale: keeps every scaled stat far inside `i32`.
const MAX_FLOOR_SCALE_PCT: f64 = 1_000_000.0;

impl FloorsDecl {
    /// Monster stat scale of `floor` in percent (floor 1 = 100).
    pub(crate) fn scale_pct(&self, floor: u16) -> u32 {
        let growth = 1.0 + f64::from(self.scale_pct_per_floor) / 100.0;
        let scale = 100.0 * growth.powi(i32::from(floor.max(1)) - 1);
        scale.min(MAX_FLOOR_SCALE_PCT).round() as u32
    }

    /// First floor of a character whose pet has this 资质.
    pub(crate) fn first_floor(&self, aptitude: u8) -> u16 {
        self.first_floor_by_aptitude
            .iter()
            .find(|first| aptitude >= first.min_aptitude)
            .map_or(1, |first| first.floor)
    }

    /// Rewards of one of the day's reward runs on `floor`; `luck` in 0..1.
    pub(crate) fn rewards_of_a_run(&self, floor: u16, luck: f64) -> Vec<RewardEntry> {
        let mut rewards = self.daily_rewards_on(floor);
        let bonus = self.high_floor_bonus.as_ref();
        if let Some(bonus) = bonus.filter(|b| floor >= b.min_floor && luck < b.chance) {
            rewards.push(bonus.reward.clone());
        }
        rewards
    }

    /// What every reward run on `floor` gives.
    pub(crate) fn daily_rewards_on(&self, floor: u16) -> Vec<RewardEntry> {
        let pct = u32::from(floor.max(1) - 1)
            .saturating_mul(self.reward_pct_per_floor)
            .saturating_add(100)
            .min(self.reward_pct_max);
        scaled_rewards(&self.daily_rewards, pct)
    }

    /// Rewards of clearing `floor` for the first time ever.
    pub(crate) fn first_clear_rewards_on(&self, floor: u16) -> &[RewardEntry] {
        if floor % self.milestone_every == 0 {
            &self.milestone_rewards
        } else {
            &self.first_clear_rewards
        }
    }

    fn validate(&self, items: &ItemCatalogue) -> Result<()> {
        ensure!(
            (1..=100).contains(&self.scale_pct_per_floor) && self.reward_pct_max >= 100,
            "beast_valley floor scales are out of range"
        );
        ensure!(self.milestone_every > 0, "beast_valley needs a milestone step");
        ensure!(
            self.lower_choices.iter().all(|below| *below > 0)
                && self.lower_choices.windows(2).all(|pair| pair[0] < pair[1]),
            "beast_valley lower choices must rise"
        );
        ensure!(
            self.first_floor_by_aptitude
                .iter()
                .all(|first| first.floor > 0)
                && self.first_floor_by_aptitude.windows(2).all(|pair| {
                    pair[0].min_aptitude > pair[1].min_aptitude && pair[0].floor >= pair[1].floor
                }),
            "beast_valley first floors must fall with aptitude"
        );
        if let Some(bonus) = &self.high_floor_bonus {
            ensure!(
                (0.0..=1.0).contains(&bonus.chance),
                "beast_valley bonus chance must be in 0..=1"
            );
            bonus.reward.validate(items)?;
        }
        for rewards in [
            &self.daily_rewards,
            &self.first_clear_rewards,
            &self.milestone_rewards,
        ] {
            ensure!(!rewards.is_empty(), "beast_valley has an empty reward list");
            rewards
                .iter()
                .try_for_each(|reward| reward.validate(items))?;
        }
        Ok(())
    }
}

/// `rewards` with every count and amount at `pct` percent (at least one).
fn scaled_rewards(rewards: &[RewardEntry], pct: u32) -> Vec<RewardEntry> {
    let scale = |value: u64| (value.saturating_mul(u64::from(pct)) / 100).max(1);
    let count = |count: &u32| u32::try_from(scale(u64::from(*count))).unwrap_or(u32::MAX);
    rewards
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
            RewardEntry::Item { name, count: items } => RewardEntry::Item {
                name: name.clone(),
                count: count(items),
            },
            RewardEntry::RandomInlayGem { count: gems } => {
                RewardEntry::RandomInlayGem { count: count(gems) }
            }
            RewardEntry::Title { title } => RewardEntry::Title {
                title: title.clone(),
            },
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TrialDecl {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) base_map: String,
    pub(crate) entry: Point,
    /// 灵兽谷 only.
    #[serde(default)]
    pub(crate) floors: Option<FloorsDecl>,
    /// 御风台 only, like the grades and their rewards.
    #[serde(default)]
    pub(crate) difficulties: Vec<DifficultyDecl>,
    pub(crate) waves: Vec<StageDecl>,
    pub(crate) boss: Option<BossDecl>,
    pub(crate) checkpoints: Vec<StageDecl>,
    #[serde(default)]
    pub(crate) grades: Vec<GradeDecl>,
    #[serde(default)]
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

    /// 御风台 grade of a run finished after `secs` seconds.
    pub(crate) fn grade_for(&self, secs: u32) -> Grade {
        self.grades
            .iter()
            .find(|grade| secs <= grade.threshold)
            .map_or(Grade::C, |grade| grade.grade)
    }

    /// Rewards of `grade` on difficulty `difficulty`, scaled by its
    /// `reward_pct` (counts and currency; at least one of each).
    pub(crate) fn rewards_for(&self, difficulty: usize, grade: Grade) -> Vec<RewardEntry> {
        let pct = self
            .difficulties
            .get(difficulty)
            .map_or(100, |difficulty| difficulty.reward_pct);
        self.rewards
            .iter()
            .find(|rewards| rewards.grade == grade)
            .map(|rewards| scaled_rewards(&rewards.rewards, pct))
            .unwrap_or_default()
    }

    /// Short preview for the 试炼副本 card: 灵兽谷's daily reward on `floor`,
    /// or the S-grade reward of 御风台's 普通.
    pub(crate) fn preview_rewards(&self, floor: u16) -> Vec<RewardEntry> {
        match &self.floors {
            Some(floors) => floors.daily_rewards_on(floor),
            None => self.rewards_for(0, Grade::S),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TrialCatalogue {
    pub(crate) format: String,
    pub(crate) version: u32,
    #[allow(dead_code)] // provenance for reviewers
    pub(crate) provenance: String,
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
        let path = data_root.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read trial declaration {}", path.display()))?;
        let mut catalogue = crate::world_tables_fbs::declarations::decode_trials(&raw)
            .with_context(|| format!("decode trial declaration {}", path.display()))?;
        catalogue
            .validate(templates, items)
            .with_context(|| format!("validate trial declaration {}", path.display()))?;
        Ok(catalogue)
    }

    fn validate(
        &mut self,
        templates: &HashMap<String, Arc<NpcTemplate>>,
        items: &ItemCatalogue,
    ) -> Result<()> {
        let catalogue = self;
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
        Ok(())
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
            ensure!(
                decl.difficulties.is_empty() && decl.grades.is_empty() && decl.rewards.is_empty(),
                "beast_valley has floors, not difficulties or grades"
            );
            return decl
                .floors
                .as_ref()
                .context("beast_valley needs floors")?
                .validate(items);
        }
        Trial::WindTerrace => {
            ensure!(
                decl.waves.is_empty() && decl.boss.is_none() && !decl.checkpoints.is_empty(),
                "御风台 needs checkpoints and no waves or boss"
            );
            ensure!(
                decl.floors.is_none() && !decl.difficulties.is_empty(),
                "wind_terrace needs difficulties and no floors"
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
    ensure!(
        thresholds.windows(2).all(|pair| pair[0] < pair[1]) && thresholds[3] == time_limit,
        "御风台 grade times must rise from S to C, ending at the time limit"
    );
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

#[cfg(test)]
impl PetMountRules {
    pub(crate) fn parse(raw: &str, items: &ItemCatalogue) -> Result<Self> {
        let rules: Self = serde_json::from_str(raw)?;
        Self::check(rules, items)
    }
}

#[cfg(test)]
impl TrialCatalogue {
    pub(crate) fn parse(
        raw: &str,
        templates: &HashMap<String, Arc<NpcTemplate>>,
        items: &ItemCatalogue,
    ) -> Result<Self> {
        let mut catalogue: Self = serde_json::from_str(raw)?;
        catalogue.validate(templates, items)?;
        Ok(catalogue)
    }
}
