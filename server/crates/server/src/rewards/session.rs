//! Session glue: `C2sWelfareRequest`, the 活动大使 dialogue and the
//! post-commit ledger flush. Every function runs inside the owning session's
//! command (`session::handle_msg_inner`) or its per-iteration hooks.

use xlqy3_shared::encode::encode_s2c;
use xlqy3_shared::models::{DialogueResponseKind, PlayerState};
use xlqy3_shared::welfare::{codec::status_frame, WelfareAction, WelfareResult, WelfareStatus};

use super::ambassador::{
    self, AmbassadorDialogue, ExchangeFacts, Intent, MenuFacts, PetMountFacts, TowerAction,
    TowerFacts, TrialFacts,
};
use crate::world::{SharedWorld, World};

/// Frames to write, and whether the character's inventory/gold/元神/元宝
/// changed (the caller then sends the usual inventory and state updates).
#[derive(Debug, Default)]
pub(crate) struct Outcome {
    pub(crate) frames: Vec<Vec<u8>>,
    pub(crate) granted: bool,
    /// A 通天塔 request from the menu; the session runs it and answers
    /// through [`tower_answer`].
    pub(crate) tower: Option<TowerAction>,
}

pub(crate) fn today(world: &World) -> i32 {
    crate::inventory::source_local_day_at(world.simulation_clock.unix_time_ms())
}

/// Whether the character's 仙侣助手 is running (a kill then is not "manual").
pub(crate) fn assistant_running(world: &World, character: &str) -> bool {
    world
        .assistant_runtimes
        .get(character)
        .is_some_and(|runtime| runtime.phase != crate::assistant::Phase::Idle)
}

pub(crate) fn status_for(player: &PlayerState, world: &World) -> WelfareStatus {
    let today = today(world);
    let (claimers, held) = match world.process_player_account(&player.name) {
        Some(account) => (
            world.reward_claims.count(account, today),
            world.reward_claims.holds(account, &player.name, today),
        ),
        None => (0, false),
    };
    let mut status = super::status(
        player,
        &super::StatusContext {
            today,
            account_claimers: claimers,
            account_slot_held: held,
        },
    );
    crate::goals::fill_status(
        &mut status,
        player,
        &world.data.items,
        world.data.goals.as_deref(),
        today,
    );
    fill_activity_facts(&mut status, world);
    status
}

/// 试炼副本 and 活动日历 facts of the status: the 通天塔 floor count, the
/// trials' S-grade rewards and the operations calendar at the world clock.
fn fill_activity_facts(status: &mut WelfareStatus, world: &World) {
    let (date, now) = ambassador::local_now(world.simulation_clock.unix_time_ms());
    status.calendar = super::schedule::week_rows(&world.data.event_calendar, date);
    (status.calendar_weekday, status.calendar_minute) = super::schedule::clock(date, now);
    status.tower_top_floor = world
        .dungeons
        .tower
        .as_ref()
        .map_or(0, |tower| u16::from(tower.top_floor()));
    status.trials = world
        .dungeons
        .trials
        .as_ref()
        .map(|catalogue| {
            catalogue
                .trials
                .iter()
                .map(|decl| xlqy3_shared::welfare::TrialInfoStatus {
                    id: decl.kind().id().to_owned(),
                    name: decl.kind().label().to_owned(),
                    top_grade_contents: crate::afk::commissions::describe_rewards(
                        &decl.rewards_for(0, crate::pet_mount::Grade::S),
                    ),
                })
                .collect()
        })
        .unwrap_or_default();
}

/// Bring daily, weekly, 赛季 and 成就 state up to date before answering.
fn refresh(player: &mut PlayerState, world: &World, today: i32) {
    super::roll(&mut player.welfare, today);
    let goals = world.data.goals.as_deref();
    super::reconcile_cycle(player, goals, today);
    if let Some(rules) = goals {
        crate::goals::roll_season(player, rules, today);
    }
    crate::goals::evaluate(player, &world.data.items, goals, today);
}

fn message_for(result: WelfareResult) -> &'static str {
    match result {
        WelfareResult::None | WelfareResult::Claimed => "",
        WelfareResult::NotEnoughPoints => xlqy3_shared::tr!("活跃度不足，还不能领取这个宝箱。"),
        WelfareResult::AlreadyClaimed => xlqy3_shared::tr!("这个宝箱今天已经领过了。"),
        WelfareResult::AccountLimit => xlqy3_shared::tr!("本账号今天已有两个角色领取过活跃宝箱。"),
        WelfareResult::BagFull => xlqy3_shared::tr!("物品栏空间不足，请整理后再领取。"),
        WelfareResult::AlreadySigned => xlqy3_shared::tr!("今天已经签到过了。"),
        WelfareResult::InvalidTier => xlqy3_shared::tr!("没有这个宝箱。"),
        WelfareResult::Unavailable => xlqy3_shared::tr!("现在不能领取。"),
        WelfareResult::NotReached => xlqy3_shared::tr!("还没有达到领取条件。"),
        WelfareResult::NoSeason => xlqy3_shared::tr!("当前没有进行中的赛季。"),
        WelfareResult::UnknownKey => xlqy3_shared::tr!("没有这个奖励。"),
    }
}

/// Run one claim (or nothing for `Status`) and return the result message.
fn perform(
    player: &mut PlayerState,
    world: &mut World,
    action: WelfareAction,
    tier: u8,
    key: &str,
) -> (WelfareResult, String) {
    let today = today(world);
    if action != WelfareAction::Status && player.dead {
        let result = WelfareResult::Unavailable;
        return (result, message_for(result).into());
    }
    let outcome = match action {
        WelfareAction::Status | WelfareAction::OpenAmbassador => {
            return (WelfareResult::None, String::new())
        }
        WelfareAction::ClaimChest => {
            let account = world
                .process_player_account(&player.name)
                .map(str::to_owned);
            let World {
                data: game_data,
                reward_claims,
                ..
            } = world;
            let crate::world::GameData { items, .. } = &**game_data;
            super::claim_chest(
                player,
                items,
                reward_claims,
                account.as_deref(),
                tier,
                today,
                &mut rand::thread_rng(),
            )
        }
        WelfareAction::SignIn => {
            super::sign_in(player, &world.data.items, today, &mut rand::thread_rng())
        }
        WelfareAction::ClaimWeekly => crate::goals::claim_weekly(
            player,
            &world.data.items,
            world.data.goals.as_deref(),
            tier,
            today,
        )
        .map(|message| super::Claimed { message }),
        WelfareAction::ClaimSeason => crate::goals::claim_season(
            player,
            &world.data.items,
            world.data.goals.as_deref(),
            tier,
            today,
        )
        .map(|message| super::Claimed { message }),
        WelfareAction::ClaimAchievement => crate::goals::claim_achievement(
            player,
            &world.data.items,
            world.data.goals.as_deref(),
            key,
            today,
        )
        .map(|message| super::Claimed { message }),
    };
    match outcome {
        Ok(claimed) => (WelfareResult::Claimed, claimed.message),
        Err(result) => (result, message_for(result).into()),
    }
}

/// `C2sWelfareRequest`: answer with one complete status frame.
pub(crate) fn welfare_request_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    action: WelfareAction,
    tier: u8,
    key: &str,
) -> Outcome {
    let today = today(&world);
    refresh(player, &world, today);
    let (result, message) = perform(player, &mut *world, action, tier, key);
    let mut status = status_for(player, &world);
    status.result = result;
    status.message = message;
    Outcome {
        frames: vec![status_frame(&status)],
        granted: result == WelfareResult::Claimed,
        tower: None,
    }
}

/// This week's 通天塔 progress (rolled on a copy, so a stale week reads 0).
pub(crate) fn tower_facts(player: &PlayerState, world: &World) -> Option<TowerFacts> {
    use crate::dungeon;
    let tower = world.dungeons.tower.as_ref()?;
    let today = dungeon::local_day_at(world.simulation_clock.unix_time_ms());
    let mut progress = player.tower.clone();
    dungeon::roll_week(&mut progress, dungeon::week_id_for_day(today));
    let swept = if progress.sweep_day == today {
        progress.swept_today
    } else {
        0
    };
    Some(TowerFacts {
        week_best: progress.week.best_floor,
        all_time_best: progress.all_time_best_floor,
        next_floor: dungeon::next_floor(&progress, tower),
        top_floor: tower.top_floor(),
        sweep_limit: dungeon::sweep_limit(&progress, tower),
        sweep_left_today: tower.sweep.daily_floor_cap.saturating_sub(swept),
    })
}

/// 灵兽谷/御风台 and 灵兽使者 facts (`None` without the declarations).
pub(crate) fn pet_mount_facts(player: &PlayerState, world: &World) -> Option<PetMountFacts> {
    use crate::pet_mount::{progression, ExchangeCost};
    let rules = world.data.items.pet_mount_rules()?;
    let catalogue = world.dungeons.trials.as_ref()?;
    let day = today(world);
    let trials = catalogue
        .trials
        .iter()
        .map(|decl| TrialFacts {
            trial: decl.kind(),
            runs_used: player.trials.runs_on(decl.kind(), day),
            runs_max: catalogue.daily_reward_runs,
            progress: crate::pet_mount::trials::progress_value(player, decl.kind()),
            difficulties: decl
                .difficulties
                .iter()
                .map(|difficulty| (difficulty.name.clone(), difficulty.min_progress))
                .collect(),
        })
        .collect();
    let spring = &rules.spring;
    Some(PetMountFacts {
        trials,
        pet: progression::pet_status(player, rules, day),
        mount: progression::mount_status(player),
        spring_rule: xlqy3_shared::tr!(
            "灵泉有效期内，出战宠物每{}秒回复{}点生命，不消耗任何东西，不能复活。每次兑换加{}天，最多保留{}天。",
            spring.interval_secs,
            spring.heal,
            spring.exchanges.first().map_or(0, |exchange| exchange.days),
            spring.max_days
        ),
        exchanges: spring
            .exchanges
            .iter()
            .map(|exchange| ExchangeFacts {
                id: exchange.id.clone(),
                cost: match &exchange.cost {
                    ExchangeCost::Item { name, count } => format!("{name}×{count}"),
                    ExchangeCost::Numen { amount } => xlqy3_shared::tr!(fmt "元神×{amount}"),
                },
                days: exchange.days,
            })
            .collect(),
        aptitude_next: progression::next_step(player, rules, progression::Line::PetAptitude),
        tier_next: progression::next_step(player, rules, progression::Line::MountTier),
    })
}

fn facts<'a>(
    player: &'a PlayerState,
    status: &'a WelfareStatus,
    world: &'a World,
) -> MenuFacts<'a> {
    let (date, now) = ambassador::local_now(world.simulation_clock.unix_time_ms());
    MenuFacts {
        status,
        player,
        date,
        now,
        tower: tower_facts(player, world),
        pet_mount: pet_mount_facts(player, world),
        afk_display: world.data.afk_display.as_deref(),
    }
}

/// Run a 灵兽使者 request on the player. Returns the dialogue text and
/// whether the player changed.
fn spirit_action(player: &mut PlayerState, world: &mut World, intent: &Intent) -> (String, bool) {
    let data = std::sync::Arc::clone(&world.data);
    let Some(rules) = data.items.pet_mount_rules() else {
        return (xlqy3_shared::tr!("灵兽使者暂未开放").into(), false);
    };
    if player.dead {
        return (xlqy3_shared::tr!("死亡状态不能操作").into(), false);
    }
    let day = today(world);
    let result = match intent {
        Intent::SpringExchange(id) => {
            crate::pet_mount::spring::exchange(player, &rules.spring, id, day).map(|done| done.text)
        }
        Intent::Raise(line) => crate::pet_mount::progression::raise(player, rules, *line, day),
        _ => return (String::new(), false),
    };
    match result {
        Ok(text) => {
            // 资质 changes the live pet's stats; 升阶 the worn mount's.
            crate::equipment::recalculate_player(player, &world.data.items, day);
            crate::effects::clamp_player_resources(player, &world.data.skills);
            world.sync_owned_pet(player);
            (text, true)
        }
        Err(reason) => (reason, false),
    }
}

/// The player talked to the 活动大使 (target already validated).
pub(crate) fn talk_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    npc_id: &str,
) -> Outcome {
    let today = today(&world);
    refresh(player, &world, today);
    crate::session::afk_requests::roll_commissions(player, &mut *world, today);
    crate::afk::activity::refresh(
        player,
        world.data.afk_display.as_deref(),
        &world.data.items,
        today,
    );
    world.next_ambassador_interaction = world.next_ambassador_interaction.wrapping_add(1);
    let interaction_id = format!("ambassador-{}", world.next_ambassador_interaction);
    let status = status_for(player, &world);
    let (dialogue, message) = ambassador::open(
        interaction_id,
        npc_id.to_owned(),
        &facts(player, &status, &world),
    );
    world
        .ambassador_dialogues
        .insert(player.name.clone(), dialogue);
    Outcome {
        frames: vec![encode_s2c(&message)],
        granted: false,
        tower: None,
    }
}

/// A HUD 活动 shortcut (`WelfareAction::OpenAmbassador`): open the 活动大使
/// menu at `page` without the NPC. `page` is [`ambassador::PAGE_MAIN`] or
/// one of the main menu's current choices, validated exactly like a click
/// on that row; anything else (unknown, 离开, a page not offered today) and a
/// dead character fail closed with a status frame and open nothing. Any
/// previous 活动大使 conversation is replaced, so its answers turn stale.
#[cfg(test)]
pub(crate) async fn open_remote(
    player: &mut PlayerState,
    world: &SharedWorld,
    page: &str,
) -> Outcome {
    crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            open_remote_in(player, job_world, page)
        })
    })
    .await
}

/// [`open_remote`] on the world itself (inside a world job).
pub(crate) fn open_remote_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    page: &str,
) -> Outcome {
    let today = today(&world);
    refresh(player, &world, today);
    let refused = |world: &World, player: &PlayerState, result: WelfareResult| {
        let mut status = status_for(player, world);
        status.result = result;
        status.message = match result {
            WelfareResult::UnknownKey => xlqy3_shared::tr!("没有这个活动页面。").to_owned(),
            _ => xlqy3_shared::tr!("死亡状态不能打开活动。").to_owned(),
        };
        Outcome {
            frames: vec![status_frame(&status)],
            granted: false,
            tower: None,
        }
    };
    if player.dead {
        return refused(&world, player, WelfareResult::Unavailable);
    }
    crate::session::afk_requests::roll_commissions(player, &mut *world, today);
    crate::afk::activity::refresh(
        player,
        world.data.afk_display.as_deref(),
        &world.data.items,
        today,
    );

    // Direct glass-UI actions (XLQY 3.0): remote unified workshop actions on
    // ANY equipment/pet/mount (equipped OR in bag) with zero legacy dialogue.
    if let Some(cmd) = page.strip_prefix("workshop:") {
        return super::workshop_remote::handle(player, world, cmd, today);
    }

    // Direct glass-UI actions (XLQY 3.0): execute commissions & special activity
    // acceptance immediately without popping the legacy 2004 NPC dialogue box.
    if page == ambassador::CHOICE_ACCEPT_COMMISSIONS {
        let seq_before = player.task_state.transition_seq;
        let accepted = crate::afk::commissions::accept_all(player, today);
        let text = if accepted > 0 {
            xlqy3_shared::tr!(fmt "已接取今日{accepted}个每日委托，完成后自动发放奖励。")
        } else {
            xlqy3_shared::tr!("今日每日委托已全部接取。").to_owned()
        };
        let mut status = status_for(player, &world);
        status.result = if accepted > 0 {
            WelfareResult::Claimed
        } else {
            WelfareResult::None
        };
        status.message = text.clone();
        let mut frames = vec![
            status_frame(&status),
            crate::session::afk_requests::status_frame(
                player,
                &world,
                xlqy3_shared::afk::AfkResult::Ok,
                &text,
            ),
        ];
        if player.task_state.transition_seq != seq_before {
            frames.push(encode_s2c(&crate::task_state::snapshot(
                player,
                &world.data,
            )));
        }
        return Outcome {
            frames,
            granted: false,
            tower: None,
        };
    }
    if let Some(slot_spec) = page.strip_prefix("accept_commission:") {
        let seq_before = player.task_state.transition_seq;
        let commission_id = slot_spec
            .parse::<usize>()
            .ok()
            .and_then(|idx| player.afk.commissions.get(idx).map(|c| c.id.clone()))
            .unwrap_or_else(|| slot_spec.to_owned());
        let key = format!("{}{}", crate::afk::activity::COMMISSION_KEY, commission_id);
        let (result, text) = match crate::afk::activity::accept(
            player,
            world.data.afk_display.as_deref(),
            &key,
            today,
            |_| true,
        ) {
            Ok(title) => (
                WelfareResult::Claimed,
                crate::afk::activity::accepted_text(&title),
            ),
            Err(reason) => (WelfareResult::Unavailable, reason),
        };
        let mut status = status_for(player, &world);
        status.result = result;
        status.message = text.clone();
        let mut frames = vec![
            status_frame(&status),
            crate::session::afk_requests::status_frame(
                player,
                &world,
                xlqy3_shared::afk::AfkResult::Ok,
                &text,
            ),
        ];
        if player.task_state.transition_seq != seq_before {
            frames.push(encode_s2c(&crate::task_state::snapshot(
                player,
                &world.data,
            )));
        }
        return Outcome {
            frames,
            granted: false,
            tower: None,
        };
    }
    if let Some(activity_key) = page.strip_prefix(ambassador::CHOICE_ACTIVITY_PREFIX) {
        let seq_before = player.task_state.transition_seq;
        let available: Vec<_> = {
            let status = status_for(player, &world);
            let facts = facts(player, &status, &world);
            crate::afk::declaration::ActivityEvent::ALL
                .into_iter()
                .filter(|event| ambassador::activity_available(&facts, *event))
                .collect()
        };
        let (result, text) = match crate::afk::activity::accept(
            player,
            world.data.afk_display.as_deref(),
            activity_key,
            today,
            |event| available.contains(&event),
        ) {
            Ok(title) => (
                WelfareResult::Claimed,
                crate::afk::activity::accepted_text(&title),
            ),
            Err(reason) => (WelfareResult::Unavailable, reason),
        };
        let mut status = status_for(player, &world);
        status.result = result;
        status.message = text.clone();
        let mut frames = vec![
            status_frame(&status),
            crate::session::afk_requests::status_frame(
                player,
                &world,
                xlqy3_shared::afk::AfkResult::Ok,
                &text,
            ),
        ];
        if player.task_state.transition_seq != seq_before {
            frames.push(encode_s2c(&crate::task_state::snapshot(
                player,
                &world.data,
            )));
        }
        return Outcome {
            frames,
            granted: false,
            tower: None,
        };
    }

    world.next_ambassador_interaction = world.next_ambassador_interaction.wrapping_add(1);
    let interaction_id = format!("ambassador-{}", world.next_ambassador_interaction);
    let status = status_for(player, &world);
    let facts = facts(player, &status, &world);
    let (mut dialogue, main) = ambassador::open(interaction_id, String::new(), &facts);
    dialogue.remote = true;
    if page.starts_with(ambassador::CHOICE_TRIAL_PREFIX) {
        // 活动中心 试炼副本 「进入挑战」: the difficulty picked in the hub,
        // validated exactly like that row of the 灵兽谷与御风台 page (which
        // must be on today's main menu); the session then enters the trial.
        let trials = ambassador::interpret(
            &dialogue,
            ambassador::NODE_MAIN,
            DialogueResponseKind::Choose,
            ambassador::CHOICE_TRIALS,
        );
        let Some(Intent::Show(target)) = trials else {
            return refused(&world, player, WelfareResult::UnknownKey);
        };
        let _ = ambassador::show(&mut dialogue, &target, &facts);
        let entry = ambassador::interpret(
            &dialogue,
            ambassador::NODE_TRIALS,
            DialogueResponseKind::Choose,
            page,
        );
        let Some(Intent::EnterTrial(trial, difficulty)) = entry else {
            return refused(&world, player, WelfareResult::UnknownKey);
        };
        world
            .ambassador_dialogues
            .insert(player.name.clone(), dialogue);
        return Outcome {
            frames: Vec::new(),
            granted: false,
            tower: Some(TowerAction::Trial(trial, difficulty)),
        };
    }
    let message = if page == ambassador::PAGE_MAIN {
        main
    } else {
        match ambassador::interpret(
            &dialogue,
            ambassador::NODE_MAIN,
            DialogueResponseKind::Choose,
            page,
        ) {
            Some(Intent::Show(target)) => ambassador::show(&mut dialogue, &target, &facts),
            _ => return refused(&world, player, WelfareResult::UnknownKey),
        }
    };
    world
        .ambassador_dialogues
        .insert(player.name.clone(), dialogue);
    Outcome {
        frames: vec![encode_s2c(&message)],
        granted: false,
        tower: None,
    }
}

/// Whether `interaction_id` belongs to this character's open 活动大使 menu.
pub(crate) fn owns_interaction_in(
    player: &PlayerState,
    world: &mut crate::world::World,
    interaction_id: &str,
) -> bool {
    world
        .ambassador_dialogues
        .get(&player.name)
        .is_some_and(|dialogue| dialogue.interaction_id == interaction_id)
}

/// Answer one `C2sDialogueResponse` of the 活动大使 menu. The caller checked
/// [`owns_interaction`]. An invalid response or a target out of range ends
/// the conversation.
pub(crate) fn respond_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    node_id: &str,
    kind: DialogueResponseKind,
    choice_id: &str,
) -> Outcome {
    let Some(mut dialogue): Option<AmbassadorDialogue> =
        world.ambassador_dialogues.remove(&player.name)
    else {
        return Outcome::default();
    };
    let in_range = !player.dead
        && (dialogue.remote
            || world
                .validate_entity_target(
                    &player.map,
                    player.x,
                    player.y,
                    &dialogue.npc_id,
                    crate::world::EntityIntent::Talk,
                )
                .is_ok_and(|npc| ambassador::is_ambassador(&player.map, &npc.template.name)));
    let intent = if in_range {
        ambassador::interpret(&dialogue, node_id, kind, choice_id)
    } else {
        None
    };
    let close = || {
        encode_s2c(&ambassador::end_message(
            &dialogue.interaction_id,
            &dialogue.npc_id,
        ))
    };
    let Some(intent) = intent else {
        return Outcome {
            frames: vec![close()],
            granted: false,
            tower: None,
        };
    };
    let task_seq_before = player.task_state.transition_seq;
    let today = today(&world);
    refresh(player, &world, today);
    crate::session::afk_requests::roll_commissions(player, &mut *world, today);
    crate::afk::activity::refresh(
        player,
        world.data.afk_display.as_deref(),
        &world.data.items,
        today,
    );
    let (message, status_frame_after, granted) = match intent {
        Intent::Close => {
            return Outcome {
                frames: vec![close()],
                granted: false,
                tower: None,
            };
        }
        Intent::EnterTower | Intent::SweepTower | Intent::EnterTrial(..) => {
            let action = match intent {
                Intent::EnterTower => TowerAction::Enter,
                Intent::EnterTrial(trial, difficulty) => TowerAction::Trial(trial, difficulty),
                _ => TowerAction::Sweep,
            };
            world
                .ambassador_dialogues
                .insert(player.name.clone(), dialogue);
            return Outcome {
                frames: Vec::new(),
                granted: false,
                tower: Some(action),
            };
        }
        Intent::Show(target) => {
            let status = status_for(player, &world);
            let message = ambassador::show(&mut dialogue, &target, &facts(player, &status, &world));
            (message, None, false)
        }
        Intent::SpringExchange(_) | Intent::Raise(_) => {
            let (text, changed) = spirit_action(player, &mut *world, &intent);
            let message = ambassador::spirit_result(&mut dialogue, text, player);
            (message, None, changed)
        }
        Intent::AcceptCommissions => {
            let accepted = crate::afk::commissions::accept_all(player, today);
            let text = if accepted > 0 {
                xlqy3_shared::tr!(fmt "已接取今日{accepted}个每日委托，完成后自动发放奖励。")
            } else {
                xlqy3_shared::tr!("今天没有可以接取的每日委托。").to_owned()
            };
            let frame = crate::session::afk_requests::status_frame(
                player,
                &world,
                xlqy3_shared::afk::AfkResult::Ok,
                &text,
            );
            let message = ambassador::afk_result(&mut dialogue, text, player);
            (message, Some(frame), false)
        }
        Intent::AcceptActivity(key) => {
            let available = {
                let status = status_for(player, &world);
                let facts = facts(player, &status, &world);
                let open: Vec<_> = crate::afk::declaration::ActivityEvent::ALL
                    .into_iter()
                    .filter(|event| ambassador::activity_available(&facts, *event))
                    .collect();
                open
            };
            let text = match crate::afk::activity::accept(
                player,
                world.data.afk_display.as_deref(),
                &key,
                today,
                |event| available.contains(&event),
            ) {
                Ok(title) => crate::afk::activity::accepted_text(&title),
                Err(reason) => reason,
            };
            // The 每日委托 rows of the web 挂机 page follow too.
            let frame = crate::session::afk_requests::status_frame(
                player,
                &world,
                xlqy3_shared::afk::AfkResult::Ok,
                &text,
            );
            let message = ambassador::daily_result(&mut dialogue, text, player);
            (message, Some(frame), false)
        }
        Intent::SetOffline(enabled) => {
            player.afk.offline.enabled = enabled;
            let text = if enabled {
                xlqy3_shared::tr!("已开启离线挂机：下线后按最近7天在线挂机效率的70%结算，每天免费8小时，托管时间可延长到16小时。")
            } else {
                xlqy3_shared::tr!("已关闭离线挂机。")
            }
            .to_owned();
            let frame = crate::session::afk_requests::status_frame(
                player,
                &world,
                xlqy3_shared::afk::AfkResult::Ok,
                &text,
            );
            let message = ambassador::afk_result(&mut dialogue, text, player);
            (message, Some(frame), false)
        }
        Intent::ClaimChest(_)
        | Intent::SignIn
        | Intent::ClaimWeekly(_)
        | Intent::ClaimSeasonAll
        | Intent::ClaimAchievement(_) => {
            let (action, tier, key, parent) = match &intent {
                Intent::ClaimChest(tier) => (
                    WelfareAction::ClaimChest,
                    *tier,
                    "",
                    ambassador::Parent::Welfare,
                ),
                Intent::ClaimWeekly(tier) => (
                    WelfareAction::ClaimWeekly,
                    *tier,
                    "",
                    ambassador::Parent::Weekly,
                ),
                Intent::ClaimSeasonAll => {
                    (WelfareAction::ClaimSeason, 0, "", ambassador::Parent::Goals)
                }
                Intent::ClaimAchievement(id) => (
                    WelfareAction::ClaimAchievement,
                    0,
                    id.as_str(),
                    ambassador::Parent::Goals,
                ),
                _ => (WelfareAction::SignIn, 0, "", ambassador::Parent::Welfare),
            };
            let (result, text) = perform(player, &mut *world, action, tier, key);
            let mut status = status_for(player, &world);
            status.result = result;
            status.message = text.clone();
            let frame = status_frame(&status);
            let message = ambassador::claim_result_to(&mut dialogue, parent, text, player);
            (message, Some(frame), result == WelfareResult::Claimed)
        }
    };
    world
        .ambassador_dialogues
        .insert(player.name.clone(), dialogue);
    let mut frames = vec![encode_s2c(&message)];
    frames.extend(status_frame_after);
    if player.task_state.transition_seq != task_seq_before {
        // An accepted 活动任务 (or a reset one) changes the task log.
        frames.push(encode_s2c(&crate::task_state::snapshot(
            player,
            &world.data,
        )));
    }
    Outcome {
        frames,
        granted,
        tower: None,
    }
}

/// Answer a tower request of the open menu: `Ok(None)` (entered: the
/// character is being moved into the tower) closes the conversation;
/// `Ok(Some(text))` (扫荡 result) and `Err(reason)` (refusal) show the text
/// as a Line that returns to the tower page.
pub(crate) async fn tower_answer(
    player: &PlayerState,
    world: &SharedWorld,
    action: TowerAction,
    result: Result<Option<String>, String>,
) -> Vec<Vec<u8>> {
    crate::session::world_job::on_world(world, |job_world| {
        tower_answer_in(player, &mut *job_world, action, result)
    })
    .await
}

/// [`tower_answer`] on the world itself (inside a world job).
pub(crate) fn tower_answer_in(
    player: &PlayerState,
    world: &mut crate::world::World,
    action: TowerAction,
    result: Result<Option<String>, String>,
) -> Vec<Vec<u8>> {
    let Some(mut dialogue) = world.ambassador_dialogues.remove(&player.name) else {
        return Vec::new();
    };
    let text = match result {
        Ok(None) => {
            return vec![encode_s2c(&ambassador::end_message(
                &dialogue.interaction_id,
                &dialogue.npc_id,
            ))];
        }
        Ok(Some(text)) | Err(text) => text,
    };
    let message = match action {
        TowerAction::Trial(..) => ambassador::trial_result(&mut dialogue, text, player),
        _ => ambassador::tower_result(&mut dialogue, text, player),
    };
    world
        .ambassador_dialogues
        .insert(player.name.clone(), dialogue);
    vec![encode_s2c(&message)]
}

/// After a committed command: hand queued grants to the ledger. A rolled-back
/// command restored the player clone, so its grants are already gone.
pub(crate) async fn flush_pending_grants(player: &mut PlayerState, world: &SharedWorld) {
    if player.welfare.pending_grants.is_empty() {
        return;
    }
    crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            flush_pending_grants_in(player, job_world)
        })
    })
    .await
}

/// [`flush_pending_grants`] on the world itself (inside a world job).
pub(crate) fn flush_pending_grants_in(player: &mut PlayerState, world: &mut crate::world::World) {
    if player.welfare.pending_grants.is_empty() {
        return;
    }
    let Some(account) = world
        .process_player_account(&player.name)
        .map(str::to_owned)
    else {
        return;
    };
    let grants = std::mem::take(&mut player.welfare.pending_grants);
    world.record_reward_grants(&account, &player.name, grants);
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
