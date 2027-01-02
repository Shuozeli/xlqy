//! Character reconnect, location validation, and disconnect persistence boundaries.

use super::clear_basic_attack;
use crate::{movement, passability::RELOCATION_MIN_OPEN_CELLS, world::SharedWorld};
use anyhow::Result;
use std::time::Instant;
use xlqy3_shared::models::{EntityState, PlayerState};

#[cfg(test)]
mod quest_names_tests;
#[cfg(test)]
mod statistics_tests;

/// Every accepted transport admission starts idle with durable counters only.
/// In-flight leases, timer tickets, and baselines must never survive relogin.
pub(super) fn restored_assistant_runtime(player: &PlayerState) -> crate::assistant::Runtime {
    let mut runtime = crate::assistant::Runtime::default();
    runtime.restore_statistics(&player.assistant_profile.statistics.counters);
    runtime.reset_statistics_baseline(0, 0);
    runtime
}

/// Move a saved, revived or reconnecting player off a blocked cell, or out
/// of a sealed pocket, to the nearest open point (see
/// `RELOCATION_MIN_OPEN_CELLS`).
pub(crate) fn relocate_blocked_player(world: &crate::world::World, player: &mut PlayerState) {
    let mounted = player.is_mounted();
    let passable = world
        .data
        .passability
        .is_passable(&player.map, player.x, player.y, mounted);
    if passable
        && world.data.passability.is_open_point(
            &player.map,
            player.x,
            player.y,
            mounted,
            RELOCATION_MIN_OPEN_CELLS,
        )
    {
        return;
    }
    let open = world.data.passability.nearest_open_point(
        &player.map,
        player.x,
        player.y,
        mounted,
        RELOCATION_MIN_OPEN_CELLS,
    );
    // No open region at all (a reduced test grid): only a blocked cell moves,
    // to the nearest passable one as before.
    let destination = open.or_else(|| {
        (!passable)
            .then(|| {
                world.data.passability.nearest_passable_point(
                    &player.map,
                    player.x,
                    player.y,
                    mounted,
                )
            })
            .flatten()
    });
    if let Some((x, y)) = destination {
        tracing::warn!(
            "Relocating '{}' from {} '{}' position ({},{}) to ({},{})",
            player.name,
            if passable { "enclosed" } else { "blocked" },
            player.map,
            player.x,
            player.y,
            x,
            y
        );
        player.x = x;
        player.y = y;
    }
}

/// Restore a persisted location against the currently loaded source maps.
///
/// Existing rows written before map/position persistence deserialize to the
/// selected-build Hangzhou spawn. A deleted or renamed map also falls back to
/// Hangzhou, or to the lexicographically first loaded map when a reduced test
/// world intentionally omits it. This must never depend on HashMap iteration.
pub(crate) fn restore_player_location(world: &crate::world::World, player: &mut PlayerState) {
    // Instances never survive a reconnect: resume at the 杭州城 return point.
    if xlqy3_shared::map_key::is_instance_key(&player.map) {
        let (map, x, y) = crate::dungeon::return_point(world);
        player.map = map;
        player.x = x;
        player.y = y;
    }
    if !world.maps.contains_key(&player.map) {
        let fallback = if world.maps.contains_key("杭州城") {
            Some("杭州城".to_string())
        } else {
            world
                .maps
                .keys()
                .filter(|key| !xlqy3_shared::map_key::is_instance_key(key))
                .min()
                .cloned()
        };
        if let Some(map) = fallback {
            let is_hangzhou = map == "杭州城";
            player.map = map;
            if is_hangzhou {
                player.x = 6_500;
                player.y = 8_400;
            } else {
                player.x = 100;
                player.y = 100;
            }
        }
    }
    relocate_blocked_player(world, player);
}

/// Apply the complete reconnect boundary shared by every network transport.
///
/// Durable fields (including current resource pools and facing) are preserved.
/// Source-derived mount identity/speed and the current collision maps are
/// revalidated, while an in-flight Run/checkpoint authority is always reset.
pub(crate) fn restore_player_for_session(
    world: &crate::world::World,
    player: &mut PlayerState,
    now: Instant,
) {
    if !player.item_lock_password.is_empty() {
        player.item_lock = true;
    }
    player.dead = false;
    player.entity_state = EntityState::Stand;
    player.relive_count = 0;
    // Source login: `m_Rank = m_Top1000.GetInt("排名", name, 0)`
    // (GameServer GameMain.cpp:17153-17154).
    player.rank = world
        .source_level_ranks
        .get(&player.name)
        .copied()
        .unwrap_or(0);
    // Login check of the timed 灵泉 buff on pets.
    crate::pet_mount::spring::expire(
        player,
        crate::inventory::source_local_day_at(world.simulation_clock.unix_time_ms()),
    );
    crate::equipment::recalculate_player(
        player,
        &world.data.items,
        crate::inventory::source_local_day(),
    );
    crate::death::restore_pet_guard(player);
    world.data.mounts.synchronize_player(player);
    world.guilds.restore_player_runtime(player);
    crate::marriage::restore_login_relationship(player);
    // The quest texts and names of this version. Later only a step that
    // changes sends the quests again.
    world.data.task_objectives.sync_presentations(player);
    restore_player_location(world, player);
    crate::effects::clear_transient_effects(player);
    crate::effects::clamp_player_resources(player, &world.data.skills);
    // A save left alive at 0 life (source 回城复活 quirk) could not attack.
    let life_max = crate::effects::effective_player_stats(player, &world.data.skills).life_max;
    crate::death::repair_living_zero_life(player, life_max);
    movement::reset_runtime(player, world.movement_timer_epoch, now);
    clear_basic_attack(player);
    player.pending_skill_cast = None;
    player.skill_release_tail = None;
    player.pending_skill_impacts.clear();
    player.pending_skill_impact_budgets.clear();
    player.skill_cast_attempts_this_second = 0;
}

/// Validate and migrate catalogue-backed learned-skill identities before an
/// authenticated character is visible to the world.
///
/// The migration is committed with the row revision before runtime-only
/// reconnect restoration. A failed ID/name validation therefore admits no
/// session and cannot partially rewrite the learned-skill list.
pub(crate) async fn prepare_player_for_session(
    world: &SharedWorld,
    account: &str,
    player: &mut PlayerState,
    revision: &mut i64,
    now: Instant,
) -> Result<bool> {
    let recovered_cursor =
        crate::session::world_job::run(world, player, |job_world, job_player| {
            crate::session::world_job::with_player(job_world, job_player, |_, player| {
                player.inventory.recover_source_cursor_into_bag()
            })
        })
        .await;
    let migrated_skills = crate::session::world_job::run(world, player, |world, job_player| {
        crate::session::world_job::with_player(
            world,
            job_player,
            |world, player| -> anyhow::Result<_> {
                Ok({
                    crate::starter_pack::skills::repair_saved_skills(
                        player,
                        &world.data.skills,
                    )?
                })
            },
        )
    })
    .await?;
    let mailed = crate::session::world_job::run(world, player, |world, job_player| {
        crate::session::world_job::with_player(world, job_player, |world, player| {
            let now_ms = world.simulation_clock.unix_time_ms();
            crate::travel_scrolls::gift::mail_on_login(player, world.travel.rules, now_ms)
        })
    })
    .await?;
    let migrated = recovered_cursor || migrated_skills || mailed;
    if migrated {
        world
            .lease()
            .await
            .snapshot_player_nonblocking(account, revision, player);
    }
    crate::session::world_job::run(world, player, |world, job_player| {
        crate::session::world_job::with_player(world, job_player, |world, player| {
            restore_player_for_session(&world, player, now);
        })
    })
    .await;
    Ok(migrated)
}

pub(super) fn source_return_destination(
    world: &crate::world::World,
    player: &PlayerState,
) -> (String, u16, u16) {
    let preferred = (!player.return_map.is_empty())
        .then_some(player.return_map.as_str())
        .filter(|map| world.maps.contains_key(*map));
    let map = preferred
        .map(str::to_string)
        .or_else(|| {
            world
                .maps
                .contains_key("杭州城")
                .then(|| "杭州城".to_string())
        })
        .or_else(|| {
            world
                .maps
                .keys()
                .filter(|key| !xlqy3_shared::map_key::is_instance_key(key))
                .min()
                .cloned()
        })
        .unwrap_or_else(|| "杭州城".to_string());
    let (x, y) = if preferred.is_some() && player.return_x > 0 && player.return_y > 0 {
        (player.return_x, player.return_y)
    } else if map == "杭州城" {
        (6_500, 8_400)
    } else {
        (100, 100)
    };
    (map, x, y)
}

pub(crate) fn player_for_disconnect_save(
    world: &crate::world::World,
    player: &PlayerState,
) -> PlayerState {
    let mut persisted = world.player_with_assistant_statistics(player);
    // Disconnect and mobile background saves must not persist an airborne
    // checkpoint over water. Only adjust the save image, never a live flight.
    if persisted.entity_state == xlqy3_shared::models::EntityState::Jump {
        super::jump::restore_interrupted_jump(&mut persisted, &world.data.passability);
    }
    // The source clears `m_OnSale` immediately before deleting/saving the
    // character on a normal logout. Only a restart of the server opens the
    // stall again, at the next login.
    persisted.stall_open_at_ms = world.stall_open_at_the_stop(player);
    persisted.on_sale = false;
    persisted.inventory.recover_source_cursor_into_bag();
    if persisted.dead {
        let (map, x, y) = source_return_destination(world, &persisted);
        persisted.map = map;
        persisted.x = x;
        persisted.y = y;
        relocate_blocked_player(world, &mut persisted);
    }
    // A character logging out inside a private instance is saved beside the
    // 杭州城 活动大使; the instance itself is process-local.
    if xlqy3_shared::map_key::is_instance_key(&persisted.map) {
        let (map, x, y) = crate::dungeon::return_point(world);
        persisted.map = map;
        persisted.x = x;
        persisted.y = y;
    }
    persisted
}

/// In the caller's world job: check that this transport still owns the
/// character and build the image its disconnect save writes. A stale
/// transport must not snapshot the replacement session's runtime or
/// overwrite its storage. The write itself happens after the lock is
/// released (`session::save_and_unregister_online_player`); the durable
/// writer is intentionally not CAS.
pub(crate) fn prepare_connected_disconnect_save(
    world: &mut crate::world::World,
    account: &str,
    session_token: &str,
    player: &PlayerState,
) -> Result<PlayerState> {
    anyhow::ensure!(
        world.owners.owns(&player.name, account, session_token),
        "disconnect save session owner mismatch",
    );
    world.run_payer_leaves(&player.name);
    let mut committed = player.clone();
    // Disconnect save: no client receives RecvSpcGetItem lines.
    let _ = super::assistant_statistics::drain_receipts(&mut committed, world);
    Ok(player_for_disconnect_save(world, &committed))
}
