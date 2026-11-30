//! Data lint over the original catalogue. The formula only validates; it
//! never generates templates (user decision 2026-11-16).
//!
//! Along an upgradable line every upgrade step raises the required level by
//! exactly ten, and no base stat decreases except the declared exceptions,
//! which must each still occur.
use super::catalogue::EquipmentLine;
use super::declaration::LintExceptionDecl;
use crate::items::{ItemCatalogue, ItemStats};
use anyhow::{anyhow, ensure, Result};
use std::collections::HashSet;

pub(super) const STATS: [(&str, fn(&ItemStats) -> i32); 10] = [
    ("attack0", |s| s.attack[0]),
    ("attack1", |s| s.attack[1]),
    ("defend0", |s| s.defend[0]),
    ("defend1", |s| s.defend[1]),
    ("accuracy", |s| s.accuracy),
    ("dodge", |s| s.dodge),
    ("life", |s| s.life),
    ("thew", |s| s.thew),
    ("mana", |s| s.mana),
    ("durability_max", |s| s.durability_max),
];

pub(super) fn check(
    lines: &[EquipmentLine],
    items: &ItemCatalogue,
    max_target_tier: u8,
    exceptions: &[LintExceptionDecl],
) -> Result<()> {
    let mut declared: HashSet<&LintExceptionDecl> = exceptions.iter().collect();
    ensure!(
        declared.len() == exceptions.len(),
        "duplicate equipment lint exception"
    );
    for line in lines.iter().filter(|line| line.upgradable) {
        for pair in line.members.windows(2) {
            let definition = |name: &str| {
                items
                    .definition(name)
                    .ok_or_else(|| anyhow!("lint: unknown item {name}"))
            };
            let (from, to) = (definition(&pair[0].name)?, definition(&pair[1].name)?);
            if pair[1].tier <= max_target_tier {
                ensure!(
                    to.requirements.level == from.requirements.level + 10,
                    "lint: {} → {} does not raise the required level by ten",
                    from.name,
                    to.name
                );
            }
            for (stat, value) in STATS {
                if value(&to.stats) < value(&from.stats) {
                    let key = LintExceptionDecl {
                        from: from.name.clone(),
                        to: to.name.clone(),
                        stat: stat.to_string(),
                    };
                    ensure!(
                        declared.remove(&key),
                        "lint: {stat} decreases from {} to {} on {}",
                        from.name,
                        to.name,
                        line.id
                    );
                }
            }
        }
    }
    ensure!(
        declared.is_empty(),
        "lint exceptions no longer occur: {declared:?}"
    );
    Ok(())
}
