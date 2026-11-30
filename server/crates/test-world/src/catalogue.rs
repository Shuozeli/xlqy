use crate::{EquipmentSlotSeed, ProfessionSeed};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemReference {
    pub allowed_equipment_slots: BTreeSet<EquipmentSlotSeed>,
    pub max_stack: u16,
}

impl ItemReference {
    pub fn equipment(slot: EquipmentSlotSeed) -> Self {
        Self {
            allowed_equipment_slots: BTreeSet::from([slot]),
            max_stack: 1,
        }
    }

    pub fn stackable(max_stack: u16) -> Self {
        Self {
            allowed_equipment_slots: BTreeSet::new(),
            max_stack,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillReference {
    /// `None` represents a source life/ANY skill available to every
    /// profession.
    pub profession: Option<ProfessionSeed>,
    pub max_level: u8,
}

pub trait ReferenceCatalogue {
    fn map_exists(&self, map: &str) -> bool;
    fn position_is_valid(&self, map: &str, x: u16, y: u16) -> bool;
    fn item(&self, item: &str) -> Option<ItemReference>;
    fn skill(&self, skill: &str) -> Option<SkillReference>;
}

/// Deterministic catalogue used by unit tests and small component fixtures.
/// The production-data adapter is added with the storage materializer phase.
#[derive(Debug, Clone, Default)]
pub struct StaticReferenceCatalogue {
    pub maps: BTreeSet<String>,
    pub blocked_positions: BTreeSet<(String, u16, u16)>,
    pub items: BTreeMap<String, ItemReference>,
    pub skills: BTreeMap<String, SkillReference>,
}

impl ReferenceCatalogue for StaticReferenceCatalogue {
    fn map_exists(&self, map: &str) -> bool {
        self.maps.contains(map)
    }

    fn position_is_valid(&self, map: &str, x: u16, y: u16) -> bool {
        self.map_exists(map) && !self.blocked_positions.contains(&(map.to_owned(), x, y))
    }

    fn item(&self, item: &str) -> Option<ItemReference> {
        self.items.get(item).cloned()
    }

    fn skill(&self, skill: &str) -> Option<SkillReference> {
        self.skills.get(skill).copied()
    }
}
