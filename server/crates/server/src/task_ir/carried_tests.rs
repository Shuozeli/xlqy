//! Scripts count and take an item over all of its stacks.

use super::carried::{held, parts, Stack, Worth};
use super::event_rewards::TOKENS;
use super::event_rewards_tests::{hero, Street};
use super::*;
use crate::daily_limits::Daily;
use xlqy3_shared::item_ledger::{Kind, Step};
use xlqy3_shared::v3::bag::V3InfiniteBag;

const TOKEN: &str = "幽冥令";
const TODAY: i32 = 20_000;

/// A 五飞 with one stack of 幽冥令 for each of `stacks`: units, and whether
/// they are 认主.
fn with_tokens(street: &Street, stacks: &[(u16, bool)]) -> PlayerState {
    let mut player = hero(Daily::Tokens, 0);
    for (slot, (units, bound)) in stacks.iter().enumerate() {
        let mut item = street.items.new_source_slot(TOKEN, *units).expect(TOKEN);
        item.bound = *bound;
        player.inventory.bag[slot] = Some(item);
    }
    player.inventory.normalize_source_item_order();
    player
}

/// The units of the stacks of 幽冥令 that are left.
fn tokens(player: &PlayerState) -> Vec<(u16, bool)> {
    let bag = player.inventory.bag.iter().flatten();
    bag.filter(|item| item.name == TOKEN)
        .map(|item| (item.quantity, item.bound))
        .collect()
}

/// What can be traded stays, also when it would do alone. The reward is the
/// same.
#[test]
fn what_is_bound_goes_first_and_the_rest_comes_from_the_others() {
    // Arrange
    let street = Street::with("杭州城守将");
    let cases = [
        ([(9, true), (31, false)], vec![(30, false)]),
        ([(31, false), (9, true)], vec![(30, false)]),
        ([(31, false), (12, true)], vec![(31, false), (2, true)]),
    ];

    for (carried, left) in cases {
        let mut player = with_tokens(&street, &carried);

        // Act
        street.asking(&mut player, TOKENS);

        // Assert
        assert!(player.exp >= 500_000);
        assert_eq!(Daily::Tokens.had(&player), 1);
        assert_eq!(tokens(&player), left);
    }
}

#[test]
fn what_no_stack_has_alone_comes_from_all_of_them() {
    // Arrange
    let street = Street::with("杭州城守将");
    let mut player = with_tokens(&street, &[(4, false), (3, false), (8, true)]);

    // Act
    street.asking(&mut player, TOKENS);

    // Assert
    assert!(player.exp >= 500_000);
    assert_eq!(tokens(&player), [(2, false), (3, false)]);
    let logged = player.event_log.entries().map(|entry| entry.text());
    let handed_over: Vec<_> = logged.filter(|text| text.contains("交出了")).collect();
    assert_eq!(handed_over, ["交出了幽冥令×10"]);
}

#[test]
fn what_ends_soonest_goes_before_what_is_bound() {
    // Arrange
    let street = Street::with("杭州城守将");
    let mut player = with_tokens(&street, &[(5, false), (6, true), (6, false)]);
    player.inventory.bag[2].as_mut().unwrap().expires_at_day = 90_000;

    // Act
    street.asking(&mut player, TOKENS);

    // Assert
    assert_eq!(tokens(&player), [(5, false), (2, true)]);
}

/// The item ledger sees one step of the script, with all that went.
#[test]
fn the_ledger_has_the_script_and_every_unit() {
    // Arrange
    let street = Street::with("杭州城守将");
    let mut player = with_tokens(&street, &[(4, false), (3, false), (8, true)]);
    player.end_step(None);

    // Act
    street.asking(&mut player, TOKENS);
    let steps = player.take_steps(None);

    // Assert
    let units = |step: &Step| {
        let bag = step.holdings.carried[0].iter().flatten();
        let tokens = bag.filter(|item| item.name == TOKEN);
        tokens.map(|item| item.quantity).sum::<u16>()
    };
    let [before, exchange] = steps.as_slice() else {
        panic!("{steps:?}");
    };
    assert_eq!((units(before), units(exchange)), (15, 5));
    assert_eq!(exchange.cause.kind, Kind::Script);
    let source = exchange.cause.detail.as_deref().expect("the script");
    assert!(source.contains("幽冥令兑换奖励"), "{source}");
}

#[test]
fn a_refusal_by_the_daily_limit_takes_from_no_stack() {
    // Arrange
    let street = Street::with("杭州城守将");
    let carried = [(4, false), (8, true)];
    let mut player = with_tokens(&street, &carried);
    let limit = Daily::Tokens.limit();
    crate::task_state::set_source_value(&mut player, "Day", Daily::Tokens.key(), limit).unwrap();

    // Act
    street.asking(&mut player, TOKENS);

    // Assert
    assert_eq!(player.exp, 0);
    assert_eq!(tokens(&player), carried);
}

/// Nothing is refused for want of room: a reward waits at the cursor.
#[test]
fn a_full_bag_loses_neither_tokens_nor_reward() {
    // Arrange
    let street = Street::with("杭州城守将");
    let mut player = with_tokens(&street, &[(9, false), (9, true)]);
    let herbs = street.items.new_source_slot("止血草", 1).unwrap();
    for place in player
        .inventory
        .bag
        .iter_mut()
        .filter(|place| place.is_none())
    {
        *place = Some(herbs.clone());
    }
    player.inventory.normalize_source_item_order();

    // Act
    street.asking(&mut player, TOKENS);

    // Assert
    assert!(player.exp >= 500_000);
    assert_eq!(tokens(&player), [(8, false)]);
}

#[test]
fn too_few_in_all_stacks_are_refused_and_stay() {
    // Arrange
    let street = Street::with("杭州城守将");
    let carried = [(4, true), (5, false)];
    let mut player = with_tokens(&street, &carried);

    // Act
    street.asking(&mut player, TOKENS);

    // Assert
    assert_eq!((player.exp, player.numen), (0, 0));
    assert_eq!(tokens(&player), carried);
    assert_eq!(Daily::Tokens.had(&player), 0);
}

#[test]
fn an_expired_stack_counts_for_nothing() {
    // Arrange
    let street = Street::with("杭州城守将");
    let mut player = with_tokens(&street, &[(9, false), (5, true)]);
    player.inventory.bag[1].as_mut().unwrap().expires_at_day = 1;

    // Act
    street.asking(&mut player, TOKENS);

    // Assert
    assert_eq!(player.exp, 0);
    assert_eq!(tokens(&player), [(9, false), (5, true)]);
}

/// The scripts of dying monsters ask the same way.
#[test]
fn fewer_than_the_minimum_are_none() {
    // Arrange
    let street = Street::with("杭州城守将");
    let player = with_tokens(&street, &[(12, false), (8, true)]);

    // Act
    let answers = [1, 20, 21].map(|minimum| held(&player, TOKEN, minimum, TODAY));

    // Assert
    assert_eq!(answers, [20, 20, 0]);
}

#[test]
fn the_order_is_the_same_for_every_number() {
    // Arrange
    let carried = || {
        Vec::from([
            ('a', 4, 0, false),
            ('b', 12, 0, false),
            ('c', 8, 0, true),
            ('d', 12, 0, true),
            ('e', 2, 30_000, false),
            ('f', 3, 20_001, false),
        ])
        .into_iter()
        .map(|(place, units, expires_at_day, bound)| Stack {
            place,
            units,
            expires_at_day,
            bound,
            worth: Worth::default(),
        })
        .collect::<Vec<_>>()
    };

    // Act
    let takes = [0, 2, 5, 12, 14, 41, 42].map(|wanted| parts(carried(), wanted));

    // Assert
    assert!(takes[0].is_empty());
    assert_eq!(takes[1], [('f', 2)]);
    assert_eq!(takes[2], [('f', 3), ('e', 2)]);
    assert_eq!(takes[3], [('f', 3), ('e', 2), ('c', 7)]);
    assert_eq!(takes[4], [('f', 3), ('e', 2), ('c', 8), ('d', 1)]);
    let all = [('f', 3), ('e', 2), ('c', 8), ('d', 12), ('a', 4), ('b', 12)];
    assert_eq!(takes[5], all);
    assert!(takes[6].is_empty());
}

const PET: &str = "山鸡";
const CATCH: &str = r"task\主线任务\捕捉山鸡.txt";

/// A 山鸡 as it is caught, of the lowest class.
fn plain_pet(street: &Street) -> ItemSlot {
    let mut pet = street.items.new_source_slot(PET, 1).expect(PET);
    pet.item_class = 0;
    pet.quality = 0;
    pet
}

/// Everything that somebody can put into a piece makes it stay, even when it
/// would go first by its last day and its 认主.
#[test]
fn a_plain_piece_goes_before_an_improved_one() {
    // Arrange
    let street = Street::with("韩闯");
    let improvements: [fn(&mut ItemSlot); 6] = [
        |pet| pet.item_class = 1,
        |pet| pet.enchant = 1,
        |pet| pet.gem_count = 1,
        |pet| pet.pet_aptitude = 1,
        |pet| pet.quality = 1,
        |pet| pet.pet_level += 1,
    ];

    for (case, improve) in improvements.into_iter().enumerate() {
        let mut player = with_tokens(&street, &[]);
        let mut improved = plain_pet(&street);
        improve(&mut improved);
        improved.bound = true;
        improved.expires_at_day = 90_000;
        player.inventory.bag[0] = Some(improved.clone());
        player.inventory.bag[1] = Some(plain_pet(&street));
        player.inventory.normalize_source_item_order();

        // Act
        street.asking(&mut player, CATCH);

        // Assert
        let left: Vec<_> = player.inventory.bag.iter().flatten().collect();
        let [left] = left.as_slice() else {
            panic!("case {case}: {left:?}");
        };
        assert_eq!((left.bound, left.expires_at_day), (true, 90_000), "{case}");
        assert_eq!(crate::task_state::source_log(&player, "捕捉山鸡"), 1);
    }
}

#[test]
fn what_is_worn_is_neither_counted_nor_taken() {
    // Arrange
    let street = Street::with("韩闯");
    let mut player = with_tokens(&street, &[]);
    player.inventory.equip[9] = Some(plain_pet(&street));

    // Act
    street.asking(&mut player, CATCH);

    // Assert
    assert_eq!(crate::task_state::source_log(&player, "捕捉山鸡"), 0);
    assert!(player.inventory.equip[9].is_some());
}

/// The item lock keeps a pet. The materials of the same script stay as well,
/// and the player hears why.
#[test]
fn a_locked_piece_stays_and_the_player_is_told() {
    // Arrange
    let street = Street::with("卢晓义");
    let mut player = with_tokens(&street, &[]);
    crate::task_state::set_source_log(&mut player, "杀虫王", 2).unwrap();
    let wanted = [
        ("解毒药方", 1),
        ("甘草", 5),
        ("防风", 3),
        ("毒箭木", 10),
        ("剧毒蜂", 1),
    ];
    for (place, (name, units)) in wanted.into_iter().enumerate() {
        player.inventory.bag[place] = Some(street.items.new_source_slot(name, units).expect(name));
    }
    player.inventory.normalize_source_item_order();
    player.item_lock = true;
    let numen = player.numen;

    // Act
    let (told, _) = street.asking(&mut player, r"task\活动\杀虫王元神奖励.txt");

    // Assert
    let refusal = ["剧毒蜂个数不够！", "背包里还有 1 个，物品锁打开后才算。"];
    assert_eq!(told, refusal);
    assert_eq!(player.numen, numen);
    let left = player.inventory.bag.iter().flatten();
    let left: Vec<_> = left
        .map(|item| (item.name.as_str(), item.quantity))
        .collect();
    assert_eq!(left, wanted);
}

/// The lock is for equipment, mounts and pets: everything else can still be
/// handed over.
#[test]
fn the_item_lock_stops_no_exchange_of_other_things() {
    // Arrange
    let street = Street::with("杭州城守将");
    let mut player = with_tokens(&street, &[(10, true)]);
    player.item_lock = true;

    // Act
    street.asking(&mut player, TOKENS);

    // Assert
    assert!(player.exp >= 500_000);
    assert!(tokens(&player).is_empty());
}

/// `player` has `units` more of `name` in the 百宝囊.
fn waiting(player: &mut PlayerState, name: &str, units: u64) {
    let mut bag = V3InfiniteBag::default();
    bag.add_item(name, 0, units, false, Vec::new());
    player.end_step(Some(&bag.into()));
}

#[test]
fn whoever_has_enough_with_the_other_bag_is_told_so() {
    // Arrange
    let street = Street::with("杭州城守将");
    let cases = [(6, true), (5, false)];

    for (units, told_so) in cases {
        let mut player = with_tokens(&street, &[(4, true)]);
        waiting(&mut player, TOKEN, units);

        // Act
        let (told, _) = street.asking(&mut player, TOKENS);

        // Assert
        let line = format!("百宝囊里还有 {units} 个，取到背包里才算。");
        assert_eq!(told[0], "您身上的幽冥令不足10个");
        assert_eq!(told[1..] == [line], told_so, "{told:?}");
        assert_eq!(told.len(), if told_so { 2 } else { 1 });
        assert_eq!(tokens(&player), [(4, true)]);
    }
}

#[test]
fn whoever_is_not_refused_hears_nothing_of_the_other_bag() {
    // Arrange
    let street = Street::with("杭州城守将");
    let mut player = with_tokens(&street, &[(10, true)]);
    waiting(&mut player, TOKEN, 6);

    // Act
    let (told, _) = street.asking(&mut player, TOKENS);

    // Assert
    assert!(told.iter().all(|line| !line.contains("百宝囊")), "{told:?}");
}

/// Everything that is said in the talk `id`.
fn talk(street: &Street, player: &mut PlayerState, id: &str) -> Vec<String> {
    let script = street.ir.script(id).expect(id);
    let runtime = || TaskRuntime {
        items: Some(&street.items),
        ir: Some(&street.ir),
        ..TaskRuntime::default()
    };
    let mut session = TaskDialogueSession::new(script, "npc".into(), player).unwrap();
    let mut advance = session.start_inner(player, runtime()).expect(id);
    let mut said = Vec::new();
    while let Some(S2cMsg::DialogueNode {
        interaction_id,
        node_id,
        text,
        requires_response: true,
        ..
    }) = advance.message
    {
        said.push(text);
        let go_on = DialogueResponseKind::Continue;
        advance = session
            .respond_inner(&interaction_id, &node_id, go_on, "", "", player, runtime())
            .expect(id);
    }
    said
}

#[test]
fn a_talk_that_ends_with_a_refusal_has_one_more_line() {
    // Arrange
    let street = Street::with("杭州城守将");
    let id = r"talk\杭州城\怪异的村民.txt";
    let mut without = with_tokens(&street, &[]);
    let mut with = without.clone();
    waiting(&mut with, "密探腰牌", 1);

    // Act
    let said = [&mut without, &mut with].map(|player| talk(&street, player, id));

    // Assert
    assert_eq!(said[0], ["这人好古怪，还是离他远点吧。"]);
    let [refusal, line] = said[1].as_slice() else {
        panic!("{:?}", said[1]);
    };
    assert_eq!(*refusal, said[0][0]);
    assert_eq!(line, "百宝囊里还有 1 个，取到背包里才算。");
}

/// Each step of 忍死须臾 looks at how far the task is. A second letter gives
/// neither a step nor a reward.
#[test]
fn a_second_letter_is_good_for_nothing() {
    // Arrange
    let street = Street::with("李绅");
    let task = "忍死须臾";
    let letters = |player: &PlayerState| held(player, "刘恭谨的回信", 1, TODAY);
    let mut player = with_tokens(&street, &[]);
    for place in 0..2 {
        let mut letter = street.items.new_source_slot("刘恭谨的回信", 1).unwrap();
        letter.bound = place == 1;
        player.inventory.bag[place] = Some(letter);
    }
    player.inventory.normalize_source_item_order();
    crate::task_state::set_source_log(&mut player, "三株奇草", 1).unwrap();
    crate::task_state::set_source_log(&mut player, task, 3).unwrap();
    let mut seen = Vec::new();

    // Act
    for _ in 0..4 {
        street.asking(&mut player, r"task\江陵府\忍死须臾.txt");
        let step = crate::task_state::source_log(&player, task);
        seen.push((step, letters(&player), player.fame));
    }

    // Assert
    let fame = player.fame;
    assert_eq!(
        seen,
        [(4, 1, fame - 1), (5, 1, fame), (5, 1, fame), (5, 1, fame)]
    );
}

/// 情缘仙子 only talks: what she would run is not there.
#[test]
fn the_fairy_of_the_lovers_gives_nothing() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = TaskIrCatalogue::load(&data).expect("task IR");
    let script = catalogue.script(r"talk\杭州城\情缘仙子.txt").unwrap();

    // Act
    let runs: Vec<_> = (script.instructions.iter())
        .filter(|line| line.op == "script_handoff")
        .map(|line| line.resolution.as_str())
        .collect();

    // Assert
    assert_eq!(runs, ["missing"]);
}

/// Now that the stacks count together, `== 1` would refuse whoever has two.
#[test]
fn no_script_asks_for_exactly_so_many() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = TaskIrCatalogue::load(&data).expect("task IR");
    let scripts = catalogue.server_scripts.iter();
    let mut exact = Vec::new();

    // Act
    for script in scripts.chain(&catalogue.client_scripts) {
        for pair in script.instructions.windows(2) {
            let [asks, check] = pair else { continue };
            let answer = asks.arguments.iter().rev().find_map(IrArgument::variable);
            if asks.host_name == "GetItem"
                && check.op == "if"
                && answer == Some(check.left.name.as_str())
                && matches!(check.operator.normalized.as_str(), "==" | "!=")
                && check.right.value != 0
            {
                exact.push((script.id.as_str(), check.source_line));
            }
        }
    }

    // Assert
    assert!(exact.is_empty(), "{exact:?}");
}
