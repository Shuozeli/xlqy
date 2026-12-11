use crate::session::Out;
use crate::world::companion_control::Order;
use std::time::{Duration, Instant};
use xlqy3_shared::models::{PlayerState, S2cMsg};

#[cfg(test)]
pub(in crate::session) async fn handle(
    player: &mut PlayerState,
    world: &crate::world::SharedWorld,
    map_id: &str,
    order: Order<'_>,
    now: Instant,
    writer: &mut Out,
) -> anyhow::Result<()> {
    let mut job_out = Out::new();
    let result = crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            let writer = &mut job_out;
            handle_in(player, job_world, map_id, order, now, writer)
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

pub(in crate::session) fn handle_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    map_id: &str,
    order: Order<'_>,
    now: Instant,
    writer: &mut Out,
) -> anyhow::Result<()> {
    // Revalidate before cancelling a pending activity: stale-map messages must
    // not change the new scene. Original MouseDown rejects dead players/scripts.
    if player.actor.dead
        || player.pools.life <= 0
        || player.location.map != map_id
        || world.task_dialogues.contains_key(&player.name)
    {
        return Ok(());
    }
    // KmNpc::CancelCont consumes the first click while gathering/peeling.
    if let Some(cancelled) =
        super::super::interrupt_pending_resource_action(player, "interrupted-by-action")
    {
        super::super::enter_current_stand_state_in(player, world);
        return super::super::write_s2c_messages(
            writer,
            &[
                cancelled,
                super::super::state_update_with(player, &world.data),
            ],
        );
    }
    // GameMain refuses cancellation during the final 25 source activations.
    if player
        .cast
        .pending_skill_cast
        .as_ref()
        .is_some_and(|cast| cast.ready_at.saturating_duration_since(now) <= Duration::from_secs(1))
    {
        return Ok(());
    }
    let result = {
        let result = world.control_companions(player, map_id, order);
        if result.is_ok() {
            // GameMain.cpp:667/700: the Shift branch leaves `m_Spc.m_Object`
            // NULL, so a later idle pass cannot re-adopt an older click.
            world.set_combat_object(player, map_id, "");
        }
        result
    };
    match result {
        Ok(_) => {
            super::super::clear_basic_attack(player);
            // The helper has its own MainLoop. A companion-only order does not
            // masquerade as owner movement or fabricate an assistant stop.
            super::super::write_s2c_messages(
                writer,
                &[super::super::state_update_with(player, &world.data)],
            )
        }
        Err(reason) => super::super::write_s2c_messages(
            writer,
            &[S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text: xlqy3_shared::tr!(fmt "无法指挥宠物：{reason}"),
            }],
        ),
    }
}

#[cfg(test)]
pub(in crate::session) async fn select_combat_object(
    player: &mut PlayerState,
    world: &crate::world::SharedWorld,
    map_id: &str,
    target_id: &str,
) {
    crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            select_combat_object_in(player, job_world, map_id, target_id)
        })
    })
    .await
}

/// Plain left click (`GameMain.cpp:667-686`): replace the owner's combat
/// object. This is selection only: the owner still approaches and attacks
/// through the ordinary movement/attack path, while owned AI may adopt it.
pub(in crate::session) fn select_combat_object_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    map_id: &str,
    target_id: &str,
) {
    if player.location.map != map_id {
        return;
    }
    world.set_combat_object(player, map_id, target_id);
}
