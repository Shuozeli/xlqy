//! Session side of `C2sAfkRequest` and the 挂机 batch 3 timers: the
//! `S2cAfkStatus` answer, the 每日任务 and 材料收购 commands, today's 每日任务
//! draw, the per-minute 离线挂机
//! efficiency sample and the login 离线挂机 settlement.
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
use xlqy3_shared::models::{PlayerState, S2cMsg};

use crate::assistant;
use crate::world::{SharedWorld, World};

fn system_text(text: impl Into<String>) -> S2cMsg {
    S2cMsg::Chat {
        channel: xlqy3_shared::chat_channel::SYSTEM,
        from: String::new(),
        to: String::new(),
        text: text.into(),
    }
}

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
            player.afk.offline.enabled = request.offline_enabled;
            let text = if request.offline_enabled {
                xlqy3_shared::tr!("已开启离线挂机：下线后按最近7天在线挂机效率的70%结算")
            } else {
                xlqy3_shared::tr!("已关闭离线挂机")
            };
            (AfkResult::Ok, text.to_owned())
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

/// Minute boundary of an authenticated character: sample the online
/// assistant efficiency for 离线挂机 and draw today's 每日任务.
/// Returns the 活动任务 completion messages of this minute (周活跃 goals).
pub(crate) fn minute_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    today: i32,
) -> Vec<String> {
    let observed = world.assistant_runtimes.get(&player.name).map(|runtime| {
        (
            runtime.phase != assistant::Phase::Idle,
            runtime.run_id,
            runtime.statistics.clone(),
        )
    });
    let (running, run_id, statistics) =
        observed.unwrap_or((false, 0, assistant::Statistics::default()));
    let (next, delta) = crate::afk::offline::RateTracker::observe(
        world.afk.rate_trackers.get(&player.name),
        running,
        run_id,
        &statistics,
        player.gold,
    );
    match next {
        Some(tracker) => {
            world.afk.rate_trackers.insert(player.name.clone(), tracker);
        }
        None => {
            world.afk.rate_trackers.remove(&player.name);
        }
    }
    if let Some(delta) = delta {
        crate::afk::offline::record_minute(&mut player.afk.offline.samples, today, &delta);
    }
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

/// Login: pay a pending 离线挂机 settlement (grant, ledger, 日志, report).
pub(crate) async fn settle_on_login(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<()> {
    let mut job_out = Out::new();
    let result = crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            let writer = &mut job_out;
            settle_on_login_in(account, revision, player, job_world, writer)
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

/// [`settle_on_login`] on the world itself (inside a world job).
pub(crate) fn settle_on_login_in(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
) -> Result<()> {
    if player.afk.offline.since_unix_ms == 0 {
        return Ok(());
    }
    let (text, frame) = {
        let now_ms = world.simulation_clock.unix_time_ms();
        let today = crate::inventory::source_local_day_at(now_ms);
        let segments = crate::afk::offline::split_by_day(
            player.afk.offline.since_unix_ms,
            now_ms,
            crate::inventory::source_local_day_at,
            crate::afk::offline::local_day_start_ms,
        );
        let items = &world.data.items;
        let Some(settlement) = crate::afk::offline::settle(player, &segments, now_ms, |name| {
            items.definition(name).is_some()
        }) else {
            return Ok(());
        };
        player.manage_time_seconds = player
            .manage_time_seconds
            .saturating_sub(i32::try_from(settlement.manage_secs_used).unwrap_or(i32::MAX))
            .max(0);
        if !settlement.rewards.is_empty() {
            let source = crate::reward_grant::RewardSource {
                kind: crate::afk::offline::LEDGER_KIND,
                detail: format!("{}m", settlement.report.settled_secs / 60),
                day: today,
            };
            if let Err(error) = crate::reward_grant::grant_reward(
                player,
                &world.data.items,
                &source,
                &settlement.rewards,
            ) {
                tracing::warn!(player = %player.name, %error, "offline settlement grant failed");
            }
        }
        let report = settlement.report;
        crate::player_log::record(
            player,
            xlqy3_shared::player_log::PlayerLogEntry::offline_settled(
                report.settled_secs / 60,
                report.numen,
                report.gold,
            ),
        );
        let text = crate::afk::offline::report_text(&report);
        player.afk.offline.last_report = Some(report);
        world.snapshot_player_nonblocking(account, revision, player);
        if world.online.contains_key(&player.name) {
            world.online.insert(player.name.clone(), player.clone());
        }
        let frame = status_frame(player, &world, AfkResult::Ok, &text);
        (text, frame)
    };
    writer.push(Outgoing::Message(system_text(text)));
    writer.push(Outgoing::Message(super::projection::inventory_update(
        player,
    )));
    writer.push(Outgoing::Message(super::projection::state_update_with(
        player,
        &world.data,
    )));
    writer.push(Outgoing::Encoded(frame));
    Ok(())
}
