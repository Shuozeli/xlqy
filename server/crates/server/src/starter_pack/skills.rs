//! Every profession and 生活 skill for a new character (user decision
//! 2026-11-18, restoring the skill part of the removed test starter), and
//! again at every 飞升 stage (user decision 2026-11-20) and every 转职 (owner
//! decision 2026-12-17).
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
    player.class_change_skills_checked = true;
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

/// Every repair of a saved character's skills, run at login and by the
/// `--repair-skills` batch ([`super::repair_skills`]). Returns whether
/// anything changed.
pub(crate) fn repair_saved_skills(
    player: &mut PlayerState,
    skills: &SkillCatalogue,
) -> Result<bool> {
    let mut changed = skills.normalize_player_skills(player)?;
    skills.normalize_player_quick_skills(player)?;
    // Once per stage: characters saved before the free rank-1 skill grant
    // (user decision 2026-11-20) receive it for their current 飞升 stage; the
    // recorded stage makes later logins a no-op.
    changed |= backfill_on_login(player, skills);
    // Characters who changed profession while 转职 still left the new skills
    // unlearned (owner decision 2026-12-17).
    changed |= repair_class_change_on_login(player, skills);
    // Once: 采矿, 摘取 and 剥取 below rank 5 are raised to it (owner decision
    // 2026-12-13). The allowance repair below then gives back the 生活点
    // spent on those ranks.
    changed |= raise_gathering_skills_on_login(player, skills);
    // CHAR-02 repair: characters levelled while the free 生活 rank 1 still
    // counted as spent were withheld 生活点. Restore the source
    // `CheckSpcPoint` allowance; a character already at it is untouched.
    changed |= crate::skills::restore_life_point_allowance(player, skills);
    Ok(changed)
}

/// Login repair for characters who changed profession before 转职 granted the
/// new skills (owner decision 2026-12-17): the profession's skills that are
/// missing, or at rank 0 as the 传功长老 teaches them, are set to rank 1, and the fight points spent on buying rank 1 come
/// back. Only 转职 removes combat skills (洗点 keeps the entries), and it
/// reset the fight points to level + 5 × class, so the points left plus the
/// ranks above the free one must add up to that total again. Every character
/// is checked once; one holding every skill only has the check recorded.
/// Returns whether its skills or points changed.
pub(crate) fn repair_class_change_on_login(
    player: &mut PlayerState,
    skills: &SkillCatalogue,
) -> bool {
    if player.class_change_skills_checked {
        return false;
    }
    player.class_change_skills_checked = true;
    let Some(profession) = label(player.profession) else {
        return false;
    };
    let is_own = |t: &crate::skills::SkillTemplate| t.profession == profession && t.max_level > 0;
    let complete = skills
        .by_id
        .values()
        .filter(|t| is_own(t))
        .all(|t| {
            player
                .skills
                .iter()
                .any(|entry| entry.skill_id == t.id && entry.level > 0)
        });
    if complete {
        return false;
    }
    grant_free_ranks(player, skills, Some(profession));
    player.fight_pts += missing_fight_points(player, skills);
    true
}

/// How many fight points `player` is short of a whole reset's total (level +
/// 5 × class), counting the ranks above the free one as spent.
pub(crate) fn missing_fight_points(player: &PlayerState, skills: &SkillCatalogue) -> i32 {
    let profession = label(player.profession);
    let spent = player
        .skills
        .iter()
        .filter(|entry| {
            skills
                .template_for_entry(entry)
                .is_some_and(|t| Some(t.profession.as_str()) == profession && t.max_level > 0)
        })
        .map(|entry| i32::from(entry.level.saturating_sub(1)))
        .sum::<i32>();
    (crate::task_ir::source_fight_point_total(player) - spent - player.fight_pts).max(0)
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
