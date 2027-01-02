//! Lines of the selected scripts that are repaired when the IR is loaded.

use super::event_rewards_tests::{hero, Street};
use super::*;
use crate::daily_limits::Daily;

const ADVERT: &str = "www.soke163.com";
const ADVERT_SCRIPTS: [&str; 3] = [
    r"talk\杭州城\儒家传功长老.txt",
    r"talk\杭州城\道家传功长老.txt",
    r"talk\杭州城\释家传功长老.txt",
];
const FISHERMAN_SCRIPT: &str = r"talk\杭州城\渔翁.txt";
const FAREWELL: &str = "那我们去了，前辈再见！";
const CLASS_CHANGE_SCRIPT: &str = r"talk\主角\转职丹.txt";
const CLASS_CHANGE_SOURCE: &str =
    "使用转职丹转职后，职业技能将被清空，生活技能保留。技能点将被重置，需要自行学习新职业技能。";
const CLASS_CHANGE_TEXT: &str =
    "使用转职丹转职后，原职业技能将被清空，生活技能保留。技能点将被重置，新职业的全部技能会自动学会1级，不花技能点。";
const ENHANCE_PACK_SCRIPT: &str = r"task\物品\强化礼包.txt";
const LOST_IFS: [(&str, u32, i64); 2] = [
    (r"task\物品\寻宝锄.txt", 107, 3),
    (r"task\活动\幽冥令兑换奖励.txt", 56, 10),
];
pub(super) const LOOT: &str = r"task\活动\赃物奖励.txt";
const WRONG_NUMBERS: [(&str, u32, &str, &str); 10] = [
    (r"talk\杭州城\萧木.txt", 50, "hmg", "bmg"),
    (r"talk\杭州城\萧木.txt", 54, "hmg", "lmg"),
    (r"talk\杭州城\萧木.txt", 58, "hmg", "mg"),
    (r"talk\杭州城\萧木.txt", 62, "hmg", "zmg"),
    (ROSES, 44, "hmg", "bmg"),
    (ROSES, 47, "hmg", "lmg"),
    (ROSES, 50, "hmg", "mg"),
    (ROSES, 53, "hmg", "zmg"),
    (r"talk\杭州城\马致远.txt", 83, "amc", "bmc"),
    (SWORD, 21, "amc", "bmc"),
];
pub(super) const ROSES: &str = r"task\情侣任务\一往情深的奖励.txt";
const SWORD: &str = r"task\主线任务\玉剑青桐奖励.txt";
pub(super) const FILIAL: &str = r"task\活动\孝感动天奖励.txt";
pub(super) const SURPRISE: &str = r"task\杭州城\意外之喜奖励.txt";
const RUN_TOGETHER: [(&str, u32); 4] = [
    (r"task\情侣任务\宝藏尽现的奖励.txt", 55),
    (r"task\情侣任务\宝藏尽现的奖励.txt", 57),
    (r"task\情侣任务\斩除蝎妖的奖励.txt", 64),
    (r"task\情侣任务\斩除蝎妖的奖励.txt", 67),
];
const TRAVELLER: &str = r"task\特殊任务\循环\行者之路奖励.txt";
const TRAVELLER_LINE: (u32, i64) = (40, 860);

fn catalogue() -> TaskIrCatalogue {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    TaskIrCatalogue::load(&data).expect("task IR")
}

#[test]
fn no_script_speaks_the_advertisement() {
    // Arrange
    let catalogue = catalogue();

    // Act
    let spoken = catalogue
        .client_scripts
        .iter()
        .flat_map(|script| &script.instructions)
        .filter(|instruction| instruction.op == "dialogue" && instruction.text.contains(ADVERT))
        .count();

    // Assert
    assert_eq!(spoken, 0);
}

#[test]
fn the_class_elders_go_from_the_greeting_straight_to_their_menu() {
    for id in ADVERT_SCRIPTS {
        // Arrange
        let catalogue = catalogue();
        let script = catalogue.script(id).expect("elder script");
        let menu = script
            .instructions
            .iter()
            .position(|instruction| instruction.op == "choice_prompt")
            .expect("elder menu");

        // Act
        let around = [menu - 1, menu].map(|at| script.instructions[at].op.as_str());

        // Assert
        assert_eq!(around, ["dialogue", "choice_prompt"], "{id}");
        assert!(
            !script
                .instructions
                .iter()
                .any(|instruction| instruction.text.contains(ADVERT) || instruction.raw.contains(ADVERT)),
            "{id} must not retain the advertisement"
        );
    }
}

#[test]
fn the_player_says_goodbye_to_the_fisherman() {
    // Arrange
    let catalogue = catalogue();
    let script = catalogue
        .script(FISHERMAN_SCRIPT)
        .expect("fisherman script");

    // Act
    let farewell = script
        .instructions
        .iter()
        .find(|instruction| instruction.text == FAREWELL)
        .expect("farewell line");

    // Assert
    assert_eq!(
        (farewell.speaker.as_str(), farewell.portrait.as_str()),
        ("主角", "主角")
    );
}

#[test]
fn the_class_change_pill_says_that_the_new_skills_are_learned() {
    // Arrange
    let catalogue = catalogue();

    // Act
    let script = catalogue.script(CLASS_CHANGE_SCRIPT).expect("pill script");
    let says = |text: &str| script.instructions.iter().any(|line| line.text == text);

    // Assert
    assert!(says(CLASS_CHANGE_TEXT));
    assert!(!says(CLASS_CHANGE_SOURCE));
}

#[test]
fn the_traveller_is_paid_behind_the_end_if_that_swallowed_the_money() {
    // Arrange
    let catalogue = catalogue();
    let script = catalogue.script(TRAVELLER).expect("the traveller's reward");

    // Act
    let line: Vec<_> = (script.instructions.iter())
        .filter(|line| line.source_line == TRAVELLER_LINE.0)
        .map(|line| (line.op.as_str(), line.raw.trim()))
        .collect();
    let pays = (script.instructions.iter()).filter(|line| line.host_name == "GiveGold");

    // Assert
    assert_eq!(line[1], ("host_call", "GiveGold(860)"));
    assert_eq!((line[0].0, line.len(), pays.count()), ("end_if", 2, 1));
}

#[test]
fn every_repaired_draw_has_its_condition() {
    // Arrange
    let catalogue = catalogue();

    for (id, number, _) in LOST_IFS {
        let script = catalogue.script(id).expect(id);
        let drawn = |line: &IrInstruction| line.source_line == number;
        let draw = script.instructions.iter().position(drawn).expect("draw");

        // Act
        let ops: Vec<_> = script.instructions[draw..draw + 5]
            .iter()
            .map(|line| line.op.as_str())
            .collect();
        let count = |op: &str| script.operation_counts.get(op).copied();

        // Assert
        let whole = ["host_call", "if", "host_call", "return", "end_if"];
        assert_eq!(ops, whole, "{id}");
        assert_eq!(count("if"), count("end_if"), "{id}");
        for (name, begins) in &script.procedure_indices {
            assert_eq!(script.instructions[*begins].op, "proc", "{id} {name}");
        }
    }
}

/// Every script that asks `GetItemNum`, with the free slots it wants and the
/// slots it can fill: units of one item with the same 认主 flag share one.
#[test]
fn every_script_that_asks_for_room_asks_for_enough() {
    // Arrange
    let catalogue = catalogue();
    let asks = |line: &IrInstruction| line.host_name == "GetItemNum";

    // Act
    let mut room: Vec<(&str, i64, usize)> = catalogue
        .server_scripts
        .iter()
        .chain(&catalogue.client_scripts)
        .filter_map(|script| {
            let at = script.instructions.iter().position(asks)?;
            let check = &script.instructions[at + 1];
            assert_eq!(
                (check.op.as_str(), check.operator.normalized.as_str()),
                ("if", ">"),
                "{} asks for something else than room",
                script.id
            );
            let given: HashSet<(String, i64)> = script
                .instructions
                .iter()
                .filter(|line| line.host_name == "GiveItem")
                .map(|line| {
                    let name = line.arguments[0].string().expect("item name");
                    let bound = line.arguments.get(2).and_then(IrArgument::integer);
                    (name.to_owned(), bound.unwrap_or(0))
                })
                .collect();
            let wanted = Inventory::BAG_PAGE_SLOTS as i64 - check.right.value;
            Some((script.id.as_str(), wanted, given.len()))
        })
        .collect();
    room.sort_unstable();

    // Assert
    assert_eq!(
        room,
        [
            (r"task\物品\三次飞升礼包.txt", 9, 4),
            (r"task\物品\四次飞升礼包.txt", 3, 3),
            (r"task\物品\帮派冲级礼包.txt", 9, 2),
            (ENHANCE_PACK_SCRIPT, 3, 3),
            (r"task\物品\循环任务宝盒.txt", 1, 1),
            (r"task\物品\月饼礼盒.txt", 2, 2),
            (r"task\物品\松子枣泥月饼.txt", 5, 5),
            (r"task\物品\水晶百果月饼.txt", 5, 5),
            (r"task\物品\飞升礼包.txt", 9, 6),
        ]
    );
    assert!(room
        .iter()
        .all(|(_, wanted, given)| *wanted >= *given as i64));
}

/// `player` gets one stack of each of `things`.
fn give(street: &Street, player: &mut PlayerState, things: &[(&str, u16)]) {
    for (place, (name, units)) in things.iter().enumerate() {
        let item = street.items.new_source_slot(name, *units).expect(name);
        player.inventory.bag[place] = Some(item);
    }
    player.inventory.normalize_source_item_order();
}

fn carried(player: &PlayerState) -> Vec<(&str, u16)> {
    let bag = player.inventory.bag.iter().flatten();
    bag.map(|item| (item.name.as_str(), item.quantity))
        .collect()
}

#[test]
fn every_number_that_is_asked_for_is_looked_at() {
    // Arrange
    let catalogue = catalogue();

    for (id, number, _, right) in WRONG_NUMBERS {
        let lines = &catalogue.script(id).expect(id).instructions;

        // Act
        let looks_at: HashSet<_> = (lines.iter())
            .filter(|line| line.op == "if")
            .map(|line| line.left.name.clone())
            .collect();
        let asked = lines.iter().filter(|line| line.host_name == "GetItem");
        let unused: Vec<_> = asked
            .map(|line| {
                source_get_item_arguments(line, &HashMap::new())
                    .expect(id)
                    .2
            })
            .filter(|answer| !looks_at.contains(answer))
            .collect();
        let check = (lines.iter())
            .find(|line| line.op == "if" && line.source_line == number)
            .unwrap();

        // Assert
        assert!(unused.is_empty(), "{id}: {unused:?}");
        assert_eq!(check.left.name, right, "{id}:{number}");
    }
}

#[test]
fn whoever_lacks_the_fan_keeps_the_sword() {
    // Arrange
    let street = Street::with("马致远");
    let mut player = hero(Daily::Tokens, 0);
    let things = [("古玉剑", 1), ("镇妖石", 1)];
    give(&street, &mut player, &things);

    // Act
    street.asking(&mut player, SWORD);

    // Assert
    assert_eq!(carried(&player), things);
    assert_eq!(crate::task_state::source_log(&player, "玉剑青桐"), 0);
}

#[test]
fn whoever_finds_the_fan_later_has_the_sword_sealed() {
    // Arrange: turned away once for the fan.
    let street = Street::with("马致远");
    let mut player = hero(Daily::Tokens, 0);
    let mut things = vec![("古玉剑", 1), ("镇妖石", 1)];
    give(&street, &mut player, &things);
    street.asking(&mut player, SWORD);
    things.push(("降魔扇", 1));
    give(&street, &mut player, &things);

    // Act
    street.asking(&mut player, SWORD);

    // Assert
    assert_eq!(carried(&player), []);
    assert_eq!(crate::task_state::source_log(&player, "玉剑青桐"), 1);
    assert_eq!(player.task_vars.get("玉剑青桐"), Some(&2));
}

#[test]
fn the_dragon_king_takes_what_he_asks_for() {
    // Arrange
    let street = Street::with("太湖龙王");
    let mut player = hero(Daily::Tokens, 0);
    give(&street, &mut player, &[("土灵石", 1), ("盐石", 1)]);
    crate::task_state::set_source_log(&mut player, "孝感动天", 68).unwrap();

    // Act
    street.asking(&mut player, FILIAL);

    // Assert
    assert_eq!(carried(&player), [("盐石", 1)]);
    assert_eq!(crate::task_state::source_log(&player, "孝感动天"), 72);
}

/// Some 50 lines have the number in quotes.
#[test]
fn a_number_in_quotes_is_a_number() {
    // Arrange
    let catalogue = catalogue();
    let scripts = catalogue.server_scripts.iter();
    let lines = scripts
        .chain(&catalogue.client_scripts)
        .flat_map(|script| &script.instructions)
        .filter(|line| line.host_name == "GetItem" && line.arguments.len() >= 3);
    let mut quoted = 0;

    for line in lines {
        let Some(number) = line.arguments[1].string() else {
            continue;
        };

        // Act
        let (_, minimum, _) = source_get_item_arguments(line, &HashMap::new()).expect(&line.raw);

        // Assert
        assert_eq!(minimum.to_string(), number, "{}", line.raw);
        quoted += 1;
    }
    assert!(quoted >= 50, "{quoted}");
}

/// One line lacks the comma, and has its variable in quotes.
#[test]
fn the_question_for_the_map_is_understood() {
    // Arrange
    let catalogue = catalogue();
    let script = catalogue.script(r"talk\杭州城\王难姑.txt").unwrap();
    let asks = |line: &&IrInstruction| line.raw.contains(r#"GetItem("金河图",1"$jht")"#);
    let line = script.instructions.iter().find(asks).unwrap();

    // Act
    let asked = source_get_item_arguments(line, &HashMap::new()).unwrap();

    // Assert
    assert_eq!(asked, ("金河图".into(), 1, "jht".into()));
}

/// They stood on one line with the call behind them.
#[test]
fn every_gift_of_a_couple_is_bound() {
    // Arrange
    let catalogue = catalogue();

    for (id, number) in RUN_TOGETHER {
        // Act
        let lines = &catalogue.script(id).expect(id).instructions;
        let gift = (lines.iter())
            .find(|line| line.source_line == number)
            .unwrap();
        let numbers: Vec<_> = gift.arguments[1..]
            .iter()
            .map(IrArgument::integer)
            .collect();

        // Assert
        assert_eq!(numbers, [Some(1), Some(1)], "{}", gift.raw);
    }
}

/// 章大夫 pays once, also for whoever had the reward from an older program.
#[test]
fn whoever_had_the_surprise_brings_the_herbs_for_nothing() {
    // Arrange
    let street = Street::with("章大夫");
    let mut player = hero(Daily::Tokens, 0);
    let things = [("芥草须", 10), ("莆根叶", 10), ("破碗", 1), ("翠松石", 1)];
    give(&street, &mut player, &things);
    crate::task_state::set_source_log(&mut player, "意外之喜", 1).unwrap();
    let before = (player.gold, player.exp, player.fame);

    // Act
    street.asking(&mut player, SURPRISE);

    // Assert
    assert_eq!(carried(&player), things);
    assert_eq!((player.gold, player.exp, player.fame), before);
}

#[test]
fn the_staff_is_replaced_from_level_16_on() {
    // Arrange
    let catalogue = catalogue();
    let script = catalogue
        .script(r"task\杭州城\补雷盟的法杖.txt")
        .expect("the script");

    // Act
    let check = script.instructions.iter().find(|line| line.op == "if");

    // Assert
    let check = check.expect("a check");
    assert_eq!(
        (check.left.name.as_str(), check.operator.normalized.as_str()),
        ("L", "<")
    );
    assert_eq!(check.right.value, 16);
}
