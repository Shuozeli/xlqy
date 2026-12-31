//! `data/items/equipment_refine.json`: the versioned 洗练 declaration.
//!
//! Format/version, every field, every tier, stat and value range are
//! validated fail-closed at startup into [`RefineRules`]. The declaration is
//! storage/config only; clients see 洗练 lines over FlatBuffers.
use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use xlqy3_shared::equipment_progression::{RefineStat, RefineTier};

use crate::items::ItemCatalogue;

#[cfg(test)]
pub(crate) const PATH: &str = "items/equipment_refine.json";
const FORMAT: &str = "xlqy-equipment-refine";
const SCHEMA_VERSION: u32 = 1;
/// A lock mask is one byte.
const MAX_LINES: u8 = 8;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Declaration {
    pub(crate) format: String,
    pub(crate) schema_version: u32,
    #[allow(dead_code)] // provenance for reviewers
    pub(crate) provenance: String,
    pub(crate) stone: String,
    pub(crate) roll_cost: u16,
    pub(crate) lock_cost: u16,
    pub(crate) line_slots: Vec<DeclaredSlots>,
    pub(crate) tiers: Vec<DeclaredTier>,
    pub(crate) pity: DeclaredPity,
    pub(crate) broadcast_tier: String,
    pub(crate) stats: Vec<DeclaredStat>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeclaredSlots {
    pub(crate) item_class: i32,
    pub(crate) lines: u8,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeclaredTier {
    pub(crate) tier: String,
    pub(crate) weight: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeclaredPity {
    pub(crate) purple_after: u32,
    pub(crate) gold_after: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeclaredStat {
    pub(crate) stat: String,
    pub(crate) values: HashMap<String, [i32; 2]>,
}

/// Typed, validated 洗练 rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RefineRules {
    pub(crate) stone: String,
    pub(crate) roll_cost: u16,
    pub(crate) lock_cost: u16,
    /// Lines per source item class (classes without an entry have none).
    pub(crate) line_slots: Vec<(i32, u8)>,
    /// Weights in ascending tier order (白, 蓝, 紫, 金).
    pub(crate) tier_weights: [(RefineTier, u32); 4],
    pub(crate) purple_after: u32,
    pub(crate) gold_after: u32,
    pub(crate) broadcast_tier: RefineTier,
    /// `(stat, [(min, max); 4 tiers])` in declaration order.
    pub(crate) stats: Vec<(RefineStat, [(i32, i32); 4])>,
}

/// No lines for any class: 洗练 is unavailable until the declaration loads.
impl Default for RefineRules {
    fn default() -> Self {
        Self {
            stone: String::new(),
            roll_cost: 1,
            lock_cost: 1,
            line_slots: Vec::new(),
            tier_weights: RefineTier::ALL.map(|tier| (tier, 25)),
            purple_after: u32::MAX,
            gold_after: u32::MAX,
            broadcast_tier: RefineTier::Gold,
            stats: Vec::new(),
        }
    }
}

impl RefineRules {
    pub(crate) fn load(data_root: &Path, items: &ItemCatalogue) -> Result<Self> {
        let path = data_root.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| xlqy3_shared::tr!("read 洗练 declaration {}", path.display()))?;
        let declaration = crate::world_tables_fbs::equipment::decode_equipment_refine(&raw)
            .with_context(|| xlqy3_shared::tr!("decode 洗练 declaration {}", path.display()))?;
        build(declaration, items)
    }

    pub(crate) fn slots_for(&self, item_class: i32) -> u8 {
        self.line_slots
            .iter()
            .find(|(class, _)| *class == item_class)
            .map_or(0, |(_, lines)| *lines)
    }
}

fn tier(key: &str) -> Result<RefineTier> {
    RefineTier::from_key(key).with_context(|| xlqy3_shared::tr!(fmt "unknown 洗练 tier '{key}'"))
}

fn build(declaration: Declaration, items: &ItemCatalogue) -> Result<RefineRules> {
    ensure!(
        declaration.format == FORMAT,
        "洗练 declaration format '{}' is not '{FORMAT}'",
        declaration.format
    );
    ensure!(
        declaration.schema_version == SCHEMA_VERSION,
        "unsupported 洗练 declaration version {}",
        declaration.schema_version
    );
    let stone = items
        .definition(&declaration.stone)
        .with_context(|| xlqy3_shared::tr!("洗练 stone '{}' is not an item", declaration.stone))?;
    ensure!(
        stone.behavior.stack.enabled,
        "洗练 stone '{}' must stack",
        declaration.stone
    );
    ensure!(
        declaration.roll_cost > 0 && declaration.lock_cost > 0,
        "洗练 costs must be positive"
    );

    let mut classes = HashSet::new();
    let mut line_slots = Vec::new();
    for slots in &declaration.line_slots {
        ensure!(
            (0..=4).contains(&slots.item_class) && classes.insert(slots.item_class),
            "洗练 line slots name an invalid or repeated class {}",
            slots.item_class
        );
        ensure!(
            (1..=MAX_LINES).contains(&slots.lines),
            "洗练 class {} declares {} lines",
            slots.item_class,
            slots.lines
        );
        line_slots.push((slots.item_class, slots.lines));
    }
    ensure!(!line_slots.is_empty(), "洗练 declares no line slots");

    ensure!(
        declaration.tiers.len() == RefineTier::ALL.len(),
        "洗练 must declare exactly the four tiers"
    );
    let mut tier_weights = [(RefineTier::White, 0_u32); 4];
    for (index, declared) in declaration.tiers.iter().enumerate() {
        let tier = tier(&declared.tier)?;
        ensure!(
            tier == RefineTier::ALL[index],
            "洗练 tiers must be listed white, blue, purple, gold"
        );
        ensure!(declared.weight > 0, "洗练 tier {} has no weight", declared.tier);
        tier_weights[index] = (tier, declared.weight);
    }
    ensure!(
        tier_weights.iter().map(|(_, weight)| weight).sum::<u32>() == 100,
        "洗练 tier weights must sum to 100"
    );
    let pity = &declaration.pity;
    ensure!(
        pity.purple_after > 0 && pity.purple_after < pity.gold_after,
        "洗练 pity must satisfy 0 < purple_after < gold_after"
    );
    let broadcast_tier = tier(&declaration.broadcast_tier)?;

    ensure!(!declaration.stats.is_empty(), "洗练 declares no stats");
    let mut seen = HashSet::new();
    let mut stats = Vec::with_capacity(declaration.stats.len());
    for declared in &declaration.stats {
        let stat = RefineStat::from_key(&declared.stat)
            .with_context(|| xlqy3_shared::tr!("unknown 洗练 stat '{}'", declared.stat))?;
        ensure!(seen.insert(stat), "洗练 stat '{}' is repeated", declared.stat);
        ensure!(
            declared.values.len() == RefineTier::ALL.len(),
            "洗练 stat '{}' must give one range per tier",
            declared.stat
        );
        let mut ranges = [(0, 0); 4];
        let mut previous = (0, 0);
        for (index, tier) in RefineTier::ALL.into_iter().enumerate() {
            let Some([min, max]) = declared.values.get(tier.key()).copied() else {
                bail!("洗练 stat '{}' lacks tier {}", declared.stat, tier.key());
            };
            ensure!(
                0 < min && min <= max && min >= previous.0 && max >= previous.1,
                "洗练 stat '{}' tier {} range [{min}, {max}] is invalid or below the tier under it",
                declared.stat,
                tier.key()
            );
            ranges[index] = (min, max);
            previous = (min, max);
        }
        stats.push((stat, ranges));
    }

    Ok(RefineRules {
        stone: declaration.stone,
        roll_cost: declaration.roll_cost,
        lock_cost: declaration.lock_cost,
        line_slots,
        tier_weights,
        purple_after: pity.purple_after,
        gold_after: pity.gold_after,
        broadcast_tier,
        stats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
    }

    fn items() -> &'static ItemCatalogue {
        static ITEMS: std::sync::OnceLock<ItemCatalogue> = std::sync::OnceLock::new();
        ITEMS.get_or_init(|| ItemCatalogue::load(&data()).expect("items"))
    }

    fn declared() -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(data().join(PATH)).unwrap()).unwrap()
    }

    fn build_value(value: serde_json::Value) -> Result<RefineRules> {
        build(serde_json::from_value(value)?, items())
    }

    #[test]
    fn production_declaration_loads_with_the_decided_rules() {
        // Arrange
        let root = data();

        // Act
        let rules = RefineRules::load(&root, items()).expect("rules");

        // Assert
        assert_eq!(rules.stone, "洗练石");
        assert_eq!((rules.slots_for(3), rules.slots_for(4), rules.slots_for(2)), (2, 3, 0));
        assert_eq!(rules.tier_weights.map(|(_, weight)| weight), [60, 28, 10, 2]);
        assert_eq!((rules.purple_after, rules.gold_after), (20, 100));
        assert_eq!(rules.broadcast_tier, RefineTier::Gold);
        assert_eq!(rules.stats.len(), RefineStat::ALL.len());
    }

    #[test]
    fn unknown_version_fails_closed() {
        // Arrange
        let mut value = declared();
        value["schema_version"] = serde_json::json!(2);

        // Act
        let result = build_value(value);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn weights_that_do_not_sum_to_one_hundred_fail_closed() {
        // Arrange
        let mut value = declared();
        value["tiers"][0]["weight"] = serde_json::json!(61);

        // Act
        let result = build_value(value);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn unknown_stat_fails_closed() {
        // Arrange
        let mut value = declared();
        value["stats"][0]["stat"] = serde_json::json!("moon_attack");

        // Act
        let result = build_value(value);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn a_tier_range_below_the_tier_under_it_fails_closed() {
        // Arrange
        let mut value = declared();
        value["stats"][0]["values"]["gold"] = serde_json::json!([1, 2]);

        // Act
        let result = build_value(value);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn unknown_field_fails_closed() {
        // Arrange
        let mut value = declared();
        value["bonus"] = serde_json::json!(true);

        // Act
        let result = build_value(value);

        // Assert
        assert!(result.is_err());
    }
}
