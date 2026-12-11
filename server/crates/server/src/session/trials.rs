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
    if player.vending.on_sale {
        return TowerAttempt {
            messages: Vec::new(),
            result: Err(xlqy3_shared::tr!("摆摊时不能进入{}", trial.label())),
        };
    }
    let now = w.simulation_clock.now();
    let day = today(&w);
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
        entry.transfer.notice.clone()
    });
    TowerAttempt {
        messages: Vec::new(),
        result,
    }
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
    if player.location.map != clear.key {
        return Ok(Vec::new());
    }
    let w = &mut *world;
    let Some(catalogue) = w.dungeons.trials.as_ref() else {
        return Ok(Vec::new());
    };
    let day = today(&w);
    let label = clear.trial.label();
    let difficulty = catalogue
        .trial(clear.trial)
        .and_then(|decl| decl.difficulties.get(usize::from(clear.difficulty)))
        .map_or_else(String::new, |difficulty| difficulty.name.clone());
    let mut messages = vec![system_text(xlqy3_shared::tr!(
        "{label}（{difficulty}）评分{}",
        clear.grade.label()
    ))];
    let rewards = match trials::clear_rewards(catalogue, player, clear, day) {
        Ok(rewards) => rewards,
        Err(reason) => {
            messages.push(system_text(reason));
            return Ok(messages);
        }
    };
    let mut next = player.clone();
    next.trials.record_run(clear.trial, day);
    crate::rewards::credit_trial_clear(&mut next, w.data.goals.as_deref(), day);
    crate::goals::credit_trial_clear(&mut next, w.data.goals.as_deref(), day);
    // 活动任务: an accepted 每日灵兽谷 / 每日御风台 goal counts rewarded runs.
    let task_before = player.quests.task_state.transition_seq;
    let activity_texts = crate::afk::activity::record(
        &mut next,
        w.data.afk_display.as_deref(),
        &w.data.items,
        crate::afk::declaration::ActivityEvent::trial_run(clear.trial),
        day,
    );
    let source = RewardSource {
        kind: ledger_kind(clear.trial),
        detail: format!("difficulty={difficulty} grade={}", clear.grade.label()),
        day,
    };
    // 邮箱 (2026-11-30): the rewards wait in the mailbox until claimed.
    let detail = match clear.trial {
        Trial::BeastValley => xlqy3_shared::tr!("宠物伤害占比{}%", clear.value),
        Trial::WindTerrace => xlqy3_shared::tr!("用时{}秒", clear.value),
    };
    let mailed = crate::mailbox::send_rewards(
        &mut next,
        xlqy3_shared::tr!(fmt "{label}（{difficulty}）通关奖励"),
        xlqy3_shared::tr!(
            "{label}（{difficulty}）通关，评分{}，{detail}。",
            clear.grade.label()
        ),
        source.ledger_source(),
        &rewards,
        w.simulation_clock.unix_time_ms() as i64,
    );
    *player = next;
    let left = catalogue
        .daily_reward_runs
        .saturating_sub(player.trials.runs_on(clear.trial, day));
    if let Some(line) = mailed {
        messages.push(system_text(
            xlqy3_shared::tr!(fmt "{line}（今日还剩{left}次奖励）"),
        ));
    }
    messages.extend(activity_texts.into_iter().map(system_text));
    let task_log_changed = player.quests.task_state.transition_seq != task_before;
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
        gold: player.wallet.gold,
        store_gold: player.wallet.store_gold,
        item_gold: player.wallet.item_gold,
        cloth_appearance: player.profile.cloth_appearance,
        weapon_appearance: player.profile.weapon_appearance,
    });
    messages.push(state_update_with(player, &world.data));
    if task_log_changed {
        messages.push(crate::task_state::snapshot(player, &world.data));
    }
    Ok(messages)
}
