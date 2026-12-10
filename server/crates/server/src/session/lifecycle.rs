//! Character reconnect, location validation, and disconnect persistence boundaries.

use super::clear_basic_attack;
use crate::{db, movement, world::SharedWorld};
use anyhow::Result;
use std::time::Instant;
use xlqy3_shared::models::{EntityState, PlayerState};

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

/// A repaired position must leave the walker this many reachable cells: a
/// passable cell sealed in by walls and a standing NPC is not a place to put
/// a player (the 杭州城 fallback (6500,8400) once repaired to (6496,8432),
/// a two-cell pocket whose only exit is 铁铺掌柜's cell).
pub(crate) const RELOCATION_MIN_OPEN_CELLS: usize = 24;

/// Standing fixed NPCs (friendly NPCs and task objects) the source FindPath
/// routes around (`NPC_OBST`). Players, enemies, pets and summons are left
/// out on purpose: they move away, so a player who logs in beside a crowd or
/// a monster pack must not be relocated for it.
fn relocation_occupancy(
    world: &crate::world::World,
    player: &PlayerState,
) -> crate::passability::SourceNpcOccupancy {
    let mut occupancy = crate::passability::SourceNpcOccupancy::default();
    if player.is_mounted() {
        return occupancy;
    }
    if let Some(map) = world.maps.get(&player.location.map) {
        for npc in &map.npcs {
            let fixed = matches!(
                npc.entity_kind,
                xlqy3_shared::models::EntityKind::FriendlyNpc
                    | xlqy3_shared::models::EntityKind::TaskObject
            );
            if fixed && npc.state == EntityState::Stand && npc.relive_timer == 0 {
                occupancy.mark(npc.x, npc.y);
            }
        }
    }
    occupancy
}

/// Move a saved, revived or reconnecting player off a blocked cell, or out
/// of a sealed pocket, to the nearest open point (see
/// `RELOCATION_MIN_OPEN_CELLS`).
pub(crate) fn relocate_blocked_player(world: &crate::world::World, player: &mut PlayerState) {
    let mounted = player.is_mounted();
    let passable = world.data.passability.is_passable(
        &player.location.map,
        player.location.x,
        player.location.y,
        mounted,
    );
    let occupancy = relocation_occupancy(world, player);
    if passable
        && world.data.passability.is_open_point(
            &player.location.map,
            player.location.x,
            player.location.y,
            mounted,
            &occupancy,
            RELOCATION_MIN_OPEN_CELLS,
        )
    {
        return;
    }
    let open = world.data.passability.nearest_open_point(
        &player.location.map,
        player.location.x,
        player.location.y,
        mounted,
        &occupancy,
        RELOCATION_MIN_OPEN_CELLS,
    );
    // No open region at all (a reduced test grid): only a blocked cell moves,
    // to the nearest passable one as before.
    let destination = open.or_else(|| {
        (!passable)
            .then(|| {
                world.data.passability.nearest_passable_point(
                    &player.location.map,
                    player.location.x,
                    player.location.y,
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
            player.location.map,
            player.location.x,
            player.location.y,
            x,
            y
        );
        player.location.x = x;
        player.location.y = y;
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
    if xlqy3_shared::map_key::is_instance_key(&player.location.map) {
        let (map, x, y) = crate::dungeon::return_point(world);
        player.location.map = map;
        player.location.x = x;
        player.location.y = y;
    }
    if !world.maps.contains_key(&player.location.map) {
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
            player.location.map = map;
            if is_hangzhou {
                player.location.x = 6_500;
                player.location.y = 8_400;
            } else {
                player.location.x = 100;
                player.location.y = 100;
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
    if !player.item_guard.item_lock_password.is_empty() {
        player.item_guard.item_lock = true;
    }
    player.actor.dead = false;
    player.actor.entity_state = EntityState::Stand;
    player.actor.relive_count = 0;
    // Source login: `m_Rank = m_Top1000.GetInt("排名", name, 0)`
    // (GameServer GameMain.cpp:17153-17154).
    player.standing.rank = world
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
    world.data.mounts.synchronize_player(player);
    world.guilds.restore_player_runtime(player);
    crate::marriage::restore_login_relationship(player);
    restore_player_location(world, player);
    crate::effects::clear_transient_effects(player);
    crate::effects::clamp_player_resources(player, &world.data.skills);
    // A save left alive at 0 life (source 回城复活 quirk) could not attack.
    let life_max = crate::effects::effective_player_stats(player, &world.data.skills).life_max;
    crate::death::repair_living_zero_life(player, life_max);
    movement::reset_runtime(player, world.movement_timer_epoch, now);
    clear_basic_attack(player);
    player.cast.pending_skill_cast = None;
    player.cast.skill_release_tail = None;
    player.cast.pending_skill_impacts.clear();
    player.cast.pending_skill_impact_budgets.clear();
    player.cast.skill_cast_attempts_this_second = 0;
}

/// Validate and migrate catalogue-backed learned-skill identities before an
/// authenticated character is visible to the world.
///
/// The migration is committed with the row revision before runtime-only
/// reconnect restoration. A failed ID/name validation therefore admits no
/// session and cannot partially rewrite the learned-skill list.
pub(crate) async fn prepare_player_for_session(
    world: &SharedWorld,
    storage_url: &str,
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
                    let mut migrated = world.data.skills.normalize_player_skills(player)?;
                    world.data.skills.normalize_player_quick_skills(player)?;
                    // Once per stage: characters saved before the free rank-1 skill
                    // grant (user decision 2026-11-20) receive it for their current
                    // 飞升 stage; the recorded stage makes later logins a no-op.
                    migrated |=
                        crate::starter_pack::skills::backfill_on_login(player, &world.data.skills);
                    // CHAR-02 repair: characters levelled while the free 生活 rank 1
                    // still counted as spent were withheld 生活点. Restore the source
                    // `CheckSpcPoint` allowance; a character already at it is untouched.
                    migrated |=
                        crate::skills::restore_life_point_allowance(player, &world.data.skills);
                    migrated
                })
            },
        )
    })
    .await?;
    let migrated = recovered_cursor || migrated_skills;
    if migrated {
        let (storage_url, account, expected, migrated_player) = (
            storage_url.to_owned(),
            account.to_owned(),
            *revision,
            player.clone(),
        );
        // A storage request (stage 3a-1b).
        let (saved, hold) = crate::session::world_job::storage::request(
            world,
            vec![migrated_player.name.clone()],
            move || db::save_player_if_revision(&storage_url, &account, expected, &migrated_player),
        )
        .await;
        drop(hold);
        *revision = saved?;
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
    let preferred = (!player.location.return_map.is_empty())
        .then_some(player.location.return_map.as_str())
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
    let (x, y) =
        if preferred.is_some() && player.location.return_x > 0 && player.location.return_y > 0 {
            (player.location.return_x, player.location.return_y)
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
    // The source clears `m_OnSale` immediately before deleting/saving the
    // character on a normal logout. Never restore a detached vending stall.
    persisted.vending.on_sale = false;
    persisted.inventory.recover_source_cursor_into_bag();
    if persisted.actor.dead {
        let (map, x, y) = source_return_destination(world, &persisted);
        persisted.location.map = map;
        persisted.location.x = x;
        persisted.location.y = y;
        relocate_blocked_player(world, &mut persisted);
    }
    // A character logging out inside a private instance is saved beside the
    // 杭州城 活动大使; the instance itself is process-local.
    if xlqy3_shared::map_key::is_instance_key(&persisted.location.map) {
        let (map, x, y) = crate::dungeon::return_point(world);
        persisted.location.map = map;
        persisted.location.x = x;
        persisted.location.y = y;
    }
    persisted
}

/// Under the caller's world lock: check that this transport still owns the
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
    let mut committed = player.clone();
    // Disconnect save: no client receives RecvSpcGetItem lines.
    let _ = super::assistant_statistics::drain_receipts(&mut committed, world);
    let mut persisted = player_for_disconnect_save(world, &committed);
    // 离线挂机: the logout time and efficiency are durable with this save.
    let now_ms = world.simulation_clock.unix_time_ms();
    crate::afk::offline::begin(
        &mut persisted,
        now_ms,
        crate::inventory::source_local_day_at(now_ms),
    );
    Ok(persisted)
}
