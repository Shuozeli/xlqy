//! Default F1–F10 skill bar for newly created characters
//! (docs/default-quick-bar.md).
//!
//! The selected Windows client starts every character with an empty
//! `m_QuickSkill` bar. This remake pre-fills it once, at character creation,
//! from the versioned declaration `data/skills/default_quick_bar.json`. The
//! declaration is validated fail-closed against the skill catalogue at
//! startup, converted into typed slots and never served: clients receive the
//! resulting bar inside the ordinary FlatBuffers player state. Existing
//! characters are never touched (no backfill).
use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use xlqy3_shared::models::{PlayerState, Profession, QUICK_SKILL_SLOTS};

use crate::skills::{source_skill_function, SkillCatalogue};

#[cfg(test)]
pub(crate) const PATH: &str = "skills/default_quick_bar.json";
const FORMAT: &str = "xlqy-default-quick-bar";
const SCHEMA_VERSION: u32 = 1;
/// Skills every profession may place (`生活/捕捉` 捕捉宠物). Other 生活 skills
/// are life operations and are rejected as non-placeable below.
const SHARED_PROFESSION: &str = "生活";
const PLAYABLE: [(Profession, &str); 3] = [
    (Profession::Buddhist, "释家"),
    (Profession::Taoist, "道家"),
    (Profession::Scholar, "儒家"),
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Declaration {
    pub(crate) format: String,
    pub(crate) schema_version: u32,
    #[allow(dead_code)] // provenance for audits; never interpreted
    pub(crate) provenance: HashMap<String, String>,
    pub(crate) professions: Vec<ProfessionDecl>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProfessionDecl {
    pub(crate) profession: String,
    pub(crate) slots: Vec<SlotDecl>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SlotDecl {
    pub(crate) key: String,
    pub(crate) skill_id: String,
    pub(crate) name: String,
}

/// Typed default bar: one F1–F10 row of skill ids per playable profession.
#[derive(Debug, Clone, Default)]
pub struct DefaultQuickBar {
    by_profession: Vec<(Profession, [String; QUICK_SKILL_SLOTS])>,
}

/// The player level the source `AddPoint` requires to take a skill from rank
/// 0 to rank 1 (`upgrade_skill`): `[Init]` for life/catch skills, otherwise
/// the unlock row. Only test fixtures still train skills by this gate; the
/// starter grant gives every skill at rank 1.
#[cfg(test)]
pub(crate) fn rank_one_required_level(template: &crate::skills::SkillTemplate) -> u8 {
    if matches!(template.func.as_str(), "19" | "20") {
        template.runtime_base.req_level
    } else {
        template.unlock.req_level
    }
}

impl DefaultQuickBar {
    pub(crate) fn load(data_dir: &Path, skills: &SkillCatalogue) -> Result<Self> {
        let path = data_dir.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read default quick bar {}", path.display()))?;
        let declaration = crate::world_tables_fbs::declarations::decode_default_quick_bar(&raw)
            .with_context(|| format!("decode default quick bar {}", path.display()))?;
        Self::from_declaration(declaration, skills)
            .with_context(|| format!("validate default quick bar {}", path.display()))
    }

    fn from_declaration(declaration: Declaration, skills: &SkillCatalogue) -> Result<Self> {
        ensure!(
            declaration.format == FORMAT && declaration.schema_version == SCHEMA_VERSION,
            "unsupported default quick bar declaration {} v{}",
            declaration.format,
            declaration.schema_version
        );
        let mut by_profession: Vec<(Profession, [String; QUICK_SKILL_SLOTS])> = Vec::new();
        for decl in &declaration.professions {
            let Some(&(profession, _)) = PLAYABLE.iter().find(|(_, n)| *n == decl.profession)
            else {
                bail!("unknown profession {}", decl.profession);
            };
            ensure!(
                decl.slots.len() == QUICK_SKILL_SLOTS,
                "{} declares {} slots, expected {QUICK_SKILL_SLOTS}",
                decl.profession,
                decl.slots.len()
            );
            let mut seen = HashSet::new();
            let mut row: [String; QUICK_SKILL_SLOTS] = Default::default();
            for (index, slot) in decl.slots.iter().enumerate() {
                let key = format!("F{}", index + 1);
                ensure!(
                    slot.key == key,
                    "{} slot {} is labelled {}, expected {key}",
                    decl.profession,
                    index,
                    slot.key
                );
                validate_skill(skills, &decl.profession, &key, slot)?;
                ensure!(
                    seen.insert(slot.skill_id.as_str()),
                    "{} places {} twice",
                    decl.profession,
                    slot.skill_id
                );
                row[index] = slot.skill_id.clone();
            }
            ensure!(
                by_profession.iter().all(|(seen, _)| *seen != profession),
                "profession {} is declared twice",
                decl.profession
            );
            by_profession.push((profession, row));
        }
        for (profession, name) in PLAYABLE {
            ensure!(
                by_profession.iter().any(|(seen, _)| *seen == profession),
                "profession {name} has no default quick bar"
            );
        }
        Ok(Self { by_profession })
    }

    pub(crate) fn row(&self, profession: Profession) -> Option<&[String; QUICK_SKILL_SLOTS]> {
        self.by_profession
            .iter()
            .find(|(candidate, _)| *candidate == profession)
            .map(|(_, row)| row)
    }

    /// Fill the empty bar of a character being created. A declared skill the
    /// character does not hold (at any rank) leaves its slot empty. Returns
    /// the number of filled slots. Refuses a bar that already holds anything, so it can never
    /// overwrite a player's own layout.
    pub(crate) fn fill_new_character(
        &self,
        player: &mut PlayerState,
        skills: &SkillCatalogue,
    ) -> Result<usize> {
        ensure!(
            player.quick_skill_ids.iter().all(String::is_empty),
            "default quick bar only fills an empty new-character bar"
        );
        let Some(row) = self.row(player.profession) else {
            bail!("no default quick bar for {:?}", player.profession);
        };
        let mut filled = 0;
        for (slot, skill_id) in row.iter().enumerate() {
            // Since 2026-11-18 a new character holds every profession skill,
            // the not-yet-learnable ones at rank 0. The bar takes them too:
            // a rank-0 skill cannot be cast (no runtime row) and becomes
            // usable from the bar once learned at its source unlock level.
            let held = player
                .skills
                .iter()
                .any(|entry| entry.skill_id == *skill_id);
            if held {
                player.quick_skill_ids[slot] = skill_id.clone();
                filled += 1;
            }
        }
        skills.normalize_player_quick_skills(player)?;
        Ok(filled)
    }
}

fn validate_skill(
    skills: &SkillCatalogue,
    profession: &str,
    key: &str,
    slot: &SlotDecl,
) -> Result<()> {
    let Some(template) = skills.get_by_id(&slot.skill_id) else {
        bail!("{profession} {key}: unknown skill {}", slot.skill_id);
    };
    ensure!(
        template.name == slot.name,
        "{profession} {key}: {} is {}, not {}",
        slot.skill_id,
        template.name,
        slot.name
    );
    ensure!(
        template.profession == profession || template.profession == SHARED_PROFESSION,
        "{profession} {key}: {} belongs to {}",
        slot.skill_id,
        template.profession
    );
    let Some(function) = source_skill_function(template) else {
        bail!(
            "{profession} {key}: {} has no source function",
            slot.skill_id
        );
    };
    if let Some(reason) = function.active_cast_rejection() {
        bail!(
            "{profession} {key}: {} cannot enter the bar ({reason})",
            slot.skill_id
        );
    }
    ensure!(
        template.max_level > 0,
        "{profession} {key}: {} has no usable rank",
        slot.skill_id
    );
    Ok(())
}

#[cfg(test)]
impl DefaultQuickBar {
    pub(crate) fn parse(raw: &str, skills: &SkillCatalogue) -> Result<Self> {
        let declaration: Declaration = serde_json::from_str(raw)?;
        Self::from_declaration(declaration, skills)
    }
}

#[cfg(test)]
mod tests;
