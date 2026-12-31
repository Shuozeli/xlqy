//! Builds the 今日 cards from the server state the client holds (the rules
//! and numbers stay on the server).

use crate::activity_shortcuts::ActivityShortcut;
use crate::afk::{AfkStatus, COMMISSION_GATHER};
use crate::welfare::WelfareStatus;
use crate::world::{Quest, WorldSnapshot};
use crate::MapNpcPlacement;

use super::capture::{DailyOffer, CHOICE_PREFIX, COMMISSION_PREFIX};
use super::projection::{CardAction, CardKind, CardStatus, DailyCard};
use super::tasks::{DailyTasksView, TaskOption};

/// `WelfareStatus::sources` in the server's fixed order
/// (`rewards::status`): 循环任务, 在线时长, 定时活动, 世界首领, 通天塔,
/// 灵兽谷/御风台, 每日委托.
const SOURCE_ONLINE: usize = 1;
const SOURCE_EVENT: usize = 2;
const SOURCE_BOSS: usize = 3;

/// The NPCs that hand out 循环任务 (杭州城 / 江陵府).
const CYCLE_NPCS: [&str; 2] = ["钟步庭", "钟步修"];
/// The order of the declared 活动任务 cards.
const ACTIVITY_ORDER: [&str; 3] = ["daily/tower", "daily/beast_valley", "daily/wind_terrace"];

fn quest_done(quest: &Quest) -> bool {
    (!quest.objectives.is_empty() && quest.objectives.iter().all(|o| o.complete))
        || quest.status == "已完成"
        || quest.status.eq_ignore_ascii_case("completed")
}

fn sign_card(welfare: &WelfareStatus) -> DailyCard {
    let status = if welfare.signed_today { CardStatus::Done } else { CardStatus::Claimable };
    DailyCard {
        id: "signin".into(),
        kind: CardKind::SignIn,
        title: crate::tr!("每日签到").into(),
        detail: crate::tr!("本月已签{}天，累签7/14/21/28天另有奖励", welfare.sign_mask.count_ones()),
        reward: welfare.sign_daily_contents.clone(),
        progress: u32::from(welfare.signed_today),
        required: 1,
        status,
        action: (!welfare.signed_today).then_some(CardAction::SignIn),
    }
}

fn chest_card(welfare: &WelfareStatus) -> DailyCard {
    let claimable = welfare.chests.iter().find(|c| c.claimable && !c.claimed);
    let next = claimable.or_else(|| welfare.chests.iter().find(|c| !c.claimed));
    let status = if claimable.is_some() {
        CardStatus::Claimable
    } else if next.is_none() && !welfare.chests.is_empty() {
        CardStatus::Done
    } else {
        CardStatus::Waiting
    };
    let detail = match next {
        Some(chest) => crate::tr!("{}点宝箱", chest.points_required),
        None => crate::tr!("今天的宝箱都领完了").to_owned(),
    };
    DailyCard {
        id: "chest".into(),
        kind: CardKind::Chest,
        title: crate::tr!("活跃宝箱").into(),
        detail,
        reward: next.map(|c| c.contents.clone()).unwrap_or_default(),
        progress: u32::from(welfare.points),
        required: u32::from(next.map_or(welfare.points_cap.max(1), |c| c.points_required.max(1))),
        status,
        action: claimable.map(|c| CardAction::ClaimChest(c.tier)),
    }
}

fn commission_cards(afk: &AfkStatus, offers: &[DailyOffer]) -> Vec<DailyCard> {
    let mut commission_offers = offers.iter().filter(|offer| offer.is_commission());
    afk.commissions
        .iter()
        .enumerate()
        .map(|(index, c)| {
            // The k-th open commission is the k-th 委托 row of the page
            // (both follow the server's commission order).
            let offer = (!c.accepted).then(|| commission_offers.next()).flatten();
            let (status, action) = if c.completed {
                (CardStatus::Done, None)
            } else if !c.accepted {
                let action = offer.map_or(CardAction::AcceptAll, |o| CardAction::Accept(o.key.clone()));
                (CardStatus::Acceptable, Some(action))
            } else {
                (CardStatus::InProgress, None)
            };
            let title = if c.kind == COMMISSION_GATHER {
                crate::tr!("每日委托：采集{}", c.target)
            } else {
                crate::tr!("每日委托：击败{}", c.target)
            };
            DailyCard {
                id: format!("commission.{index}"),
                kind: CardKind::Commission,
                title,
                detail: crate::tr!("地点：{} · 完成+10活跃", c.map),
                reward: c.reward.clone(),
                progress: u32::from(c.progress),
                required: u32::from(c.required.max(1)),
                status,
                action,
            }
        })
        .collect()
}

/// One card for all 每日任务: the picks are made on their own tab.
fn tasks_card(tasks: &DailyTasksView) -> DailyCard {
    let picks: u16 = tasks.rewards.iter().map(|pick| pick.count).sum();
    let ready = picks > 0 || tasks.options.iter().any(TaskOption::ready);
    let done = tasks.done >= tasks.picks;
    let detail = if picks > 0 {
        crate::tr!("有{}份自选奖励没选", picks)
    } else if tasks.picked < tasks.picks {
        crate::tr!("{}选{}，已选{}个 · 每个+{}活跃", tasks.options.len(), tasks.picks, tasks.picked, tasks.points)
    } else {
        crate::tr!("今天的任务已选好 · 每个+{}活跃", tasks.points)
    };
    DailyCard {
        id: "tasks".into(),
        kind: CardKind::Commission,
        title: crate::tr!("每日任务").into(),
        detail,
        reward: crate::tr!("{}，再自选1样", tasks.reward),
        progress: tasks.done as u32,
        required: tasks.picks.max(1) as u32,
        status: match (ready, done) {
            (true, _) => CardStatus::Claimable,
            (_, true) => CardStatus::Done,
            _ => CardStatus::InProgress,
        },
        action: (ready || !done).then_some(CardAction::Tasks),
    }
}

fn activity_go(key: &str) -> Option<CardAction> {
    if key.ends_with("tower") {
        Some(CardAction::Ambassador("tower".into()))
    } else if key.ends_with("beast_valley") || key.ends_with("wind_terrace") {
        Some(CardAction::Hub(ActivityShortcut::Dungeon))
    } else {
        None
    }
}

/// What an offer asks for. The 今日日常 page names only the title; the
/// task snapshot brings the server's own text once it is accepted.
fn offer_detail(key: &str) -> &'static str {
    match key {
        "daily/tower" => crate::tr!("今天通关1层通天塔（扫荡不算）"),
        "daily/beast_valley" => crate::tr!("今天完成1次灵兽谷"),
        "daily/wind_terrace" => crate::tr!("今天完成1次御风台"),
        "weekly/active" => crate::tr!("本周活跃累计达到300点"),
        _ => crate::tr!("接取后开始计数，完成自动发奖"),
    }
}

/// The reward of an offer not accepted yet (tests pin both texts to the
/// `data/afk/activity_tasks` declaration); empty for an unknown one.
fn offer_reward(key: &str) -> &'static str {
    match key {
        "daily/tower" | "daily/beast_valley" | "daily/wind_terrace" => {
            crate::tr!("元神30、1万钱、随机属性宝石1")
        }
        "weekly/active" => crate::tr!("元神100、3万钱"),
        _ => "",
    }
}

fn activity_rank(key: &str) -> usize {
    ACTIVITY_ORDER.iter().position(|k| *k == key).unwrap_or(ACTIVITY_ORDER.len())
}

fn activity_cards(world: &WorldSnapshot) -> Vec<DailyCard> {
    let mut cards: Vec<(String, DailyCard)> = Vec::new();
    for quest in world.quests.iter().filter(|q| q.activity) {
        let Some(key) = quest.id.strip_prefix(CHOICE_PREFIX) else {
            continue;
        };
        if key.starts_with(COMMISSION_PREFIX) {
            continue;
        }
        let (progress, required) = quest.objectives.first().map_or((0, 1), |o| {
            (o.progress.max(0) as u32, o.required.max(1) as u32)
        });
        let done = quest_done(quest) || progress >= required;
        let detail = if quest.text.is_empty() { quest.description.clone() } else { quest.text.clone() };
        cards.push((
            key.to_owned(),
            DailyCard {
                id: format!("activity.{key}"),
                kind: CardKind::Activity,
                title: quest.title.clone(),
                detail,
                reward: quest.reward_text.clone(),
                progress,
                required,
                status: if done { CardStatus::Done } else { CardStatus::InProgress },
                action: if done { None } else { activity_go(key) },
            },
        ));
    }
    for offer in world.daily_offers.offers.iter().filter(|o| !o.is_commission()) {
        if cards.iter().any(|(key, _)| *key == offer.key) {
            continue;
        }
        cards.push((
            offer.key.clone(),
            DailyCard {
                id: format!("activity.{}", offer.key),
                kind: CardKind::Activity,
                title: offer.title.clone(),
                detail: offer_detail(&offer.key).into(),
                reward: offer_reward(&offer.key).into(),
                progress: 0,
                required: 1,
                status: CardStatus::Acceptable,
                action: Some(CardAction::Accept(offer.key.clone())),
            },
        ));
    }
    cards.sort_by_key(|(key, _)| activity_rank(key));
    cards.into_iter().map(|(_, card)| card).collect()
}

fn cycle_card(afk: &AfkStatus, placements: &[MapNpcPlacement]) -> DailyCard {
    let max = afk.cycle_max.max(1);
    let done = afk.cycle_done_today >= max;
    let npc = placements
        .iter()
        .find(|p| CYCLE_NPCS.contains(&p.name.as_str()) && p.x >= 0 && p.y >= 0);
    DailyCard {
        id: "cycle".into(),
        kind: CardKind::Cycle,
        title: crate::tr!("循环任务").into(),
        detail: crate::tr!("杭州城钟步庭、江陵府钟步修 · 每次+5活跃").into(),
        reward: crate::tr!("经验、钱、活跃度").into(),
        progress: u32::from(afk.cycle_done_today),
        required: u32::from(max),
        status: if done { CardStatus::Done } else { CardStatus::InProgress },
        action: (!done)
            .then(|| npc.map(|p| CardAction::FindNpc { name: p.name.clone(), x: p.x, y: p.y }))
            .flatten(),
    }
}

/// 离线挂机: off-line earnings, a switch the player sets once.
fn offline_card(afk: &AfkStatus) -> DailyCard {
    DailyCard {
        id: "offline".into(),
        kind: CardKind::Setting,
        title: crate::tr!("离线挂机").into(),
        detail: crate::tr!("下线后按最近7天挂机效率的{}%结算", afk.offline_percent),
        reward: crate::tr!("元神、钱、物品（无经验）").into(),
        progress: 0,
        required: 0,
        status: CardStatus::InProgress,
        action: Some(CardAction::ToggleOffline(!afk.offline_enabled)),
    }
}

fn source_card(welfare: &WelfareStatus, index: usize) -> Option<DailyCard> {
    let source = welfare.sources.get(index)?;
    let (id, detail, action) = match index {
        SOURCE_ONLINE => ("online", crate::tr!("在线每满1小时+5活跃"), None),
        SOURCE_EVENT => ("event", crate::tr!("定时活动怪物每天首次击杀+10活跃"), Some(CardAction::Calendar)),
        SOURCE_BOSS => ("boss", crate::tr!("亲手击杀世界首领+10活跃（挂机不计）"), None),
        _ => return None,
    };
    let required = u32::from(source.max_points.max(1));
    let done = u32::from(source.points) >= required;
    Some(DailyCard {
        id: id.into(),
        kind: CardKind::Source,
        title: source.label.clone(),
        detail: detail.into(),
        reward: crate::tr!("活跃度{}点", source.max_points),
        progress: u32::from(source.points),
        required,
        status: if done { CardStatus::Done } else { CardStatus::InProgress },
        action: if done { None } else { action },
    })
}

/// Every 今日 card in list order (status first, then the table order).
pub(crate) fn cards(
    welfare: Option<&WelfareStatus>,
    afk: Option<&AfkStatus>,
    tasks: Option<&DailyTasksView>,
    world: &WorldSnapshot,
    placements: &[MapNpcPlacement],
) -> Vec<DailyCard> {
    let offers = &world.daily_offers.offers;
    let mut cards = Vec::new();
    if let Some(welfare) = welfare {
        cards.push(sign_card(welfare));
        cards.push(chest_card(welfare));
    }
    match (afk, tasks.filter(|tasks| !tasks.options.is_empty())) {
        (_, Some(tasks)) => cards.push(tasks_card(tasks)),
        // An older server, or the old 每日委托 of the update day.
        (Some(afk), None) => cards.extend(commission_cards(afk, offers)),
        (None, None) => {}
    }
    cards.extend(activity_cards(world));
    if let Some(afk) = afk {
        cards.push(cycle_card(afk, placements));
    }
    if let Some(welfare) = welfare {
        for index in [SOURCE_ONLINE, SOURCE_EVENT, SOURCE_BOSS] {
            cards.extend(source_card(welfare, index));
        }
    }
    // 3.0 has no offline AFK: its server pays 0% and gets no switch.
    if let Some(afk) = afk.filter(|afk| afk.offline_percent > 0) {
        cards.push(offline_card(afk));
    }
    // A stable sort keeps the table order inside each status.
    cards.sort_by_key(|card| (card.status, card.kind == CardKind::Setting));
    cards
}
