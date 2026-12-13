//! Every profession and 生活 skill for a new character (user decision
//! 2026-11-18, restoring the skill part of the removed test starter), and
//! again at every 飞升 stage (user decision 2026-11-20).
//!
//! User decision 2026-11-19: every such skill is granted at rank 1
//! regardless of its rank-one level gate. Later ranks are learned through
//! `upgrade_skill`, which applies the source unlock level, fight-point and
//! 元神 costs. A rank the player already holds is never lowered.
//!
//! Owner decision 2026-12-13: 采矿, 摘取 and 剥取 start at rank 5
//! ([`free_life_skill_rank`]). Existing characters are raised once, at their
//! next login.
//!
//! The grant is free: rank 1 is the one point the source `SpcUpgradeSkill`
//! would spend, but neither `fight_pts` nor any currency is touched.

use anyhow::{bail, Result};
use xlqy3_shared::models::{PlayerState, Profession, SkillEntry};

use crate::skills::{free_life_skill_rank, SkillCatalogue, FREE_GATHERING_RANK};

/// Skill catalogue profession label for `profession`.
fn label(profession: Profession) -> Option<&'static str> {
    match profession {
        Profession::Buddhist => Some("释家"),
        Profession::Scholar => Some("儒家"),
        Profession::Taoist => Some("道家"),
        Profession::None => None,
    }
}

/// Raise every profession and 生活 skill to at least its free rank, adding
/// any missing entry. Returns how many entries were added or raised.
fn grant_free_ranks(
    player: &mut PlayerState,
    skills: &SkillCatalogue,
    profession: Option<&str>,
) -> usize {
    let mut templates = skills
        .by_id
        .values()
        .filter(|t| Some(t.profession.as_str()) == profession || t.profession == "生活")
        .filter(|t| t.max_level > 0)
        .collect::<Vec<_>>();
    templates.sort_by(|a, b| a.id.cmp(&b.id));
    let mut changed = 0;
    for template in templates {
        match player
            .skills
            .iter_mut()
            .find(|entry| entry.skill_id == template.id)
        {
            Some(entry) => {
                if entry.level < free_life_skill_rank(&template.id) {
                    entry.level = free_life_skill_rank(&template.id);
                    changed += 1;
                }
            }
            None => {
                player.skills.push(SkillEntry {
                    skill_id: template.id.clone(),
                    name: template.name.clone(),
                    level: free_life_skill_rank(&template.id),
                    exp: 0,
                    cooldown_ticks: 0,
                });
                changed += 1;
            }
        }
    }
    changed
}

/// Grant every profession and 生活 skill to a new character and record the
/// grant for its (白名) stage. Returns how many entries were added or raised.
pub(crate) fn grant_all(player: &mut PlayerState, skills: &SkillCatalogue) -> Result<usize> {
    let Some(profession) = label(player.profession) else {
        bail!("new character has no profession");
    };
    let changed = grant_free_ranks(player, skills, Some(profession));
    player.stage_skill_grant = Some(player.asc_class);
    player.life_skill_grant = FREE_GATHERING_RANK;
    Ok(changed)
}

/// The 飞升 grant (user decision 2026-11-20: "飞升之后也应该自动给每个技能
/// 都加一个点数，不让玩家自己学"). Run after the source ascension script's
/// `ClassUpgrade` and again after its `ResetFightPoint`, which puts every
/// non-catch, non-life skill back to the free rank 1 (the source zeroed
/// them). Records the stage. Returns how many entries
/// were added or raised.
pub(crate) fn grant_stage(player: &mut PlayerState, skills: &SkillCatalogue) -> usize {
    let changed = grant_free_ranks(player, skills, label(player.profession));
    player.stage_skill_grant = Some(player.asc_class);
    player.life_skill_grant = FREE_GATHERING_RANK;
    changed
}

/// Login backfill for characters saved before the 飞升 grant (or before the
/// rank-1 new-character rule): grant once for the current stage. A character
/// whose current stage is already recorded is left untouched, so a later
/// 洗点 is never refilled by relogging. Returns whether anything changed
/// (including the recorded stage).
pub(crate) fn backfill_on_login(player: &mut PlayerState, skills: &SkillCatalogue) -> bool {
    if player.stage_skill_grant == Some(player.asc_class) {
        return false;
    }
    grant_stage(player, skills);
    true
}

/// Login backfill for characters saved before 采矿, 摘取 and 剥取 were free up
/// to rank 5 (owner decision 2026-12-13): raise the ones below it, once. Higher ranks
/// and proficiency are kept, and combat skills are not touched. Returns
/// whether anything changed (including the recorded rank).
pub(crate) fn raise_gathering_skills_on_login(
    player: &mut PlayerState,
    skills: &SkillCatalogue,
) -> bool {
    if player.life_skill_grant >= FREE_GATHERING_RANK {
        return false;
    }
    grant_free_ranks(player, skills, None);
    player.life_skill_grant = FREE_GATHERING_RANK;
    true
}

/// Raise every held skill whose rank-one gate `player` now meets from rank 0
/// to rank 1. Test helper for scenarios that need a trained new character.
#[cfg(test)]
pub(crate) fn learn_reached(player: &mut PlayerState, skills: &SkillCatalogue) {
    for entry in &mut player.skills {
        let reached = skills
            .template_for_entry(entry)
            .is_some_and(|t| t.max_level > 0 && crate::default_quick_bar::rank_one_required_level(t) <= player.level);
        if entry.level == 0 && reached {
            entry.level = 1;
        }
    }
}
