use crate::session::Out;
use crate::{
    assistant::medicine::{self, Decision},
    world::{SessionVisibility, SharedWorld, World},
};
use anyhow::Result;
use xlqy3_shared::models::{PlayerState, ASSISTANT_CONFIG_SCHEMA_VERSION};

pub(in crate::session) type EvaluatedMedicine = (Decision, Option<(u8, String)>, Option<u64>);

/// Evaluate medicine/chat callbacks inside an existing world lease.
pub(in crate::session) fn evaluate_in(
    player: &PlayerState,
    world: &mut World,
    now_ms: u64,
) -> Option<EvaluatedMedicine> {
    if player.assistant_profile.schema_version != ASSISTANT_CONFIG_SCHEMA_VERSION {
        return None;
    }
    let observation = medicine::observe(player, &world.data.items, &world.data.skills);
    let runtime = world
        .assistant_runtimes
        .entry(player.name.clone())
        .or_default();
    let decision = runtime.medicine_tick(
        now_ms,
        &player.assistant_profile.config.medicine,
        &observation,
        &player.inventory,
    );
    let chat = decision
        .as_ref()
        .and_then(|_| runtime.chat_callback(&player.assistant_profile.config.chat));
    let callback_counter = runtime.pending_main_loop_counter(now_ms);
    Some((decision?, chat, callback_counter))
}

#[allow(clippy::too_many_arguments)]
pub(in crate::session) async fn finish_decision(
    evaluated: EvaluatedMedicine,
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
    now_ms: u64,
) -> Result<Option<u64>> {
    let (decision, chat, callback_counter) = evaluated;
    if let Some((channel, text)) = chat {
        // Original MainLoop AutoChat precedes death, medicine and m_Running.
        // Use the normal scoped chat router (including mute/team/guild rules).
        super::super::deliver_source_chat(player, world, writer, channel, text, String::new())
            .await?;
    }
    if let Decision::Use(_, request) = decision {
        super::execute::execute(
            request,
            account,
            revision,
            player,
            world,
            storage_url,
            writer,
            map_rx,
            visibility,
            now_ms,
        )
        .await?;
    }
    if let Some(runtime) = world.lease().await.assistant_runtimes.get_mut(&player.name) {
        runtime.finish_medicine_callback(player.dead);
    }
    Ok(callback_counter)
}

#[allow(dead_code, clippy::too_many_arguments)]
pub(in crate::session) async fn tick(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
    now_ms: u64,
) -> Result<Option<u64>> {
    // An unsupported persisted version is not permission to execute its fields.
    if player.assistant_profile.schema_version != ASSISTANT_CONFIG_SCHEMA_VERSION {
        return Ok(None);
    }
    let evaluated =
        crate::session::world_job::on_world(world, |job_world| evaluate_in(player, job_world, now_ms))
            .await;
    let Some(evaluated) = evaluated else {
        return Ok(None);
    };
    finish_decision(
        evaluated,
        account,
        revision,
        player,
        world,
        storage_url,
        writer,
        map_rx,
        visibility,
        now_ms,
    )
    .await
}
