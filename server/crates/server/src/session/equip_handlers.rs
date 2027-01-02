use super::*;

pub(super) async fn handle_equip(
    bag_slot: u16,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    player_state_publications: &mut Vec<PlayerStatePublication>,
) -> Result<()> {
    // A world job (stage 3a, `session::world_job`).
    let mut job_out = Out::new();
    let result = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
            let writer = &mut job_out;
            let selected_item_name = player
                .inventory
                .bag
                .get(usize::from(bag_slot))
                .and_then(Option::as_ref)
                .map(|item| item.name.clone())
                .unwrap_or_default();
            let outcome = world_job::run_in(job_world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    let outcome = crate::equipment::equip_from_bag(
                        player,
                        &world.data.items,
                        bag_slot,
                        crate::inventory::source_local_day(),
                    );
                    if outcome.is_ok() {
                        crate::effects::clamp_player_resources(player, &world.data.skills);
                        world.data.mounts.synchronize_player(player);
                    }
                    outcome
                })
            });
            match outcome {
                Ok(change) => {
                    player_state_publications.push(PlayerStatePublication {
                        player: player.clone(),
                    });
                    send!(
                        writer,
                        player_action_result(
                            player,
                            ActionKind::Equip,
                            ActionResultKind::Accepted,
                            "",
                            "",
                            0,
                            0,
                            &change.name,
                            u32::from(change.quantity),
                            &player.map,
                            "",
                        )
                    );
                    send!(writer, inventory_update(player));
                    send!(writer, mount_appearance(player, &job_world.data));
                    send!(writer, attr_update_with(player, &job_world.data));
                    send!(writer, state_update_with(player, &job_world.data));
                    // Push updated authoritative Combat Power immediately so the
                    // 《魔域》-style CP emblem & center-screen surge fire on equip!
                    writer.push(Outgoing::v3_state());
                }
                Err(error) => send!(
                    writer,
                    player_action_result(
                        player,
                        ActionKind::Equip,
                        ActionResultKind::Rejected,
                        "",
                        "",
                        0,
                        0,
                        &selected_item_name,
                        0,
                        &player.map,
                        error.0,
                    )
                ),
            }
            Ok(())
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

pub(super) async fn handle_unequip(
    equip_slot: u8,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    player_state_publications: &mut Vec<PlayerStatePublication>,
) -> Result<()> {
    // A world job (stage 3a, `session::world_job`).
    let mut job_out = Out::new();
    let result = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
            let writer = &mut job_out;
            let outcome = world_job::run_in(job_world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    let outcome = crate::equipment::unequip_to_bag(
                        player,
                        &world.data.items,
                        equip_slot,
                        crate::inventory::source_local_day(),
                    );
                    if outcome.is_ok() {
                        crate::effects::clamp_player_resources(player, &world.data.skills);
                        world.data.mounts.synchronize_player(player);
                    }
                    outcome
                })
            });
            match outcome {
                Ok(change) => {
                    if !player.is_mounted() {
                        movement::reset_run(player);
                        clear_basic_attack(player);
                    }
                    player_state_publications.push(PlayerStatePublication {
                        player: player.clone(),
                    });
                    send!(
                        writer,
                        player_action_result(
                            player,
                            ActionKind::Unequip,
                            ActionResultKind::Accepted,
                            "",
                            "",
                            0,
                            0,
                            &change.name,
                            u32::from(change.quantity),
                            &player.map,
                            "",
                        )
                    );
                    send!(writer, inventory_update(player));
                    send!(writer, mount_appearance(player, &job_world.data));
                    send!(writer, attr_update_with(player, &job_world.data));
                    send!(writer, state_update_with(player, &job_world.data));
                    writer.push(Outgoing::v3_state());
                }
                Err(error) => send!(
                    writer,
                    rejected_player_action(player, ActionKind::Unequip, "", "", error.0)
                ),
            }
            Ok(())
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}
