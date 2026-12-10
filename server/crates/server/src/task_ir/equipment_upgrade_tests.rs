//! 欧冶子 升级装备 dialogue (user decision 2026-11-16).
//!
//! Proc B 我要升级装备 no longer shows the 60/70/80 tier and class menus: it
//! runs `OpenEquipmentUpgrade()` and the session sends the one-step preview
//! (`crate::equipment_lines`, where every line × tier × class upgrade is
//! tested). The original tier scripts stay in the IR, unreachable from 欧冶子.

use super::*;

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

    /// Every (`CompString` source name, `SetItemName` target) pair of one
    /// selected upgrade script, in source order.
    fn upgrade_pairs(&self, script: &str) -> Vec<(String, String)> {
        let script = self
            .ir
            .script(&format!(r"task\活动\{script}.txt"))
            .expect("selected upgrade script");
        let mut pairs = Vec::new();
        let mut pending = None;
        for instruction in &script.instructions {
            match instruction.host_name.as_str() {
                "CompString" => {
                    pending = instruction.arguments[1].string().map(str::to_string);
                }
                "SetItemName" => {
                    let target = instruction.arguments[0].string().expect("literal name");
                    pairs.push((
                        pending.take().expect("CompString precedes SetItemName"),
                        target.to_string(),
                    ));
                }
                _ => {}
            }
        }
        pairs
    }
}

const TIERS: [&str; 3] = ["60", "70", "80"];
const CLASSES: [&str; 5] = ["凡", "法", "宝", "仙", "神"];

struct DialogueRun {
    player: PlayerState,
    effects: TaskMutationEffects,
    labels: Vec<String>,
}

/// Talk to 欧冶子 and answer the given choice labels in order.
fn talk_to_ouyezi(cats: &Catalogues, mut player: PlayerState, answers: &[&str]) -> DialogueRun {
    let script = cats
        .ir
        .script(r"talk\杭州城\欧冶子.txt")
        .expect("欧冶子 talk");
    let mut session =
        TaskDialogueSession::new(script, "entity/npc-spawn/华东/杭州城/436".into(), &player)
            .expect("欧冶子 session");
    let mut effects = TaskMutationEffects::default();
    let mut labels = Vec::new();
    let mut advance = session
        .start_inner(&mut player, cats.runtime())
        .expect("start 欧冶子");
    for _ in 0..16 {
        effects.merge(std::mem::take(&mut advance.effects));
        if advance.complete {
            break;
        }
        let Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind,
            choices,
            ..
        }) = advance.message.as_ref()
        else {
            panic!("unexpected 欧冶子 step: {:#?}", advance.message);
        };
        labels.extend(choices.iter().map(|choice| choice.label.clone()));
        let (response, choice) = match kind {
            DialogueNodeKind::Choice | DialogueNodeKind::ChoiceTable => {
                let choice = choices
                    .iter()
                    .find(|choice| answers.contains(&choice.label.as_str()))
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
                &mut player,
                cats.runtime(),
            )
            .expect("answer 欧冶子");
    }
    assert!(advance.complete, "欧冶子 session did not finish");
    DialogueRun {
        player,
        effects,
        labels,
    }
}

fn upgrade_player(cats: &Catalogues) -> PlayerState {
    let mut player = PlayerState::default();
    let mut item = cats.items.new_slot("霜冥刃", 1).expect("upgrade item");
    item.item_class = 4;
    player.inventory.craft[0] = Some(item);
    player.inventory.bag[0] = Some(cats.items.new_slot("完美升级宝石", 5).expect("gem"));
    player
}

#[test]
fn want_to_upgrade_opens_the_one_step_preview_without_mutation() {
    // Arrange
    let cats = Catalogues::load();
    let player = upgrade_player(&cats);
    let before = format!("{:?}", player.inventory);

    // Act
    let run = talk_to_ouyezi(&cats, player, &["升级装备", "我要升级装备"]);

    // Assert
    assert!(run.effects.equipment_upgrade_opened);
    assert!(!run.effects.inventory_changed);
    assert!(run.effects.system_messages.is_empty());
    assert_eq!(format!("{:?}", run.player.inventory), before);
    assert!(
        !run.labels
            .iter()
            .any(|label| label.contains("级装备升级至")),
        "the tier menu is gone: {:?}",
        run.labels
    );
}

#[test]
fn gem_explanation_still_answers_without_opening_the_window() {
    // Arrange
    let cats = Catalogues::load();
    let player = upgrade_player(&cats);

    // Act
    let run = talk_to_ouyezi(
        &cats,
        player,
        &["升级装备", "我想详细了解一下升级宝石和升级装备"],
    );

    // Assert
    assert!(!run.effects.equipment_upgrade_opened);
}

#[test]
fn ouyezi_no_longer_hands_off_to_any_tier_script() {
    // Arrange
    let cats = Catalogues::load();
    let script = cats.ir.script(r"talk\杭州城\欧冶子.txt").unwrap();

    // Act
    let handoffs: Vec<_> = script
        .instructions
        .iter()
        .filter(|instruction| instruction.op == "script_handoff")
        .map(|instruction| instruction.raw.clone())
        .collect();
    let opens = script
        .instructions
        .iter()
        .filter(|instruction| instruction.host_name == "OpenEquipmentUpgrade")
        .count();

    // Assert
    assert!(handoffs.is_empty(), "{handoffs:?}");
    assert_eq!(opens, 1);
    // 强化装备 (Proc A) keeps its client EnhanceItem, renamed to the prompt
    // host (see ouyezi_enhance).
    assert!(script
        .instructions
        .iter()
        .any(|instruction| instruction.host_name == super::ouyezi_enhance::PROMPT_HOST));
}

#[test]
fn original_tier_scripts_stay_in_the_ir_and_name_known_items() {
    // Arrange
    let cats = Catalogues::load();

    // Act
    let unknown: Vec<String> = TIERS
        .iter()
        .flat_map(|level| CLASSES.iter().map(move |class| format!("{level}级{class}")))
        .flat_map(|script| {
            cats.upgrade_pairs(&script)
                .into_iter()
                .flat_map(|(from, to)| [from, to])
                .map(move |name| (script.clone(), name))
        })
        .filter(|(_, name)| cats.items.definition(name).is_none())
        .map(|(script, name)| format!("{script}:{name}"))
        .collect();

    // Assert
    assert!(
        unknown.is_empty(),
        "upgrade scripts name unknown items: {unknown:?}"
    );
    assert!(
        cats.ir.script(r"task\活动\50级神.txt").is_none(),
        "no synthesized tiers"
    );
}
