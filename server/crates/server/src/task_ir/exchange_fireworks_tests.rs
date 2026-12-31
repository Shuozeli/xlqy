//! Exchange fireworks through the real NPC talk scripts.
//!
//! 藏仙 魔魄兑换奖励 (RunTask 宝洞/魔魄奖励), 试炼仙子 领取试炼石奖励
//! (RunTask 活动/试炼石随机), 寿星 兑换谪仙露活动 (RunTask 活动/寿星的奖励)
//! and 混元大仙 五行幻石 (RunTask 活动/五行幻石兑换脚本) end every 经验 /
//! 元神 / 金钱 branch with `AddEffect("\Skill\效果\烟花\00N.txt")`, N in
//! 4..=8; the 声望 and 强化宝石 branches have none. The source
//! GmFuncAddEffect sends it with SendSpcEffect: the player's own copy and the
//! map broadcast that reaches every nearby player.

use super::*;

const FIREWORKS: [&str; 5] = [
    "效果/烟花/004",
    "效果/烟花/005",
    "效果/烟花/006",
    "效果/烟花/007",
    // 寿星的奖励 only.
    "效果/烟花/008",
];

struct Catalogues {
    ir: TaskIrCatalogue,
    objectives: crate::task_objectives::TaskObjectiveCatalogue,
    items: crate::items::ItemCatalogue,
    skills: crate::skills::SkillCatalogue,
}

impl Catalogues {
    fn load() -> Self {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        Self {
            ir: TaskIrCatalogue::load(&data).expect("task IR"),
            objectives: crate::task_objectives::TaskObjectiveCatalogue::load(&data)
                .expect("objectives"),
            items: crate::items::ItemCatalogue::load(&data).expect("items"),
            skills: crate::skills::SkillCatalogue::load(&data),
        }
    }
}

struct Exchange {
    map: &'static str,
    npc: &'static str,
    item: &'static str,
    ascension: xlqy3_shared::models::AscClass,
    answers: &'static [&'static str],
    /// The script has a 金钱 branch (Proc C of 魔魄奖励) that plays a firework.
    gold_branch: bool,
}

const SOUL: Exchange = Exchange {
    map: "杭州城",
    npc: "藏仙",
    item: "魔魄",
    ascension: xlqy3_shared::models::AscClass::Third,
    answers: &["魔魄兑换奖励。", "兑换1个"],
    gold_branch: true,
};

const TRIAL_STONE: Exchange = Exchange {
    map: "杭州城",
    npc: "试炼仙子",
    item: "试炼石",
    ascension: xlqy3_shared::models::AscClass::Third,
    answers: &["领取试炼石奖励", "是的，我确定用试炼石兑换随机奖励"],
    gold_branch: false,
};

const IMMORTAL_DEW: Exchange = Exchange {
    map: "杭州城",
    npc: "寿星",
    item: "谪仙露",
    ascension: xlqy3_shared::models::AscClass::Third,
    answers: &["兑换谪仙露活动", "我是来换取经验的"],
    gold_branch: true,
};

const FIVE_ELEMENT_STONE: Exchange = Exchange {
    map: "五行山东",
    npc: "混元大仙",
    item: "五行幻石",
    ascension: xlqy3_shared::models::AscClass::Fourth,
    answers: &["五行幻石兑换", "是的，我确定要用五行幻石兑换奖励"],
    gold_branch: false,
};

struct Run {
    player: PlayerState,
    presented: Vec<String>,
    broadcast: Vec<String>,
    /// The SendMsgToSpc-equivalent lines the session sends as SYSTEM chat.
    system: Vec<String>,
    /// Texts of every dialogue line node shown.
    lines: Vec<String>,
    /// Some prompt offered 「兑换10个」.
    offered_ten: bool,
}

fn firework_ids(effects: impl Iterator<Item = String>) -> Vec<String> {
    effects
        .filter(|skill_id| skill_id.starts_with("效果/烟花/"))
        .collect()
}

/// Talk to the exchange NPC holding one item and give every listed answer.
fn exchange_once(cats: &Catalogues, exchange: &Exchange) -> Run {
    exchange_once_at(cats, exchange, 80)
}

/// [`exchange_once`] at `level` (90 is the 三飞 stage cap).
fn exchange_once_at(cats: &Catalogues, exchange: &Exchange, level: u8) -> Run {
    exchange_run(cats, exchange, level, 1, exchange.answers)
}

/// Talk to the exchange NPC holding `count` items, answering with `answers`.
fn exchange_run(
    cats: &Catalogues,
    exchange: &Exchange,
    level: u8,
    count: u16,
    answers: &[&str],
) -> Run {
    exchange_run_after(cats, exchange, level, count, answers, |_| {})
}

fn exchange_run_after(
    cats: &Catalogues,
    exchange: &Exchange,
    level: u8,
    count: u16,
    answers: &[&str],
    prepare: impl FnOnce(&mut PlayerState),
) -> Run {
    use xlqy3_shared::models::EntityState;
    let mut map = crate::world::MapInstance::new(exchange.map.into());
    map.npcs.push(super::tests::task_test_npc(
        exchange.npc,
        1_020,
        1_010,
        EntityState::Stand,
    ));
    let maps = HashMap::from([(exchange.map.to_owned(), map)]);
    let mut player = PlayerState {
        name: "兑换烟花者".into(),
        map: exchange.map.into(),
        x: 1_000,
        y: 1_000,
        level,
        asc_class: exchange.ascension,
        ..PlayerState::default()
    };
    if count > 0 {
        player.inventory.bag[0] = Some(cats.items.new_slot(exchange.item, count).expect("item"));
    }
    prepare(&mut player);
    let script = cats
        .ir
        .script(&format!(r"talk\{}\{}.txt", exchange.map, exchange.npc))
        .expect("exchange talk");
    let runtime = || TaskRuntime {
        objectives: Some(&cats.objectives),
        items: Some(&cats.items),
        skills: Some(&cats.skills),
        ir: Some(&cats.ir),
        maps: Some(&maps),
        ..TaskRuntime::default()
    };
    let mut session = TaskDialogueSession::new(script, format!("npc/{}", exchange.npc), &player)
        .expect("exchange session");
    let mut advance = session.start_inner(&mut player, runtime()).expect("talk");
    let (mut presented, mut broadcast, mut system) = (Vec::new(), Vec::new(), Vec::new());
    let (mut lines, mut offered_ten) = (Vec::new(), false);
    for _ in 0..16 {
        system.extend(advance.effects.system_messages.iter().cloned());
        presented.extend(
            advance
                .effects
                .presentations
                .iter()
                .filter_map(|event| match event {
                    TaskPresentationEvent::ActorEffect(effect) => Some(effect.skill_id.clone()),
                    _ => None,
                }),
        );
        broadcast.extend(
            advance
                .world_actions
                .iter()
                .filter_map(|action| match action {
                    TaskWorldAction::ActorEffect(effect) => Some(effect.skill_id.clone()),
                    _ => None,
                }),
        );
        if advance.complete {
            break;
        }
        let Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind,
            choices,
            text,
            ..
        }) = advance.message.as_ref()
        else {
            panic!("unexpected exchange step: {:#?}", advance.message);
        };
        if *kind == DialogueNodeKind::Line {
            lines.push(text.clone());
        }
        offered_ten |= choices.iter().any(|choice| choice.label == "兑换10个");
        let (response, choice) = match kind {
            DialogueNodeKind::Choice | DialogueNodeKind::ChoiceTable => {
                let choice = choices
                    .iter()
                    .find(|choice| {
                        answers.iter().any(|answer| {
                            std::iter::once(&choice.label)
                                .chain(&choice.columns)
                                .any(|text| text.contains(answer))
                        })
                    })
                    .unwrap_or_else(|| panic!("no exchange answer in {choices:#?}"));
                (DialogueResponseKind::Choose, choice.id.clone())
            }
            _ => (DialogueResponseKind::Continue, String::new()),
        };
        advance = session
            .respond_inner(
                interaction_id,
                node_id,
                response,
                &choice,
                "",
                &mut player,
                runtime(),
            )
            .expect("answer exchange");
    }
    assert!(advance.complete, "exchange dialogue did not finish");
    Run {
        player,
        presented: firework_ids(presented.into_iter()),
        broadcast: firework_ids(broadcast.into_iter()),
        system,
        lines,
        offered_ten,
    }
}

impl Run {
    /// The 经验 / 元神 (and, for 魔魄, 金钱) branches: the ones that call
    /// AddEffect 烟花 (the player starts with none). Gold counts only where the
    /// script has a 金钱 branch; elsewhere it can arrive from unrelated grants. At the
    /// stage cap a small AddExp only grows the 满级经验转元神 remainder.
    fn rewarded(&self, exchange: &Exchange) -> bool {
        self.player.exp > 0
            || self.player.numen > 0
            || self.player.welfare.cap_exp_remainder > 0
            || (exchange.gold_branch && self.player.gold > 0)
    }
}

/// Exchange with fresh players until one draws a 经验 / 元神 reward
/// (at most 24 runs).
fn exchange_until_rewarded(cats: &Catalogues, exchange: &Exchange) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    while runs.len() < 24 && !runs.last().is_some_and(|run| run.rewarded(exchange)) {
        runs.push(exchange_once(cats, exchange));
    }
    runs
}

fn assert_fireworks(runs: &[Run], exchange: &Exchange) {
    let item = exchange.item;
    assert!(
        runs.last().is_some_and(|run| run.rewarded(exchange)),
        "no rewarded exchange"
    );
    for run in runs {
        assert!(
            !run.player
                .inventory
                .bag
                .iter()
                .flatten()
                .any(|slot| slot.name == item),
            "{item} was not consumed"
        );
        if !run.rewarded(exchange) {
            assert!(run.presented.is_empty() && run.broadcast.is_empty());
            continue;
        }
        assert_eq!(run.presented.len(), 1, "own copy: {:?} exp={} numen={} gold={} fame={}", run.presented, run.player.exp, run.player.numen, run.player.gold, run.player.fame);
        assert!(FIREWORKS.contains(&run.presented[0].as_str()));
        assert_eq!(
            run.broadcast, run.presented,
            "nearby players see the same firework"
        );
    }
}

#[test]
fn zang_xian_magic_soul_dialogue_plays_a_source_firework_for_self_and_nearby() {
    // Arrange
    let cats = Catalogues::load();

    // Act
    let runs = exchange_until_rewarded(&cats, &SOUL);

    // Assert
    assert_eq!(runs.len(), 1, "every 魔魄 branch is rewarded");
    assert_fireworks(&runs, &SOUL);
}

#[test]
fn trial_fairy_trial_stone_dialogue_plays_a_source_firework_for_self_and_nearby() {
    // Arrange
    let cats = Catalogues::load();

    // Act
    let runs = exchange_until_rewarded(&cats, &TRIAL_STONE);

    // Assert
    assert_fireworks(&runs, &TRIAL_STONE);
}

#[test]
fn hun_yuan_five_element_stone_dialogue_plays_a_source_firework_for_self_and_nearby() {
    // Arrange
    let cats = Catalogues::load();

    // Act
    let runs = exchange_until_rewarded(&cats, &FIVE_ELEMENT_STONE);

    // Assert
    assert_fireworks(&runs, &FIVE_ELEMENT_STONE);
}

#[test]
fn shou_xing_immortal_dew_dialogue_plays_a_source_firework_for_self_and_nearby() {
    // Arrange
    let cats = Catalogues::load();

    // Act
    let runs = exchange_until_rewarded(&cats, &IMMORTAL_DEW);

    // Assert
    assert_eq!(runs.len(), 1, "every 谪仙露 branch is rewarded");
    assert_fireworks(&runs, &IMMORTAL_DEW);
}

/// Exchange at the 三飞 stage cap (level 90) until an 经验 branch is drawn
/// (its AddExp becomes 满级经验转元神 remainder); at most 40 runs.
fn capped_exp_exchange(cats: &Catalogues, exchange: &Exchange) -> Run {
    (0..40)
        .map(|_| exchange_once_at(cats, exchange, 90))
        .find(|run| run.player.welfare.cap_exp_remainder > 0)
        .expect("no 经验 branch in 40 capped exchanges")
}

fn assert_capped_exp_is_reported(run: &Run) {
    let gained = run.player.welfare.cap_exp_remainder;
    assert_eq!(run.player.exp, 0, "no EXP at the stage cap");
    assert_eq!(
        run.system,
        [format!("等级已达上限，{gained}经验转为元神储备（{gained}/100000）")],
        "the capped 经验 reward is announced"
    );
    assert_eq!(run.presented.len(), 1, "the firework still plays");
}

#[test]
fn zang_xian_magic_soul_exp_at_the_stage_cap_reports_the_conversion() {
    // Arrange
    let cats = Catalogues::load();

    // Act
    let run = capped_exp_exchange(&cats, &SOUL);

    // Assert
    assert_capped_exp_is_reported(&run);
}

#[test]
fn trial_fairy_trial_stone_exp_at_the_stage_cap_reports_the_conversion() {
    // Arrange
    let cats = Catalogues::load();

    // Act
    let run = capped_exp_exchange(&cats, &TRIAL_STONE);

    // Assert
    assert_capped_exp_is_reported(&run);
}

// 「兑换10个」 (owner decision 2026-11-23): each exchange menu offers a
// ten-item exchange beside the single one. With at least ten items it runs
// the source exchange script ten times in one transaction; with one to nine
// it exchanges one; with none the NPC refuses with its source line.

fn held(run: &Run, item: &str) -> u32 {
    run.player
        .inventory
        .bag
        .iter()
        .chain(run.player.inventory.quick.iter())
        .flatten()
        .filter(|slot| slot.name == item)
        .map(|slot| u32::from(slot.quantity))
        .sum()
}

const SOUL_TEN: &[&str] = &["魔魄兑换奖励。", "兑换10个"];
const TRIAL_STONE_TEN: &[&str] = &["领取试炼石奖励", "兑换10个"];
const IMMORTAL_DEW_TEN: &[&str] = &["兑换谪仙露活动", "兑换10个"];
// Row 「3. 五行幻石兑换」: its confirmation also contains 五行幻石兑换.
const FIVE_ELEMENT_STONE_TEN: &[&str] = &["3.", "兑换10个"];

#[test]
fn exchanging_ten_magic_souls_runs_the_source_reward_ten_times() {
    // Arrange
    let cats = Catalogues::load();

    // Act
    let run = exchange_run(&cats, &SOUL, 80, 12, SOUL_TEN);

    // Assert: ten 魔魄 consumed, ten 魔魄奖励 rewards (every branch plays a
    // firework), all of them in this one dialogue command.
    assert_eq!(held(&run, "魔魄"), 2);
    assert_eq!(run.presented.len(), 10, "{:?}", run.presented);
    assert_eq!(run.broadcast, run.presented);
    assert!(run.presented.iter().all(|id| FIREWORKS.contains(&id.as_str())));
}

#[test]
fn exchanging_ten_trial_stones_immortal_dew_and_five_element_stones_consumes_ten() {
    // Arrange
    let cats = Catalogues::load();

    // Act
    let stones = exchange_run(&cats, &TRIAL_STONE, 80, 10, TRIAL_STONE_TEN);
    let dew = exchange_run(&cats, &IMMORTAL_DEW, 80, 11, IMMORTAL_DEW_TEN);
    let five = exchange_run(&cats, &FIVE_ELEMENT_STONE, 120, 10, FIVE_ELEMENT_STONE_TEN);

    // Assert
    assert_eq!(held(&stones, "试炼石"), 0);
    assert_eq!(held(&dew, "谪仙露"), 1);
    assert_eq!(dew.presented.len(), 10, "every 寿星的奖励 branch plays one");
    assert_eq!(held(&five, "五行幻石"), 0);
}

#[test]
fn exchanging_ten_with_fewer_than_ten_exchanges_one() {
    // Arrange
    let cats = Catalogues::load();

    // Act
    let run = exchange_run(&cats, &SOUL, 80, 5, SOUL_TEN);

    // Assert
    assert_eq!(held(&run, "魔魄"), 4);
    assert_eq!(run.presented.len(), 1);
    assert!(run.rewarded(&SOUL));
}

#[test]
fn exchanging_with_no_magic_soul_is_refused_with_the_source_line() {
    // Arrange
    let cats = Catalogues::load();

    // Act: 藏仙 checks 魔魄 before the exchange line, so neither the single
    // nor the ten-item exchange is offered.
    let run = exchange_run(&cats, &SOUL, 80, 0, SOUL_TEN);

    // Assert
    assert!(run.lines.iter().any(|line| line == "你没有获得魔魄啊，再去努力吧！"), "{:?}", run.lines);
    assert!(!run.offered_ten);
    assert!(run.presented.is_empty());
    assert_eq!((run.player.exp, run.player.numen), (0, 0));
}

#[test]
fn the_single_exchange_stays_beside_the_ten_item_exchange() {
    // Arrange
    let cats = Catalogues::load();

    // Act
    let run = exchange_run(&cats, &TRIAL_STONE, 80, 12, TRIAL_STONE.answers);

    // Assert
    assert!(run.offered_ten);
    assert_eq!(held(&run, "试炼石"), 11);
}

// 魔魄 pay a fixed experience, so many a day (owner decision 2026-12-24).

fn day_souls(player: &PlayerState) -> i32 {
    crate::task_state::source_value(player, "Day", "魔魄经验")
}

#[test]
fn each_magic_soul_pays_the_configured_experience() {
    // Arrange
    let cats = Catalogues::load();
    let rule = crate::v3_config::current().economy.soul_exchange;

    // Act
    let run = exchange_run(&cats, &SOUL, 80, 10, SOUL_TEN);

    // Assert: on top of whatever the ten source rewards were
    assert_eq!(day_souls(&run.player), 10);
    assert!(run.player.exp >= rule.exp * 10, "{}", run.player.exp);
}

#[test]
fn a_magic_soul_at_the_level_cap_counts_but_pays_no_fixed_experience() {
    // Arrange
    let cats = Catalogues::load();

    // Act
    let run = exchange_once_at(&cats, &SOUL, 90);

    // Assert: it would have become 元神
    assert_eq!((run.player.exp, day_souls(&run.player)), (0, 1));
}

#[test]
fn magic_souls_have_no_daily_exchange_cap_when_daily_count_is_zero() {
    // Arrange: 3.0.8 lifted the 100/day cap (`daily_count == 0`).
    let cats = Catalogues::load();
    let rule = crate::v3_config::current().economy.soul_exchange;
    assert_eq!(rule.daily_count, 0);
    let many_already = |player: &mut PlayerState| {
        crate::task_state::set_source_value(player, "Day", "魔魄经验", 200).unwrap();
    };

    // Act
    let run = exchange_run_after(&cats, &SOUL, 80, 10, SOUL_TEN, many_already);

    // Assert: all 10 souls exchanged without refusal and still grant fixed exp.
    assert_eq!(held(&run, "魔魄"), 0);
    assert_eq!(day_souls(&run.player), 210);
    assert!(run.player.exp >= rule.exp * 10, "{}", run.player.exp);
    let refusals = run.system.iter().filter(|line| line.contains("请明日再来"));
    assert_eq!(refusals.count(), 0);
}
