//! XLQY 3.0 `C2sMsg::V3Action` session dispatcher extracted out of `session.rs`.
//!
//! An action is one piece of work on the live player (`session::world_job`):
//! nothing else changes the player between reading and writing it.

use anyhow::Result;
use xlqy3_shared::models::{PlayerState, S2cMsg};
use xlqy3_shared::v3::codec::{V3ActionKind, V3EquipFilterWire};

use super::{
    attr_update_with, inventory_update, mount_appearance, prepare_source_task_teleport_in,
    state_update_with, world_job, write_s2c_messages, Out, Outgoing, SessionTeleportPublication,
    TeleportPublication,
};
use crate::world::{SharedWorld, World};

/// Read `name`'s 3.0 record before that character enters the world. When it
/// cannot be read the login fails: playing on with an empty record would
/// lose the 3.0 bag at the next save.
pub(super) async fn load_record(
    world: &SharedWorld,
    storage_url: &str,
    account: &str,
    name: &str,
) -> Result<()> {
    if world.lease().await.v3.knows(name) {
        return Ok(());
    }
    let stored = {
        let (storage_url, account, name) =
            (storage_url.to_owned(), account.to_owned(), name.to_owned());
        crate::runtime::storage_blocking(move || {
            crate::db::load_v3_record(&storage_url, &account, &name)
        })
        .await
    };
    let stored = stored.map_err(|error| {
        tracing::error!(player = name, %error, "the 3.0 record cannot be read");
        anyhow::anyhow!(xlqy3_shared::tr!("角色数据读取失败，请稍后再试"))
    })?;
    let mut world = world.lease().await;
    world.v3.install_player(account, name, stored);
    Ok(())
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
            writer.push(Outgoing::Message(if ok {
                xlqy3_shared::chat_channel::system_text(message.clone())
            } else {
                xlqy3_shared::chat_channel::refusal(message.clone())
            }));
        }
        writer.push(Outgoing::v3_answer(ok, message));
        return Ok(());
    }

    let page = (action == V3ActionKind::SecretRealmTravel)
        .then(|| crate::v3_service::dungeon_page(&param_str))
        .flatten();
    if let Some(page) = page {
        // A dungeon has no place to walk into: its page offers the levels.
        let opened = world_job::run(world, player, |world, name| {
            world_job::with_player(world, name, |world, player| {
                crate::rewards::session::open_remote_in(player, world, page)
            })
        })
        .await;
        for frame in opened.frames {
            writer.push(Outgoing::Encoded(frame));
        }
        return Ok(());
    }

    let mut out = Out::new();
    let result = world_job::run(world, player, |world, name| {
        world_job::with_player(world, name, |world, player| {
            run_action(
                player,
                world,
                &mut out,
                teleport_publications,
                session_teleport_publications,
                action,
                &param_str,
                param_u64,
                min_tier,
                min_affixes,
                min_gold_affixes,
                filter,
            )
        })
    })
    .await;
    writer.append(&mut out);
    result
}

/// The action itself, on the live player.
#[allow(clippy::too_many_arguments)]
fn run_action(
    player: &mut PlayerState,
    world: &mut World,
    out: &mut Out,
    teleport_publications: &mut Vec<TeleportPublication>,
    session_teleport_publications: &mut Vec<SessionTeleportPublication>,
    action: V3ActionKind,
    param_str: &str,
    param_u64: u64,
    min_tier: u8,
    min_affixes: u8,
    min_gold_affixes: u8,
    filter: V3EquipFilterWire,
) -> Result<()> {
    let now_ms = world.simulation_clock.unix_time_ms();
    let data = std::sync::Arc::clone(&world.data);
    let gold_before = player.gold;
    let numen_before = player.numen;
    let title_before = (player.active_title.clone(), player.active_title_tier);
    let bonuses_before = player.title_bonuses;
    let cosmetics_before = player.cosmetics.clone();
    let inv_before = player.inventory.clone();
    let timed_realms_before = world
        .v3
        .players
        .get(&player.name)
        .map(|rec| rec.timed_realms.clone());
    // 3.0.8 PK / red-name gate for V3 travel, gacha, recycle, craft, and enchant actions.
    // In-place timed secret-realm renewal performs no teleport, so it is permitted under feud-lock.
    let allow_in_place_renewal = action == V3ActionKind::SecretRealmTravel
        && crate::v3_service::V3RuntimeService::is_in_place_timed_realm_renewal(
            player,
            crate::v3_config::current(),
            param_str,
            param_u64,
        );
    let pk_refusal = if allow_in_place_renewal {
        None
    } else {
        super::pk_guards::v3_action_refusal(player, action)
    };
    // The dead and those with a stall hear of that first.
    let land_refusal =
        (action == V3ActionKind::LandScrollTravel && !player.dead && !player.on_sale)
            .then(|| crate::travel_scrolls::land_refusal(player, world))
            .flatten();
    let (state, teleport, mut inventory_changed, pet_or_mount_changed) = {
        let v3 = &mut world.v3;
        if let Some(reason) = pk_refusal {
            let st = v3.build_wire_summary(player, now_ms, false, reason);
            (st, None, false, false)
        } else if matches!(
            action,
            V3ActionKind::ListEquipToStall
                | V3ActionKind::ListStackToStall
                | V3ActionKind::WearEquipment
        ) {
            let st = v3.build_wire_summary(
                player,
                now_ms,
                false,
                xlqy3_shared::tr!("百宝囊已合并至背包，请直接在背包中穿戴或摆摊").into(),
            );
            (st, None, false, false)
        } else if action == V3ActionKind::RevertBody {
            let today = crate::inventory::source_local_day_at(now_ms);
            let reverted = crate::equipment::revert_body_transform(player, &data.items, today);
            let msg = if reverted {
                xlqy3_shared::tr!("已解除变身")
            } else {
                xlqy3_shared::tr!("当前未处于变身状态")
            };
            let st = v3.build_wire_summary(player, now_ms, reverted, msg.to_string());
            (st, None, reverted, reverted)
        } else if matches!(
            action,
            V3ActionKind::UnlockCosmetic | V3ActionKind::ApplyCosmetic
        ) {
            let cfg = crate::v3_config::current();
            v3.ensure_player_record(player);
            let pname = player.name.clone();
            let (ok, message) = if action == V3ActionKind::UnlockCosmetic {
                v3.handle_unlock_cosmetic(player, cfg, &pname, param_str)
            } else {
                v3.handle_apply_cosmetic(player, &data.pets, cfg, &pname, param_str)
            };
            let _ = v3.sync_player_titles(player, now_ms);
            let st = v3.build_wire_summary(player, now_ms, ok, message);
            (st, None, false, false)
        } else if let Some(refusal) = land_refusal {
            let st = v3.build_wire_summary(player, now_ms, false, refusal.text);
            (st, None, false, false)
        } else {
            let mut rng = rand::thread_rng();
            let (st, tp) = v3.handle_session_action_with_filter(
                player,
                &data.items,
                now_ms,
                action,
                param_str,
                param_u64,
                min_tier,
                min_affixes,
                min_gold_affixes,
                filter,
                &mut rng,
            );
            // A repair or an enchantment changes what worn items give.
            let worn_changed = !player.inventory.equip.is_same(&inv_before.equip);
            if worn_changed {
                let today = crate::inventory::source_local_day_at(now_ms);
                crate::equipment::recalculate_player(player, &data.items, today);
            }
            (st, tp, false, worn_changed)
        }
    };
    let (mut ok, mut message) = (state.ok, state.message);
    if !inventory_changed
        && (!player.inventory.bag.is_same(&inv_before.bag)
            || !player.inventory.store.is_same(&inv_before.store)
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

    let cosmetics_changed = player.cosmetics != cosmetics_before;
    if cosmetics_changed {
        crate::equipment::project_source_equipment_appearance(player, &data.items);
        data.mounts.synchronize_player(player);
        inventory_changed = true;
    }

    let title_changed =
        player.active_title != title_before.0 || player.active_title_tier != title_before.1;
    let player_mutated = teleport.is_some()
        || pet_or_mount_changed
        || cosmetics_changed
        || inventory_changed
        || title_changed
        || player.gold != gold_before
        || player.numen != numen_before
        || player.title_bonuses != bonuses_before;

    if player_mutated {
        let mut teleport_refunded = false;
        {
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
            if pet_or_mount_changed {
                world.sync_owned_pet(player);
                out.push(Outgoing::Message(attr_update_with(player, &world.data)));
                out.push(Outgoing::Message(state_update_with(player, &world.data)));
                let view = crate::world::player_view(player, &world.data);
                if let Some(map) = world.maps.get(&player.map) {
                    map.broadcast(S2cMsg::NpcChanged { npc: view });
                }
            } else if cosmetics_changed {
                world.sync_owned_pet(player);
                out.push(Outgoing::Message(mount_appearance(player, &world.data)));
                let view = crate::world::player_view(player, &world.data);
                if let Some(map) = world.maps.get(&player.map) {
                    map.broadcast(S2cMsg::NpcChanged { npc: view });
                }
            }
            if let Some((dest_map, dest_x, dest_y)) = teleport {
                world.ensure_map_populated(&dest_map);
                if !world.maps.contains_key(&dest_map) {
                    // Destination map is not loaded: refund charged scroll fee & restore timed tickets.
                    if player.gold != gold_before {
                        player.gold = gold_before;
                        if world.online.contains_key(&player.name) {
                            world.online.insert(player.name.clone(), player.clone());
                        }
                    }
                    if let Some(rec) = world.v3.players.get_mut(&player.name) {
                        if let Some(prev) = timed_realms_before.as_ref() {
                            if rec.timed_realms != *prev {
                                rec.timed_realms = prev.clone();
                                world.v3.unsaved.record(rec);
                            }
                        }
                    }
                    teleport_refunded = true;
                } else {
                    for closed in crate::world::task_dialogues::end_for_travel(world, player) {
                        out.push(Outgoing::Message(closed));
                    }
                    let before_tp = player.clone();
                    player.map = dest_map.clone();
                    player.x = dest_x;
                    player.y = dest_y;
                    if world.online.contains_key(&player.name) {
                        world.online.insert(player.name.clone(), player.clone());
                    }
                    prepare_source_task_teleport_in(
                        &before_tp,
                        player,
                        "v3-scroll",
                        world,
                        out,
                        teleport_publications,
                        session_teleport_publications,
                    )?;
                    // Stop any running 仙侣助手 if teleporting into a 华中 map where AFK is disallowed.
                    if let Err(afk_err) = crate::v3_rules::can_use_afk_on_map(&player.map) {
                        if let Some(rt) = world.assistant_runtimes.get_mut(&player.name) {
                            if rt.phase != crate::assistant::Phase::Idle {
                                let _ = rt.stop(crate::assistant::StopReason::ExclusiveActivity);
                                out.push(Outgoing::Message(crate::assistant::snapshot(
                                    rt,
                                    &player.assistant_profile,
                                )));
                                out.push(Outgoing::Message(S2cMsg::Chat {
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
            if title_changed && !pet_or_mount_changed && !cosmetics_changed {
                let view = crate::world::player_view(player, &world.data);
                if let Some(map) = world.maps.get(&player.map) {
                    map.broadcast(S2cMsg::NpcChanged { npc: view });
                }
            }
        }
        if teleport_refunded {
            ok = false;
            message = xlqy3_shared::tr!("目标地图暂未开放，未扣除任何费用").into();
        }
    }

    if inventory_changed {
        out.push(Outgoing::Message(inventory_update(player)));
    }
    if !message.is_empty() {
        out.push(Outgoing::Message(S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: message.clone(),
        }));
    }
    if player.gold != gold_before {
        out.push(Outgoing::Message(S2cMsg::GoldUpdate {
            gold: player.gold,
            store_gold: player.store_gold,
        }));
    }
    if !pet_or_mount_changed
        && (player.title_bonuses != bonuses_before || player.numen != numen_before)
    {
        out.push(Outgoing::Message(state_update_with(player, &data)));
    }
    out.push(Outgoing::v3_answer(ok, message));
    Ok(())
}

/// Exact chat command fallback (`解除变身` / `/解除变身`) so clients without
/// the 3.0.7 button can also clear a transformed body stuck by `ChangeBody`/`SetBody`.
pub(super) async fn handle_revert_body_chat_command(
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    text: &str,
) -> Result<bool> {
    if !matches!(text.trim(), "解除变身" | "/解除变身") {
        return Ok(false);
    }
    let mut out = Out::new();
    world_job::run(world, player, |world, name| {
        world_job::with_player(world, name, |world, player| {
            let now_ms = world.simulation_clock.unix_time_ms();
            let today = crate::inventory::source_local_day_at(now_ms);
            let data = std::sync::Arc::clone(&world.data);
            let reverted = crate::equipment::revert_body_transform(player, &data.items, today);
            if reverted {
                crate::effects::clamp_player_resources(player, &data.skills);
                data.mounts.synchronize_player(player);
                if world.online.contains_key(&player.name) {
                    world.online.insert(player.name.clone(), player.clone());
                }
                world.sync_owned_pet(player);
                out.push(Outgoing::Message(attr_update_with(player, &data)));
                out.push(Outgoing::Message(state_update_with(player, &data)));
                out.push(Outgoing::Message(inventory_update(player)));
                let view = crate::world::player_view(player, &data);
                if let Some(map) = world.maps.get(&player.map) {
                    map.broadcast(S2cMsg::NpcChanged { npc: view });
                }
                out.push(Outgoing::Message(xlqy3_shared::chat_channel::system_text(
                    xlqy3_shared::tr!("已解除变身"),
                )));
            } else {
                out.push(Outgoing::Message(xlqy3_shared::chat_channel::system_text(
                    xlqy3_shared::tr!("当前未处于变身状态"),
                )));
            }
        })
    })
    .await;
    writer.append(&mut out);
    Ok(true)
}
