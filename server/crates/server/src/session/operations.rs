//! GM operations commands (design §3.8, batch 4). GM accounts only
//! (`account_kind != 0`, or a debug-simulation server), following the
//! `/通天塔` chat command pattern:
//!
//! * `/运营 账本 <角色> [条数]` — newest reward ledger rows of a character.
//! * `/运营 撤销 <角色> <账本号>` — take back one ledger row from an online
//!   character (as far as it is still held) and record `revoke:<号>`.
//! * `/运营 全服奖励 元神|铜钱|元宝 <数量>` / `物品 <名字> <数量>` — grant to
//!   every online character through `grant_reward` (ledger `gm.grant_all`).
//! * `/运营 活动 列表|开始 <活动>|结束 <活动>` — the event calendar and a
//!   timed event started or stopped now.
//!
//! Effects on another character run inside that character's own session
//! (`OperationsSessionEvent` on the remote event channel), like every other
//! cross-session mutation.

use crate::session::Out;
use anyhow::Result;
use xlqy3_shared::models::{PlayerState, S2cMsg};

use super::state_update;
use crate::operations::calendar::{MinuteEvent, EVENTS};
use crate::operations::{self, OperationsSessionEvent};
use crate::reward_grant::{grant_reward, RewardSource};
use crate::rewards::ledger::RewardLedgerEntry;
use crate::world::{RemoteRecallSessionEvent, SharedWorld, StepReply, World};

const USAGE: &str = "用法：/运营 账本 <角色> [条数]｜撤销 <角色> <账本号>｜全服奖励 元神|铜钱|元宝 <数量>｜全服奖励 物品 <名字> <数量>｜活动 列表|开始 <活动>|结束 <活动>";
const MAX_ROWS: usize = 50;
/// Rows searched for a revocation id and its earlier reversal.
const REVOKE_SEARCH: usize = 5_000;

fn system_text(text: impl Into<String>) -> S2cMsg {
    S2cMsg::Chat {
        channel: 5,
        from: String::new(),
        to: String::new(),
        text: text.into(),
    }
}

fn today(world: &World) -> i32 {
    crate::inventory::source_local_day_at(world.simulation_clock.unix_time_ms())
}

/// Hand `then` the ledger rows of `character`, newest first: the durable
/// ledger, read by the storage thread and used in a later turn, when the
/// world has storage; otherwise (tests, storage-less dev) this process's
/// recent rows numbered by position, at once.
fn with_ledger_rows(
    player: &mut PlayerState,
    world: &mut World,
    character: &str,
    limit: usize,
    then: impl FnOnce(&mut World, &mut PlayerState, Vec<RewardLedgerEntry>) -> StepReply
        + Send
        + 'static,
) -> StepReply {
    if let Some(storage) = world.dungeons.storage_url.clone() {
        let character = character.to_owned();
        world.ask_storage(
            &player.name,
            move || crate::db::reward_ledger(&storage, &character, limit),
            move |world, player, rows| match rows {
                Ok(rows) => then(world, player, rows),
                Err(error) => said(xlqy3_shared::tr!(fmt "账本查询失败：{error}")),
            },
        );
        return StepReply::default();
    }
    let rows = world
        .reward_ledger_recent
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, entry)| entry.character == character)
        .take(limit)
        .map(|(index, entry)| RewardLedgerEntry {
            id: if entry.id == 0 {
                index as i64 + 1
            } else {
                entry.id
            },
            ..entry.clone()
        })
        .collect();
    then(world, player, rows)
}

fn said(text: impl Into<String>) -> StepReply {
    StepReply {
        messages: vec![system_text(text)],
        changed: false,
    }
}

fn row_text(entry: &RewardLedgerEntry) -> String {
    let date = crate::inventory::date_from_day_number(entry.day)
        .map_or_else(String::new, |date| date.format("%m-%d").to_string());
    let mut parts = Vec::new();
    if entry.gold != 0 {
        parts.push(xlqy3_shared::tr!("铜钱{:+}", entry.gold));
    }
    if entry.numen != 0 {
        parts.push(xlqy3_shared::tr!("元神{:+}", entry.numen));
    }
    if entry.item_gold != 0 {
        parts.push(xlqy3_shared::tr!("元宝{:+}", entry.item_gold));
    }
    for (name, quantity) in &entry.items {
        parts.push(format!("{name}×{quantity}"));
    }
    format!(
        "#{} {date} {} {}",
        entry.id,
        entry.source,
        if parts.is_empty() {
            "-".to_owned()
        } else {
            parts.join(" ")
        }
    )
}

/// `/运营 …`. Returns false when `text` is not an operations command.
pub(super) async fn handle_chat_command(
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    text: &str,
) -> Result<bool> {
    let trimmed = text.trim();
    let Some(rest) = trimmed
        .strip_prefix("/运营")
        .or_else(|| trimmed.strip_prefix("/gm"))
    else {
        return Ok(false);
    };
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return Ok(false);
    }
    let messages = command(player, world, rest).await;
    super::write_s2c_messages(writer, &messages)?;
    Ok(true)
}

/// Run one operations command for `player` and return its chat lines.
pub(crate) async fn command(
    player: &mut PlayerState,
    world: &SharedWorld,
    rest: &str,
) -> Vec<S2cMsg> {
    let allowed = crate::session::world_job::run(world, player, |w, job_player| {
        crate::session::world_job::with_player(w, job_player, |w, player| {
            w.debug_simulation || player.account_kind != 0
        })
    })
    .await;
    if !allowed {
        return vec![system_text(xlqy3_shared::tr!("只有GM账号可以使用运营命令"))];
    }
    let args: Vec<&str> = rest.split_whitespace().collect();
    match args.as_slice() {
        ["账本" | "ledger", character] => ledger(player, world, character, 10).await,
        ["账本" | "ledger", character, limit] => {
            let limit = limit.parse().unwrap_or(10).clamp(1, MAX_ROWS);
            ledger(player, world, character, limit).await
        }
        ["撤销" | "revoke", character, id] => match id.trim_start_matches('#').parse::<i64>() {
            Ok(id) => revoke(player, world, character, id).await,
            Err(_) => vec![system_text(xlqy3_shared::tr!(fmt "账本号「{id}」无效"))],
        },
        ["全服奖励" | "grant", reward @ ..] => {
            vec![system_text(grant_all(player, world, reward).await)]
        }
        ["活动" | "event"] | ["活动" | "event", "列表" | "list"] => event_list(world).await,
        ["活动" | "event", action @ ("开始" | "start" | "结束" | "stop"), name] => {
            let Some(event) = MinuteEvent::from_id(name) else {
                return vec![system_text(xlqy3_shared::tr!(
                    fmt "没有活动「{name}」，用 /运营 活动 列表 查看"
                ))];
            };
            let start = matches!(*action, "开始" | "start");
            // A world job (stage 3a-5, `session::world_job`).
            let job_result = crate::session::world_job::on_world(world, |job_world| {
                    let w = &mut *job_world;
                    if start {
                        w.start_minute_event(event);
                    } else {
                        w.stop_minute_event(event);
                    }
                    tracing::info!(gm = %player.name, event = event.info().id, start, "GM timed event override");
                    {
                    vec![system_text(xlqy3_shared::tr!(
                        "已{}活动「{}」",
                        if start { "开始" } else { "结束" },
                        event.info().name
                    ))]
                    }
            })
            .await;
            job_result
        }
        _ => vec![system_text(USAGE)],
    }
}

async fn ledger(
    player: &mut PlayerState,
    world: &SharedWorld,
    character: &str,
    limit: usize,
) -> Vec<S2cMsg> {
    let character = character.to_owned();
    crate::session::world_job::run(world, player, |world, name| {
        crate::session::world_job::with_player(world, name, |world, player| {
            let name = character.clone();
            with_ledger_rows(player, world, &name, limit, move |_, _, rows| {
                if rows.is_empty() {
                    return said(xlqy3_shared::tr!(fmt "{character}没有账本记录"));
                }
                let mut messages = vec![system_text(xlqy3_shared::tr!(
                    "{character}最近{}条账本记录（新的在前）：",
                    rows.len()
                ))];
                messages.extend(rows.iter().map(|row| system_text(row_text(row))));
                StepReply {
                    messages,
                    changed: false,
                }
            })
            .messages
        })
    })
    .await
}

async fn revoke(
    player: &mut PlayerState,
    world: &SharedWorld,
    character: &str,
    id: i64,
) -> Vec<S2cMsg> {
    let character = character.to_owned();
    crate::session::world_job::run(world, player, |world, name| {
        crate::session::world_job::with_player(world, name, |world, player| {
            let name = character.clone();
            with_ledger_rows(
                player,
                world,
                &name,
                REVOKE_SEARCH,
                move |world, player, rows| revoke_in(player, world, &character, id, &rows),
            )
            .messages
        })
    })
    .await
}

fn revoke_in(
    player: &mut PlayerState,
    world: &mut World,
    character: &str,
    id: i64,
    rows: &[RewardLedgerEntry],
) -> StepReply {
    let Some(entry) = rows.iter().find(|row| row.id == id).cloned() else {
        return said(xlqy3_shared::tr!(fmt "{character}没有账本号#{id}"));
    };
    if let Err(reason) = operations::revocable(&entry) {
        return said(format!("#{id}：{reason}"));
    }
    let reversal = format!("{}{id}", operations::REVOKE_PREFIX);
    let already = rows.iter().any(|row| row.source == reversal)
        || world
            .reward_ledger_recent
            .iter()
            .any(|row| row.character == character && row.source == reversal);
    if already {
        return said(xlqy3_shared::tr!(fmt "#{id}已经撤销过了"));
    }
    tracing::info!(gm = %player.name, %character, id, source = %entry.source, "GM ledger revoke");
    if character == player.name {
        let day = today(world);
        let revoked = operations::revoke(player, &entry, day);
        return StepReply {
            changed: true,
            ..said(xlqy3_shared::tr!(
                "已撤销#{id}，收回：{}",
                revoked.describe()
            ))
        };
    }
    let sent = world.mailboxes.remote_recall.post(
        character,
        RemoteRecallSessionEvent::Operations(OperationsSessionEvent::Revoke {
            entry,
            by: player.name.clone(),
        }),
    );
    said(if sent {
        xlqy3_shared::tr!(fmt "已通知{character}的会话撤销#{id}")
    } else {
        xlqy3_shared::tr!(fmt "{character}不在线，暂不能撤销（上线后再试）")
    })
}

async fn grant_all(player: &PlayerState, world: &SharedWorld, args: &[&str]) -> String {
    crate::session::world_job::on_world(world, |job_world| {
        grant_all_in(player, &mut *job_world, args)
    })
    .await
}

/// [`grant_all`] on the world itself (inside a world job).
fn grant_all_in(player: &PlayerState, world: &mut crate::world::World, args: &[&str]) -> String {
    let reward = match operations::parse_grant(args) {
        Ok(reward) => reward,
        Err(reason) => return reason,
    };
    let w = &mut *world;
    if let Err(error) = reward.validate(&w.data.items) {
        return xlqy3_shared::tr!(fmt "奖励无效：{error}");
    }
    w.next_gm_grant = w.next_gm_grant.wrapping_add(1);
    let detail = format!(
        "id={}-{} by={}",
        w.simulation_clock.unix_time_ms(),
        w.next_gm_grant,
        player.name
    );
    let mut sent = 0;
    for (_, sender) in w.mailboxes.remote_recall.addresses() {
        let event = OperationsSessionEvent::Grant {
            detail: detail.clone(),
            rewards: vec![reward.clone()],
            by: player.name.clone(),
        };
        if sender
            .send(RemoteRecallSessionEvent::Operations(event))
            .is_ok()
        {
            sent += 1;
        }
    }
    tracing::info!(gm = %player.name, ?reward, sent, "GM grant to all online");
    xlqy3_shared::tr!(fmt "全服奖励已发给{sent}个在线角色（账本来源 gm.grant_all:{detail}）")
}

async fn event_list(world: &SharedWorld) -> Vec<S2cMsg> {
    crate::session::world_job::on_world(world, |job_world| event_list_in(&mut *job_world)).await
}

/// [`event_list`] on the world itself (inside a world job).
fn event_list_in(world: &mut crate::world::World) -> Vec<S2cMsg> {
    let w = &mut *world;
    let now = crate::inventory::source_local_datetime_at(w.simulation_clock.unix_time_ms());
    let date = now.date_naive();
    let mut messages = vec![system_text(xlqy3_shared::tr!(
        "活动日历（{}）：活动名/编号 状态",
        date.format(xlqy3_shared::tr!("%m月%d日"))
    ))];
    for info in &EVENTS {
        let state = match w.event_overrides.get(&info.event) {
            Some(operations::EventOverride::Started { .. }) => xlqy3_shared::tr!("GM开启中"),
            Some(operations::EventOverride::Stopped { .. }) => xlqy3_shared::tr!("GM已结束"),
            None if w.data.event_calendar.event_enabled(info.event, date) => {
                xlqy3_shared::tr!("开启")
            }
            None => xlqy3_shared::tr!("关闭"),
        };
        messages.push(system_text(format!(
            "{}（{}）：{state}",
            info.name, info.id
        )));
    }
    for multiplier in &w.data.event_calendar.multipliers {
        messages.push(system_text(xlqy3_shared::tr!(
            "倍率「{}」{} {}%：{}",
            multiplier.name,
            multiplier.kind.label(),
            multiplier.percent,
            if multiplier.active_on(date) {
                xlqy3_shared::tr!("生效中")
            } else {
                xlqy3_shared::tr!("未生效")
            }
        )));
    }
    messages
}

/// An operations event in this character's own session: apply, persist and
/// tell the player.
pub(crate) async fn deliver_event(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    event: OperationsSessionEvent,
) -> Result<()> {
    // A world job (stage 3a, `session::world_job`).
    let messages = crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            let w = &mut *job_world;
            let day = today(&w);
            let messages = match event {
                OperationsSessionEvent::Revoke { entry, by } => {
                    if entry.character != player.name {
                        return None;
                    }
                    let revoked = operations::revoke(player, &entry, day);
                    tracing::info!(character = %player.name, %by, id = entry.id, "ledger row revoked");
                    vec![system_text(xlqy3_shared::tr!(
                        "GM撤销了一笔奖励（{}）：{}",
                        entry.source,
                        revoked.describe()
                    ))]
                }
                OperationsSessionEvent::Grant {
                    detail,
                    rewards,
                    by,
                } => {
                    let source = RewardSource {
                        kind: operations::SOURCE_GRANT_ALL,
                        detail,
                        day,
                    };
                    match grant_reward(player, &w.data.items, &source, &rewards) {
                        Ok(outcome) => vec![system_text(xlqy3_shared::tr!(
                            "全服奖励：{}",
                            outcome.describe()
                        ))],
                        Err(error) => {
                            tracing::warn!(character = %player.name, %by, %error, "GM grant refused");
                            return None;
                        }
                    }
                }
            };
            w.snapshot_player_nonblocking(account, revision, player);
            Some(messages)
        })
    })
    .await;
    let Some(mut messages) = messages else {
        return Ok(());
    };
    crate::session::world_job::run(world, player, |w, job_player| {
        crate::session::world_job::with_player(w, job_player, |w, player| {
            if w.online.contains_key(&player.name) {
                w.online.insert(player.name.clone(), player.clone());
            }
        })
    })
    .await;
    messages.push(S2cMsg::Inventory {
        inv: player.inventory.clone(),
        gold: player.gold,
        store_gold: player.store_gold,
        item_gold: player.item_gold,
        cloth_appearance: player.cloth_appearance,
        weapon_appearance: player.weapon_appearance,
    });
    messages.push(state_update(player, world).await);
    super::write_s2c_messages(writer, &messages)
}

#[cfg(test)]
mod tests;
