//! Session side of `C2sAfkRequest` and the 挂机 batch 3 timers: the
//! `S2cAfkStatus` answer, the 每日任务 and 材料收购 commands, today's 每日任务
//! draw and the
//! minute timer.
//!
//! The 仙侣助手 任务挂机 (the automatic 循环任务 loop) was removed on
//! 2026-11-23: its requests are refused with a typed `Rejected` status and
//! the normal 仙侣助手 挂机 is unaffected.

#[cfg(test)]
#[path = "afk_requests_tests.rs"]
mod tests;

use crate::session::{Out, Outgoing};
use anyhow::Result;

use xlqy3_shared::afk::{AfkAction, AfkRequest, AfkResult, DailyKind};
use xlqy3_shared::models::PlayerState;

#[cfg(test)]
use crate::world::SharedWorld;
use crate::world::World;

/// The complete status frame with a result.
pub(crate) fn status_frame(player: &PlayerState, world: &World, result: AfkResult, message: &str) -> Vec<u8> {
    let mut status = crate::afk::status::build(player, world);
    status.result = result;
    status.message = message.to_owned();
    xlqy3_shared::afk::codec::status_frame(&status)
}

/// `C2sAfkRequest`: apply and answer with one complete status. The removed
/// 任务挂机 actions (an older client) get a typed `Rejected` status.
#[cfg(test)]
pub(super) async fn request(
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    request: AfkRequest,
) -> Result<()> {
    let mut job_out = Out::new();
    let result = crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            let writer = &mut job_out;
            request_in(player, job_world, writer, request)
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

/// [`request`] on the world itself (inside a world job).
pub(super) fn request_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
    request: AfkRequest,
) -> Result<()> {
    let today = crate::rewards::session::today(&world);
    roll_commissions(player, &mut *world, today);
    let task_seq_before = player.task_state.transition_seq;
    let mut granted = false;
    let (result, message) = match request.action {
        AfkAction::Status => (AfkResult::None, String::new()),
        AfkAction::SetQuestConfig | AfkAction::StartQuest | AfkAction::StopQuest => (
            AfkResult::Rejected,
            xlqy3_shared::tr!("任务挂机已移除，请使用仙侣助手挂机").to_owned(),
        ),
        AfkAction::SetOffline => {
            (AfkResult::Rejected, xlqy3_shared::tr!("离线挂机已取消").to_owned())
        }
        AfkAction::ChooseDaily
        | AfkAction::DropDaily
        | AfkAction::DeliverDaily
        | AfkAction::PickDailyReward
        | AfkAction::SellMaterial => match daily_command(player, world, request, today) {
            Ok(message) => {
                granted = !matches!(request.action, AfkAction::ChooseDaily | AfkAction::DropDaily);
                (AfkResult::Ok, message)
            }
            Err(reason) => (AfkResult::Rejected, reason),
        },
    };
    if granted {
        for message in [
            super::projection::inventory_update(player),
            super::projection::state_update_with(player, &world.data),
        ] {
            writer.push(Outgoing::Message(message));
        }
    }
    if player.task_state.transition_seq != task_seq_before {
        writer.push(Outgoing::Message(crate::task_state::snapshot(player, &world.data)));
    }
    let frame = status_frame(player, &world, result, &message);
    writer.push(Outgoing::Encoded(frame));
    Ok(())
}

/// Run one 每日任务 / 材料收购 command.
fn daily_command(
    player: &mut PlayerState,
    world: &World,
    request: AfkRequest,
    today: i32,
) -> std::result::Result<String, String> {
    use crate::afk::daily;
    let Some(ctx) = daily_context(world, today) else {
        return Err(xlqy3_shared::tr!("每日任务暂未开放。").into());
    };
    let (index, option, revision) =
        (usize::from(request.index), usize::from(request.option), request.revision);
    match request.action {
        AfkAction::ChooseDaily => daily::choose(player, today, index, revision),
        AfkAction::DropDaily => daily::drop_task(player, today, index, revision),
        AfkAction::DeliverDaily => daily::deliver(player, &ctx, index, revision),
        AfkAction::PickDailyReward => {
            let kind = match index {
                0 => DailyKind::Kill,
                _ => DailyKind::Deliver,
            };
            daily::pick_reward(player, &ctx, kind, option, revision)
        }
        _ => daily::sell(player, &ctx, index, option == 1, revision),
    }
}

/// What the 每日任务 rules need of the world (`None`: not loaded).
pub(crate) fn daily_context(world: &World, today: i32) -> Option<crate::afk::daily::Context<'_>> {
    Some(crate::afk::daily::Context {
        catalogue: world.afk.daily.as_ref()?,
        items: &world.data.items,
        goals: world.data.goals.as_deref(),
        display: world.data.afk_display.as_deref(),
        today,
    })
}

/// Draw today's 每日任务 when the day changed.
pub(crate) fn roll_commissions(player: &mut PlayerState, world: &mut World, today: i32) -> bool {
    let Some(catalogue) = world.afk.daily.as_ref() else {
        return false;
    };
    match world.debug_random_seed {
        // `--debug-random-seed` (test worlds, browser E2E): the same draw
        // every run for this character and day.
        Some(seed) => {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            (seed, today, &player.name).hash(&mut hasher);
            let mut rng = <rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(hasher.finish());
            crate::afk::commissions::roll(player, catalogue, today, &mut rng)
        }
        None => crate::afk::commissions::roll(player, catalogue, today, &mut rand::thread_rng()),
    }
}

/// Minute boundary of an authenticated character: draw today's 每日任务.
/// Returns the 活动任务 completion messages of this minute (周活跃 goals).
pub(crate) fn minute_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    today: i32,
) -> Vec<String> {
    roll_commissions(player, &mut *world, today);
    // 活动任务: daily/weekly reset and the week's 周活跃 progress.
    crate::afk::activity::refresh(
        player,
        world.data.afk_display.as_deref(),
        &world.data.items,
        today,
    )
    .1
}
