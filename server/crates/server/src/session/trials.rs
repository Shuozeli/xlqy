//! Session half of 灵兽谷 / 御风台 (pet/mount progression): entry from the
//! 活动大使 and the rewards of a finished run. The world tick decides when a
//! run is finished (`pet_mount::trials::tick`); the owning session counts
//! the daily reward run, mails the rewards to the 邮箱 (granted on claim
//! through `reward_grant::grant_reward`, ledger source
//! `mail:<trial>.clear:…`), credits 活跃度 and persists the row.
use anyhow::Result;
use xlqy3_shared::models::{PlayerState, S2cMsg};
use xlqy3_shared::pet_mount::Trial;

use super::instance::TowerAttempt;
use super::state_update_with;
use crate::dungeon::{self, DungeonSessionEvent};
use crate::pet_mount::trials::{self, TrialClear};
use crate::reward_grant::RewardSource;
use crate::world::SharedWorld;

fn system_text(text: impl Into<String>) -> S2cMsg {
    S2cMsg::Chat {
        channel: 5,
        from: String::new(),
        to: String::new(),
        text: text.into(),
    }
}

fn today(world: &crate::world::World) -> i32 {
    crate::inventory::source_local_day_at(world.simulation_clock.unix_time_ms())
}

/// Ledger source kind of a trial's rewards.
pub(crate) fn ledger_kind(trial: Trial) -> &'static str {
    match trial {
        Trial::BeastValley => "beast_valley.clear",
        Trial::WindTerrace => "wind_terrace.clear",
    }
}

/// 活动大使「灵兽谷/御风台」: open (or join) a run and move every
/// participant in. Returns messages for the caller and the answer.
pub(crate) async fn enter_trial(
    player: &mut PlayerState,
    world: &SharedWorld,
    trial: Trial,
    difficulty: usize,
) -> TowerAttempt {
    crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            enter_trial_in(player, job_world, trial, difficulty)
        })
    })
    .await
}

/// [`enter_trial`] on the world itself (inside a world job).
pub(crate) fn enter_trial_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    trial: Trial,
    difficulty: usize,
) -> TowerAttempt {
    let w = &mut *world;
    if player.on_sale {
        return TowerAttempt {
            messages: Vec::new(),
            result: Err(xlqy3_shared::tr!("摆摊时不能进入{}", trial.label())),
        };
    }
    let now = w.simulation_clock.now();
    let day = today(&w);
    let gold = player.gold;
    let result = trials::enter_trial(&mut *w, player, trial, difficulty, day, now).map(|entry| {
        for name in &entry.participants {
            if !dungeon::dispatch(
                &w,
                name,
                DungeonSessionEvent::Transfer(entry.transfer.clone()),
            ) {
                tracing::warn!(character = %name, "trial participant has no session");
            }
        }
        if entry.opened {
            let fee = crate::v3_rules::pay_dungeon(player, trial.id());
            w.run_paid(&entry.key, &player.name, fee);
        }
        entry.transfer.notice.clone()
    });
    let mut messages = Vec::new();
    if player.gold != gold {
        messages.push(super::inventory_update(player));
    }
    TowerAttempt { messages, result }
}

/// Apply a finished run on this character: count the daily reward run,
/// grant the graded rewards and 活跃度, persist.
pub(crate) async fn apply_trial_clear(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    clear: &TrialClear,
) -> Result<Vec<S2cMsg>> {
    crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            apply_trial_clear_in(account, revision, player, job_world, clear)
        })
    })
    .await
}

/// [`apply_trial_clear`] on the world itself (inside a world job).
pub(crate) fn apply_trial_clear_in(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    clear: &TrialClear,
) -> Result<Vec<S2cMsg>> {
    if player.map != clear.key {
        return Ok(Vec::new());
    }
    let w = &mut *world;
    let Some(catalogue) = w.dungeons.trials.as_ref() else {
        return Ok(Vec::new());
    };
    let day = today(&w);
    let label = clear.trial.label();
    let Some(decl) = catalogue.trial(clear.trial) else {
        return Ok(Vec::new());
    };
    let level = trials::level_name(decl, usize::from(clear.difficulty), clear.floor);
    let mut messages = Vec::new();
    if let Some(grade) = clear.grade {
        messages.push(system_text(xlqy3_shared::tr!(
            "{label}（{level}）评分{}",
            grade.label()
        )));
    }
    let daily_runs = catalogue.daily_reward_runs;
    let mut next = player.clone();
    let rewards = trials::settle_clear(decl, daily_runs, &mut next, clear, day, rand::random());
    let task_before = player.task_state.transition_seq;
    let now_ms = w.simulation_clock.unix_time_ms() as i64;
    let mut activity_texts = Vec::new();
    let mut mailed = Vec::new();
    if let Some(entries) = &rewards.daily {
        crate::rewards::credit_trial_clear(&mut next, w.data.goals.as_deref(), day);
        crate::goals::credit_trial_clear(&mut next, w.data.goals.as_deref(), day);
        // 活动任务: the 每日灵兽谷 / 每日御风台 goal counts rewarded runs.
        activity_texts = crate::afk::activity::record(
            &mut next,
            w.data.afk_display.as_deref(),
            &w.data.items,
            crate::afk::declaration::ActivityEvent::trial_run(clear.trial),
            day,
        );
        let (detail, body) = match clear.grade {
            Some(grade) => (
                format!("difficulty={level} grade={}", grade.label()),
                xlqy3_shared::tr!(
                    "{label}（{level}）通关，评分{}，用时{}秒。",
                    grade.label(),
                    clear.secs
                ),
            ),
            None => (
                format!("floor={}", clear.floor),
                xlqy3_shared::tr!("{label}（{level}）通关，用时{}秒。", clear.secs),
            ),
        };
        // 邮箱 (2026-11-30): the rewards wait in the mailbox until claimed.
        let line = crate::mailbox::send_rewards(
            &mut next,
            xlqy3_shared::tr!(fmt "{label}（{level}）通关奖励"),
            body,
            RewardSource { kind: ledger_kind(clear.trial), detail, day }.ledger_source(),
            entries,
            now_ms,
        );
        let left = daily_runs.saturating_sub(next.trials.runs_on(clear.trial, day));
        mailed.extend(line.map(|line| xlqy3_shared::tr!(fmt "{line}（今日还剩{left}次奖励）")));
    } else {
        messages.push(system_text(xlqy3_shared::tr!(
            "今日{}奖励次数已用完（每天{}次），本次没有每日奖励",
            label, daily_runs
        )));
    }
    if !rewards.first_clear.is_empty() {
        let best = next.trials.beast_valley_best;
        let floors = decl.floors.as_ref().expect("a first clear has floors");
        let tomorrow = trials::todays_floor(&next, floors, day + 1);
        mailed.extend(crate::mailbox::send_rewards(
            &mut next,
            xlqy3_shared::tr!("灵兽谷第{}层首次通关奖励", best),
            xlqy3_shared::tr!("第一次通过灵兽谷第{}层。明天从第{}层开始。", best, tomorrow),
            RewardSource {
                kind: "beast_valley.first",
                detail: format!("floor={best}"),
                day,
            }
            .ledger_source(),
            &rewards.first_clear,
            now_ms,
        ));
    }
    *player = next;
    messages.extend(mailed.into_iter().map(system_text));
    messages.extend(activity_texts.into_iter().map(system_text));
    let task_log_changed = player.task_state.transition_seq != task_before;
    w.snapshot_player_nonblocking(account, revision, player);
    crate::session::world_job::run_in(world, player, |w, job_player| {
        crate::session::world_job::with_player(w, job_player, |w, player| {
            if w.online.contains_key(&player.name) {
                w.online.insert(player.name.clone(), player.clone());
            }
        })
    });
    messages.push(S2cMsg::Inventory {
        inv: player.inventory.clone(),
        gold: player.gold,
        store_gold: player.store_gold,
        item_gold: player.item_gold,
        cloth_appearance: player.cloth_appearance,
        weapon_appearance: player.weapon_appearance,
    });
    messages.push(state_update_with(player, &world.data));
    if task_log_changed {
        messages.push(crate::task_state::snapshot(player, &world.data));
    }
    Ok(messages)
}
