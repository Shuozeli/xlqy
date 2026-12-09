use super::*;

const NOW: i64 = 10_000 * MINUTE_MS;

fn entry(minutes_ago: i64, kind: &str, subject: &str) -> LogEntry {
    LogEntry {
        account: "acct-a".into(),
        character: "甲".into(),
        at_ms: NOW - minutes_ago * MINUTE_MS,
        kind: kind.into(),
        subject: subject.into(),
        ..LogEntry::default()
    }
}

fn refs(entries: &[LogEntry]) -> Vec<&LogEntry> {
    entries.iter().collect()
}

#[test]
fn lines_follow_the_game_log_text() {
    // Arrange
    let mut kill = entry(0, "Kill", "小妖");
    kill.quantity = 120;
    let mut pickup = entry(0, "Pickup", "金创药");
    pickup.quantity = 2;
    let mut buy = entry(0, "ShopBuy", "回城符");
    (buy.quantity, buy.amount, buy.before) = (1, 50, 2);
    let mut died = entry(0, "Died", "");
    (died.place, died.counterpart, died.before) = ("天台山".into(), "乙".into(), 2);
    let mut stop = entry(0, "AssistantStopped", "");
    stop.before = 3;
    let mut upgrade = entry(0, "UpgradeSucceeded", "青锋剑");
    (upgrade.before, upgrade.after, upgrade.gold_delta) = (2, 3, -500);
    // Act
    let lines: Vec<String> = [kill, pickup, buy, died, stop, upgrade, entry(0, "SomethingNew", "x")].iter().map(text).collect();
    // Assert
    assert_eq!(
        lines,
        [
            "击败了小妖，经验+120",
            "拾取了金创药×2",
            "购买了回城符，花费50元宝",
            "在天台山被玩家乙击败",
            "停止挂机（仙侣助手）：角色死亡",
            "强化青锋剑成功：2星→3星，花费500金钱",
            "SomethingNew x",
        ]
    );
}

#[test]
fn a_running_assistant_is_auto_with_the_monsters_it_fights() {
    // Arrange
    let entries = [
        entry(30, "AssistantStarted", ""),
        entry(9, "Kill", "蝙蝠"),
        entry(5, "Kill", "小妖"),
        entry(1, "Kill", "小妖"),
    ];
    // Act
    let activity = activity(None, &refs(&entries), None, &Recent::default(), NOW);
    // Assert
    assert_eq!(activity.doing, Doing::Auto);
    assert_eq!(activity.detail, "小妖×2、蝙蝠×1");
    assert_eq!(activity.since_ms, Some(NOW - 30 * MINUTE_MS));
}

#[test]
fn a_stopped_assistant_leaves_recent_kills_as_fighting_since_the_streak_began() {
    // Arrange
    let entries = [
        entry(40, "AssistantStarted", ""),
        entry(20, "AssistantStopped", ""),
        entry(12, "QuestAccepted", "除妖"),
        entry(5, "Kill", "小妖"),
        entry(3, "Kill", "小妖"),
        entry(1, "Pickup", "金创药"),
    ];
    // Act
    let activity = activity(None, &refs(&entries), None, &Recent::default(), NOW);
    // Assert
    assert_eq!((activity.doing, activity.detail.as_str()), (Doing::Fighting, "小妖×2"));
    assert_eq!(activity.since_ms, Some(NOW - 5 * MINUTE_MS));
}

#[test]
fn recent_quest_shop_and_upgrade_entries_name_the_activity() {
    // Arrange
    let quest = [entry(1, "QuestCompleted", "除妖")];
    let shop = [entry(2, "ShopSell", "铁剑")];
    let forge = [entry(0, "EquipmentForged", "青锋剑")];
    // Act
    let kinds = [&quest[..], &shop[..], &forge[..]].map(|e| activity(None, &refs(e), None, &Recent::default(), NOW).doing);
    // Assert
    assert_eq!(kinds, [Doing::Questing, Doing::Trading, Doing::Upgrading]);
}

#[test]
fn a_recent_death_wins_and_old_entries_leave_idle_or_moving() {
    // Arrange
    let died = [entry(10, "AssistantStarted", ""), entry(1, "Died", "")];
    let old = [entry(30, "Kill", "小妖")];
    // Act
    let dead = activity(None, &refs(&died), None, &Recent::default(), NOW).doing;
    let idle = activity(None, &refs(&old), None, &Recent::default(), NOW);
    let moving = activity(None, &refs(&old), Some(NOW - MINUTE_MS), &Recent::default(), NOW).doing;
    // Assert
    assert_eq!((dead, idle.doing, moving), (Doing::Dead, Doing::Idle, Doing::Moving));
    assert_eq!(idle.since_ms, Some(NOW - 30 * MINUTE_MS));
}

#[test]
fn vending_characters_are_vending() {
    // Arrange
    let character = Character { vending: true, ..Character::default() };
    // Act
    let activity = activity(Some(&character), &[], None, &Recent::default(), NOW);
    // Assert
    assert_eq!(activity.doing, Doing::Vending);
}

#[test]
fn rates_count_kills_experience_and_net_gold_of_the_last_hour() {
    // Arrange
    let mut entries = vec![entry(90, "Kill", "小妖"), entry(30, "Kill", "小妖"), entry(5, "Kill", "小妖")];
    entries[1].quantity = 100;
    entries[2].quantity = 50;
    let mut sold = entry(2, "ShopSell", "铁剑");
    sold.gold_delta = 30;
    let mut bought = entry(1, "ShopBuy", "药");
    bought.gold_delta = -10;
    entries.extend([sold, bought]);
    // Act
    let r = rates(&refs(&entries), NOW);
    // Assert
    assert_eq!((r.kills_10m, r.kills_1h, r.exp_1h, r.gold_1h), (1, 2, 150, 20));
    assert_eq!(r.last_entry_ms, Some(NOW - MINUTE_MS));
}

#[test]
fn tally_groups_kills_items_gold_and_levels() {
    // Arrange
    let mut entries = vec![entry(9, "Kill", "小妖"), entry(8, "Kill", "蝙蝠"), entry(7, "Kill", "小妖")];
    for (e, exp) in entries.iter_mut().zip([10, 20, 30]) {
        e.quantity = exp;
    }
    let mut pickup = entry(6, "Pickup", "金创药");
    pickup.quantity = 3;
    let mut level = entry(5, "PlayerLevelUp", "");
    level.after = 13;
    let mut spent = entry(4, "UpgradeFailed", "剑");
    spent.gold_delta = -200;
    let mut earned = entry(3, "GoldChanged", "");
    earned.gold_delta = 50;
    entries.extend([pickup, entry(2, "ItemGained", "金创药"), level, spent, earned]);
    // Act
    let t = tally(&entries);
    // Assert
    assert_eq!(t.kills, vec![("小妖".to_string(), 2, 40), ("蝙蝠".to_string(), 1, 20)]);
    assert_eq!(t.items, vec![("金创药".to_string(), 4)]);
    assert_eq!((t.gold_in, t.gold_out), (50, 200));
    assert_eq!(t.levels, vec![(NOW - 5 * MINUTE_MS, 13)]);
}

fn sent(commands: &[(&str, i64)]) -> Recent {
    Recent {
        commands: commands.iter().map(|(name, n)| (name.to_string(), *n)).collect(),
        map: "天台山".into(),
        ..Recent::default()
    }
}

#[test]
fn commands_of_the_last_minute_name_the_activity_before_older_log_lines() {
    // Arrange
    let old_quest = [entry(2, "QuestAccepted", "除妖")];
    // Act
    let doing = [
        activity(None, &[], None, &sent(&[("Move", 9), ("Attack", 1)]), NOW),
        activity(None, &[], None, &sent(&[("Chat", 2), ("Move", 1)]), NOW),
        activity(None, &[], None, &sent(&[("Move", 3)]), NOW),
        activity(None, &refs(&old_quest), None, &sent(&[("TalkToNpc", 1)]), NOW),
        activity(None, &refs(&old_quest), None, &sent(&[("BuyItem", 1)]), NOW),
    ];
    // Assert
    let summary: Vec<(Doing, &str)> = doing.iter().map(|a| (a.doing, a.detail.as_str())).collect();
    assert_eq!(
        summary,
        vec![
            (Doing::Fighting, "手动攻击"),
            (Doing::Chatting, ""),
            (Doing::Moving, "天台山"),
            (Doing::Questing, "除妖"),
            (Doing::Trading, ""),
        ]
    );
}

#[test]
fn a_dead_presence_and_a_running_assistant_win_over_commands() {
    // Arrange
    let dead = Recent { dead: true, ..sent(&[("Attack", 1)]) };
    let auto = [entry(5, "AssistantStarted", "")];
    // Act
    let (a, b) = (
        activity(None, &[], None, &dead, NOW).doing,
        activity(None, &refs(&auto), None, &sent(&[("Attack", 1)]), NOW).doing,
    );
    // Assert
    assert_eq!((a, b), (Doing::Dead, Doing::Auto));
}
