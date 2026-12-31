//! The magic objects of a cast on their way: moved and checked together,
//! many to one world job. What a check hit is carried out in the session.

use std::collections::VecDeque;
use std::sync::Arc;

use xlqy3_shared::models::{PendingSkillImpact, PlayerState, SkillEntry};

use super::*;
use crate::skills::SourceSkillFunction;
use crate::world::World;

/// What one check of a magic object did, before its hits are carried out.
pub(super) struct PreparedSkillImpact {
    pub(super) impact: PendingSkillImpact,
    pub(super) skill_index: usize,
    pub(super) entry: SkillEntry,
    pub(super) function: SourceSkillFunction,
    pub(super) targets: SourceSkillImpactTargets,
    pub(super) deterministic_catch_seed: Option<u64>,
}

/// Move and check the object of `impact`. `None` when it does nothing any
/// more: it hit something before, or its caster died, left or changed.
fn prepare_source_skill_impact_in(
    impact: PendingSkillImpact,
    player: &mut PlayerState,
    world: &mut World,
) -> Option<PreparedSkillImpact> {
    let cast_token = impact.cast_token;
    let active_object = begin_source_skill_impact(player, cast_token, impact.geometry_phase)?;
    if !active_object || player.dead || player.map != impact.map_id {
        finish_source_skill_impact(player, cast_token);
        return None;
    }
    let Some(skill_index) = player
        .skills
        .iter()
        .position(|entry| entry.skill_id == impact.skill_id)
    else {
        finish_source_skill_impact(player, cast_token);
        return None;
    };
    let entry = player.skills[skill_index].clone();
    if entry.level != impact.learned_level {
        finish_source_skill_impact(player, cast_token);
        return None;
    }
    let data = Arc::clone(&world.data);
    let known = data
        .skills
        .get_by_id(&impact.skill_id)
        .and_then(|template| {
            crate::skills::runtime_level_for_entry(template, &entry).map(|level| (template, level))
        });
    let Some((template, level)) = known else {
        finish_source_skill_impact(player, cast_token);
        return None;
    };
    let Some(function) =
        crate::skills::source_skill_function(template).filter(|function| function.is_offensive())
    else {
        finish_source_skill_impact(player, cast_token);
        return None;
    };
    let targets = source_skill_enemy_impacts_in(player, world, template, &level, &impact);
    if targets.retire_object {
        retire_source_skill_object(player, cast_token, impact.geometry_phase);
    }
    let deterministic_catch_seed = world.debug_random_seed.map(|seed| {
        let counter = world.debug_random_counter;
        world.debug_random_counter = counter.wrapping_add(1);
        seed.wrapping_add(counter)
    });
    if targets.target_ids.is_empty() {
        finish_source_skill_impact(player, cast_token);
    }
    Some(PreparedSkillImpact {
        impact,
        skill_index,
        entry,
        function,
        targets,
        deterministic_catch_seed,
    })
}

/// The objects in `waiting` go on flying; `waiting` is empty afterwards.
pub(super) async fn queue_source_skill_impacts(
    waiting: &mut Vec<PendingSkillImpact>,
    player: &mut PlayerState,
    world: &SharedWorld,
) {
    if waiting.is_empty() {
        return;
    }
    let mut waiting = std::mem::take(waiting);
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |_, player| {
            player.pending_skill_impacts.append(&mut waiting);
        })
    })
    .await;
}

/// Carry out `impacts` in their order; whether any of them struck something.
///
/// Most checks of a flight hit nothing. They share one job up to and with the
/// next one that hits: a job copies the character, and a cast can have a
/// thousand checks.
pub(super) async fn apply_source_skill_impacts(
    impacts: Vec<PendingSkillImpact>,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    publications: &mut Vec<WorldMutationPublication>,
) -> Result<bool> {
    let mut struck = false;
    let mut impacts = VecDeque::from(impacts);
    while !impacts.is_empty() {
        let prepared = world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                let mut prepared = Vec::new();
                while let Some(impact) = impacts.pop_front() {
                    let Some(next) = prepare_source_skill_impact_in(impact, player, job_world)
                    else {
                        continue;
                    };
                    let hits = !next.targets.target_ids.is_empty();
                    prepared.push(next);
                    if hits {
                        struck = true;
                        break;
                    }
                }
                prepared
            })
        })
        .await;
        for prepared in prepared {
            finish_prepared_skill_impact(prepared, player, world, writer, publications).await?;
        }
    }
    Ok(struck)
}
