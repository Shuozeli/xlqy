//! Every task of a couple that gives a reward, for a first couple and for a
//! second one, and the ring of the wedding.

use super::couple_rewards::{forget_tasks, REWARDS, RING, RING_ORDER, SECTION};
use super::event_rewards_tests::{hero, Street};
use super::tests::{online_player, source_connections};
use super::*;
use crate::daily_limits::Daily;
use crate::task_state::{delete_source_log, set_source_log, set_source_var, source_log};
use std::collections::BTreeMap;
use xlqy3_shared::models::Gender;

struct Line {
    script: &'static str,
    task: &'static str,
    /// The step before, which the partner has finished.
    before: &'static str,
    /// What the person asks for.
    wanted: &'static [(&'static str, u16)],
    gifts: &'static [(&'static str, u16)],
    /// The gift that a later task wants; it comes every time.
    piece: &'static str,
    /// The gifts are bound and have an end.
    lent: bool,
    money: u64,
}

/// The first two are the last steps of the two long lines.
const LINES: [Line; 5] = [
    Line {
        script: REWARDS[0].0,
        task: REWARDS[0].1,
        before: "鸳鸯二箭",
        wanted: &[("金池玉匙", 1)],
        gifts: &[("礼花", 5), ("星光灿烂", 1), ("荧光点点", 1)],
        piece: "",
        lent: true,
        money: 600,
    },
    Line {
        script: REWARDS[1].0,
        task: REWARDS[1].1,
        before: "转危为安",
        wanted: &[("重玄晶", 1)],
        gifts: &[
            ("礼花", 5),
            ("爆竹", 5),
            ("心心相印", 1),
            ("鸾凤合鸣", 1),
            ("雪纷飞", 1),
        ],
        piece: "",
        lent: true,
        money: 1_200,
    },
    Line {
        script: REWARDS[2].0,
        task: REWARDS[2].1,
        before: "天台夺符",
        wanted: &[("灯芯草", 10), ("孔雀石", 10), ("蓝色矿石", 10)],
        gifts: &[
            ("二生石", 1),
            ("比翼双飞符", 6),
            ("红玫瑰", 10),
            ("黑玫瑰", 5),
        ],
        piece: "二生石",
        lent: false,
        money: 60,
    },
    Line {
        script: REWARDS[3].0,
        task: REWARDS[3].1,
        before: "兄妹反目",
        wanted: &[("二生石", 1), ("疾风符", 6), ("五雷护身符", 6)],
        gifts: &[("比翼双飞符", 4), ("蓝玫瑰", 5), ("紫玫瑰", 5)],
        piece: "",
        lent: false,
        money: 40,
    },
    Line {
        script: REWARDS[4].0,
        task: REWARDS[4].1,
        before: "马贩之忧",
        wanted: &[("步景", 1)],
        gifts: &[("比翼双飞符", 4), ("蓝玫瑰", 5), ("黑玫瑰", 5)],
        piece: "",
        lent: false,
        money: 40,
    },
];

/// `player` and `partner` are a couple and a team of two, and the partner has
/// finished the task `finished`.
pub(super) fn pair(street: &mut Street, player: &mut PlayerState, partner: &str, finished: &str) {
    player.partner = partner.into();
    let mut other = online_player(
        partner,
        Gender::Female,
        &player.name,
        &player.map,
        1_000,
        1_000,
    );
    other.teammate_query.task_logs.insert(finished.into(), 2);
    let mut online = source_connections(2, vec![other]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/couple".into(),
        leader: partner.into(),
        members: vec![partner.into(), player.name.clone()],
    });
    street.online = Some(online);
}

/// Accept the task of `line`, bring what is wanted, and take the reward.
/// Returns what the player is told.
fn walk(street: &Street, player: &mut PlayerState, line: &Line) -> Vec<String> {
    set_source_log(player, line.task, 1).unwrap();
    set_source_var(player, line.task, 1).unwrap();
    for (name, quantity) in line.wanted {
        let wanted = street.items.new_source_slot(name, *quantity).unwrap();
        crate::inventory::receive_source_item(&mut player.inventory, &street.items, wanted)
            .unwrap();
    }
    street.asking(player, line.script);
    street.asking(player, line.script).0
}

/// How many of each thing are in the bag.
fn owned(player: &PlayerState) -> BTreeMap<&str, u16> {
    let mut things = BTreeMap::new();
    for item in player.inventory.bag.iter().flatten() {
        *things.entry(item.name.as_str()).or_insert(0) += item.quantity;
    }
    things
}

/// The gifts of `line`, after `times` times at its end.
fn gifts(line: &Line, times: u16) -> BTreeMap<&'static str, u16> {
    let count = |name: &str, quantity| quantity * if name == line.piece { times } else { 1 };
    (line.gifts.iter())
        .map(|(name, quantity)| (*name, count(name, *quantity)))
        .collect()
}

fn ended(player: &PlayerState, line: &Line) -> (i32, i32) {
    (source_log(player, line.task), player.task_vars[line.task])
}

#[test]
fn a_couple_gets_every_reward() {
    for line in LINES {
        // Arrange
        let mut street = Street::with("路人");
        let mut player = hero(Daily::Tokens, 0);
        pair(&mut street, &mut player, "甲", line.before);
        let gold = player.gold;

        // Act
        walk(&street, &mut player, &line);

        // Assert
        assert_eq!(ended(&player, &line), (2, 3), "{}", line.task);
        assert_eq!(owned(&player), gifts(&line, 1));
        let mut bag = player.inventory.bag.iter().flatten();
        assert!(bag.all(|item| (item.bound, item.expires_at_day > 0) == (line.lent, line.lent)));
        assert_eq!(player.gold, gold + line.money);
        assert!(player.favor > 0);
    }
}

/// Before this program the last step failed: a character stood at it with
/// the wanted thing already given.
#[test]
fn whoever_stood_at_the_reward_gets_it() {
    for line in LINES {
        // Arrange
        let mut street = Street::with("路人");
        let mut player = hero(Daily::Tokens, 0);
        pair(&mut street, &mut player, "甲", line.before);
        set_source_log(&mut player, line.task, 1).unwrap();
        set_source_var(&mut player, line.task, 2).unwrap();

        // Act
        street.asking(&mut player, line.script);

        // Assert
        assert_eq!(ended(&player, &line), (2, 3), "{}", line.task);
        assert_eq!(owned(&player), gifts(&line, 1));
    }
}

/// The partner accepts the task anew, and that sets it back for both.
#[test]
fn a_partner_who_begins_again_brings_no_second_reward() {
    for line in LINES {
        // Arrange
        let mut street = Street::with("路人");
        let mut player = hero(Daily::Tokens, 0);
        pair(&mut street, &mut player, "甲", line.before);
        walk(&street, &mut player, &line);
        let (gold, favor) = (player.gold, player.favor);

        // Act
        walk(&street, &mut player, &line);

        // Assert
        assert_eq!(ended(&player, &line), (2, 3), "{}", line.task);
        assert_eq!(owned(&player), gifts(&line, 2));
        assert_eq!((player.gold, player.favor), (gold, favor));
    }
}

#[test]
fn a_second_couple_gets_to_the_end_without_a_second_reward() {
    for line in LINES {
        // Arrange
        let mut street = Street::with("路人");
        let mut player = hero(Daily::Tokens, 0);
        pair(&mut street, &mut player, "甲", line.before);
        walk(&street, &mut player, &line);
        let (gold, favor) = (player.gold, player.favor);
        // 结为情侣 forgets the tasks, and a new day begins.
        delete_source_log(&mut player, line.task).unwrap();
        set_source_var(&mut player, line.task, 0).unwrap();
        player.task_state.source_values.remove("Day");
        pair(&mut street, &mut player, "乙", line.before);

        // Act
        let told = walk(&street, &mut player, &line);

        // Assert
        assert_eq!(ended(&player, &line), (2, 3), "{}", line.task);
        assert_eq!(owned(&player), gifts(&line, 2));
        assert_eq!((player.gold, player.favor), (gold, favor));
        let once = |text: &String| text.contains(line.task) && text.contains("只能领一次");
        assert!(told.iter().any(once), "{told:?}");
    }
}

#[test]
fn each_line_pays_for_itself() {
    // Arrange
    let mut street = Street::with("路人");
    let mut player = hero(Daily::Tokens, 0);
    pair(&mut street, &mut player, "甲", LINES[0].before);
    walk(&street, &mut player, &LINES[0]);
    let gold = player.gold;
    pair(&mut street, &mut player, "甲", LINES[1].before);

    // Act
    walk(&street, &mut player, &LINES[1]);

    // Assert
    assert_eq!(player.gold, gold + LINES[1].money);
    assert_eq!(player.task_state.source_values[SECTION].len(), 2);
}

/// Forgetting every task leaves what was paid.
#[test]
fn what_was_paid_outlives_the_tasks() {
    // Arrange
    let mut street = Street::with("路人");
    let mut player = hero(Daily::Tokens, 0);
    pair(&mut street, &mut player, "甲", LINES[0].before);
    walk(&street, &mut player, &LINES[0]);

    // Act
    crate::task_state::clear_source_task_data(&mut player).unwrap();

    // Assert
    let paid = crate::task_state::source_value(&player, SECTION, LINES[0].task);
    assert_eq!(paid, 1);
}

/// The state of the order of the ring, and the money that is left.
fn order_ring(street: &Street, player: &mut PlayerState) -> (i32, u64, Vec<String>) {
    let told = street.asking(player, RING_ORDER).0;
    (source_log(player, RING), player.gold, told)
}

#[test]
fn a_ring_is_ordered_for_money() {
    // Arrange
    let street = Street::with("路人");
    let mut player = hero(Daily::Tokens, 0);
    player.gold = 5_000;

    // Act
    let (state, gold, told) = order_ring(&street, &mut player);

    // Assert
    assert_eq!((state, gold), (1, 4_000), "{told:?}");
    assert_eq!(player.task_vars[RING], 1);
}

/// An ascension forgets the tasks, but not that the ring was given.
#[test]
fn whoever_had_the_ring_gets_no_second_one() {
    // Arrange
    let street = Street::with("路人");
    let mut player = hero(Daily::Tokens, 0);
    player.gold = 5_000;
    set_source_log(&mut player, RING, 2).unwrap();
    forget_tasks(&mut player).unwrap();

    // Act
    let (state, gold, told) = order_ring(&street, &mut player);

    // Assert
    assert_eq!((state, gold), (2, 5_000));
    assert_eq!(player.task_vars[RING], 1);
    let once = |text: &String| text.contains("每人只有一枚");
    assert!(told.iter().any(once), "{told:?}");
}

/// The ring was ordered, but there was no wedding before the ascension.
#[test]
fn an_order_without_a_wedding_can_be_made_again() {
    // Arrange
    let street = Street::with("路人");
    let mut player = hero(Daily::Tokens, 0);
    player.gold = 5_000;
    order_ring(&street, &mut player);
    forget_tasks(&mut player).unwrap();

    // Act
    let (state, gold, told) = order_ring(&street, &mut player);

    // Assert
    assert_eq!((state, gold), (1, 3_000), "{told:?}");
}

/// The people ask for exactly 1, and had the length of the partner's name: no
/// couple could begin with any of these tasks.
#[test]
fn a_couple_that_comes_together_is_let_in() {
    // Arrange
    let mut street = Street::with("彩霞");
    let mut player = hero(Daily::Tokens, 0);
    pair(&mut street, &mut player, "甲", "爱意绵绵");
    let near = crate::world::SourceClientPlayerSnapshot {
        name: "甲".into(),
        gender: Gender::Female as u8,
        level: 100,
        profession: 0,
        asc_class: 0,
    };
    street.online.as_mut().unwrap().client_players = Some(vec![near]);
    set_source_var(&mut player, "爱意绵绵", 3).unwrap();
    let script = street.ir.script(r"talk\杭州城\彩霞.txt").unwrap();
    let mut session = TaskDialogueSession::new(script, "彩霞".into(), &player).unwrap();
    let runtime = TaskRuntime {
        items: Some(&street.items),
        ir: Some(&street.ir),
        online_players: street.online.as_ref(),
        ..TaskRuntime::default()
    };

    // Act
    let advance = session.start_inner(&mut player, runtime).unwrap();

    // Assert
    let said = format!("{:?}", advance.message);
    assert!(said.contains("你们怎么才来看我"), "{said}");
}
