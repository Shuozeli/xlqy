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

/// Mutable process-global projection of `m_DigItem`, `m_GetItem`, and `m_PeelItem`.
#[derive(Debug, Clone, Default)]
pub struct SourceGatheringCatalogue {
    categories: Vec<SourceCategory>,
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
        Ok(Self { categories })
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

    /// Test-only: give every reward row of one table the same odds
    /// (10000 always rewards the first row, 0 never rewards).
    #[cfg(test)]
    pub(crate) fn set_reward_odds_for_test(
        &mut self,
        interaction: EntityInteraction,
        resource_name: &str,
        value: u16,
    ) {
        let table = self
            .category_mut(interaction)
            .and_then(|category| {
                category
                    .tables
                    .iter_mut()
                    .find(|table| table.name == resource_name)
            })
            .expect("test resource table");
        for entry in table.entries.iter_mut().filter(|entry| !entry.is_level) {
            entry.value = value;
        }
    }

    /// Mirror the ordered `GmRandom(1,10000)` walk and successful-key rotation.
    pub(crate) fn roll<R: Rng>(
        &mut self,
        interaction: EntityInteraction,
        resource_name: &str,
        rng: &mut R,
    ) -> Option<ResourceReward> {
        let category = self.category_mut(interaction)?;
        let table = category
            .tables
            .iter_mut()
            .find(|table| table.name == resource_name)?;
        let mut reward_index = None;
        for (index, entry) in table.entries.iter().enumerate() {
            let roll = rng.gen_range(1_u16..=10_000);
            if roll > entry.value || entry.is_level {
                continue;
            }
            reward_index = Some(index);
            break;
        }
        let index = reward_index?;
        let entry = table.entries.remove(index);
        let item_name = entry.name.clone();
        table.entries.push(entry);
        Some(ResourceReward {
            item_name,
            required_level: table.required_level,
        })
    }

    fn category(&self, interaction: EntityInteraction) -> Option<&SourceCategory> {
        self.categories
            .iter()
            .find(|category| category_interaction(category) == interaction)
    }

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
mod tests {
    use std::path::PathBuf;

    use rand::rngs::mock::StepRng;

    use super::*;

    fn source_data() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
    }

    #[test]
    fn level_zero_node_rolls_quality_one_about_one_time_in_ten() {
        // Arrange: GetQuality(1, 1, 10) is one GmRandom(1, 10) == 1 draw.
        use rand::SeedableRng;
        let mut rng = rand::rngs::SmallRng::seed_from_u64(7);

        // Act
        let scores = (0..10_000)
            .map(|_| source_quality_roll(0, &mut rng))
            .collect::<Vec<_>>();

        // Assert
        let ones = scores.iter().filter(|score| **score == 1).count();
        assert!(scores.iter().all(|score| *score <= 1));
        assert!((800..=1_200).contains(&ones), "{ones}");
    }

    #[test]
    fn gathered_material_keeps_its_rolled_class_and_quality() {
        // Arrange: score 7 is class 1, quality 2 for a kind-10 material.
        let mut material = xlqy3_shared::models::ItemSlot {
            kind: 10,
            ..Default::default()
        };

        // Act
        for score in [6, 7, 8] {
            assert_eq!(
                gathered_quality(material.kind, score, 10),
                GatheredQuality { class: 1, quality: 2, wear_max: 17 },
            );
        }
        apply_source_quality(&mut material, 7, 10);

        // Assert
        assert_eq!((material.item_class, material.quality), (1, 2));
        assert_eq!((material.wear_max, material.wear), (17, 17));
    }

    #[test]
    fn gathered_food_drops_its_rolled_quality() {
        // Arrange: InitItemData clears class/quality for kind >= ITEM_FOOD.
        let mut food = xlqy3_shared::models::ItemSlot {
            kind: 11,
            ..Default::default()
        };

        // Act
        apply_source_quality(&mut food, 7, 10);

        // Assert
        assert_eq!((food.item_class, food.quality, food.wear_max), (0, 0, 10));
    }

    #[test]
    fn selected_catalogue_loads_all_resource_tables_and_rewards() {
        let data = source_data();
        let items = ItemCatalogue::load(&data).expect("source items");
        let catalogue =
            SourceGatheringCatalogue::load(&data, &items).expect("source gathering tables");
        assert_eq!(
            catalogue.len(),
            SELECTED_RESOURCE_TABLES + SELECTED_PEEL_TABLES + V3_RESOURCE_TABLES + V3_PEEL_TABLES
        );
        let ore = catalogue
            .rule(EntityInteraction::Dig, "初级矿藏")
            .expect("starter ore");
        assert_eq!(ore.interaction, EntityInteraction::Dig);
        assert_eq!(ore.source_action, 4);
        assert_eq!(ore.skill_id, "生活/挖矿");
        assert_eq!(ore.skill_display_name, "采矿");
        assert_eq!(ore.server_command, "挖矿");
        assert_eq!(ore.ready_seconds, 5);

        let herbs = catalogue
            .rule(EntityInteraction::Gather, "初级药草")
            .expect("starter herbs");
        assert_eq!(herbs.interaction, EntityInteraction::Gather);
        assert_eq!(herbs.source_action, 5);
        assert_eq!(herbs.skill_id, "生活/采集");
        assert_eq!(herbs.skill_display_name, "摘取");
        assert_eq!(herbs.server_command, "采集");
        assert_eq!(herbs.ready_seconds, 5);

        let peel = catalogue
            .rule(EntityInteraction::Item, "雪貂")
            .expect("snow-marten peeling");
        assert_eq!(peel.interaction, EntityInteraction::Item);
        assert_eq!(peel.source_action, 3);
        assert_eq!(peel.skill_id, "生活/剥取");
        assert_eq!(peel.skill_display_name, "剥取");
        assert_eq!(peel.server_command, "剥取");
        assert_eq!(peel.ready_seconds, 5);

        // Assert
        assert_eq!(catalogue.resource_names(EntityInteraction::Dig).len(), 20);
        assert_eq!(
            catalogue.resource_names(EntityInteraction::Gather).len(),
            26
        );
        assert_eq!(catalogue.resource_names(EntityInteraction::Item).len(), 47);
        for (inter, node, reward) in [
            (EntityInteraction::Dig, "八级矿藏", "玄天陨铁"),
            (EntityInteraction::Dig, "八级灵石", "太初灵石"),
            (EntityInteraction::Gather, "八级药草", "九叶还魂草"),
            (EntityInteraction::Gather, "八级神木", "建木神枝"),
            (EntityInteraction::Gather, "八级灵泉", "瑶池仙露"),
            (EntityInteraction::Item, "灵境雪麟", "太古兽皮"),
            (EntityInteraction::Item, "太古玄龟", "神兽灵筋"),
        ] {
            let rule = catalogue.rule(inter, node).expect(node);
            assert_eq!(rule.required_level, 8, "{node}");
            assert!(catalogue.may_yield(inter, node, reward), "{node} -> {reward}");
        }
    }

    #[test]
    fn ordered_roll_consumes_level_row_and_rotates_success_to_tail() {
        let mut catalogue = SourceGatheringCatalogue {
            categories: vec![SourceCategory {
                id: "dig".into(),
                interaction: "Dig".into(),
                source_action: 4,
                entity_state: "Dig".into(),
                skill_id: "生活/挖矿".into(),
                skill_display_name: "采矿".into(),
                server_command: "挖矿".into(),
                ready_seconds: 5,
                source: SourceContract {
                    sha256: SELECTED_DIG_SHA256.into(),
                },
                tables: vec![ResourceTable {
                    name: "测试矿藏".into(),
                    required_level: 0,
                    entries: vec![
                        ResourceEntry {
                            name: "等级".into(),
                            value: 10_000,
                            is_level: true,
                            source_line: 1,
                        },
                        ResourceEntry {
                            name: "铁矿石".into(),
                            value: 10_000,
                            is_level: false,
                            source_line: 2,
                        },
                        ResourceEntry {
                            name: "孔雀石".into(),
                            value: 10_000,
                            is_level: false,
                            source_line: 3,
                        },
                    ],
                }],
            }],
        };
        let mut rng = StepRng::new(0, 0);
        let first = catalogue
            .roll(EntityInteraction::Dig, "测试矿藏", &mut rng)
            .expect("first reward");
        let second = catalogue
            .roll(EntityInteraction::Dig, "测试矿藏", &mut rng)
            .expect("rotated reward");
        assert_eq!(first.item_name, "铁矿石");
        assert_eq!(second.item_name, "孔雀石");
    }

    #[test]
    fn source_client_range_uses_truncated_anisotropic_distance() {
        assert!(source_client_resource_in_range(1_000, 1_000, 1_100, 1_000));
        assert!(source_client_resource_in_range(1_000, 1_000, 1_000, 1_050));
        assert!(!source_client_resource_in_range(1_000, 1_000, 1_000, 1_051));
        assert!(!source_client_resource_in_range(1_000, 1_000, 1_101, 1_000));
    }

    #[test]
    fn gathering_proficiency_stops_at_the_selected_source_cap() {
        let mut skill = SkillEntry {
            skill_id: "生活/采集".into(),
            name: "摘取".into(),
            level: 1,
            exp: 399,
            cooldown_ticks: 0,
        };
        add_source_live_exp(&mut skill, 50);
        assert_eq!(skill.exp, 400);

        skill.level = 10;
        skill.exp = 9_999;
        add_source_live_exp(&mut skill, 50);
        assert_eq!(skill.exp, 9_999);
    }
}
