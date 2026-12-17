//! Default attack skills for an assistant that has none it could cast
//! (owner decision 2026-12-17: 「应该自动加载default攻击」).
//!
//! The attack rows name F keys, so "no attack skill" is either every row
//! switched off or rows whose keys hold nothing castable: an empty key (the
//! bar is empty after 转职), a skill never learned or at rank 0, one of
//! another profession, a buff. The skills come from the default F1–F10 bar
//! of the profession (`data/skills/default_quick_bar.json`), the same one a
//! new character starts with; there is no second list here.
use xlqy3_shared::models::{PlayerState, StoredAssistantActivityKind, StoredAssistantSkillSlot};

use crate::skills::{SkillCatalogue, SkillLevel, SkillTemplate, SourceSkillFunction};

/// Attack rows of the assistant form (`Assistant.cpp` AutoUseSkill).
const ATTACK_ROWS: usize = 6;
/// Interval of a row which never had a key, as in the first-open settings.
const ROW_INTERVAL_MS: u32 = 3_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Moment {
    /// The player starts the assistant.
    Start {
        /// A living pet or summon of the player can fight.
        has_living_companions: bool,
    },
    /// The assistant is running. Rows the player has just switched off stay
    /// off until the next start.
    Running,
}

/// What [`load`] put into the attack rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Loaded {
    pub skill_names: Vec<String>,
    /// The attack rows changed (and with them the revision). Otherwise only
    /// the keys they name got their skills.
    pub config_changed: bool,
}

/// The learned skill behind `skill_id`, if this character can cast it at all.
/// Costs are not checked.
fn castable<'a>(
    player: &PlayerState,
    skills: &'a SkillCatalogue,
    skill_id: &str,
) -> Option<(&'a SkillTemplate, SourceSkillFunction, SkillLevel)> {
    if skill_id.is_empty() {
        return None;
    }
    let entry = player
        .skills
        .iter()
        .find(|entry| entry.skill_id == skill_id)?;
    let template = skills.template_for_entry(entry)?;
    let function = crate::skills::source_skill_function(template)?;
    if function.active_cast_rejection().is_some()
        || !crate::skills::source_profession_matches(player, template)
    {
        return None;
    }
    // `None` for a skill which is still at rank 0.
    let level = crate::skills::runtime_level_for_entry(template, entry)?;
    Some((template, function, level))
}

/// Skills a player can put into an attack row to make the assistant fight:
/// attacks, curses, summons and 捕捉. Such a row is his own choice.
fn fights(function: SourceSkillFunction) -> bool {
    function.is_offensive() || function == SourceSkillFunction::Summon
}

/// Whether full pools would pay for the skill.
fn affordable(player: &PlayerState, skills: &SkillCatalogue, level: &SkillLevel) -> bool {
    let maxima = crate::effects::effective_player_stats(player, skills);
    level.costs.mana <= maxima.mana_max
        && level.costs.thew <= maxima.thew_max
        && level.costs.life <= maxima.life_max
        && level.costs.dander <= maxima.dander_max
}

fn row_skill<'a>(player: &'a PlayerState, row: &StoredAssistantSkillSlot) -> &'a str {
    row.quick_slot
        .filter(|_| !row.disabled)
        .and_then(|key| player.quick_skill_ids.get(usize::from(key)))
        .map_or("", String::as_str)
}

/// The skill of an enabled row with which the assistant fights.
fn row_fight(
    player: &PlayerState,
    skills: &SkillCatalogue,
    row: &StoredAssistantSkillSlot,
) -> Option<SkillLevel> {
    castable(player, skills, row_skill(player, row))
        .filter(|(_, function, _)| fights(*function))
        .map(|(_, _, level)| level)
}

/// Whether the settings ask for an attack skill and have none. 自动打怪
/// needs one. 采集, 挖矿 and 剥取 use the rows to strike back, so there the
/// switched-on rows say that the player wants it. 拾取 alone never does.
pub(crate) fn needed(player: &PlayerState, skills: &SkillCatalogue, moment: Moment) -> bool {
    let config = &player.assistant_profile.config;
    let on = |wanted: &[StoredAssistantActivityKind]| {
        config
            .activities
            .iter()
            .any(|activity| activity.enabled && wanted.contains(&activity.kind))
    };
    use StoredAssistantActivityKind as Kind;
    let combat = on(&[Kind::Combat]);
    if config.attack_skills.iter().all(|row| row.disabled) {
        // Every row switched off: the player may leave the fight to his pet
        // or only catch pets. Otherwise nothing at all would attack.
        return combat
            && !config.auto_capture
            && moment
                == Moment::Start {
                    has_living_companions: false,
                };
    }
    if !combat && !on(&[Kind::Gather, Kind::Mine, Kind::Skin]) {
        return false;
    }
    !config.attack_skills.iter().any(|row| {
        row_fight(player, skills, row)
            .is_some_and(|level| moment == Moment::Running || affordable(player, skills, &level))
    })
}

/// Put `skill_id` on the quick bar without taking a castable skill off it,
/// and without giving an attack to a key the auxiliary rows cast.
fn place_on_bar(
    player: &mut PlayerState,
    skills: &SkillCatalogue,
    skill_id: &str,
    default_key: usize,
) -> Option<u8> {
    let bar = &player.quick_skill_ids;
    let support = &player.assistant_profile.config.support_skills;
    let free = |key: usize| {
        !support
            .iter()
            .any(|row| !row.disabled && row.quick_slot.map(usize::from) == Some(key))
    };
    let first =
        |wanted: &dyn Fn(&str) -> bool| (0..bar.len()).find(|key| free(*key) && wanted(&bar[*key]));
    let key = bar
        .iter()
        .position(|held| held == skill_id)
        .or_else(|| (free(default_key) && bar[default_key].is_empty()).then_some(default_key))
        .or_else(|| first(&str::is_empty))
        .or_else(|| first(&|held| castable(player, skills, held).is_none()))?;
    if player.quick_skill_ids[key] != skill_id {
        player.quick_skill_ids[key] = skill_id.to_owned();
    }
    u8::try_from(key).ok()
}

/// Load the default attack skills if the settings need an attack and have
/// none that can be cast. Returns `None` when nothing changed.
///
/// Order: skills full pools can pay for, single-target skills, then the
/// order of the default bar. A skill that is still too expensive is loaded
/// last; the assistant skips it until the character has grown.
pub(crate) fn load(
    player: &mut PlayerState,
    skills: &SkillCatalogue,
    moment: Moment,
) -> Option<Loaded> {
    if !needed(player, skills, moment) {
        return None;
    }
    let config = &player.assistant_profile.config;
    if config
        .attack_skills
        .iter()
        .chain(&config.support_skills)
        .any(|row| !row.skill_id.is_empty())
    {
        // A pre-v3 binding is refused at start and must be reassigned.
        return None;
    }
    let defaults = skills.default_quick_bar.row(player.profession)?;
    let mut attacks = defaults
        .iter()
        .enumerate()
        .filter_map(|(key, id)| {
            let (template, function, level) = castable(player, skills, id)?;
            (function == SourceSkillFunction::Attack).then(|| {
                let order = (
                    !affordable(player, skills, &level),
                    template.target != "ENTITY",
                    key,
                );
                (order, template)
            })
        })
        .collect::<Vec<_>>();
    if attacks.is_empty() {
        return None;
    }
    attacks.sort_by_key(|(order, _)| *order);

    let mut rows = player.assistant_profile.config.attack_skills.clone();
    while rows.len() < ATTACK_ROWS {
        rows.push(StoredAssistantSkillSlot {
            disabled: true,
            ..Default::default()
        });
    }
    // A learned attack that is only too expensive now keeps its row.
    let kept = rows
        .iter()
        .map(|row| row_fight(player, skills, row).is_some())
        .collect::<Vec<_>>();
    let kept_skills = rows
        .iter()
        .zip(&kept)
        .filter(|(_, kept)| **kept)
        .map(|(row, _)| row_skill(player, row).to_owned())
        .collect::<Vec<_>>();
    let bar_before = player.quick_skill_ids.clone();
    if bar_before.iter().all(String::is_empty) {
        // 转职 emptied the whole bar: the auxiliary rows need their keys too,
        // so it gets the bar of a new character.
        if let Err(error) = skills.default_quick_bar.fill_new_character(player, skills) {
            tracing::error!(player = %player.name, %error, "default quick bar");
            player.quick_skill_ids = bar_before;
            return None;
        }
    }

    let mut free = (0..rows.len()).filter(|index| !kept[*index]);
    let mut skill_names = Vec::new();
    for ((_, _, default_key), template) in attacks {
        if kept_skills.contains(&template.id) {
            continue;
        }
        let Some(index) = free.next() else { break };
        let Some(key) = place_on_bar(player, skills, &template.id, default_key) else {
            break;
        };
        let interval = if rows[index].quick_slot.is_some() {
            rows[index].min_interval_ms
        } else {
            ROW_INTERVAL_MS
        };
        rows[index] = StoredAssistantSkillSlot {
            quick_slot: Some(key),
            min_interval_ms: interval,
            ..Default::default()
        };
        skill_names.push(template.name.clone());
    }
    let rows_changed = rows != player.assistant_profile.config.attack_skills;
    if skill_names.is_empty() || (!rows_changed && player.quick_skill_ids == bar_before) {
        player.quick_skill_ids = bar_before;
        return None;
    }
    if rows_changed {
        let profile = &mut *player.assistant_profile;
        profile.config.attack_skills = rows;
        profile.config_revision = profile.config_revision.saturating_add(1);
    }
    Some(Loaded {
        skill_names,
        config_changed: rows_changed,
    })
}

#[cfg(test)]
mod tests;
