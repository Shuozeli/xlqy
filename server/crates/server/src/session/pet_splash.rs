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
    let mut publications: Vec<crate::combat::AttackPublication> = Vec::new();
    for mut result in results {
        let mut pub_entry = result.publication.take();
        let moon_box_recheck = if result.killed {
            match world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    run_moon_box_kill_recheck_in(player, job_world, &result.npc_name)
                })
            })
            .await
            {
                Ok(advance) => advance,
                Err(error) => {
                    if let Some(p) = pub_entry.take() {
                        p.rollback(world).await;
                    }
                    for p in publications {
                        p.rollback(world).await;
                    }
                    return Err(error);
                }
            }
        } else {
            None
        };
        if let Some(advance) = &moon_box_recheck {
            if let Some(p) = pub_entry.as_mut() {
                for message in moon_box_recheck_public_messages(advance) {
                    p.push_public_event(message);
                }
            }
        }
        writer.push(Outgoing::Message(result.action_result));
        let events = result.direct_events.into_iter();
        events.for_each(|event| writer.push(Outgoing::Message(event)));
        if let Some(advance) = &moon_box_recheck {
            let task_data =
                world_job::on_world(world, |job_world| std::sync::Arc::clone(&job_world.data))
                    .await;
            for message in moon_box_recheck_direct_messages(player, &task_data, advance) {
                writer.push(Outgoing::Message(message));
            }
        }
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
        publications.extend(pub_entry);
    }
    if killed {
        let attributes = attr_update(player, world).await;
        writer.push(Outgoing::Message(attributes));
    }
    Ok(publications)
}
