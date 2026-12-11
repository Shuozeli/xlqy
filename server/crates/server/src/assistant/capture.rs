//! Remake-only 自动捕捉 (assistant config schema v13).
//!
//! The original 仙侣助手 (GameClient/Src/Assistant.cpp / Assistant.dfm) has
//! no pet-capture option: AutoAttack (Assistant.cpp:526-605) only casts the
//! six 攻击技能 rows, and AutoSkill (Assistant.cpp:1312-1336) casts the four
//! 辅助技能 rows at the player's own position. This module is a user-requested
//! addition. When enabled, a 自动打怪 target that the server's catch handler
//! (`session::process_source_catch_with_rng`, mirroring GameServer
//! `TMainForm::CatchPetNpc`) would accept is cast on with the learned
//! 捕捉宠物 skill instead of being attacked to death. The eligibility checks
//! here are an assistant-side prediction only; the ordinary skill command
//! path still validates every rule authoritatively.
use std::collections::HashSet;

use super::{PlayerObservation, SkillObservation, TargetObservation};

/// Capture inputs observed with the rest of the decision snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Observation {
    /// Saved `StoredAssistantConfig::auto_capture`.
    pub enabled: bool,
    /// Learned skill whose source function is 19 CATCH.
    pub skill_id: Option<String>,
    /// A captured pet is a new carried item (`AddSpcItem`); without a free
    /// bag entry the server answers 「背包已满，无法获得捕捉到的宠物」.
    pub bag_has_room: bool,
    /// Enemy entity ids passing the source catch rules: the monster name is a
    /// pet item (`m_Kind == ITEM_PET`), `玩家等级 >= 怪物等级` and
    /// `技能等级 >= 怪物等级 / 10`. HP is not checked (2026-11-15 decision:
    /// capture has no HP gate or probability).
    pub capturable: HashSet<String>,
}

/// What the combat driver does with its current target.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Plan<'a> {
    /// Capture is off, impossible, or not for this target: fight normally.
    Fight,
    /// Cast this catch skill on the target.
    Cast(&'a SkillObservation),
    /// The target is capturable but the catch skill is cooling down or a
    /// cast is pending. Do not attack it to death meanwhile.
    Wait,
}

pub(super) fn plan<'a>(
    player: &PlayerObservation,
    target: &TargetObservation,
    skills: &'a [SkillObservation],
) -> Plan<'a> {
    let capture = &player.capture;
    if !capture.enabled || !capture.bag_has_room || !capture.capturable.contains(&target.entity_id)
    {
        return Plan::Fight;
    }
    let Some(skill) = capture
        .skill_id
        .as_ref()
        .and_then(|id| skills.iter().find(|skill| &skill.skill_id == id))
    else {
        return Plan::Fight;
    };
    if !skill.active_castable || !skill.resources_available {
        return Plan::Fight;
    }
    if skill.ready {
        Plan::Cast(skill)
    } else {
        Plan::Wait
    }
}

/// Source catch rules evaluated against the authoritative world.
pub(super) fn observe(
    player: &xlqy3_shared::models::PlayerState,
    world: &crate::world::World,
) -> Observation {
    use xlqy3_shared::models::EntityKind;

    let enabled = player.assistant_profile.config.auto_capture;
    let learned = player.skills.iter().find(|entry| {
        world
            .data
            .skills
            .template_for_entry(entry)
            .and_then(crate::skills::source_skill_function)
            == Some(crate::skills::SourceSkillFunction::Catch)
    });
    let bag_has_room = player.inventory.bag.iter().any(Option::is_none);
    let capturable = match (enabled, learned) {
        (true, Some(entry)) => world
            .maps
            .get(&player.location.map)
            .map(|map| {
                map.npcs
                    .iter()
                    .filter(|npc| {
                        npc.entity_kind == EntityKind::Enemy
                            && npc.is_alive()
                            && world
                                .data
                                .items
                                .definition(&npc.template.name)
                                .is_some_and(|definition| definition.kind.source_id == 8)
                            && player.progress.level >= npc.template.level
                            && i32::from(entry.level) >= i32::from(npc.template.level) / 10
                    })
                    .map(|npc| npc.id.clone())
                    .collect()
            })
            .unwrap_or_default(),
        _ => HashSet::new(),
    };
    Observation {
        enabled,
        skill_id: learned.map(|entry| entry.skill_id.clone()),
        bag_has_room,
        capturable,
    }
}

impl super::Runtime {
    /// AutoAttack's companion step (`Assistant.cpp:566-568` points m_Pet and
    /// m_Summon at the target). While 自动捕捉 is going to catch this target
    /// (cast now or after the catch cooldown) the companions are released
    /// from it instead, so they cannot kill it first. Normal coordination
    /// resumes as soon as the target is caught or no longer eligible.
    pub(super) fn direct_companions(
        &mut self,
        player: &PlayerObservation,
        target: &TargetObservation,
        skills: &[SkillObservation],
    ) -> super::Intent {
        if plan(player, target, skills) == Plan::Fight {
            self.capture_hold_target = None;
            self.coordinate_companions(player, target)
        } else {
            self.capture_hold_target = Some(target.entity_id.clone());
            self.release_companions(player, target)
        }
    }
}
