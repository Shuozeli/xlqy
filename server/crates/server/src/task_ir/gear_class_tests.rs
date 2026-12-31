//! Equipment belongs to one class for good (owner decision 2026-12-28).

use super::*;
use xlqy3_shared::equipment_progression::{InlayStack, InlayStat};
use xlqy3_shared::models::Profession;
use xlqy3_shared::v3::equipment::V3Affix;

const NOTICE: &str = "装备不能转换成别的职业。";
const NPC_SCRIPT: &str = r"talk\杭州城\万八卦.txt";
/// The converter scripts of the source, by the class they would produce.
const CONVERTERS: [(&str, Profession, &str); 3] = [
    (
        r"task\活动\装备转换脚本战.txt",
        Profession::Buddhist,
        "青冥宝剑",
    ),
    (
        r"task\活动\装备转换脚本法.txt",
        Profession::Scholar,
        "青冥宝剑",
    ),
    (
        r"task\活动\装备转换脚本道.txt",
        Profession::Taoist,
        "古锭刀",
    ),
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

    fn runtime(&self) -> TaskRuntime<'_> {
        TaskRuntime {
            objectives: Some(&self.objectives),
            items: Some(&self.items),
            skills: Some(&self.skills),
            ir: Some(&self.ir),
            ..TaskRuntime::default()
        }
    }

    /// A player of `profession` with an enhanced, inlaid 仙器 in the life slot
    /// and another piece worn.
    fn player(&self, profession: Profession, piece: &str) -> PlayerState {
        let mut item = self.items.new_slot(piece, 1).expect("piece");
        item.item_class = 3;
        item.quality = 4;
        item.enchant = 9;
        item.gem_count = 3;
        item.inlay_stacks = vec![InlayStack {
            stat: InlayStat::Life,
            count: 5,
            bonus: 0,
        }];
        item.innate_affixes = vec![V3Affix {
            id: "crit".into(),
            label: "暴击".into(),
            value: 7,
            unit: "%".into(),
            is_gold: true,
        }];
        item.appearance_flags = 0b1011;
        let mut player = PlayerState {
            profession,
            gold: 1_000_000,
            level: 80,
            ..PlayerState::default()
        };
        player.inventory.equip[7] = Some(item.clone());
        player.inventory.craft[0] = Some(item);
        player.inventory.bag[0] = Some(self.items.new_slot("转职丹", 1).expect("pill"));
        player
    }

    /// A menu script that asks for `target`, as a client request would.
    fn asks_for(&self, target: &str) -> IrScript {
        let mut script = self.ir.script(NPC_SCRIPT).expect("NPC script").clone();
        let request = script
            .instructions
            .iter()
            .find(|line| line.op == "script_handoff")
            .cloned()
            .map(|mut line| {
                line.normalized_target = target.into();
                line.target = IrOperand::default();
                line
            })
            .expect("a RunTask");
        let first = script.instructions[0].clone();
        let last = script.instructions.last().expect("EndProc").clone();
        script.instructions = vec![first, request, last];
        script.procedure_indices = HashMap::from([("Main".into(), 0)]);
        script
    }
}

struct Talk {
    effects: TaskMutationEffects,
    labels: Vec<String>,
    texts: Vec<String>,
}

/// Rows of a compact menu have a label, rows of a table have columns.
fn offers(row: &DialogueChoice, answer: &str) -> bool {
    row.label.contains(answer) || row.columns.iter().any(|text| text.contains(answer))
}

/// Run `script`, answering every menu with the first of `answers` it offers.
fn talk(cats: &Catalogues, script: &IrScript, player: &mut PlayerState, answers: &[&str]) -> Talk {
    let mut session =
        TaskDialogueSession::new(script, "entity/npc".into(), player).expect("session");
    let mut talk = Talk {
        effects: TaskMutationEffects::default(),
        labels: Vec::new(),
        texts: Vec::new(),
    };
    let mut advance = session
        .start_inner(player, cats.runtime())
        .expect("start the talk");
    for _ in 0..16 {
        talk.effects.merge(std::mem::take(&mut advance.effects));
        if advance.complete {
            return talk;
        }
        let Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind,
            text,
            choices,
            ..
        }) = advance.message.as_ref()
        else {
            panic!("unexpected step: {:#?}", advance.message);
        };
        talk.texts.push(text.clone());
        talk.labels
            .extend(choices.iter().map(|choice| choice.label.clone()));
        let (response, choice) = match kind {
            DialogueNodeKind::Choice | DialogueNodeKind::ChoiceTable => {
                let choice = answers
                    .iter()
                    .find_map(|answer| choices.iter().find(|row| offers(row, answer)))
                    .unwrap_or_else(|| panic!("no scripted answer in {choices:#?}"));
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
                player,
                cats.runtime(),
            )
            .expect("answer");
    }
    panic!("the talk did not end: {:#?}", talk.texts);
}

fn belongings(player: &PlayerState) -> String {
    format!("{} {:?}", player.gold, player.inventory)
}

/// The worn pieces and the one in the life slot, without the ids that a
/// receipt gives to stacks.
fn pieces(player: &PlayerState) -> Vec<String> {
    let inventory = &player.inventory;
    inventory
        .equip
        .iter()
        .chain(inventory.craft.iter())
        .flatten()
        .map(|item| {
            let mut item = item.clone();
            item.source_instance_id = 0;
            format!("{item:?}")
        })
        .collect()
}

#[test]
fn a_menu_cannot_run_a_converter() {
    let cats = Catalogues::load();
    for (id, profession, piece) in CONVERTERS {
        // Arrange
        let mut player = cats.player(profession, piece);
        let before = belongings(&player);

        // Act
        let talk = talk(&cats, &cats.asks_for(id), &mut player, &[]);

        // Assert
        assert_eq!(belongings(&player), before, "{id}");
        assert_eq!(talk.effects.system_messages, [NOTICE], "{id}");
    }
}

#[test]
fn a_converter_started_by_itself_changes_nothing() {
    let cats = Catalogues::load();
    for (id, profession, piece) in CONVERTERS {
        // Arrange
        let mut player = cats.player(profession, piece);
        let before = belongings(&player);
        let script = cats.ir.script(id).expect("converter");
        let mut session =
            TaskDialogueSession::new(script, "entity/npc".into(), &player).expect("session");

        // Act
        let outcome = session.start_inner(&mut player, cats.runtime());

        // Assert
        assert_eq!(belongings(&player), before, "{id}");
        assert!(outcome.is_err(), "{id}");
    }
}

#[test]
fn only_the_closed_scripts_would_give_a_piece_another_class() {
    // Arrange
    let cats = Catalogues::load();
    let class_of = |name: &str| {
        cats.items
            .definition(name)
            .map(|item| item.requirements.profession)
    };

    // Act
    let mut converters = Vec::new();
    for script in cats.ir.client_scripts.iter().chain(&cats.ir.server_scripts) {
        let mut source = None;
        for line in &script.instructions {
            let literal = line.arguments.iter().find_map(IrArgument::string);
            match line.host_name.as_str() {
                "CompString" => source = literal.and_then(class_of),
                "SetItemName" => {
                    let target = literal.and_then(class_of);
                    if source.is_some() && source != target {
                        converters.push(script.id.as_str());
                    }
                }
                _ => {}
            }
        }
    }
    converters.dedup();
    converters.sort_unstable();

    // Assert
    let mut closed = CONVERTERS.map(|(id, ..)| id);
    closed.sort_unstable();
    assert_eq!(converters, closed);
}

#[test]
fn the_npc_offers_no_conversion_and_says_so() {
    // Arrange
    let cats = Catalogues::load();
    let script = cats.ir.script(NPC_SCRIPT).expect("NPC script");
    let mut player = cats.player(Profession::Buddhist, "青冥宝剑");
    let before = belongings(&player);

    // Act
    let talk = talk(
        &cats,
        script,
        &mut player,
        &["活动规则详述", "装备转换规则介绍"],
    );

    // Assert
    assert_eq!(
        talk.labels,
        ["收费转职", "活动规则详述", "装备转换规则介绍", "转职介绍"]
    );
    assert_eq!(talk.texts.last().map(String::as_str), Some(NOTICE));
    assert_eq!(belongings(&player), before);
    assert!(!script
        .instructions
        .iter()
        .any(|line| line.normalized_target.contains("装备转换")));
}

#[test]
fn the_npc_still_explains_the_class_change() {
    for route in [
        &["活动规则详述", "转职介绍"][..],
        &["收费转职", "转职规则详细描述", "转职介绍"][..],
    ] {
        // Arrange
        let cats = Catalogues::load();
        let script = cats.ir.script(NPC_SCRIPT).expect("NPC script");
        let mut player = cats.player(Profession::Buddhist, "青冥宝剑");

        // Act
        let talk = talk(&cats, script, &mut player, route);

        // Assert
        assert!(talk.texts.iter().any(|text| text.contains("20万仙币")));
        assert!(!talk.texts.iter().any(|text| text == NOTICE));
    }
}

#[test]
fn a_class_change_leaves_every_piece_as_it_was() {
    let cats = Catalogues::load();
    for (script, answers, cost, result) in [
        (
            NPC_SCRIPT,
            ["收费转职", "转职成儒家", "我确定"],
            200_000,
            Profession::Scholar,
        ),
        (
            NPC_SCRIPT,
            ["收费转职", "转职成道家", "我确定"],
            200_000,
            Profession::Taoist,
        ),
        (
            r"talk\主角\转职丹.txt",
            ["我确定要进行转职", "转职为儒家", "-"],
            0,
            Profession::Scholar,
        ),
    ] {
        // Arrange
        let script = cats.ir.script(script).expect("class change script");
        let mut player = cats.player(Profession::Buddhist, "古锭刀");
        let before = player.clone();

        // Act
        talk(&cats, script, &mut player, &answers);

        // Assert
        assert_eq!(player.profession, result);
        assert_eq!(before.gold - player.gold, cost);
        assert_eq!(pieces(&player), pieces(&before));
    }
}
