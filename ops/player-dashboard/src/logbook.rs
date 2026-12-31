//! The 日志 side of the report: each entry's line, what an online character
//! is doing, recent rates and per-character tallies. Pure functions.
//!
//! The lines follow the game's own 日志 text
//! (`server/crates/shared/src/player_log/text.rs`), so the dashboard reads
//! like the panel players see.

use std::collections::BTreeMap;

use crate::store::{Character, LogEntry};

pub const MINUTE_MS: i64 = 60_000;
/// An entry this recent still describes what a character is doing.
const RECENT_MS: i64 = 3 * MINUTE_MS;
/// A position change this recent counts as moving.
const MOVING_MS: i64 = 2 * MINUTE_MS;
/// Kills within this window describe the current fight.
const FIGHT_WINDOW_MS: i64 = 10 * MINUTE_MS;

/// `ShopBuy`/`ShopSell` keep the currency in `before`; `Died` keeps the
/// killer's kind there.
const CURRENCY_ITEM_GOLD: i64 = 2;
const KILLER_PLAYER: i64 = 2;

fn signed(value: i64) -> String {
    if value > 0 {
        format!("+{value}")
    } else {
        value.to_string()
    }
}

fn spent(gold_delta: i64) -> String {
    if gold_delta < 0 {
        format!("，花费{}金钱", -gold_delta)
    } else {
        String::new()
    }
}

fn stop_reason(code: i64) -> Option<&'static str> {
    Some(match code {
        1 => "用户停止",
        2 => "已由手动操作接管",
        3 => "角色死亡",
        4 => "地图已切换",
        5 => "正在进行互斥操作",
        6 => "没有在线控制端",
        7 => "没有可用技能",
        8 => "状态同步异常",
        9 => "服务端已重启",
        _ => return None,
    })
}

/// The entry's 日志 line.
pub fn text(e: &LogEntry) -> String {
    let s = &e.subject;
    let q = e.quantity;
    let many = q != 1;
    let times = if many { format!("×{q}") } else { String::new() };
    let currency = if e.before == CURRENCY_ITEM_GOLD { "元宝" } else { "金钱" };
    let who = &e.counterpart;
    match e.kind.as_str() {
        "Kill" if q > 0 => format!("击败了{s}，经验+{q}"),
        "Kill" => format!("击败了{s}"),
        "Pickup" => format!("拾取了{s}{times}"),
        "ItemGained" if !who.is_empty() => format!("从{who}处交易获得{s}{times}"),
        "ItemGained" => format!("获得了{s}{times}"),
        "ItemLost" if !who.is_empty() => format!("交易给{who}：{s}{times}"),
        "ItemLost" => format!("交出了{s}{times}"),
        "ShopBuy" => format!("购买了{s}{times}，花费{}{currency}", e.amount),
        "ShopSell" => format!("出售了{s}{times}，得到{}{currency}", e.amount),
        "TradeGold" => format!("与{who}交易，金钱{}", signed(e.gold_delta)),
        "UpgradeSucceeded" => format!("强化{s}成功：{}星→{}星{}", e.before, e.after, spent(e.gold_delta)),
        "UpgradeFailed" => format!("强化{s}失败：{}星→{}星{}", e.before, e.after, spent(e.gold_delta)),
        "ItemTierUp" if e.gold_delta < 0 => format!("装备升级：{who}→{s}，花费{}金钱", -e.gold_delta),
        "ItemTierUp" => format!("装备升级：{who}→{s}"),
        "QuestAccepted" => format!("接受了任务「{s}」"),
        "QuestCompleted" => format!("完成了任务「{s}」"),
        "PlayerLevelUp" => format!("等级提升到{}级", e.after),
        "PetLevelUp" => format!("宠物{s}升到了{}级", e.after),
        "Died" => {
            let place = if e.place.is_empty() { String::new() } else { format!("在{}", e.place) };
            match (who.as_str(), e.before) {
                ("", _) if place.is_empty() => "死亡".into(),
                ("", _) => format!("{place}死亡"),
                (killer, KILLER_PLAYER) => format!("{place}被玩家{killer}击败"),
                (killer, _) => format!("{place}被{killer}击败"),
            }
        }
        "GoldChanged" => format!("金钱{}，现有{}", signed(e.gold_delta), e.amount),
        "AssistantStarted" => "开始挂机（仙侣助手）".into(),
        "AssistantStopped" => match stop_reason(e.before) {
            Some(reason) => format!("停止挂机（仙侣助手）：{reason}"),
            None => "停止挂机（仙侣助手）".into(),
        },
        "EquipmentEffectExpired" => format!("{s}的限时特效「{who}」已到期"),
        "EquipmentEffectApplied" => format!("{s}获得限时特效「{who}」，剩余{}天", e.after),
        "EquipmentForged" => format!("{s}锻造成神器{}", spent(e.gold_delta)),
        "EquipmentRefined" => format!("{s}洗练：{who}"),
        "AfkTaskSkipped" => format!("任务挂机跳过「{s}」：{who}"),
        "AfkQuestStopped" => format!("任务挂机停止：{who}"),
        "OfflineSettled" => format!("离线挂机结算{q}分钟：元神+{}，钱+{}", e.amount, e.gold_delta),
        // Only a kind this version does not know, by the name `event_log` gave it.
        other => format!("{other} {s}").trim().to_string(),
    }
}

/// What an online character is doing (`Doing` of the schema).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    Idle,
    Auto,
    Fighting,
    Questing,
    Trading,
    Upgrading,
    Vending,
    Dead,
    Moving,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    pub doing: Doing,
    pub detail: String,
    pub since_ms: Option<i64>,
}

/// What the server's presence lines say of the last minute (empty before
/// the server writes them).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recent {
    pub dead: bool,
    /// Client commands of the last minute, by name (`C2sMsg::name`).
    pub commands: BTreeMap<String, i64>,
    pub map: String,
}

/// The activity a client command belongs to.
fn command_class(name: &str) -> Option<Doing> {
    Some(match name {
        "Attack" | "ForcedAttack" | "UseSkill" | "SkillCommand" | "CombatObject" | "CompanionAttack" => Doing::Fighting,
        "Craft" | "CraftPrompt" | "EquipmentUpgrade" | "EquipmentRefine" | "EquipmentInlay" | "EquipmentRecycle" => {
            Doing::Upgrading
        }
        "OpenShop" | "BuyItem" | "SellItem" | "TradeCommand" | "VendingCommand" | "BuyVendingItem" => Doing::Trading,
        "TalkToNpc" | "DialogueResponse" | "QuestAction" | "TaskCommand" | "QuestionCommand" => Doing::Questing,
        "Move" | "Run" | "MoveCommand" | "PathRequest" | "Jump" | "UsePortal" => Doing::Moving,
        _ => return None,
    })
}

/// When several kinds of command were sent, the first of these names the
/// activity.
const COMMAND_ORDER: [Doing; 5] = [Doing::Fighting, Doing::Upgrading, Doing::Trading, Doing::Questing, Doing::Moving];

fn class(kind: &str) -> Option<Doing> {
    Some(match kind {
        "Kill" => Doing::Fighting,
        "QuestAccepted" | "QuestCompleted" => Doing::Questing,
        "ShopBuy" | "ShopSell" | "TradeGold" => Doing::Trading,
        "UpgradeSucceeded" | "UpgradeFailed" | "ItemTierUp" | "EquipmentForged" | "EquipmentRefined" => Doing::Upgrading,
        _ => return None,
    })
}

/// "小妖×5、蝙蝠×2": the monsters killed since `since_ms`, most first.
fn monsters(entries: &[&LogEntry], since_ms: i64) -> String {
    let mut counts: BTreeMap<&str, i64> = BTreeMap::new();
    for e in entries.iter().filter(|e| e.kind == "Kill" && e.at_ms >= since_ms) {
        *counts.entry(e.subject.as_str()).or_default() += 1;
    }
    let mut counts: Vec<(&str, i64)> = counts.into_iter().collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    counts.iter().take(3).map(|(name, n)| format!("{name}×{n}")).collect::<Vec<_>>().join("、")
}

/// What `character` is doing now. `entries` are its 日志 entries since its
/// session began, oldest first; `moved_ms` is when its position last
/// changed; `recent` is what the server's presence lines say.
///
/// In order: dead, vending, 挂机, the commands of the last minute, a 日志
/// activity of the last 3 minutes, moving in the last 2 minutes, idle.
pub fn activity(
    character: Option<&Character>,
    entries: &[&LogEntry],
    moved_ms: Option<i64>,
    recent: &Recent,
    now: i64,
) -> Activity {
    let last = entries.last();
    if let Some(e) = last.filter(|e| e.kind == "Died" && now - e.at_ms <= RECENT_MS) {
        return Activity { doing: Doing::Dead, detail: text(e), since_ms: Some(e.at_ms) };
    }
    if recent.dead {
        return Activity { doing: Doing::Dead, detail: String::new(), since_ms: None };
    }
    if character.is_some_and(|c| c.vending) {
        return Activity { doing: Doing::Vending, detail: String::new(), since_ms: None };
    }
    let started = entries.iter().rev().find(|e| e.kind == "AssistantStarted");
    let stopped = entries.iter().rev().find(|e| e.kind == "AssistantStopped");
    if let Some(started) = started.filter(|s| stopped.is_none_or(|t| t.at_ms <= s.at_ms)) {
        let detail = monsters(entries, now - FIGHT_WINDOW_MS);
        return Activity { doing: Doing::Auto, detail, since_ms: Some(started.at_ms) };
    }
    let sent = |doing: Doing| recent.commands.keys().any(|c| command_class(c) == Some(doing));
    if let Some(doing) = COMMAND_ORDER.into_iter().find(|d| sent(*d)) {
        let detail = match doing {
            Doing::Fighting => {
                let fought = monsters(entries, now - FIGHT_WINDOW_MS);
                if fought.is_empty() { "手动攻击".to_string() } else { fought }
            }
            Doing::Questing => entries
                .iter()
                .rev()
                .find(|e| class(&e.kind) == Some(Doing::Questing) && now - e.at_ms <= RECENT_MS)
                .map_or_else(|| "和 NPC 对话".to_string(), |e| e.subject.clone()),
            Doing::Moving => recent.map.clone(),
            _ => String::new(),
        };
        return Activity { doing, detail, since_ms: None };
    }
    if let Some((index, e)) =
        entries.iter().enumerate().rev().find(|(_, e)| class(&e.kind).is_some() && now - e.at_ms <= RECENT_MS)
    {
        let doing = class(&e.kind).unwrap();
        // The activity began where a gap longer than RECENT_MS or another
        // kind of activity interrupts it.
        let mut since = e.at_ms;
        for earlier in entries[..index].iter().rev() {
            if since - earlier.at_ms > RECENT_MS {
                break;
            }
            match class(&earlier.kind) {
                Some(d) if d == doing => since = earlier.at_ms,
                Some(_) => break,
                None => {}
            }
        }
        let detail = match doing {
            Doing::Fighting => monsters(entries, now - FIGHT_WINDOW_MS),
            Doing::Questing => e.subject.clone(),
            _ => text(e),
        };
        return Activity { doing, detail, since_ms: Some(since) };
    }
    if let Some(moved) = moved_ms.filter(|m| now - m <= MOVING_MS) {
        let map = character.map(|c| c.map.clone()).unwrap_or_default();
        return Activity { doing: Doing::Moving, detail: map, since_ms: Some(moved) };
    }
    let quiet = [last.map(|e| e.at_ms), moved_ms].into_iter().flatten().max();
    Activity { doing: Doing::Idle, detail: String::new(), since_ms: quiet }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rates {
    pub kills_10m: u32,
    pub kills_1h: u32,
    pub exp_1h: i64,
    pub gold_1h: i64,
    pub last_entry_ms: Option<i64>,
}

/// Kills, experience from kills and net gold of the last hour.
pub fn rates(entries: &[&LogEntry], now: i64) -> Rates {
    let mut r = Rates { last_entry_ms: entries.iter().map(|e| e.at_ms).max(), ..Rates::default() };
    for e in entries.iter().filter(|e| now - e.at_ms <= 60 * MINUTE_MS) {
        r.gold_1h += e.gold_delta;
        if e.kind == "Kill" {
            r.kills_1h += 1;
            r.exp_1h += e.quantity;
            if now - e.at_ms <= 10 * MINUTE_MS {
                r.kills_10m += 1;
            }
        }
    }
    r
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tally {
    /// (monster, kills, experience), most kills first.
    pub kills: Vec<(String, i64, i64)>,
    /// (item, count), most first.
    pub items: Vec<(String, i64)>,
    pub gold_in: i64,
    pub gold_out: i64,
    /// (time, new level) of each level-up.
    pub levels: Vec<(i64, i64)>,
}

/// Totals of a character's entries.
pub fn tally(entries: &[LogEntry]) -> Tally {
    let mut kills: BTreeMap<&str, (i64, i64)> = BTreeMap::new();
    let mut items: BTreeMap<&str, i64> = BTreeMap::new();
    let mut t = Tally::default();
    for e in entries {
        match e.kind.as_str() {
            "Kill" => {
                let k = kills.entry(&e.subject).or_default();
                k.0 += 1;
                k.1 += e.quantity;
            }
            "Pickup" | "ItemGained" => *items.entry(&e.subject).or_default() += e.quantity.max(1),
            "PlayerLevelUp" => t.levels.push((e.at_ms, e.after)),
            _ => {}
        }
        if e.gold_delta > 0 {
            t.gold_in += e.gold_delta;
        } else {
            t.gold_out -= e.gold_delta;
        }
    }
    t.kills = kills.into_iter().map(|(name, (n, exp))| (name.to_string(), n, exp)).collect();
    t.kills.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    t.items = items.into_iter().map(|(name, n)| (name.to_string(), n)).collect();
    t.items.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    t
}

#[cfg(test)]
mod tests;
