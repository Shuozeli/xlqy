//! XLQY 3.0 `C2sMsg::V3Action` session dispatcher extracted out of `session.rs`.

use anyhow::Result;
use xlqy3_shared::models::{PlayerState, S2cMsg};
use xlqy3_shared::v3::codec::{V3ActionKind, V3EquipFilterWire};

use super::{
    attr_update_with, inventory_update, prepare_source_task_teleport_in, state_update_with,
    write_s2c_messages, Out, Outgoing, SessionTeleportPublication, TeleportPublication,
};
use crate::lock_manager::{LockKey, LockPlan};
use crate::world::SharedWorld;

/// Conservative 2PL pre-declaration: compute the exact Read (`Shared`) and
/// Write (`Exclusive`) lock set for a `C2sMsg::V3Action` before touching any
/// state.
fn plan_v3_action_locks(
    player: &PlayerState,
    action: V3ActionKind,
    param_str: &str,
) -> LockPlan {
    let mut plan = LockPlan::new();
    let is_summon_pet = action == V3ActionKind::Status
        && (param_str == "summon_pet" || param_str.starts_with("summon_pet:"));
    let is_read_only = action == V3ActionKind::Status && !is_summon_pet;
    if is_read_only {
        plan = plan.read(LockKey::V3Player(player.name.clone()));
    } else {
        plan = plan
            .write(LockKey::Player(player.name.clone()))
            .write(LockKey::V3Player(player.name.clone()));
        if is_summon_pet {
            plan = plan.read(LockKey::Map(player.map.clone()));
        }
    }
    plan
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn handle_v3_action(
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    teleport_publications: &mut Vec<TeleportPublication>,
    session_teleport_publications: &mut Vec<SessionTeleportPublication>,
    action: V3ActionKind,
    param_str: String,
    param_u64: u64,
    min_tier: u8,
    min_affixes: u8,
    min_gold_affixes: u8,
    filter: V3EquipFilterWire,
) -> Result<()> {
    if action == V3ActionKind::TowerChallenge {
        let attempt = crate::session::instance::enter_tower(player, world).await?;
        write_s2c_messages(writer, &attempt.messages)?;
        let (ok, message) = match attempt.result {
            Ok(msg) => (true, msg),
            Err(err) => (false, err),
        };
        if !message.is_empty() {
            writer.push(Outgoing::Message(S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text: message.clone(),
            }));
        }
        let _v3_guard = world
            .locks()
            .acquire_exclusive(crate::lock_manager::LockKey::V3Player(player.name.clone()))
            .await;
        let now_ms = world.simulation_clock().unix_time_ms();
        let st = world.v3().lock().build_wire_state(player, now_ms, ok, message);
        let frame = xlqy3_shared::v3::codec::encode_state_frame(&st);
        writer.push(Outgoing::Encoded(frame));
        return Ok(());
    }

    // Conservative 2PL + Wound-Wait: pre-compute all Read/Write locks before
    // executing any V3 economy / bag / gacha / alchemy / combat-finder logic.
    let lock_plan = plan_v3_action_locks(player, action, &param_str);
    let _v3_guard = world.locks().acquire(lock_plan).await;
    let now_ms = world.simulation_clock().unix_time_ms();
    let data = world.data().await;
    let gold_before = player.gold;
    let numen_before = player.numen;
    let title_before = (player.active_title.clone(), player.active_title_tier);
    let bonuses_before = player.title_bonuses;
    let inv_before = player.inventory.clone();
    let is_summon_pet = action == V3ActionKind::Status
        && (param_str == "summon_pet" || param_str.starts_with("summon_pet:"));
    let (mut state, teleport, mut inventory_changed, pet_or_mount_changed) = {
        let mut v3 = world.v3().lock();
        if matches!(
            action,
            V3ActionKind::ListEquipToStall | V3ActionKind::ListStackToStall
        ) {
            let (st, inv_changed) = v3.handle_stall_list_action(
                player,
                &data.items,
                now_ms,
                action,
                &param_str,
                param_u64,
            );
            (st, None, inv_changed, false)
        } else if is_summon_pet {
            let name_hint = param_str.strip_prefix("summon_pet:").unwrap_or("");
            let (st, changed) =
                v3.handle_summon_v3_pet(player, &data.items, now_ms, param_u64, name_hint);
            (st, None, changed, changed)
        } else {
            let had_broken_equip = action == V3ActionKind::MaterialRepair
                && player
                    .inventory
                    .equip
                    .iter()
                    .flatten()
                    .any(|it| it.wear_max > 0 && it.wear == 0);
            let mut rng = rand::thread_rng();
            let (st, tp) = v3.handle_session_action_with_filter(
                player,
                now_ms,
                action,
                &param_str,
                param_u64,
                min_tier,
                min_affixes,
                min_gold_affixes,
                filter,
                &mut rng,
            );
            let repaired_broken = had_broken_equip
                && player
                    .inventory
                    .equip
                    .iter()
                    .flatten()
                    .all(|it| it.wear_max <= 0 || it.wear > 0);
            if repaired_broken {
                crate::equipment::recalculate_player(
                    player,
                    &data.items,
                    crate::inventory::source_local_day(),
                );
            }
            (st, tp, false, repaired_broken)
        }
    };
    if !inventory_changed
        && (!player.inventory.bag.is_same(&inv_before.bag)
            || !player.inventory.equip.is_same(&inv_before.equip))
    {
        inventory_changed = true;
    }
    if pet_or_mount_changed {
        crate::effects::clamp_player_resources(player, &data.skills);
        data.mounts.synchronize_player(player);
    }
    if inventory_changed {
        for slot in player.inventory.sale.iter_mut().flatten() {
            crate::v3_service::V3RuntimeService::refresh_slot_v3_timers(slot, now_ms);
        }
    }

    // Release the V3/Player lock set before lazily populating a destination map
    // so we never nest a higher-tier `LockKey::Map` acquisition inside
    // `LockKey::Player`/`V3Player`.
    drop(_v3_guard);

    // If a V3 scroll triggered a teleport, lazily populate the destination map
    // outside `world.lease()` and acquire the pre-computed cross-map transfer
    // LockPlan (`Write(Map(from)) + Write(Map(to)) + Write(Player)`).
    let _transfer_guard = if let Some((ref dest_map, _, _)) = teleport {
        crate::world::ensure_map_populated_async(world, dest_map).await;
        let plan = crate::world::plan_cross_map_transfer(&player.name, &player.map, dest_map);
        Some(world.locks().acquire(plan).await)
    } else {
        None
    };

    let title_changed =
        player.active_title != title_before.0 || player.active_title_tier != title_before.1;
    let player_mutated = teleport.is_some()
        || pet_or_mount_changed
        || inventory_changed
        || title_changed
        || player.gold != gold_before
        || player.numen != numen_before
        || player.title_bonuses != bonuses_before;

    let mut job_out = Out::new();
    let result = if player_mutated {
        let mut teleport_refunded = false;
        let res = {
            let mut job_world = world.lease().await;
            if job_world.online.contains_key(&player.name) {
                job_world.online.insert(player.name.clone(), player.clone());
            }
            if pet_or_mount_changed {
                job_world.sync_owned_pet(player);
                job_out.push(Outgoing::Message(attr_update_with(player, &job_world.data)));
                job_out.push(Outgoing::Message(state_update_with(player, &job_world.data)));
                let view = crate::world::player_view(player, &job_world.data);
                if let Some(map) = job_world.maps.get(&player.map) {
                    map.broadcast(S2cMsg::NpcChanged { npc: view });
                }
            }
            if let Some((dest_map, dest_x, dest_y)) = teleport {
                job_world.ensure_map_populated(&dest_map);
                if !job_world.maps.contains_key(&dest_map) {
                    // Destination map is not loaded: refund charged scroll fee below.
                    if player.gold != gold_before {
                        player.gold = gold_before;
                        if job_world.online.contains_key(&player.name) {
                            job_world.online.insert(player.name.clone(), player.clone());
                        }
                    }
                    teleport_refunded = true;
                } else {
                    let before_tp = player.clone();
                    player.map = dest_map.clone();
                    player.x = dest_x;
                    player.y = dest_y;
                    if job_world.online.contains_key(&player.name) {
                        job_world.online.insert(player.name.clone(), player.clone());
                    }
                    prepare_source_task_teleport_in(
                        &before_tp,
                        player,
                        "v3-scroll",
                        &mut job_world,
                        &mut job_out,
                        teleport_publications,
                        session_teleport_publications,
                    )?;
                    // Stop any running 仙侣助手 if teleporting into a 华中 map where AFK is disallowed.
                    if let Err(afk_err) = crate::v3_rules::can_use_afk_on_map(&player.map) {
                        if let Some(rt) = job_world.assistant_runtimes.get_mut(&player.name) {
                            if rt.phase != crate::assistant::Phase::Idle {
                                let _ = rt.stop(crate::assistant::StopReason::ExclusiveActivity);
                                job_out.push(Outgoing::Message(crate::assistant::snapshot(
                                    rt,
                                    &player.assistant_profile,
                                )));
                                job_out.push(Outgoing::Message(S2cMsg::Chat {
                                    channel: xlqy3_shared::chat_channel::SYSTEM,
                                    from: String::new(),
                                    to: String::new(),
                                    text: afk_err,
                                }));
                            }
                        }
                    }
                }
            }
            if title_changed && !pet_or_mount_changed {
                let view = crate::world::player_view(player, &job_world.data);
                if let Some(map) = job_world.maps.get(&player.map) {
                    map.broadcast(S2cMsg::NpcChanged { npc: view });
                }
            }
            Ok(())
        };
        if teleport_refunded {
            let mut v3_guard = world.v3().lock();
            let v3 = &mut *v3_guard;
            if let Some(rec) = v3.players.get_mut(&player.name) {
                rec.money = gold_before;
                let _ = v3.store.save_player(rec, now_ms);
            }
            state = v3.build_wire_state(
                player,
                now_ms,
                false,
                xlqy3_shared::tr!("目标地图暂未开放，未扣除任何费用").into(),
            );
        }
        res
    } else {
        Ok(())
    };

    if inventory_changed {
        job_out.push(Outgoing::Message(inventory_update(player)));
    }
    if !state.message.is_empty() {
        job_out.push(Outgoing::Message(S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: state.message.clone(),
        }));
    }
    if player.gold != gold_before {
        job_out.push(Outgoing::Message(S2cMsg::GoldUpdate {
            gold: player.gold,
            store_gold: player.store_gold,
        }));
    }
    if !pet_or_mount_changed
        && (player.title_bonuses != bonuses_before || player.numen != numen_before)
    {
        job_out.push(Outgoing::Message(state_update_with(player, &data)));
    }
    job_out.push(Outgoing::Encoded(
        xlqy3_shared::v3::codec::encode_state_frame(&state),
    ));
    writer.append(&mut job_out);
    result
}
