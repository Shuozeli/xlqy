use crate::world::{companion_control::Order, SharedWorld};
use std::time::{Duration, Instant};
use xlqy3_shared::models::{PlayerState, S2cMsg};

pub(in crate::session) async fn handle(
    player: &mut PlayerState,
    world: &SharedWorld,
    map_id: &str,
    order: Order<'_>,
    now: Instant,
    writer: &mut (impl tokio::io::AsyncWrite + Unpin),
) -> anyhow::Result<()> {
    // Revalidate before cancelling a pending activity: stale-map messages must
    // not change the new scene. Original MouseDown rejects dead players/scripts.
    if player.dead
        || player.life <= 0
        || player.map != map_id
        || world.lock().await.task_dialogues.contains_key(&player.name)
    {
        return Ok(());
    }
    // KmNpc::CancelCont consumes the first click while gathering/peeling.
    if let Some(cancelled) =
        super::super::interrupt_pending_resource_action(player, "interrupted-by-action")
    {
        super::super::enter_current_stand_state(player, world).await;
        return super::super::write_s2c_messages(
            writer,
            &[cancelled, super::super::state_update(player, world).await],
        )
        .await;
    }
    // GameMain refuses cancellation during the final 25 source activations.
    if player
        .pending_skill_cast
        .as_ref()
        .is_some_and(|cast| cast.ready_at.saturating_duration_since(now) <= Duration::from_secs(1))
    {
        return Ok(());
    }
    let result = {
        let mut world = world.lock().await;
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
                &[super::super::state_update(player, world).await],
            )
            .await
        }
        Err(reason) => {
            super::super::write_s2c_messages(
                writer,
                &[S2cMsg::Chat {
                    channel: xlqy3_shared::chat_channel::SYSTEM,
                    from: String::new(),
                    to: String::new(),
                    text: xlqy3_shared::tr!(fmt "无法指挥宠物：{reason}"),
                }],
            )
            .await
        }
    }
}

/// Plain left click (`GameMain.cpp:667-686`): replace the owner's combat
/// object. This is selection only: the owner still approaches and attacks
/// through the ordinary movement/attack path, while owned AI may adopt it.
pub(in crate::session) async fn select_combat_object(
    player: &mut PlayerState,
    world: &SharedWorld,
    map_id: &str,
    target_id: &str,
) {
    if player.map != map_id {
        return;
    }
    world
        .lock()
        .await
        .set_combat_object(player, map_id, target_id);
}
