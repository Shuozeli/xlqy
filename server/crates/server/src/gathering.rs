//! Selected Windows mining, herb-gathering, and corpse-peeling tables.
//!
//! `SendSpcExploreItem` walks a mutable INI key list in source order, consumes
//! one probability roll for every key (including `等级`), and moves a
//! successful reward key to the tail. The generated catalogue preserves that
//! process-global ordering instead of flattening the tables into maps.

use std::collections::HashSet;
use std::path::Path;

use anyhow::{bail, Context, Result};
use rand::Rng;
use serde::Deserialize;
use xlqy3_shared::models::EntityInteraction;
use xlqy3_shared::models::SkillEntry;

use crate::items::ItemCatalogue;

pub(crate) mod herb_additions;

const SELECTED_DIG_SHA256: &str =
    "e315b8e889e6535a247f1d2c7ee9389a267662afb1a871e6b633670c1a3ad2fc";
const SELECTED_GATHER_SHA256: &str =
    "28f492d5930dc4c007bfc753eec2eec2a8d2b205a8450419770dbc3afe311492";
const SELECTED_PEEL_SHA256: &str =
    "31768cffdc6bc21c6abfd6e876e1c12f3bcf811a7ceb888cc8b2be8f9693fc03";
const SELECTED_RESOURCE_TABLES: usize = 41;
const SELECTED_RESOURCE_ROWS: usize = 182;
const SELECTED_RESOURCE_SPAWNS: usize = 4_400;
const SELECTED_PEEL_TABLES: usize = 45;
const SELECTED_PEEL_ROWS: usize = 176;
#[cfg(test)]
const V3_RESOURCE_TABLES: usize = 5;
#[cfg(test)]
const V3_PEEL_TABLES: usize = 2;

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourceFile {
    pub(crate) schema_version: u8,
    pub(crate) summary: SourceSummary,
    pub(crate) categories: Vec<SourceCategory>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourceSummary {
    pub(crate) category_count: usize,
    pub(crate) table_count: usize,
    pub(crate) resource_template_count: usize,
    pub(crate) resource_spawn_count: usize,
    pub(crate) entry_count: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct PeelingSourceFile {
    pub(crate) schema_version: u8,
    pub(crate) summary: PeelingSourceSummary,
    pub(crate) category: SourceCategory,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct PeelingSourceSummary {
    pub(crate) table_count: usize,
    pub(crate) entry_count: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourceContract {
    pub(crate) sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourceCategory {
    pub(crate) id: String,
    pub(crate) interaction: String,
    pub(crate) source_action: u8,
    pub(crate) entity_state: String,
    pub(crate) skill_id: String,
    pub(crate) skill_display_name: String,
    pub(crate) server_command: String,
    pub(crate) ready_seconds: u8,
    pub(crate) source: SourceContract,
    pub(crate) tables: Vec<ResourceTable>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ResourceTable {
    pub(crate) name: String,
    pub(crate) entries: Vec<ResourceEntry>,
    pub(crate) required_level: u8,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ResourceEntry {
    pub(crate) name: String,
    pub(crate) value: u16,
    pub(crate) is_level: bool,
    pub(crate) source_line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResourceRule {
    pub interaction: EntityInteraction,
    pub source_action: u8,
    pub skill_id: String,
    pub skill_display_name: String,
    pub server_command: String,
    pub ready_seconds: u8,
    pub required_level: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResourceReward {
    pub item_name: String,
    pub required_level: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct GatheringRollOutcome {
    pub primary: Option<ResourceReward>,
    pub bonus: Option<ResourceReward>,
}

/// Cap for tail-positioned high-odds quest entries (e.g. 六级矿藏/六级药草
/// `9000`/`10000` rows that originally only rolled when every normal material
/// missed) so independent bonus quest drops stay genuinely random without
/// flooding bags on every swing.
const BONUS_DROP_MAX_ODDS: u16 = 2_000;

/// Quest and seasonal-event items mixed into ordinary gathering tables, keyed by
/// immutable ASCII catalogue IDs (`谪仙露`, `断龙石`, `洛羽仙芝`, `病之凝魄`,
/// `命之丹`, `法之丹`, `生之凝魄`). When a table also contains ordinary crafting
/// materials, these roll on an independent bonus side-roll so they never displace
/// normal materials.
const BONUS_DROP_ITEM_IDS: &[&str] = &[
    "item/d4fad67eaca00800", // 谪仙露
    "item/0eb6a2d812a73e37", // 断龙石
    "item/c8153dc24af5f16e", // 洛羽仙芝
    "item/d3f4cfa09dfee326", // 病之凝魄
    "item/0663e9e74f7da0be", // 命之丹
    "item/3ace365fde3971a1", // 法之丹
    "item/989185fa742b6534", // 生之凝魄
];

fn is_bonus_definition(definition: &crate::items::ItemDefinition) -> bool {
    BONUS_DROP_ITEM_IDS.contains(&definition.id.as_str())
}

/// Mutable process-global projection of `m_DigItem`, `m_GetItem`, and `m_PeelItem`.
#[derive(Debug, Clone, Default)]
pub struct SourceGatheringCatalogue {
    categories: Vec<SourceCategory>,
    /// Quest/event reward names that roll on an independent bonus side-roll
    /// whenever a table also yields ordinary crafting materials.
    bonus_items: HashSet<String>,
}

impl SourceGatheringCatalogue {
    pub fn load(data_dir: &Path, items: &ItemCatalogue) -> Result<Self> {
        let path = data_dir.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read gathering catalogue {}", path.display()))?;
        let (source, peeling, v3_tables) =
            crate::world_tables_fbs::world_maps::decode_gathering(&raw)
                .with_context(|| format!("decode gathering catalogue {}", path.display()))?;
        validate_source(&source, items)?;
        validate_peeling_source(&peeling, items)?;
        let mut categories = source.categories;
        herb_additions::load(data_dir, &mut categories, items)?;
        categories.push(peeling.category);
        append_v3_tables(&mut categories, v3_tables, items)?;
        let bonus_items = categories
            .iter()
            .flat_map(|category| &category.tables)
            .flat_map(|table| &table.entries)
            .filter(|entry| !entry.is_level)
            .filter(|entry| {
                items
                    .definition(&entry.name)
                    .is_some_and(is_bonus_definition)
            })
            .map(|entry| entry.name.clone())
            .collect();
        Ok(Self {
            categories,
            bonus_items,
        })
    }

    pub fn len(&self) -> usize {
        self.categories
            .iter()
            .map(|category| category.tables.len())
            .sum()
    }

    pub(crate) fn resource_names(&self, interaction: EntityInteraction) -> Vec<String> {
        self.category(interaction)
            .map(|category| {
                category
                    .tables
                    .iter()
                    .map(|table| table.name.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(crate) fn rule(
        &self,
        interaction: EntityInteraction,
        resource_name: &str,
    ) -> Option<ResourceRule> {
        let category = self.category(interaction)?;
        let table = category
            .tables
            .iter()
            .find(|table| table.name == resource_name)?;
        Some(ResourceRule {
            interaction,
            source_action: category.source_action,
            skill_id: category.skill_id.clone(),
            skill_display_name: category.skill_display_name.clone(),
            server_command: category.server_command.clone(),
            ready_seconds: category.ready_seconds,
            required_level: table.required_level,
        })
    }

    /// Whether working `resource_name` may yield `item`.
    pub(crate) fn may_yield(
        &self,
        interaction: EntityInteraction,
        resource_name: &str,
        item: &str,
    ) -> bool {
        self.category(interaction).is_some_and(|category| {
            category
                .tables
                .iter()
                .filter(|table| table.name == resource_name)
                .flat_map(|table| &table.entries)
                .any(|entry| !entry.is_level && entry.value > 0 && entry.name == item)
        })
    }

    /// Test-only: give every primary reward row of one table the same odds
    /// (10000 always rewards the first normal row, 0 never rewards) and zero
    /// bonus side-rolls on mixed tables so deterministic single-drop tests stay exact.
    #[cfg(test)]
    pub(crate) fn set_reward_odds_for_test(
        &mut self,
        interaction: EntityInteraction,
        resource_name: &str,
        value: u16,
    ) {
        let bonus_items = self.bonus_items.clone();
        let table = self
            .category_mut(interaction)
            .and_then(|category| {
                category
                    .tables
                    .iter_mut()
                    .find(|table| table.name == resource_name)
            })
            .expect("test resource table");
        let has_normal = table
            .entries
            .iter()
            .any(|entry| !entry.is_level && !bonus_items.contains(&entry.name));
        for entry in table.entries.iter_mut().filter(|entry| !entry.is_level) {
            if has_normal && bonus_items.contains(&entry.name) {
                entry.value = 0;
            } else {
                entry.value = value;
            }
        }
    }

    /// Mirror the ordered `GmRandom(1,10000)` walk and successful-key rotation.
    ///
    /// When a table contains both ordinary crafting materials and bonus
    /// quest/event items (such as `谪仙露`, `断龙石`, `洛羽仙芝`, `病之凝魄`,
    /// `命之丹`, `法之丹`, `生之凝魄`), they roll independently:
    /// 1. Roll 1 rolls only normal materials so bonus items never steal normal drops.
    /// 2. Roll 2 independently rolls at most one bonus quest/event item from the
    ///    table (capping tail-positioned high-odds entries at `BONUS_DROP_MAX_ODDS`).
    ///
    /// Dedicated single-purpose tables (e.g. `并蒂莲`, `乱葬岗`, `五行灵矿`) have no
    /// split and keep their exact single-roll behavior.
    pub(crate) fn roll_with_bonus<R: Rng>(
        &mut self,
        interaction: EntityInteraction,
        resource_name: &str,
        rng: &mut R,
    ) -> GatheringRollOutcome {
        let bonus_items = &self.bonus_items;
        let Some(category) = self
            .categories
            .iter_mut()
            .find(|category| category_interaction(category) == interaction)
        else {
            return GatheringRollOutcome::default();
        };
        let Some(table) = category
            .tables
            .iter_mut()
            .find(|table| table.name == resource_name)
        else {
            return GatheringRollOutcome::default();
        };
        let has_normal = table
            .entries
            .iter()
            .any(|entry| !entry.is_level && !bonus_items.contains(&entry.name));
        let has_bonus = table
            .entries
            .iter()
            .any(|entry| !entry.is_level && bonus_items.contains(&entry.name));
        let split_bonus = has_normal && has_bonus;

        // Roll 1: primary normal material (or full table for dedicated pure nodes).
        let mut primary_index = None;
        for (index, entry) in table.entries.iter().enumerate() {
            if split_bonus && bonus_items.contains(&entry.name) {
                continue;
            }
            let roll = rng.gen_range(1_u16..=10_000);
            if roll > entry.value || entry.is_level {
                continue;
            }
            primary_index = Some(index);
            break;
        }
        let primary = primary_index.map(|index| {
            let entry = table.entries.remove(index);
            let item_name = entry.name.clone();
            table.entries.push(entry);
            ResourceReward {
                item_name,
                required_level: table.required_level,
            }
        });

        // Roll 2: independent bonus quest/event side-roll (at most one item).
        let mut bonus = None;
        if split_bonus {
            let mut bonus_index = None;
            for (index, entry) in table.entries.iter().enumerate() {
                if entry.is_level || !bonus_items.contains(&entry.name) {
                    continue;
                }
                let odds = entry.value.min(BONUS_DROP_MAX_ODDS);
                if odds == 0 {
                    continue;
                }
                let roll = rng.gen_range(1_u16..=10_000);
                if roll > odds {
                    continue;
                }
                bonus_index = Some(index);
                break;
            }
            bonus = bonus_index.map(|index| {
                let entry = table.entries.remove(index);
                let item_name = entry.name.clone();
                table.entries.push(entry);
                ResourceReward {
                    item_name,
                    required_level: table.required_level,
                }
            });
        }

        GatheringRollOutcome { primary, bonus }
    }

    #[cfg(test)]
    pub(crate) fn roll<R: Rng>(
        &mut self,
        interaction: EntityInteraction,
        resource_name: &str,
        rng: &mut R,
    ) -> Option<ResourceReward> {
        self.roll_with_bonus(interaction, resource_name, rng).primary
    }

    fn category(&self, interaction: EntityInteraction) -> Option<&SourceCategory> {
        self.categories
            .iter()
            .find(|category| category_interaction(category) == interaction)
    }

    #[cfg(test)]
    fn category_mut(&mut self, interaction: EntityInteraction) -> Option<&mut SourceCategory> {
        self.categories
            .iter_mut()
            .find(|category| category_interaction(category) == interaction)
    }
}

fn category_interaction(category: &SourceCategory) -> EntityInteraction {
    match category.source_action {
        3 => EntityInteraction::Item,
        4 => EntityInteraction::Dig,
        5 => EntityInteraction::Gather,
        _ => EntityInteraction::Unspecified,
    }
}

fn validate_peeling_source(source: &PeelingSourceFile, items: &ItemCatalogue) -> Result<()> {
    if source.schema_version != 1
        || source.summary.table_count != SELECTED_PEEL_TABLES
        || source.summary.entry_count != SELECTED_PEEL_ROWS
        || source.category.tables.len() != SELECTED_PEEL_TABLES
        || source.category.id != "peel"
        || source.category.interaction != "Item"
        || source.category.source_action != 3
        || source.category.entity_state != "Gather"
        || source.category.skill_id != "生活/剥取"
        || source.category.skill_display_name != "剥取"
        || source.category.server_command != "剥取"
        || source.category.ready_seconds != 5
        || source.category.source.sha256 != SELECTED_PEEL_SHA256
    {
        bail!("peeling catalogue no longer matches the selected Windows source");
    }

    let mut table_names = HashSet::new();
    let mut row_count = 0;
    for table in &source.category.tables {
        if table.name.is_empty() || !table_names.insert(table.name.clone()) {
            bail!("duplicate or empty peeling table '{}'", table.name);
        }
        let levels = table
            .entries
            .iter()
            .filter(|entry| entry.is_level)
            .collect::<Vec<_>>();
        if levels.len() != 1
            || levels[0].value != u16::from(table.required_level)
            || table.required_level > 10
        {
            bail!("peeling table '{}' has an invalid level row", table.name);
        }
        let mut entry_names = HashSet::new();
        for entry in &table.entries {
            row_count += 1;
            if entry.name.is_empty()
                || entry.source_line == 0
                || entry.value > 10_000
                || !entry_names.insert(entry.name.clone())
            {
                bail!("peeling table '{}' has an invalid ordered row", table.name);
            }
            if !entry.is_level && items.definition(&entry.name).is_none() {
                bail!(
                    "peeling reward '{}/{}' is absent from the item catalogue",
                    table.name,
                    entry.name
                );
            }
        }
        if table.entries.iter().all(|entry| entry.is_level) {
            bail!("peeling table '{}' contains no reward", table.name);
        }
    }
    if table_names.len() != SELECTED_PEEL_TABLES || row_count != SELECTED_PEEL_ROWS {
        bail!("peeling catalogue selected row totals changed");
    }
    Ok(())
}

fn validate_source(source: &SourceFile, items: &ItemCatalogue) -> Result<()> {
    if source.schema_version != 1 {
        bail!(
            "unsupported gathering catalogue schema {}",
            source.schema_version
        );
    }
    if source.summary.category_count != 2
        || source.categories.len() != 2
        || source.summary.table_count != SELECTED_RESOURCE_TABLES
        || source.summary.resource_template_count != SELECTED_RESOURCE_TABLES
        || source.summary.resource_spawn_count != SELECTED_RESOURCE_SPAWNS
        || source.summary.entry_count != SELECTED_RESOURCE_ROWS
    {
        bail!("gathering catalogue no longer matches the selected Windows population");
    }

    let mut table_names = HashSet::new();
    let mut row_count = 0;
    for category in &source.categories {
        let (expected_id, expected_interaction, expected_state, expected_sha) =
            match category.source_action {
                4 => ("dig", "Dig", "Dig", SELECTED_DIG_SHA256),
                5 => ("gather", "Gather", "Gather", SELECTED_GATHER_SHA256),
                value => bail!("unsupported gathering source action {value}"),
            };
        if category.id != expected_id
            || category.interaction != expected_interaction
            || category.entity_state != expected_state
            || category.source.sha256 != expected_sha
            || category.ready_seconds != 5
            || category.skill_id.is_empty()
            || category.skill_display_name.is_empty()
            || category.server_command.is_empty()
        {
            bail!(
                "gathering category '{}' failed provenance validation",
                category.id
            );
        }
        for table in &category.tables {
            if table.name.is_empty() || !table_names.insert(table.name.clone()) {
                bail!("duplicate or empty gathering table '{}'", table.name);
            }
            let levels = table
                .entries
                .iter()
                .filter(|entry| entry.is_level)
                .collect::<Vec<_>>();
            if levels.len() > 1
                || levels
                    .first()
                    .is_some_and(|entry| entry.value != u16::from(table.required_level))
            {
                bail!("gathering table '{}' has an invalid level row", table.name);
            }
            if table.required_level > 10 {
                bail!("gathering table '{}' has an invalid level", table.name);
            }
            let mut entry_names = HashSet::new();
            for entry in &table.entries {
                row_count += 1;
                if entry.name.is_empty()
                    || entry.source_line == 0
                    || entry.value > 10_000
                    || !entry_names.insert(entry.name.clone())
                {
                    bail!(
                        "gathering table '{}' has an invalid ordered row",
                        table.name
                    );
                }
                if !entry.is_level && items.definition(&entry.name).is_none() {
                    bail!(
                        "gathering reward '{}/{}' is absent from the item catalogue",
                        table.name,
                        entry.name
                    );
                }
                if !entry.is_level
                    && items
                        .definition(&entry.name)
                        .is_some_and(|definition| definition.kind.source_id < 10)
                {
                    bail!(
                        "gathering reward '{}/{}' is not a source material/object item",
                        table.name,
                        entry.name
                    );
                }
            }
            if table.entries.iter().all(|entry| entry.is_level) {
                bail!("gathering table '{}' contains no reward", table.name);
            }
        }
    }
    if table_names.len() != SELECTED_RESOURCE_TABLES || row_count != SELECTED_RESOURCE_ROWS {
        bail!("gathering catalogue selected row totals changed");
    }
    Ok(())
}

fn append_v3_tables(
    categories: &mut [SourceCategory],
    v3_tables: Vec<(String, ResourceTable)>,
    items: &ItemCatalogue,
) -> Result<()> {
    let mut existing: HashSet<String> = categories
        .iter()
        .flat_map(|c| c.tables.iter().map(|t| t.name.clone()))
        .collect();
    for (category_id, table) in v3_tables {
        if table.name.is_empty() || !existing.insert(table.name.clone()) {
            bail!("duplicate or empty v3 gathering table '{}'", table.name);
        }
        if table.required_level > 10 {
            bail!("v3 gathering table '{}' has invalid level", table.name);
        }
        let mut entry_names = HashSet::new();
        for entry in &table.entries {
            if entry.name.is_empty()
                || entry.value > 10_000
                || !entry_names.insert(entry.name.clone())
            {
                bail!("v3 gathering table '{}' has invalid entry", table.name);
            }
            if !entry.is_level {
                let Some(def) = items.definition(&entry.name) else {
                    bail!(
                        "v3 gathering reward '{}/{}' is absent from item catalogue",
                        table.name,
                        entry.name
                    );
                };
                if def.kind.source_id < 9 {
                    bail!(
                        "v3 gathering reward '{}/{}' is not a material/object item",
                        table.name,
                        entry.name
                    );
                }
            }
        }
        if table.entries.iter().all(|e| e.is_level) {
            bail!("v3 gathering table '{}' has no reward", table.name);
        }
        let Some(cat) = categories.iter_mut().find(|c| c.id == category_id) else {
            bail!("v3 gathering table '{}' names unknown category '{}'", table.name, category_id);
        };
        cat.tables.push(table);
    }
    Ok(())
}

/// The exact `GetQuality(1, Level * 2 + 1, 10)` roll of `SendSpcExploreItem`
/// and peeling (GameMain.cpp:15914-15916, 16038-16040), returning the score
/// (0 when no tier hits). `InitItemData` clears class/quality only for
/// `m_Kind >= ITEM_FOOD` (KsItem.cpp:247-251), so materials keep it; see
/// `apply_source_quality`.
pub(crate) fn source_quality_roll<R: Rng>(required_level: u8, rng: &mut R) -> i32 {
    let minimum = 1_i32;
    let maximum = (i32::from(required_level) * 2 + 1).min(20);
    for quality in (minimum..=maximum).rev() {
        let upper = 10_i32.saturating_mul(1_i32 << (quality - minimum));
        if rng.gen_range(1..=upper) == 1 {
            return quality;
        }
    }
    0
}

#[derive(Debug, PartialEq, Eq)]
struct GatheredQuality {
    class: i32,
    quality: i32,
    wear_max: i32,
}

fn gathered_quality(kind: u8, score: i32, durability_max: i32) -> GatheredQuality {
    let score = if kind >= 11 { 0 } else { score };
    let class = score / 5;
    let quality = crate::items::produced_quality(kind, score % 5);
    let score = class * 5 + quality;
    GatheredQuality {
        class,
        quality,
        wear_max: durability_max.saturating_add(score.saturating_mul(durability_max) / 10),
    }
}

/// `m_Class = Q / 5; m_Quality = Q % 5; LoadItemData; m_Wear = m_WearMax`
/// for one gathered item. Group material qualities before computing wear.
/// Kinds from food on keep class/quality 0.
pub(crate) fn apply_source_quality(
    item: &mut xlqy3_shared::models::ItemSlot,
    score: i32,
    durability_max: i32,
) {
    let result = gathered_quality(item.kind, score, durability_max);
    item.item_class = result.class;
    item.quality = result.quality;
    item.wear_max = result.wear_max;
    item.wear = item.wear_max;
}

/// Gathering uses the selected server's `100 * (level + 1)^2` proficiency
/// cap, which intentionally differs from crafting's 50-point multiplier.
pub(crate) fn add_source_live_exp(skill: &mut SkillEntry, amount: i32) {
    if skill.level >= 10 {
        return;
    }
    let next = i32::from(skill.level) + 1;
    let maximum = 100 * next * next;
    if skill.exp < maximum {
        skill.exp = skill.exp.saturating_add(amount).min(maximum);
    }
}

/// Client `GetDistance` truncates `sqrt(dx² + 4dy²)` before comparing to 100.
pub(crate) fn source_client_resource_in_range(
    player_x: u16,
    player_y: u16,
    target_x: u16,
    target_y: u16,
) -> bool {
    let dx = i64::from(target_x) - i64::from(player_x);
    let dy = i64::from(target_y) - i64::from(player_y);
    dx * dx + 4 * dy * dy < 101 * 101
}

#[cfg(test)]
mod tests;
