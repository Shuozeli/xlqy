//! 每日任务 v2 and 材料收购 (`docs/design/daily-tasks-v2.md`).
//!
//! Every day a character gets five options — two 杀怪 and one material each
//! from 挖矿, 采集 and 剥取 — and picks up to three. A 杀怪 task finishes on
//! its last kill, a material task when the player hands the materials in from
//! the bag. Each finished task grants the stage's fixed reward and 活跃度 and
//! leaves one 自选奖励 to pick; those never expire.
//!
//! Every command works on a copy of the character and commits it only when
//! everything succeeded, so taking materials and granting the reward are one
//! step (and one save). Commands carry the revision they were made for: a
//! double click or a resend after a reconnect is refused.

use rand::seq::SliceRandom;
use rand::Rng;
use xlqy3_shared::afk::{
    DailyKind, DailyTask, DailyTaskView, DailyTasksView, MaterialSourceView, PurchaseView,
    DAILY_OPTIONS, DAILY_PICKS,
};
use xlqy3_shared::map_key::base_map_name;
use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::commissions::{describe_rewards, Completed};
use super::daily_declaration::{DailyCatalogue, KillTarget, Material, MaterialSkill};
use crate::items::ItemCatalogue;
use crate::reward_grant::{grant_reward, RewardEntry, RewardSource};

/// Ledger source kinds.
pub(crate) const LEDGER_TASK: &str = "daily_task";
pub(crate) const LEDGER_PICK: &str = "daily_task_pick";
pub(crate) const LEDGER_PURCHASE: &str = "material_purchase";

const KILL_OPTIONS: usize = 2;
/// 杀怪 targets are at most this far below / above the character.
const KILL_LEVELS_BELOW: u8 = 10;
const KILL_LEVELS_ABOVE: u8 = 3;
/// Targets for characters above every ordinary map.
const HIGH_LEVEL_KILLS: std::ops::RangeInclusive<u8> = 50..=68;
/// A material map may be at most this many levels above the character.
const MATERIAL_LEVELS_ABOVE: u8 = 4;
/// Materials are drawn from this many of the best ranks in reach.
const BEST_RANKS: usize = 2;
/// 材料收购 takes one material up to this rank and one above it per skill,
/// so beginners and specialists both find something.
const PURCHASE_LOW_RANK: u8 = 3;

/// What the rules need besides the character.
pub(crate) struct Context<'a> {
    pub(crate) catalogue: &'a DailyCatalogue,
    pub(crate) items: &'a ItemCatalogue,
    pub(crate) goals: Option<&'a crate::goals::GoalRules>,
    /// The goals of the day and week.
    pub(crate) display: Option<&'a super::activity::Display>,
    pub(crate) today: i32,
}

/// The character's rank in a life skill (`None`: not learned).
fn rank(player: &PlayerState, skill: MaterialSkill) -> Option<u8> {
    player
        .skills
        .iter()
        .find(|entry| entry.skill_id == skill.skill_id())
        .map(|entry| entry.level)
}

fn pick_kills<'a>(
    catalogue: &'a DailyCatalogue,
    level: u8,
    count: usize,
    rng: &mut impl Rng,
) -> Vec<&'a KillTarget> {
    let mut within = |low: u8, high: u8| -> Vec<&'a KillTarget> {
        let mut pool: Vec<&KillTarget> = catalogue
            .kills
            .iter()
            .filter(|kill| (low..=high).contains(&kill.level))
            .collect();
        pool.shuffle(rng);
        pool
    };
    let mut pool = within(
        level.saturating_sub(KILL_LEVELS_BELOW),
        level.saturating_add(KILL_LEVELS_ABOVE),
    );
    let one_map = pool.iter().all(|kill| kill.map == pool[0].map);
    if pool.len() < count || (one_map && level > *HIGH_LEVEL_KILLS.end()) {
        pool = if level < *HIGH_LEVEL_KILLS.start() {
            // 3.0 raises whole maps to level 60, so a character on the way up
            // may find nothing near: then easier targets, never harder ones.
            within(0, level.saturating_add(KILL_LEVELS_ABOVE))
        } else {
            within(*HIGH_LEVEL_KILLS.start(), *HIGH_LEVEL_KILLS.end())
        };
    }
    // Different maps first; a beginner has only one.
    let mut picked: Vec<&KillTarget> = Vec::new();
    for distinct in [true, false] {
        for kill in &pool {
            if picked.len() < count
                && !picked.contains(kill)
                && (!distinct || picked.iter().all(|other| other.map != kill.map))
            {
                picked.push(kill);
            }
        }
    }
    picked
}

/// The source a character of `level` can work, if any.
fn reachable_map(material: &Material, level: u8) -> Option<&str> {
    material
        .sources
        .iter()
        .find(|source| source.level <= level.saturating_add(MATERIAL_LEVELS_ABOVE))
        .map(|source| source.map.as_str())
}

fn pick_material<'a>(
    catalogue: &'a DailyCatalogue,
    skill: MaterialSkill,
    rank: u8,
    level: u8,
    rng: &mut impl Rng,
) -> Option<(&'a Material, &'a str)> {
    let pool: Vec<(&Material, &str)> = catalogue
        .materials
        .iter()
        .filter(|material| material.skill == skill && material.rank <= rank)
        .filter_map(|material| Some((material, reachable_map(material, level)?)))
        .collect();
    let mut ranks: Vec<u8> = pool.iter().map(|(material, _)| material.rank).collect();
    ranks.sort_unstable_by(|a, b| b.cmp(a));
    ranks.dedup();
    ranks.truncate(BEST_RANKS);
    pool.into_iter()
        .filter(|(material, _)| ranks.contains(&material.rank))
        .collect::<Vec<_>>()
        .choose(rng)
        .copied()
}

/// Five options for the character. A life skill it lacks is replaced by one
/// more 杀怪.
pub(crate) fn draw(
    player: &PlayerState,
    catalogue: &DailyCatalogue,
    rng: &mut impl Rng,
) -> Vec<DailyTask> {
    let materials: Vec<DailyTask> = MaterialSkill::ALL
        .into_iter()
        .filter_map(|skill| {
            let (material, map) =
                pick_material(catalogue, skill, rank(player, skill)?, player.level, rng)?;
            Some(DailyTask {
                kind: DailyKind::Deliver,
                target: material.name.clone(),
                map: map.to_owned(),
                required: catalogue.deliver_count,
                ..DailyTask::default()
            })
        })
        .collect();
    let kills = (DAILY_OPTIONS - materials.len()).max(KILL_OPTIONS);
    let count = catalogue.stage(player.asc_class as u8).kill_count;
    pick_kills(catalogue, player.level, kills, rng)
        .into_iter()
        .map(|kill| DailyTask {
            kind: DailyKind::Kill,
            target: kill.target.clone(),
            map: kill.map.clone(),
            required: count,
            ..DailyTask::default()
        })
        .chain(materials)
        .collect()
}

/// Replace yesterday's options with today's. Finished tasks' unpicked
/// rewards stay.
pub(crate) fn roll(
    player: &mut PlayerState,
    catalogue: &DailyCatalogue,
    today: i32,
    rng: &mut impl Rng,
) {
    if player.afk.daily.picked() > 0 {
        // Yesterday's picked tasks leave the task log (活动任务).
        let _ = crate::task_state::next_revision(player);
    }
    let tasks = draw(player, catalogue, rng);
    player.afk.daily.start_day(today, tasks);
}

pub(crate) fn title(task: &DailyTask) -> String {
    match task.kind {
        DailyKind::Kill => xlqy3_shared::tr!("每日任务：击败{}", task.target),
        DailyKind::Deliver => xlqy3_shared::tr!("每日任务：上交{}", task.target),
    }
}

/// Refuse a command made for an older state.
fn current(player: &PlayerState, today: i32, revision: u32) -> Result<(), String> {
    if player.dead {
        return Err(xlqy3_shared::tr!("死亡状态不能操作").into());
    }
    if player.afk.daily.revision != revision || player.afk.daily.day > today {
        return Err(xlqy3_shared::tr!("每日任务已更新，请看最新内容后再操作。").into());
    }
    Ok(())
}

fn no_task() -> String {
    xlqy3_shared::tr!("这个任务现在不能操作。").into()
}

/// Today's task `index`.
fn task(player: &PlayerState, today: i32, index: usize) -> Result<&DailyTask, String> {
    if player.afk.daily.day != today {
        return Err(no_task());
    }
    player.afk.daily.tasks.get(index).ok_or_else(no_task)
}

/// Whether one more option may be picked.
pub(crate) fn can_choose(player: &PlayerState, today: i32) -> bool {
    player.afk.daily.day == today && player.afk.daily.picked() < DAILY_PICKS
}

/// Commit `next` after an accepted command.
pub(super) fn commit(player: &mut PlayerState, mut next: PlayerState) {
    next.afk.daily.revision = next.afk.daily.revision.wrapping_add(1);
    *player = next;
}

fn set_chosen(
    player: &mut PlayerState,
    index: usize,
    chosen: bool,
) -> Result<String, String> {
    let mut next = player.clone();
    let revision = crate::task_state::next_revision(&mut next).map_err(|_| no_task())?;
    let task = &mut next.afk.daily.tasks[index];
    task.chosen = chosen;
    task.progress = 0;
    task.revision = revision;
    let title = title(task);
    if chosen {
        crate::player_log::record(
            &mut next,
            xlqy3_shared::player_log::PlayerLogEntry::quest(true, &title),
        );
    }
    commit(player, next);
    Ok(title)
}

/// Pick an option. Kills count from now on.
pub(crate) fn choose(
    player: &mut PlayerState,
    today: i32,
    index: usize,
    revision: u32,
) -> Result<String, String> {
    current(player, today, revision)?;
    if task(player, today, index)?.chosen {
        return Err(no_task());
    }
    if !can_choose(player, today) {
        return Err(xlqy3_shared::tr!(
            "今天已经选满{}个每日任务，先退掉一个没完成的再选。",
            DAILY_PICKS
        ));
    }
    let title = set_chosen(player, index, true)?;
    Ok(xlqy3_shared::tr!("已选定「{}」。", title))
}

/// Give up an unfinished pick; its progress is lost.
pub(crate) fn drop_task(
    player: &mut PlayerState,
    today: i32,
    index: usize,
    revision: u32,
) -> Result<String, String> {
    current(player, today, revision)?;
    if !task(player, today, index)?.active() {
        return Err(no_task());
    }
    let title = set_chosen(player, index, false)?;
    Ok(xlqy3_shared::tr!("已退掉「{}」，可以换别的任务。", title))
}

/// A stack that may be handed in: never 认主 or expired.
fn usable(item: &ItemSlot, name: &str, today: i32) -> bool {
    item.name == name && !item.bound && !crate::inventory::is_expired(item, today)
}

/// Take `count` of `name` from the bag, worst quality first. All or nothing.
pub(super) fn take_materials(
    player: &mut PlayerState,
    name: &str,
    count: u16,
    today: i32,
) -> Result<(), String> {
    if player.item_lock {
        return Err(xlqy3_shared::tr!("物品已加锁，先解锁再交材料。").into());
    }
    let mut stacks: Vec<(i32, usize, u16)> = player
        .inventory
        .bag
        .iter()
        .enumerate()
        .filter_map(|(index, slot)| Some((index, slot.as_ref()?)))
        .filter(|(_, item)| usable(item, name, today))
        .map(|(index, item)| {
            let quality = i32::from(item.item_class) * 5 + i32::from(item.quality);
            (quality, index, item.quantity)
        })
        .collect();
    let have: u32 = stacks.iter().map(|(_, _, quantity)| u32::from(*quantity)).sum();
    if have < u32::from(count) {
        return Err(xlqy3_shared::tr!(
            "{}不够：背包里有{}个能交的，需要{}个（认主的不能交）。",
            name,
            have,
            count
        ));
    }
    stacks.sort_unstable();
    let mut remaining = count;
    for (_, index, quantity) in stacks {
        let take = remaining.min(quantity);
        if take == 0 {
            break;
        }
        crate::crafting::consume_bag_at(&mut player.inventory, index, take);
        remaining -= take;
    }
    Ok(())
}

/// Whether the items of `rewards` fit the bag as it is now.
fn fits_bag(player: &PlayerState, items: &ItemCatalogue, rewards: &[RewardEntry]) -> bool {
    let mut inventory = player.inventory.clone();
    rewards.iter().all(|reward| match reward {
        RewardEntry::Item { name, count } => u16::try_from(*count)
            .ok()
            .and_then(|count| items.new_source_slot(name, count).ok())
            .is_some_and(|slot| {
                crate::inventory::receive_source_item_to_bag(&mut inventory, items, slot).is_ok()
            }),
        _ => true,
    })
}

/// Grant the fixed reward and the 活跃度 of task `index` and leave its
/// 自选奖励 to pick. Works in place: the caller passes a copy.
/// 3.0.8 red-name rule: while `honor_v2 > 0`, finishing a daily task yields
/// zero rewards/picks/activity and instead reduces `honor_v2` by 1 (10 full
/// days × 3 dailies = 30 PK value).
fn finish(next: &mut PlayerState, ctx: &Context<'_>, index: usize) -> anyhow::Result<Completed> {
    let task = next.afk.daily.tasks[index].clone();
    let title = title(&task);
    if crate::social::is_red_v2(next) {
        let revision = crate::task_state::next_revision(next)?;
        next.honor_v2 = next.honor_v2.saturating_sub(1);
        let row = &mut next.afk.daily.tasks[index];
        row.progress = row.required;
        row.completed = true;
        row.revision = revision;
        crate::player_log::record(
            next,
            xlqy3_shared::player_log::PlayerLogEntry::quest(false, &title),
        );
        return Ok(Completed {
            message: xlqy3_shared::tr!(
                "「{}」完成：红名洗罪，PK值-1（剩余 {}，红名期间无任务奖励）。",
                title,
                next.honor_v2
            ),
        });
    }
    let stage = ctx.catalogue.stage(next.asc_class as u8);
    let source = RewardSource {
        kind: LEDGER_TASK,
        detail: format!("{}@{}", task.target, index + 1),
        day: ctx.today,
    };
    let granted = grant_reward(next, ctx.items, &source, &stage.rewards)?.describe();
    let revision = crate::task_state::next_revision(next)?;
    let daily = &mut next.afk.daily;
    let picks = match task.kind {
        DailyKind::Kill => &mut daily.kill_picks,
        DailyKind::Deliver => &mut daily.deliver_picks,
    };
    *picks = picks.saturating_add(1);
    let row = &mut daily.tasks[index];
    row.progress = row.required;
    row.completed = true;
    row.revision = revision;
    crate::rewards::credit_commission(next, ctx.goals, crate::rewards::DAILY_TASK_POINTS, ctx.today);
    crate::player_log::record(
        next,
        xlqy3_shared::player_log::PlayerLogEntry::quest(false, &title),
    );
    Ok(Completed {
        message: xlqy3_shared::tr!("「{}」完成：{}。还可以再选1样奖励。", title, granted),
    })
}

/// A kill credited to the character (`map` may be an instance key).
pub(crate) fn record_kill(
    player: &mut PlayerState,
    ctx: &Context<'_>,
    npc_name: &str,
    map: &str,
) -> Vec<Completed> {
    if player.afk.daily.day != ctx.today {
        return Vec::new();
    }
    let map = base_map_name(map);
    let mut completed = Vec::new();
    for index in 0..player.afk.daily.tasks.len() {
        let task = &player.afk.daily.tasks[index];
        if !task.active()
            || task.kind != DailyKind::Kill
            || task.target != npc_name
            || task.map != map
        {
            continue;
        }
        if task.progress + 1 == task.required {
            // A failed grant leaves the last kill to be tried again.
            let mut next = player.clone();
            match finish(&mut next, ctx, index) {
                Ok(done) => {
                    *player = next;
                    completed.push(done);
                }
                Err(error) => tracing::warn!(%error, npc_name, "daily task reward failed"),
            }
        } else if let Ok(revision) = crate::task_state::next_revision(player) {
            let task = &mut player.afk.daily.tasks[index];
            task.progress += 1;
            task.revision = revision;
        }
    }
    completed
}

fn failed(error: anyhow::Error) -> String {
    tracing::warn!(%error, "daily task command failed");
    no_task()
}

/// Item task objectives follow the bag after materials left it.
pub(super) fn reconcile(next: &mut PlayerState) -> Result<(), String> {
    crate::task_objectives::reconcile_item_progress(next).map(|_| ()).map_err(failed)
}

/// Hand in the materials of task `index`.
pub(crate) fn deliver(
    player: &mut PlayerState,
    ctx: &Context<'_>,
    index: usize,
    revision: u32,
) -> Result<String, String> {
    current(player, ctx.today, revision)?;
    let task = task(player, ctx.today, index)?.clone();
    if !task.active() || task.kind != DailyKind::Deliver {
        return Err(no_task());
    }
    let mut next = player.clone();
    take_materials(&mut next, &task.target, task.required, ctx.today)?;
    crate::pet_mount::ledger_spend(
        &mut next,
        format!("{LEDGER_TASK}.spend:{}@{}", task.target, index + 1),
        ctx.today,
        0,
        vec![(task.target.clone(), u32::from(task.required))],
    );
    let done = finish(&mut next, ctx, index).map_err(failed)?;
    reconcile(&mut next)?;
    commit(player, next);
    Ok(done.message)
}

pub(super) fn bag_full() -> String {
    xlqy3_shared::tr!("背包放不下，整理后再来领。奖励会一直留着。").into()
}

/// Take 自选奖励 `choice` of one finished task of `kind`.
pub(crate) fn pick_reward(
    player: &mut PlayerState,
    ctx: &Context<'_>,
    kind: DailyKind,
    choice: usize,
    revision: u32,
) -> Result<String, String> {
    if crate::social::is_red_v2(player) {
        return Err(xlqy3_shared::tr!("红名期间无法领取日常自选奖励。").into());
    }
    current(player, ctx.today, revision)?;
    let rewards = ctx.catalogue.choices(kind).get(choice).ok_or_else(no_task)?;
    let mut next = player.clone();
    let picks = match kind {
        DailyKind::Kill => &mut next.afk.daily.kill_picks,
        DailyKind::Deliver => &mut next.afk.daily.deliver_picks,
    };
    *picks = picks
        .checked_sub(1)
        .ok_or_else(|| xlqy3_shared::tr!("没有可以选的奖励。").to_owned())?;
    if !fits_bag(&next, ctx.items, rewards) {
        return Err(bag_full());
    }
    let source = RewardSource {
        kind: LEDGER_PICK,
        detail: format!("{}:{}", if kind == DailyKind::Kill { "kill" } else { "deliver" }, choice + 1),
        day: ctx.today,
    };
    let granted = grant_reward(&mut next, ctx.items, &source, rewards).map_err(failed)?;
    reconcile(&mut next)?;
    commit(player, next);
    Ok(xlqy3_shared::tr!("领取自选奖励：{}", granted.describe()))
}

/// Today's 材料收购: per life skill one material of rank 0–3 and one above,
/// each list in declaration order, one step per day. The same for everybody.
pub(crate) fn purchases(catalogue: &DailyCatalogue, today: i32) -> Vec<&Material> {
    MaterialSkill::ALL
        .into_iter()
        .flat_map(|skill| {
            [false, true].map(|high| {
                let pool: Vec<&Material> = catalogue
                    .materials
                    .iter()
                    .filter(|material| {
                        material.skill == skill && (material.rank > PURCHASE_LOW_RANK) == high
                    })
                    .collect();
                pool[today.rem_euclid(pool.len() as i32) as usize]
            })
        })
        .collect()
}

fn purchases_used(player: &PlayerState, today: i32) -> u8 {
    if player.afk.daily.purchase_day == today {
        player.afk.daily.purchases
    } else {
        0
    }
}

/// 材料收购: hand in one portion of today's material `index`; `pet` takes the
/// pet material instead (剥取 only).
pub(crate) fn sell(
    player: &mut PlayerState,
    ctx: &Context<'_>,
    index: usize,
    pet: bool,
    revision: u32,
) -> Result<String, String> {
    if crate::social::is_red_v2(player) {
        return Err(xlqy3_shared::tr!("红名期间无法参与材料收购。").into());
    }
    current(player, ctx.today, revision)?;
    let purchases = purchases(ctx.catalogue, ctx.today);
    let material = *purchases.get(index).ok_or_else(no_task)?;
    let band = ctx.catalogue.band(material.rank).ok_or_else(no_task)?;
    if pet && material.skill != MaterialSkill::Peel {
        return Err(no_task());
    }
    let rewards = if pet { &band.pet_rewards } else { &band.rewards };
    let used = purchases_used(player, ctx.today);
    if used >= ctx.catalogue.purchase.per_day {
        return Err(xlqy3_shared::tr!(
            "今天的材料收购已经交满{}份，明天再来。",
            ctx.catalogue.purchase.per_day
        ));
    }
    let count = ctx.catalogue.purchase.count;
    let mut next = player.clone();
    take_materials(&mut next, &material.name, count, ctx.today)?;
    if !fits_bag(&next, ctx.items, rewards) {
        return Err(xlqy3_shared::tr!("背包放不下奖励，整理后再交。").into());
    }
    let detail = format!("{}#{}", material.name, used + 1);
    crate::pet_mount::ledger_spend(
        &mut next,
        format!("{LEDGER_PURCHASE}.spend:{detail}"),
        ctx.today,
        0,
        vec![(material.name.clone(), u32::from(count))],
    );
    let source = RewardSource {
        kind: LEDGER_PURCHASE,
        detail,
        day: ctx.today,
    };
    let granted = grant_reward(&mut next, ctx.items, &source, rewards).map_err(failed)?;
    next.afk.daily.purchase_day = ctx.today;
    next.afk.daily.purchases = used + 1;
    reconcile(&mut next)?;
    commit(player, next);
    Ok(xlqy3_shared::tr!(
        "收购了{}×{}：{}",
        material.name,
        count,
        granted.describe()
    ))
}

fn sources(material: &Material) -> Vec<MaterialSourceView> {
    material
        .sources
        .iter()
        .map(|source| MaterialSourceView {
            map: source.map.clone(),
            from: source.from.clone(),
        })
        .collect()
}

/// Status rows for the 每日日常 panel.
pub(crate) fn view(player: &PlayerState, catalogue: &DailyCatalogue, today: i32) -> DailyTasksView {
    let daily = &player.afk.daily;
    let tasks = if daily.day == today { daily.tasks.as_slice() } else { &[] };
    let choices = |kind| -> Vec<String> {
        catalogue
            .choices(kind)
            .iter()
            .map(|rewards| describe_rewards(rewards))
            .collect()
    };
    DailyTasksView {
        revision: daily.revision,
        tasks: tasks
            .iter()
            .map(|task| {
                let material = match task.kind {
                    DailyKind::Kill => None,
                    DailyKind::Deliver => catalogue.material(&task.target),
                };
                DailyTaskView {
                    kind: task.kind,
                    target: task.target.clone(),
                    map: task.map.clone(),
                    required: task.required,
                    chosen: task.chosen,
                    progress: task.progress,
                    completed: task.completed,
                    skill: material.map_or_else(String::new, |m| m.skill.label().to_owned()),
                    sources: material.map(sources).unwrap_or_default(),
                }
            })
            .collect(),
        picks: DAILY_PICKS as u8,
        reward: reward_text(player, catalogue),
        points: crate::rewards::DAILY_TASK_POINTS,
        kill_picks: daily.kill_picks,
        deliver_picks: daily.deliver_picks,
        kill_choices: choices(DailyKind::Kill),
        deliver_choices: choices(DailyKind::Deliver),
        purchases_left: catalogue
            .purchase
            .per_day
            .saturating_sub(purchases_used(player, today)),
        finished_days: daily.finished_days(),
        trade_days: 0,
        purchases: purchases(catalogue, today)
            .into_iter()
            .filter_map(|material| {
                let band = catalogue.band(material.rank)?;
                Some(PurchaseView {
                    material: material.name.clone(),
                    skill: material.skill.label().to_owned(),
                    rank: material.rank,
                    count: catalogue.purchase.count,
                    sources: sources(material),
                    reward: describe_rewards(&band.rewards),
                    pet_reward: if material.skill == MaterialSkill::Peel {
                        describe_rewards(&band.pet_rewards)
                    } else {
                        String::new()
                    },
                })
            })
            .collect(),
    }
}

/// The fixed reward of every task at the character's ascension stage.
pub(crate) fn reward_text(player: &PlayerState, catalogue: &DailyCatalogue) -> String {
    describe_rewards(&catalogue.stage(player.asc_class as u8).rewards)
}
