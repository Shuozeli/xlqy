//! 冰刃溅射 of a mythic pet: what a hit does to the monsters around its target.

use super::*;

/// Strike the monsters around the one `hit` struck and tell the player. The
/// caller publishes what comes back.
pub(super) async fn strike(
    hit: &S2cMsg,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<Vec<crate::combat::AttackPublication>> {
    let results = crate::combat::splash(hit, player, world).await?;
    let killed = results.iter().any(|result| result.killed);
    let mut publications = Vec::new();
    for result in results {
        writer.push(Outgoing::Message(result.action_result));
        let events = result.direct_events.into_iter();
        events.for_each(|event| writer.push(Outgoing::Message(event)));
        if result.leveled_up {
            let level = result.new_level;
            let base_pts = player.base_pts;
            writer.push(Outgoing::Message(S2cMsg::LevelUp { level, base_pts }));
            let effect = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    level_effect::publish_player_level_effect_in(player, world)
                })
            });
            writer.push(Outgoing::Message(effect.await));
        }
        publications.extend(result.publication);
    }
    if killed {
        let attributes = attr_update(player, world).await;
        writer.push(Outgoing::Message(attributes));
    }
    Ok(publications)
}
