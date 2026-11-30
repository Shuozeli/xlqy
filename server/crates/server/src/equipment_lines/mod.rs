//! Equipment lines and the 欧冶子 one-step upgrade (docs/equipment-system-design.md).
//!
//! A line is one (slot, profession, gender) series with exactly one template
//! per ten-level tier, declared in `data/items/equipment_lines.json` and
//! validated fail-closed at startup. Upgrading swaps the instance to the next
//! tier's template and keeps every instance property.
mod catalogue;
mod declaration;
mod lint;
mod plan;

pub use catalogue::{EquipmentLine, EquipmentLineCatalogue};
pub(crate) use plan::{
    apply_upgrade, craft_item, gem_stack, preview, upgrade_plan, UpgradeContext,
    NOT_UPGRADABLE as NOT_UPGRADABLE_MESSAGE,
};

#[cfg(test)]
mod declaration_tests;
#[cfg(test)]
mod plan_tests;
