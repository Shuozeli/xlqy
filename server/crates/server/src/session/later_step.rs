//! Step two of an event that waited for storage or a worker: a turn of its
//! own in the character's session.

use super::outgoing::push_batch;
use super::{assistant_cast, assistant_motion, world_job, Out, SessionVisibility};
use crate::world::{LaterStep, MapSubscription, SharedWorld};
use anyhow::Result;
use xlqy3_shared::models::{PlayerState, S2cMsg};

#[allow(clippy::too_many_arguments)]
pub(super) async fn take(
    step: LaterStep,
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<MapSubscription>,
    visibility: &mut SessionVisibility,
) -> Result<Vec<S2cMsg>> {
    match step {
        LaterStep::Frame(frame) => {
            writer.push(super::Outgoing::Encoded(frame));
            Ok(Vec::new())
        }
        LaterStep::V3Changed => {
            let changed = super::v3_state::V3State::ChangedNow;
            writer.push(super::Outgoing::V3State(changed));
            Ok(Vec::new())
        }
        LaterStep::Use(then) => Ok(world_job::run(world, player, |world, name| {
            world_job::with_player(world, name, |world, player| {
                let reply = then(world, player);
                if reply.changed {
                    world.snapshot_player_nonblocking(account, revision, player);
                }
                reply.messages
            })
        })
        .await),
        LaterStep::Walk(planned) => {
            let now_ms = world.open().simulation_clock.unix_time_ms();
            let mut port = assistant_cast::SessionPort {
                account,
                revision,
                player,
                world,
                storage_url,
                map_rx,
                visibility,
                response: Out::new(),
            };
            assistant_motion::set_out(&mut port, planned, now_ms).await?;
            push_batch(writer, &mut port.response);
            Ok(Vec::new())
        }
    }
}
