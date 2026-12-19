//! What the remake changes in the original 强化 table and in the price of
//! 装备升级: one declaration, `data/items/enhancement_changes.json`.
//!
//! `data/items/crafting.json` stays an exact copy of `强化.txt`. The 元神
//! divisor, the star a failure cannot fall below, 每日必成 and what an upgrade
//! charges are declared in this file and nowhere else in code. It is read once
//! at startup and validated fail-closed. Clients get the resulting table over
//! FlatBuffers (`S2cEquipmentUpgradePreview.enhance`).
use std::path::Path;

use anyhow::{ensure, Context, Result};
use serde::Deserialize;

use super::SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP;

pub(super) const PATH: &str = "items/enhancement_changes.json";
const FORMAT: &str = "xlqy-enhancement-changes";
const SCHEMA_VERSION: u32 = 1;
/// A larger divisor is a typing mistake, not a balance decision.
const MAX_DIVISOR: i32 = 100;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Declaration {
    format: String,
    schema_version: u32,
    #[allow(dead_code)] // provenance for reviewers
    provenance: String,
    numen_price: NumenPrice,
    no_setback_star: NoSetbackStar,
    daily_sure_success: DailySureSuccess,
    upgrade_charge: UpgradeCharge,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NumenPrice {
    divide_by: i32,
    reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoSetbackStar {
    value: u8,
    reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DailySureSuccess {
    below_star: u8,
    reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UpgradeCharge {
    refinement_gap: bool,
    enhancement_gap: bool,
    reason: String,
}

/// The validated values. The default changes nothing in the original.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EnhancementChanges {
    /// 元神 of one attempt = original price / this, rounded up.
    pub(crate) numen_divisor: i32,
    /// A failure never leaves a piece below this star (or its own, if lower).
    pub(crate) no_setback_star: u8,
    /// 每日必成 counts for pieces below this star; 0 = off.
    pub(crate) sure_below_star: u8,
    /// 装备升级 charges the 炼化 price gap between the two templates.
    pub(crate) charge_refinement_gap: bool,
    /// 装备升级 charges the 强化 price gap between the two templates.
    pub(crate) charge_enhancement_gap: bool,
}

impl Default for EnhancementChanges {
    fn default() -> Self {
        Self {
            numen_divisor: 1,
            no_setback_star: 0,
            sure_below_star: 0,
            charge_refinement_gap: true,
            charge_enhancement_gap: true,
        }
    }
}

impl EnhancementChanges {
    pub(super) fn load(data_root: &Path) -> Result<Self> {
        let path = data_root.join(PATH);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read enhancement changes {}", path.display()))?;
        Self::parse(&raw)
            .with_context(|| format!("validate enhancement changes {}", path.display()))
    }

    pub(super) fn parse(raw: &[u8]) -> Result<Self> {
        let declared: Declaration = super::from_declaration(raw)?;
        ensure!(
            declared.format == FORMAT && declared.schema_version == SCHEMA_VERSION,
            "unsupported enhancement changes {} v{}",
            declared.format,
            declared.schema_version
        );
        for (name, reason) in [
            ("numen_price", &declared.numen_price.reason),
            ("no_setback_star", &declared.no_setback_star.reason),
            ("daily_sure_success", &declared.daily_sure_success.reason),
            ("upgrade_charge", &declared.upgrade_charge.reason),
        ] {
            ensure!(!reason.trim().is_empty(), "{name} gives no reason");
        }
        let divide_by = declared.numen_price.divide_by;
        ensure!(
            (1..=MAX_DIVISOR).contains(&divide_by),
            "numen_price.divide_by {divide_by} is outside 1..={MAX_DIVISOR}"
        );
        for (name, star) in [
            ("no_setback_star", declared.no_setback_star.value),
            (
                "daily_sure_success.below_star",
                declared.daily_sure_success.below_star,
            ),
        ] {
            ensure!(
                star <= SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP,
                "{name} {star} is above the {SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP}-star cap"
            );
        }
        Ok(Self {
            numen_divisor: divide_by,
            no_setback_star: declared.no_setback_star.value,
            sure_below_star: declared.daily_sure_success.below_star,
            charge_refinement_gap: declared.upgrade_charge.refinement_gap,
            charge_enhancement_gap: declared.upgrade_charge.enhancement_gap,
        })
    }

    /// Stars a failed attempt at `star` really costs, before 强化灵符.
    pub(crate) fn failure_regress(&self, star: u8, original: u8) -> u8 {
        let floor = star.min(self.no_setback_star);
        star - star.saturating_sub(original).max(floor)
    }

    /// Whether the player's next 强化 of a piece at `star` is 每日必成.
    pub(crate) fn sure_success(&self, sure_day: i32, today: i32, star: u8) -> bool {
        star < self.sure_below_star && sure_day != today
    }

    /// The system line shown when 神兵工坊 opens and today's is still unused.
    pub(crate) fn sure_available_line(&self, sure_day: i32, today: i32) -> Option<String> {
        let below = self.sure_below_star;
        self.sure_success(sure_day, today, 0).then(|| {
            xlqy3_shared::tr!(fmt "每日必成：今天第一次强化+{below}以下的装备、坐骑或宠物，必定成功，不消耗幸运符和保护。")
        })
    }

    /// The system line shown after the attempt it decided.
    pub(crate) fn sure_used_line() -> &'static str {
        xlqy3_shared::tr!("每日必成已使用，本次强化必定成功；明天0点后再有一次。")
    }
}

#[cfg(test)]
#[path = "enhancement_changes_tests.rs"]
mod tests;
