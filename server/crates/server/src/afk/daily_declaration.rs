//! Versioned 每日任务 declaration (`data/afk/daily_commissions.json`,
//! version 2; `docs/design/daily-tasks-v2.md`): the 杀怪 targets, the raw
//! materials of 交材料 and 材料收购 with the maps they come from, and every
//! reward.
//!
//! Read once at startup and validated fail-closed against the live world: a
//! 杀怪 target must be a common fixed enemy of its map at the declared
//! level, and every material must really come from the named nodes or corpses
//! of every map it names, at the declared skill rank.

use std::collections::HashSet;
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use xlqy3_shared::afk::{DailyKind, DAILY_REWARD_CHOICES};
use xlqy3_shared::models::EntityInteraction;

use crate::items::ItemCatalogue;
use crate::reward_grant::RewardEntry;

pub(crate) const FORMAT: &str = "xlqy-daily-commissions";
pub(crate) const VERSION: u32 = 2;
/// A 杀怪 target needs at least this many fixed spawns on its map.
const MIN_KILL_SPAWNS: usize = 100;
/// A node kind with fewer spawns runs dry when several players want it.
const MIN_SOURCE_SPAWNS: usize = 20;
/// Highest resource rank of the source tables.
const MAX_RANK: u8 = 7;

/// The life skill a material is taken with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MaterialSkill {
    Dig,
    Gather,
    Peel,
}

impl MaterialSkill {
    pub(crate) const ALL: [Self; 3] = [Self::Dig, Self::Gather, Self::Peel];

    /// The category of `SourceGatheringCatalogue` (a corpse is an `Item`).
    pub(crate) fn interaction(self) -> EntityInteraction {
        match self {
            Self::Dig => EntityInteraction::Dig,
            Self::Gather => EntityInteraction::Gather,
            Self::Peel => EntityInteraction::Item,
        }
    }

    /// The life skill a character needs (`SkillEntry::skill_id`).
    pub(crate) fn skill_id(self) -> &'static str {
        match self {
            Self::Dig => "生活/挖矿",
            Self::Gather => "生活/采集",
            Self::Peel => "生活/剥取",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Dig => xlqy3_shared::tr!("挖矿"),
            Self::Gather => xlqy3_shared::tr!("采集"),
            Self::Peel => xlqy3_shared::tr!("剥取"),
        }
    }
}

/// Rewards and the 杀怪 count of one ascension stage.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Stage {
    pub(crate) id: String,
    pub(crate) min_ascension: u8,
    pub(crate) max_ascension: u8,
    pub(crate) kill_count: u16,
    /// The fixed reward of every finished task.
    pub(crate) rewards: Vec<RewardEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct KillTarget {
    pub(crate) target: String,
    pub(crate) map: String,
    pub(crate) level: u8,
}

/// The nodes or monsters of one map that yield a material.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MaterialSource {
    pub(crate) map: String,
    /// The lowest monster level a collector meets there (for 剥取 the lowest
    /// level among `from`).
    pub(crate) level: u8,
    pub(crate) from: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Material {
    pub(crate) name: String,
    pub(crate) skill: MaterialSkill,
    pub(crate) rank: u8,
    pub(crate) sources: Vec<MaterialSource>,
}

/// 材料收购 reward by material rank.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PurchaseBand {
    pub(crate) min_rank: u8,
    pub(crate) max_rank: u8,
    pub(crate) rewards: Vec<RewardEntry>,
    /// What a 剥取 material may be traded for instead.
    pub(crate) pet_rewards: Vec<RewardEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Purchase {
    pub(crate) per_day: u8,
    pub(crate) count: u16,
    pub(crate) bands: Vec<PurchaseBand>,
}

/// The validated declaration.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DailyCatalogue {
    pub(crate) format: String,
    pub(crate) version: u32,
    pub(crate) stages: Vec<Stage>,
    pub(crate) deliver_count: u16,
    pub(crate) kill_choices: Vec<Vec<RewardEntry>>,
    pub(crate) deliver_choices: Vec<Vec<RewardEntry>>,
    pub(crate) purchase: Purchase,
    pub(crate) kills: Vec<KillTarget>,
    pub(crate) materials: Vec<Material>,
}

/// What the declaration is checked against.
pub(crate) trait SpawnIndex {
    /// Fixed enemies `name` of `level` on `map`.
    fn enemies(&self, map: &str, name: &str, level: u8) -> usize;
    /// Whether `map` has an ordinary enemy of this level.
    fn has_level(&self, map: &str, level: u8) -> bool;
    /// Fixed nodes (挖矿, 采集) or enemies (剥取) `name` on `map`.
    fn sources(&self, map: &str, name: &str, skill: MaterialSkill) -> usize;
    /// Lowest level of the enemy `name` on `map`.
    fn enemy_level(&self, map: &str, name: &str) -> Option<u8>;
    /// Skill rank `material` needs when taken from `from`; `None` when that
    /// table does not yield it.
    fn yields(&self, skill: MaterialSkill, from: &str, material: &str) -> Option<u8>;
}

fn check_rewards(rewards: &[RewardEntry], items: &ItemCatalogue, what: &str) -> Result<()> {
    ensure!(!rewards.is_empty(), "{what} has no reward");
    for reward in rewards {
        reward.validate(items).with_context(|| what.to_owned())?;
        if matches!(reward, RewardEntry::Title { .. } | RewardEntry::Yuanbao { .. }) {
            bail!("{what}: daily tasks grant no titles or yuanbao");
        }
    }
    Ok(())
}

impl DailyCatalogue {
    pub(crate) fn load(
        data_dir: &Path,
        items: &ItemCatalogue,
        spawns: &impl SpawnIndex,
    ) -> Result<Self> {
        let path = data_dir.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read daily task declaration {}", path.display()))?;
        let catalogue = crate::world_tables_fbs::goals_gifts::decode_daily_commissions(&raw)
            .with_context(|| format!("decode daily task declaration {}", path.display()))?;
        catalogue
            .validate(items, spawns)
            .with_context(|| format!("validate daily task declaration {}", path.display()))?;
        Ok(catalogue)
    }

    #[cfg(test)]
    pub(crate) fn parse(raw: &str, items: &ItemCatalogue, spawns: &impl SpawnIndex) -> Result<Self> {
        let catalogue: Self = super::declaration::from_json(raw, "daily task")?;
        catalogue.validate(items, spawns)?;
        Ok(catalogue)
    }

    fn validate(&self, items: &ItemCatalogue, spawns: &impl SpawnIndex) -> Result<()> {
        ensure!(self.format == FORMAT, "unsupported format '{}'", self.format);
        ensure!(
            self.version == VERSION,
            "unsupported version {} (server supports {VERSION})",
            self.version
        );
        for stage in &self.stages {
            ensure!(
                !stage.id.trim().is_empty() && (1..=200).contains(&stage.kill_count),
                "stage '{}' is out of range",
                stage.id
            );
            check_rewards(&stage.rewards, items, &format!("stage {}", stage.id))?;
        }
        for ascension in 0..=5u8 {
            let covering = self.stages.iter().filter(|stage| stage.covers(ascension)).count();
            ensure!(covering == 1, "ascension {ascension} has {covering} stages");
        }
        for (what, choices) in [
            ("kill_choices", &self.kill_choices),
            ("deliver_choices", &self.deliver_choices),
        ] {
            ensure!(
                choices.len() == DAILY_REWARD_CHOICES,
                "{what} must list {DAILY_REWARD_CHOICES} rewards"
            );
            for rewards in choices {
                check_rewards(rewards, items, what)?;
            }
        }
        ensure!((1..=100).contains(&self.deliver_count), "deliver_count is out of range");
        self.validate_purchase(items)?;
        let mut seen = HashSet::new();
        for kill in &self.kills {
            ensure!(
                seen.insert((&kill.map, &kill.target)),
                "duplicate kill target {}/{}",
                kill.map,
                kill.target
            );
            let spawned = spawns.enemies(&kill.map, &kill.target, kill.level);
            ensure!(
                spawned >= MIN_KILL_SPAWNS,
                "{}/{} has {spawned} fixed enemies of level {}, needs {MIN_KILL_SPAWNS}",
                kill.map,
                kill.target,
                kill.level
            );
        }
        let mut names = HashSet::new();
        for material in &self.materials {
            ensure!(names.insert(&material.name), "duplicate material {}", material.name);
            validate_material(material, items, spawns)?;
        }
        // Both 材料收购 halves exist for every skill.
        for skill in MaterialSkill::ALL {
            for low in [true, false] {
                ensure!(
                    self.materials
                        .iter()
                        .any(|material| material.skill == skill && (material.rank <= 3) == low),
                    "{skill:?} has no {} material",
                    if low { "low-rank" } else { "high-rank" }
                );
            }
        }
        Ok(())
    }

    /// Take the monster levels of the maps that 3.0 makes harder, so nobody is
    /// sent to monsters far above the character. The declaration keeps the
    /// original levels, which are the ones checked at load.
    pub(crate) fn follow_map_levels(&mut self, level_of: impl Fn(&str) -> Option<u8>) {
        for kill in &mut self.kills {
            kill.level = level_of(&kill.map).unwrap_or(kill.level);
        }
        for source in self.materials.iter_mut().flat_map(|material| &mut material.sources) {
            source.level = level_of(&source.map).unwrap_or(source.level);
        }
    }

    fn validate_purchase(&self, items: &ItemCatalogue) -> Result<()> {
        ensure!(
            self.purchase.per_day > 0 && (1..=100).contains(&self.purchase.count),
            "purchase limits are out of range"
        );
        for rank in 0..=MAX_RANK {
            let covering = self.purchase.bands.iter().filter(|band| band.covers(rank)).count();
            ensure!(covering == 1, "rank {rank} has {covering} purchase bands");
        }
        for band in &self.purchase.bands {
            check_rewards(&band.rewards, items, "purchase band")?;
            check_rewards(&band.pet_rewards, items, "purchase band pet reward")?;
        }
        Ok(())
    }

    /// The stage of an ascension class.
    pub(crate) fn stage(&self, ascension: u8) -> &Stage {
        self.stages
            .iter()
            .find(|stage| stage.covers(ascension))
            .unwrap_or(&self.stages[self.stages.len() - 1])
    }

    pub(crate) fn material(&self, name: &str) -> Option<&Material> {
        self.materials.iter().find(|material| material.name == name)
    }

    pub(crate) fn band(&self, rank: u8) -> Option<&PurchaseBand> {
        self.purchase.bands.iter().find(|band| band.covers(rank))
    }

    pub(crate) fn choices(&self, kind: DailyKind) -> &[Vec<RewardEntry>] {
        match kind {
            DailyKind::Kill => &self.kill_choices,
            DailyKind::Deliver => &self.deliver_choices,
        }
    }
}

impl Stage {
    pub(crate) fn covers(&self, ascension: u8) -> bool {
        (self.min_ascension..=self.max_ascension).contains(&ascension)
    }
}

impl PurchaseBand {
    fn covers(&self, rank: u8) -> bool {
        (self.min_rank..=self.max_rank).contains(&rank)
    }
}

fn validate_material(
    material: &Material,
    items: &ItemCatalogue,
    spawns: &impl SpawnIndex,
) -> Result<()> {
    let name = &material.name;
    ensure!(material.rank <= MAX_RANK, "material {name} has rank {}", material.rank);
    ensure!(
        items.len() == 0 || items.definition(name).is_some(),
        "material {name} is not in the item catalogue"
    );
    ensure!(!material.sources.is_empty(), "material {name} has no source");
    for source in &material.sources {
        let map = &source.map;
        ensure!(!source.from.is_empty(), "material {name} names nothing on {map}");
        for from in &source.from {
            let spawned = spawns.sources(map, from, material.skill);
            ensure!(
                spawned >= MIN_SOURCE_SPAWNS,
                "material {name}: {map} has {spawned} of {from}, needs {MIN_SOURCE_SPAWNS}"
            );
            ensure!(
                spawns.yields(material.skill, from, name) == Some(material.rank),
                "material {name}: {from} does not yield it at rank {}",
                material.rank
            );
        }
        let level_fits = match material.skill {
            MaterialSkill::Peel => {
                source.from.iter().filter_map(|from| spawns.enemy_level(map, from)).min()
                    == Some(source.level)
            }
            _ => spawns.has_level(map, source.level),
        };
        ensure!(
            level_fits,
            "material {name}: level {} does not fit {map}",
            source.level
        );
    }
    Ok(())
}

/// Test worlds: the production declaration, spawn checks left to
/// `session::afk_requests` tests, which load the real maps.
#[cfg(test)]
pub(crate) fn production_for_tests(items: &ItemCatalogue) -> DailyCatalogue {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let raw = std::fs::read_to_string(data.join("afk/daily_commissions.json")).expect("declaration");
    let catalogue: DailyCatalogue = super::declaration::from_json(&raw, "daily task").expect("json");
    catalogue.validate(items, &DeclaredSpawns(&catalogue)).expect("每日任务 declaration");
    catalogue
}

/// Spawns exactly what the declaration says (unit tests load no maps).
#[cfg(test)]
pub(crate) struct DeclaredSpawns<'a>(pub(crate) &'a DailyCatalogue);

#[cfg(test)]
impl SpawnIndex for DeclaredSpawns<'_> {
    fn enemies(&self, _: &str, _: &str, _: u8) -> usize {
        MIN_KILL_SPAWNS
    }
    fn has_level(&self, _: &str, _: u8) -> bool {
        true
    }
    fn sources(&self, _: &str, _: &str, _: MaterialSkill) -> usize {
        MIN_SOURCE_SPAWNS
    }
    fn enemy_level(&self, map: &str, name: &str) -> Option<u8> {
        self.0
            .materials
            .iter()
            .flat_map(|material| &material.sources)
            .find(|source| source.map == map && source.from.iter().any(|from| from == name))
            .map(|source| source.level)
    }
    fn yields(&self, _: MaterialSkill, _: &str, material: &str) -> Option<u8> {
        self.0.material(material).map(|material| material.rank)
    }
}
