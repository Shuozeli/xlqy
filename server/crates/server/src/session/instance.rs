//! Session half of private dungeon instances and 通天塔.
//!
//! The world tick decides *what* happens (enter, exit, floor cleared); the
//! owning session applies it to its authoritative `PlayerState`, persists the
//! row, and moves its map subscription. Entry points other systems call:
//!
//! * [`enter_tower`] — 活动大使「进入通天塔」 (via
//!   [`ambassador_tower_action`]) and the temporary GM command.
//! * [`leave_tower`] — leave the current instance.
//! * [`refresh_tower_progress`] — weekly rollover + settlement, e.g. when the
//!   活动大使 shows the weekly page.

use super::{
    cancel_pending_skill_cast, player_action_result, state_update, state_update_with,
    write_private_system_text, RemoteRecallAdvance, SessionTeleportPublication,
    TeleportPublication,
};
use crate::dungeon::{self, DungeonSessionEvent, DungeonTransfer, PortalOutcome, RewardBundle};
use crate::reward_grant::RewardSource;
use crate::session::{Out, Outgoing};
use crate::world::{SessionVisibility, SharedWorld};
use anyhow::Result;
use xlqy3_shared::map_key::is_instance_key;
use xlqy3_shared::models::{ActionKind, ActionResultKind, PlayerState, S2cMsg};

fn system_text(text: impl Into<String>) -> S2cMsg {
    S2cMsg::Chat {
        channel: 5,
        from: String::new(),
        to: String::new(),
        text: text.into(),
    }
}

fn inventory_message(player: &PlayerState) -> S2cMsg {
    S2cMsg::Inventory {
        inv: player.inventory.clone(),
        gold: player.wallet.gold,
        store_gold: player.wallet.store_gold,
        item_gold: player.wallet.item_gold,
        cloth_appearance: player.profile.cloth_appearance,
        weapon_appearance: player.profile.weapon_appearance,
    }
}

fn now_ms(world: &crate::world::World) -> u64 {
    world.simulation_clock.unix_time_ms()
}

/// Reward-ledger calendar day (also the weekly 元宝 cap window).
fn ledger_day(world: &crate::world::World) -> i32 {
    crate::inventory::source_local_day_at(now_ms(world))
}

/// Mail every bundle (邮箱, 2026-11-30): the rewards wait in the mailbox
/// and are granted, ledgered as `mail:<bundle source>`, when claimed.
/// Returns chat lines that say where they went.
fn mail_bundles(
    player: &mut PlayerState,
    now_ms: i64,
    bundles: &[RewardBundle],
    heading: impl Fn(&RewardBundle) -> String,
) -> Vec<S2cMsg> {
    bundles
        .iter()
        .filter_map(|bundle| {
            let title = heading(bundle);
            let source = RewardSource {
                kind: bundle.source,
                detail: bundle.detail.clone(),
                day: 0,
            }
            .ledger_source();
            crate::mailbox::send_rewards(
                player,
                title,
                String::new(),
                source,
                &bundle.rewards,
                now_ms,
            )
        })
        .map(system_text)
        .collect()
}

/// What a tower request did: chat/state messages for the caller, and the
/// answer (`Ok` text of a success, `Err` refusal reason).
pub(crate) struct TowerAttempt {
    pub(crate) messages: Vec<S2cMsg>,
    pub(crate) result: std::result::Result<String, String>,
}

impl TowerAttempt {
    /// Messages for chat-style callers: the refusal becomes a system line.
    fn into_chat(self) -> Vec<S2cMsg> {
        let mut messages = self.messages;
        if let Err(reason) = self.result {
            messages.push(system_text(reason));
        }
        messages
    }
}

fn players_for_ranking(
    world: &crate::world::World,
    stored: Vec<PlayerState>,
    me: &PlayerState,
) -> Vec<PlayerState> {
    let mut by_name: std::collections::BTreeMap<String, PlayerState> = stored
        .into_iter()
        .map(|player| (player.name.clone(), player))
        .collect();
    for online in world.online.values() {
        by_name.insert(online.name.clone(), online.clone());
    }
    by_name.insert(me.name.clone(), me.clone());
    by_name.into_values().collect()
}

fn stored_players(storage_url: Option<String>) -> Vec<PlayerState> {
    let Some(storage_url) = storage_url else {
        return Vec::new();
    };
    crate::runtime::storage_in_place(|| db::active_players(&storage_url)).unwrap_or_else(|error| {
        tracing::warn!(%error, "tower ranking could not read stored characters");
        Vec::new()
    })
}

use crate::db;

/// Weekly rollover (Monday 00:00 local) and lazy settlement of finished
/// weeks: chest by the best floor plus the leaderboard reward and title.
/// Mutates only `player`; the caller persists it.
pub(crate) async fn refresh_tower_progress(
    player: &mut PlayerState,
    world: &SharedWorld,
) -> Result<Vec<S2cMsg>> {
    let (pending, storage_url) = {
        // A world job (stage 3a, `session::world_job`).
        let job_result = crate::session::world_job::run(world, player, |job_world, job_player| {
            crate::session::world_job::with_player(
                job_world,
                job_player,
                |job_world, player| -> std::ops::ControlFlow<_, _> {
                    let w = &mut *job_world;
                    if w.dungeons.tower.is_none() {
                        return std::ops::ControlFlow::Break(Ok(Vec::new()));
                    }
                    let week = dungeon::week_id_for_day(dungeon::local_day_at(now_ms(&w)));
                    dungeon::roll_week(&mut player.tower, week);
                    std::ops::ControlFlow::Continue({
                        (
                            dungeon::pending_settlements(&player.tower),
                            w.dungeons.storage_url.clone(),
                        )
                    })
                },
            )
        })
        .await;
        match job_result {
            std::ops::ControlFlow::Continue(value) => value,
            std::ops::ControlFlow::Break(early) => return early,
        }
    };
    if pending.is_empty() {
        return Ok(Vec::new());
    }
    let stored = stored_players(storage_url);
    // A world job (stage 3a, `session::world_job`): the stored players are
    // read before it, outside the world.
    crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            let w = &*job_world;
            let Some(tower) = w.dungeons.tower.as_ref() else {
                return Ok(Vec::new());
            };
            let players = players_for_ranking(&w, stored, player);
            let mut messages = Vec::new();
            for record in pending {
                let board = dungeon::leaderboard(
                    &players,
                    record.week_id,
                    usize::from(tower.leaderboard.size),
                );
                let rank = board
                    .iter()
                    .position(|row| row.name == player.name)
                    .map(|index| index + 1);
                let (bundles, title) = dungeon::settlement_bundles(tower, &record, rank);
                let day = ledger_day(&w);
                messages.extend(mail_bundles(
                    player,
                    now_ms(&w) as i64,
                    &bundles,
                    |bundle| {
                        if bundle.source == "tower.leaderboard" {
                            xlqy3_shared::tr!("通天塔周排行第{}名奖励", rank.unwrap_or(0))
                        } else {
                            xlqy3_shared::tr!("通天塔周结算（最高第{}层）", record.best_floor)
                        }
                    },
                ));
                if let Some(title) = title {
                    player
                        .welfare
                        .pending_grants
                        .push(xlqy3_shared::welfare::RewardGrant {
                            source: format!("tower.weekly_title:week={} {title}", record.week_id),
                            day,
                            ..Default::default()
                        });
                    player.tower.weekly_title = title.clone();
                    player.tower.weekly_title_week_id = record.week_id;
                    messages.push(system_text(xlqy3_shared::tr!(fmt "获得周称号「{title}」")));
                }
                player.tower.settled_week_id = record.week_id;
            }
            if !messages.is_empty() {
                messages.push(inventory_message(player));
            }
            Ok(messages)
        })
    })
    .await
}

/// 活动大使「进入通天塔」: open or join the caller's tower instance and send
/// every participant's session a transfer. Returns messages for the caller.
pub(crate) async fn enter_tower(
    player: &mut PlayerState,
    world: &SharedWorld,
) -> Result<TowerAttempt> {
    let messages = refresh_tower_progress(player, world).await?;
    let mut w = world.lease().await;
    if player.vending.on_sale {
        return Ok(TowerAttempt {
            messages,
            result: Err("摆摊时不能进入通天塔".into()),
        });
    }
    let now = w.simulation_clock.now();
    let result = dungeon::enter_tower(&mut w, player, now).map(|entry| {
        for name in &entry.participants {
            if !dungeon::dispatch(
                &w,
                name,
                DungeonSessionEvent::Transfer(entry.transfer.clone()),
            ) {
                tracing::warn!(character = %name, "tower participant has no session");
            }
        }
        xlqy3_shared::tr!("进入通天塔第{}层", entry.floor)
    });
    Ok(TowerAttempt { messages, result })
}

/// Leave the current instance for the 杭州城 return point.
pub(crate) async fn leave_tower(player: &PlayerState, world: &SharedWorld) -> Vec<S2cMsg> {
    crate::session::world_job::on_world(world, |job_world| leave_tower_in(player, &mut *job_world))
        .await
}

/// [`leave_tower`] on the world itself (inside a world job).
pub(crate) fn leave_tower_in(player: &PlayerState, world: &mut crate::world::World) -> Vec<S2cMsg> {
    let w = &mut *world;
    if !is_instance_key(&player.location.map) {
        return vec![system_text(xlqy3_shared::tr!("你不在副本中"))];
    }
    let kind = w
        .dungeons
        .instances
        .get(&player.location.map)
        .map_or("", |record| record.kind.as_str());
    let notice = xlqy3_shared::tr!("你离开了{}", dungeon::kind_label(kind));
    let transfer = dungeon::exit_transfer(&w, player.actor.dead, &notice);
    dungeon::dispatch(&w, &player.name, DungeonSessionEvent::Transfer(transfer));
    Vec::new()
}

/// 一键扫荡 (活动大使 tower page and the GM command).
pub(crate) async fn sweep_tower(
    player: &mut PlayerState,
    world: &SharedWorld,
) -> Result<TowerAttempt> {
    let mut messages = refresh_tower_progress(player, world).await?;
    // A world job (stage 3a, `session::world_job`); `None` when the tower
    // is closed.
    let swept = crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            let w = &*job_world;
            let tower = w.dungeons.tower.as_ref()?;
            let now = now_ms(w);
            let today = dungeon::local_day_at(now);
            let mut next = player.tower.clone();
            Some(match dungeon::sweep(&mut next, tower, today, now as i64) {
                Ok((reached, bundles)) => {
                    let mut granted = player.clone();
                    granted.tower = next;
                    let lines = mail_bundles(&mut granted, now as i64, &bundles, |bundle| {
                        xlqy3_shared::tr!("扫荡奖励（{}）", bundle.detail)
                    });
                    *player = granted;
                    messages.extend(lines);
                    messages.push(inventory_message(player));
                    Ok(xlqy3_shared::tr!(fmt "扫荡完成，本周进度第{reached}层"))
                }
                Err(reason) => Err(reason),
            })
        })
    })
    .await;
    let Some(result) = swept else {
        return Ok(TowerAttempt {
            messages,
            result: Err("通天塔暂未开放".into()),
        });
    };
    if let Ok(text) = &result {
        messages.push(system_text(text.clone()));
        messages.push(state_update(player, world).await);
    }
    Ok(TowerAttempt { messages, result })
}

/// Run a 活动大使 tower request and answer in the open menu: entering closes
/// it (the transfer follows as a dungeon event); 扫荡 and any refusal show
/// their text as dialogue.
pub(super) async fn ambassador_tower_action(
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    action: crate::rewards::ambassador::TowerAction,
) -> Result<()> {
    use crate::rewards::ambassador::TowerAction;
    let attempt = match action {
        TowerAction::Enter => enter_tower(player, world).await?,
        TowerAction::Sweep => sweep_tower(player, world).await?,
        TowerAction::Trial(trial, difficulty) => {
            super::trials::enter_trial(player, world, trial, usize::from(difficulty)).await
        }
    };
    super::write_s2c_messages(writer, &attempt.messages)?;
    let answer = match (action, attempt.result) {
        (TowerAction::Enter | TowerAction::Trial(..), Ok(_)) => Ok(None),
        (TowerAction::Sweep, Ok(text)) => Ok(Some(text)),
        (_, Err(reason)) => Err(reason),
    };
    for frame in crate::rewards::session::tower_answer(player, world, action, answer).await {
        writer.push(Outgoing::Encoded(frame));
    }
    Ok(())
}

fn progress_lines(player: &PlayerState, tower: &dungeon::TowerCatalogue) -> Vec<S2cMsg> {
    let progress = &player.tower;
    let mut lines = vec![system_text(xlqy3_shared::tr!(
        "通天塔：本周最高第{}层（用时{}秒），历史最高第{}层，下次从第{}层开始，可扫荡至第{}层",
        progress.week.best_floor,
        progress.week.elapsed_ms / 1_000,
        progress.all_time_best_floor,
        dungeon::next_floor(progress, tower),
        dungeon::sweep_limit(progress, tower),
    ))];
    if !progress.titles.is_empty() || !progress.weekly_title.is_empty() {
        lines.push(system_text(xlqy3_shared::tr!(
            "称号：{} {}",
            progress.titles.join("、"),
            progress.weekly_title
        )));
    }
    lines
}

/// Current-week leaderboard rows for `TopTenRequest` category 6 and chat.
pub(crate) async fn tower_top_ten(
    player: &PlayerState,
    world: &SharedWorld,
) -> Vec<xlqy3_shared::models::TopTenRow> {
    let storage_url = crate::session::world_job::on_world(world, |job_world| {
        job_world.dungeons.storage_url.clone()
    })
    .await;
    let stored = stored_players(storage_url);
    let w = world.lease().await;
    let Some(tower) = w.dungeons.tower.as_ref() else {
        return Vec::new();
    };
    let week = dungeon::week_id_for_day(dungeon::local_day_at(now_ms(&w)));
    let players = players_for_ranking(&w, stored, player);
    dungeon::leaderboard(&players, week, usize::from(tower.leaderboard.size))
        .into_iter()
        .map(|row| xlqy3_shared::models::TopTenRow {
            item0: row.name,
            item1: xlqy3_shared::tr!("第{}层", row.floor),
            item2: xlqy3_shared::tr!("{}秒", row.elapsed_ms / 1_000),
            item3: String::new(),
        })
        .collect()
}

/// Temporary GM/test entry: `/通天塔 [进入|离开|扫荡|进度|排行]`. Returns
/// false when `text` is not a tower command (ordinary chat continues).
pub(super) async fn handle_tower_chat_command(
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    text: &str,
) -> Result<bool> {
    let trimmed = text.trim();
    let Some(rest) = trimmed
        .strip_prefix("/通天塔")
        .or_else(|| trimmed.strip_prefix("/tower"))
    else {
        return Ok(false);
    };
    let allowed = crate::session::world_job::run(world, player, |w, job_player| {
        crate::session::world_job::with_player(w, job_player, |w, player| {
            w.debug_simulation || player.conn.account_kind != 0
        })
    })
    .await;
    if !allowed {
        write_private_system_text(writer, xlqy3_shared::tr!("通天塔请通过杭州城活动大使进入"))?;
        return Ok(true);
    }
    let messages = match rest.trim() {
        "" | "进入" | "enter" => enter_tower(player, world).await?.into_chat(),
        "离开" | "leave" => leave_tower(player, world).await,
        "扫荡" | "sweep" => sweep_tower(player, world).await?.into_chat(),
        "进度" | "progress" => {
            let mut messages = refresh_tower_progress(player, world).await?;
            // A world job (stage 3a-5, `session::world_job`).
            let job_result = crate::session::world_job::on_world(world, |job_world| {
                let w = &mut *job_world;
                if let Some(tower) = w.dungeons.tower.as_ref() {
                    messages.extend(progress_lines(player, tower));
                }
                messages
            })
            .await;
            job_result
        }
        "排行" | "rank" => {
            let rows = tower_top_ten(player, world).await;
            let mut messages = vec![system_text(xlqy3_shared::tr!(
                "通天塔本周排行（最高层、用时）"
            ))];
            messages.extend(rows.into_iter().enumerate().map(|(index, row)| {
                system_text(format!(
                    "{}. {} {} {}",
                    index + 1,
                    row.item0,
                    row.item1,
                    row.item2
                ))
            }));
            messages
        }
        _ => vec![system_text(xlqy3_shared::tr!(
            "用法：/通天塔 进入|离开|扫荡|进度|排行"
        ))],
    };
    super::write_s2c_messages(writer, &messages)?;
    Ok(true)
}

/// Talking to the tower portal advances the instance to the next floor (or
/// leads out from the top floor). Returns false for every other NPC.
pub(super) fn handle_tower_portal_talk_in(
    player: &PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
    npc_id: &str,
) -> Result<bool> {
    let outcome = {
        let w = &mut *world;
        if !dungeon::tower_portal_owner(&w, &player.location.map, npc_id) {
            return Ok(false);
        }
        let now = w.simulation_clock.now();
        let outcome = dungeon::advance_tower_floor(&mut *w, &player.location.map, now);
        if matches!(outcome, Ok(PortalOutcome::Exit)) {
            let transfer =
                dungeon::exit_transfer(&w, false, xlqy3_shared::tr!("你登顶通天塔，返回杭州城"));
            dungeon::dispatch(&w, &player.name, DungeonSessionEvent::Transfer(transfer));
        }
        outcome
    };
    if let Err(reason) = outcome {
        write_private_system_text(writer, &reason)?;
    }
    Ok(true)
}

/// Apply one dungeon event inside the owning session.
#[allow(clippy::too_many_arguments)]
pub(super) async fn deliver_dungeon_event(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
    event: DungeonSessionEvent,
) -> Result<()> {
    match event {
        DungeonSessionEvent::Transfer(transfer) => {
            let advance = transfer_player(account, revision, player, world, transfer).await?;
            let write_result = super::write_s2c_messages(writer, &advance.messages);
            if let Some(publication) = advance.session_publication {
                publication.publish(map_rx, visibility);
            }
            if let Some(publication) = advance.world_publication {
                publication.publish(world).await;
            }
            write_result
        }
        DungeonSessionEvent::FloorCleared {
            key,
            floor,
            elapsed_ms,
        } => {
            let mailed = player.mailbox.next_id;
            let messages =
                apply_floor_clear(account, revision, player, world, &key, floor, elapsed_ms)
                    .await?;
            super::write_s2c_messages(writer, &messages)?;
            push_mailbox_if_mailed(player, mailed, writer).await
        }
        DungeonSessionEvent::Mail(order) => {
            let mailed = player.mailbox.next_id;
            let line = crate::session::world_job::run(world, player, |w, job_player| {
                crate::session::world_job::with_player(w, job_player, |w, player| {
                    let now = w.simulation_clock.unix_time_ms() as i64;
                    let line = crate::mailbox::send_rewards(
                        player,
                        order.title,
                        order.body,
                        order.source,
                        &order.rewards,
                        now,
                    );
                    w.snapshot_player_nonblocking(account, revision, player);
                    line
                })
            })
            .await;
            if let Some(line) = line {
                super::write_s2c_messages(writer, &[system_text(line)])?;
            }
            push_mailbox_if_mailed(player, mailed, writer).await
        }
        DungeonSessionEvent::TrialCleared(clear) => {
            let mailed = player.mailbox.next_id;
            let messages =
                super::trials::apply_trial_clear(account, revision, player, world, &clear).await?;
            super::write_s2c_messages(writer, &messages)?;
            push_mailbox_if_mailed(player, mailed, writer).await
        }
    }
}

/// 邮箱: push the status when a reward mail arrived (the HUD button blinks).
async fn push_mailbox_if_mailed(
    player: &PlayerState,
    next_id_before: u64,
    writer: &mut Out,
) -> Result<()> {
    if player.mailbox.next_id == next_id_before {
        return Ok(());
    }
    let frame = crate::mailbox::status_frame(
        player,
        xlqy3_shared::mailbox::MailboxResult::Ok,
        String::new(),
    );
    writer.push(Outgoing::Encoded(frame));
    Ok(())
}

/// Record a cleared floor on this character and mail its rewards.
pub(super) async fn apply_floor_clear(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    key: &str,
    floor: u8,
    elapsed_ms: u64,
) -> Result<Vec<S2cMsg>> {
    if player.location.map != key {
        return Ok(Vec::new());
    }
    let before = player.clone();
    let mut messages = refresh_tower_progress(player, world).await?;
    // A world job (stage 3a, `session::world_job`); `None` when the tower
    // is closed.
    let task_log_changed =
        crate::session::world_job::run(world, player, |job_world, job_player| {
            crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
                let w = &mut *job_world;
                let tower = w.dungeons.tower.as_ref()?;
                let now = now_ms(&w) as i64;
                let day = ledger_day(&w);
                let mut next = player.clone();
                let bundles =
                    dungeon::record_floor_clear(&mut next.tower, tower, floor, elapsed_ms, now);
                // 活跃度: one cleared floor a day (real clears only, not 扫荡).
                crate::rewards::credit_tower_clear(&mut next, w.data.goals.as_deref(), day);
                // 活动任务: an accepted 每日通天塔 goal counts real clears.
                let activity_texts = crate::afk::activity::record(
                    &mut next,
                    w.data.afk_display.as_deref(),
                    &w.data.items,
                    crate::afk::declaration::ActivityEvent::TowerFloorClear,
                    day,
                );
                // 赛季积分 for a floor cleared for the first time this week (batch 4).
                if bundles
                    .iter()
                    .any(|bundle| bundle.source == "tower.first_clear")
                {
                    crate::goals::credit_tower_first_clear(&mut next, w.data.goals.as_deref(), day);
                }
                let lines = mail_bundles(&mut next, now, &bundles, |bundle| match bundle.source {
                    "tower.all_time_first" => xlqy3_shared::tr!(fmt "首次到达通天塔第{floor}层"),
                    _ => xlqy3_shared::tr!(fmt "本周首通通天塔第{floor}层"),
                });
                *player = next;
                // 过关特效: fireworks and a banner; the top floor is the finale.
                let top = tower.top_floor();
                messages.push(S2cMsg::StageCleared {
                    activity: xlqy3_shared::stage_clear::TOWER,
                    stage: u16::from(floor),
                    stages: u16::from(top),
                    finished: floor >= top,
                    title: if floor >= top {
                        xlqy3_shared::tr!("通天塔登顶！").to_owned()
                    } else {
                        xlqy3_shared::tr!(fmt "通天塔第{floor}层通关")
                    },
                });
                messages.push(system_text(xlqy3_shared::tr!(
                    "通天塔第{floor}层通关，用时{}秒",
                    elapsed_ms / 1_000
                )));
                messages.extend(lines);
                messages.extend(activity_texts.into_iter().map(system_text));
                let task_log_changed = player.quests.task_state.transition_seq
                    != before.quests.task_state.transition_seq;
                w.snapshot_player_nonblocking(account, revision, player);
                Some(task_log_changed)
            })
        })
        .await;
    let Some(task_log_changed) = task_log_changed else {
        return Ok(messages);
    };
    crate::session::world_job::run(world, player, |w, job_player| {
        crate::session::world_job::with_player(w, job_player, |w, player| {
            if w.online.contains_key(&player.name) {
                w.online.insert(player.name.clone(), player.clone());
            }
        })
    })
    .await;
    messages.push(inventory_message(player));
    messages.push(state_update(player, world).await);
    if task_log_changed {
        messages.push(super::task_snapshot(player, world).await);
    }
    Ok(messages)
}

/// Move this session's character to `transfer`'s map (an instance it may
/// enter, or the return point). Stale exits after the character already left
/// on its own are ignored.
async fn transfer_player(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    transfer: DungeonTransfer,
) -> Result<RemoteRecallAdvance> {
    crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            transfer_player_in(account, revision, player, job_world, transfer)
        })
    })
    .await
}

/// [`transfer_player`] on the world itself (inside a world job).
fn transfer_player_in(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    transfer: DungeonTransfer,
) -> Result<RemoteRecallAdvance> {
    let entering = is_instance_key(&transfer.map);
    if !entering && !is_instance_key(&player.location.map) {
        return Ok(RemoteRecallAdvance::empty());
    }
    if entering && player.location.map == transfer.map {
        return Ok(RemoteRecallAdvance::empty());
    }
    let before = player.clone();
    let (map, x, y, life_max) = {
        let w = &mut *world;
        let life_max = crate::effects::effective_player_stats(player, &w.data.skills).life_max;
        if dungeon::may_enter_map(&w, &transfer.map, &player.name) {
            (transfer.map.clone(), transfer.x, transfer.y, life_max)
        } else if entering {
            // The instance closed or ownership changed before delivery.
            return Ok(RemoteRecallAdvance::empty());
        } else {
            let (map, x, y) = dungeon::return_point(&w);
            (map, x, y, life_max)
        }
    };
    cancel_pending_skill_cast(player);
    // Source RecvSpcEnterMap ends with DoStand (mount bit kept).
    crate::session::stand_after_enter_map(player);
    player.pending.pending_resource_action = None;
    let revived =
        transfer.revive && crate::death::revive_from_source_script_with_life_max(player, life_max);
    player.location.map = map;
    player.location.x = x;
    player.location.y = y;

    let (view, npcs, items, pk_mode, destination_rx) = {
        let w = &mut *world;
        w.snapshot_player_nonblocking(account, revision, player);
        let map = w
            .maps
            .get(&player.location.map)
            .ok_or_else(|| anyhow::anyhow!("dungeon transfer destination is not loaded"))?;
        (
            w.client_view(&player.location.map, player.location.x, player.location.y),
            w.visible_entities_at(
                &player.location.map,
                player.location.x,
                player.location.y,
                &player.name,
            ),
            w.visible_floor_items_at(&player.location.map, player.location.x, player.location.y),
            map.pk_mode,
            Some(map.subscribe()),
        )
    };
    let action = player_action_result(
        player,
        ActionKind::Teleport,
        ActionResultKind::Accepted,
        "dungeon",
        "",
        player.location.x,
        player.location.y,
        "",
        0,
        &player.location.map,
        "",
    );
    // Instance keys have no source portal markers; public maps keep theirs.
    let portals = world
        .data
        .source_portals
        .portal_markers(&player.location.map);
    let enter_map = S2cMsg::EnterMap {
        map_id: player.location.map.clone(),
        x: player.location.x,
        y: player.location.y,
        direction: Some(player.location.move_direction),
        npcs: npcs.clone(),
        items: items.clone(),
        pk_mode,
        portals,
    };
    let motion_plans = super::npc_motion::plans_in(world, &player.location.map, &enter_map);
    let mut messages = vec![action.clone(), enter_map];
    messages.extend(motion_plans);
    if revived {
        messages.push(state_update_with(player, &world.data));
    }
    if !transfer.notice.is_empty() {
        messages.push(system_text(transfer.notice.clone()));
    }
    Ok(RemoteRecallAdvance {
        messages,
        session_publication: Some(SessionTeleportPublication {
            map_rx: destination_rx,
            visibility: SessionVisibility::new_with_items(
                &player.name,
                &player.location.map,
                view,
                &npcs,
                &items,
            ),
        }),
        world_publication: Some(TeleportPublication {
            old_map: before.location.map.clone(),
            old_player: before,
            player: player.clone(),
            action,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dungeon::tests as fixture;

    use std::time::Instant;

    fn frames(buffer: &crate::session::Out) -> Vec<S2cMsg> {
        crate::session::outgoing::game_messages(buffer)
    }

    fn shared_with_entry() -> (SharedWorld, PlayerState, crate::dungeon::TowerEntry) {
        let mut world = fixture::world();
        let inbox = fixture::join(&mut world, "甲", "杭州城");
        drop(inbox);
        let entry = fixture::enter(&mut world, "甲", Instant::now());
        let player = world.online["甲"].clone();
        (crate::world::share(world), player, entry)
    }

    #[tokio::test]
    async fn transfer_moves_the_session_into_the_instance_under_the_base_name() {
        // Arrange
        let (world, mut player, entry) = shared_with_entry();
        let mut revision = 1;
        let mut writer = crate::session::Out::new();
        let mut map_rx = None;
        let mut visibility = SessionVisibility::new(&player.name, &player.location.map, 0, 0, &[]);

        // Act
        deliver_dungeon_event(
            "account",
            &mut revision,
            &mut player,
            &world,
            &mut writer,
            &mut map_rx,
            &mut visibility,
            DungeonSessionEvent::Transfer(entry.transfer.clone()),
        )
        .await
        .expect("transfer");

        // Assert
        assert_eq!(player.location.map, entry.key);
        assert!(map_rx.is_some());
        assert_eq!(world.lease().await.online["甲"].location.map, entry.key);
        let messages = frames(&writer);
        let (map_id, visible) = messages
            .iter()
            .find_map(|message| match message {
                S2cMsg::EnterMap { map_id, npcs, .. } => Some((map_id.clone(), npcs.len())),
                _ => None,
            })
            .expect("EnterMap");
        assert_eq!(map_id, "小比武场");
        assert!(visible >= 5, "boss and adds are visible on entry");
        assert!(messages.iter().all(|message| !matches!(
            message,
            S2cMsg::ActionResult { map_id, .. } if map_id.contains('@')
        )));
    }

    #[tokio::test]
    async fn floor_clear_mails_weekly_and_lifetime_rewards_once() {
        // Arrange
        let (world, mut player, entry) = shared_with_entry();
        player.location.map = entry.key.clone();
        world
            .lease()
            .await
            .online
            .insert(player.name.clone(), player.clone());
        let mut revision = 1;
        let (gold_before, numen_before, yuanbao_before) = (
            player.wallet.gold,
            player.progress.numen,
            player.wallet.item_gold,
        );

        // Act
        let first = apply_floor_clear(
            "account",
            &mut revision,
            &mut player,
            &world,
            &entry.key,
            1,
            42_000,
        )
        .await
        .expect("first clear");
        let mails_after_first = player.mailbox.mails.len();
        let numen_after_first = player.progress.numen;
        let second = apply_floor_clear(
            "account",
            &mut revision,
            &mut player,
            &world,
            &entry.key,
            1,
            10_000,
        )
        .await
        .expect("repeat clear");
        let claimed = {
            let w = world.lease().await;
            let now = super::now_ms(&w);
            crate::mailbox::perform(
                &mut player,
                &w.data.items,
                xlqy3_shared::mailbox::MailboxAction::ClaimAll,
                0,
                crate::inventory::source_local_day_at(now),
                now as i64,
            )
        };

        // Assert: the rewards wait in the mailbox (one mail per bundle), a
        // re-clear mails nothing, and claiming grants them once.
        assert_eq!(numen_after_first, numen_before, "mailed, not granted");
        assert_eq!((mails_after_first, player.mailbox.mails.len()), (2, 2));
        assert_eq!(
            claimed.result,
            xlqy3_shared::mailbox::MailboxResult::Claimed
        );
        assert_eq!(player.progress.numen - numen_before, 100);
        assert_eq!(player.wallet.gold - gold_before, 20_000);
        assert_eq!(player.wallet.item_gold - yuanbao_before, 2);
        assert_eq!(player.tower.week.best_floor, 1);
        assert_eq!(player.tower.all_time_best_floor, 1);
        assert!(first.len() > second.len());
        assert_eq!(revision, 3);
    }

    #[tokio::test]
    async fn a_stale_exit_after_leaving_on_foot_is_ignored() {
        // Arrange
        let (world, mut player, _entry) = shared_with_entry();
        let mut revision = 1;
        let mut writer = crate::session::Out::new();
        let mut map_rx = None;
        let mut visibility = SessionVisibility::new(&player.name, &player.location.map, 0, 0, &[]);
        let exit = dungeon::exit_transfer(&*world.lease().await, false, "离开");

        // Act
        deliver_dungeon_event(
            "account",
            &mut revision,
            &mut player,
            &world,
            &mut writer,
            &mut map_rx,
            &mut visibility,
            DungeonSessionEvent::Transfer(exit),
        )
        .await
        .expect("exit");

        // Assert
        assert_eq!(player.location.map, "杭州城");
        assert!(writer.is_empty());
        assert_eq!(revision, 1);
    }
}
