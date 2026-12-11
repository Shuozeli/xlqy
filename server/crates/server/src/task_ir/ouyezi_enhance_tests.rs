//! 欧冶子 强化装备 asks before it enhances (GameClient Function.cpp:1008
//! GmFuncEnhanceItem → Combined.cpp:1299 KmCombined::EnhanceItem): the client
//! `EnhanceItem()` becomes `PromptEnhanceItem`, which spends nothing, and the
//! OK script `\Talk\主角\强化.txt` runs `\task\活动\装备强化.txt`, which
//! performs the enhancement. Owner decisions 2026-11-23: the 3 s 读条
//! (`Sleep(75)`) is removed, and 强化装备 goes straight to the prompt without
//! 欧冶子's filler lines.

use super::*;

struct Catalogues {
    ir: TaskIrCatalogue,
    objectives: crate::task_objectives::TaskObjectiveCatalogue,
    items: crate::items::ItemCatalogue,
    crafting: crate::crafting::CraftingCatalogue,
    skills: crate::skills::SkillCatalogue,
}

impl Catalogues {
    fn load() -> Self {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let items = crate::items::ItemCatalogue::load(&data).expect("items");
        Self {
            ir: TaskIrCatalogue::load(&data).expect("task IR"),
            objectives: crate::task_objectives::TaskObjectiveCatalogue::load(&data)
                .expect("objectives"),
            crafting: crate::crafting::CraftingCatalogue::load(&data, &items).expect("crafting"),
            items,
            skills: crate::skills::SkillCatalogue::load(&data),
        }
    }

    fn runtime(&self) -> TaskRuntime<'_> {
        TaskRuntime {
            objectives: Some(&self.objectives),
            items: Some(&self.items),
            crafting: Some(&self.crafting),
            skills: Some(&self.skills),
            ir: Some(&self.ir),
            ..TaskRuntime::default()
        }
    }

    fn enhance_player(&self) -> PlayerState {
        let mut player = PlayerState {
            name: "强化确认测试者".into(),
            wallet: xlqy3_shared::models::PlayerWallet {
                gold: 100_000,
                ..Default::default()
            },
            progress: xlqy3_shared::models::PlayerProgress {
                numen: 10_000,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut equipment = self.items.new_slot("暗龙冠", 1).expect("equipment");
        equipment.item_class = 1;
        player.inventory.craft[0] = Some(equipment);
        player.inventory.bag[0] = Some(self.items.new_slot("强化宝石", 5).expect("gem"));
        player.inventory.bag[1] = Some(self.items.new_slot("强化幸运符", 1).expect("luck charm"));
        player
    }
}

/// Talk to 欧冶子 and pick 强化装备.
fn ask_to_enhance(cats: &Catalogues, player: PlayerState) -> (PlayerState, TaskMutationEffects) {
    let (player, effects, _) = ask_to_enhance_counting(cats, player);
    (player, effects)
}

/// The same, also returning every node the player had to answer.
fn ask_to_enhance_counting(
    cats: &Catalogues,
    mut player: PlayerState,
) -> (
    PlayerState,
    TaskMutationEffects,
    Vec<(DialogueNodeKind, Vec<String>)>,
) {
    let answers = ["强化装备"];
    let mut steps = Vec::new();
    let script = cats
        .ir
        .script(r"talk\杭州城\欧冶子.txt")
        .expect("欧冶子 talk");
    let mut session =
        TaskDialogueSession::new(script, "entity/npc-spawn/华东/杭州城/436".into(), &player)
            .expect("欧冶子 session");
    let mut effects = TaskMutationEffects::default();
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
        steps.push((
            *kind,
            choices.iter().map(|choice| choice.label.clone()).collect(),
        ));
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
    (player, effects, steps)
}

#[test]
fn enhance_is_the_first_choice_and_one_answer_reaches_the_prompt() {
    // Arrange
    let cats = Catalogues::load();
    let player = cats.enhance_player();

    // Act
    let (_, effects, steps) = ask_to_enhance_counting(&cats, player);

    // Assert: no 欧冶子 filler Talk and no second 说明/强化 Select.
    assert_eq!(steps.len(), 1, "{steps:#?}");
    assert_eq!(steps[0].0, DialogueNodeKind::Choice);
    assert_eq!(steps[0].1.first().map(String::as_str), Some("强化装备"));
    assert!(effects.enhance_prompt.is_some());
}

#[test]
fn only_the_ouyezi_client_call_becomes_the_prompt() {
    // Arrange
    let cats = Catalogues::load();

    // Act
    let client_enhance: Vec<_> = cats
        .ir
        .client_scripts
        .iter()
        .flat_map(|script| script.instructions.iter().map(move |i| (&script.id, i)))
        .filter(|(_, instruction)| {
            matches!(
                instruction.host_name.as_str(),
                "EnhanceItem" | ouyezi_enhance::PROMPT_HOST
            )
        })
        .map(|(id, instruction)| (id.clone(), instruction.host_name.clone()))
        .collect();
    let server_task = cats
        .ir
        .script(r"task\活动\装备强化.txt")
        .expect("server enhancement task");

    // Assert
    assert_eq!(
        client_enhance,
        [(
            r"talk\杭州城\欧冶子.txt".to_string(),
            ouyezi_enhance::PROMPT_HOST.to_string()
        )]
    );
    assert!(server_task
        .instructions
        .iter()
        .any(|instruction| instruction.host_name == "EnhanceItem"));
}

#[test]
fn choosing_to_enhance_asks_with_the_step_cost_and_spends_nothing() {
    // Arrange
    let cats = Catalogues::load();
    let player = cats.enhance_player();
    let before = (
        format!("{:?}", player.inventory),
        player.wallet.gold,
        player.progress.numen,
    );
    let expected = cats
        .crafting
        .enhance_source_equipment_prompt(&player, &cats.items)
        .expect("prompt")
        .expect("craft item");

    // Act
    let (player, effects) = ask_to_enhance(&cats, player);

    // Assert
    let sentence = effects.enhance_prompt.expect("enhance confirmation");
    assert_eq!(sentence, expected.sentence());
    assert!(
        sentence.starts_with("第1步强化需要消耗：强化宝石"),
        "{sentence}"
    );
    assert!(sentence.ends_with("确定开始强化吗？"), "{sentence}");
    assert!(effects.craft_results.is_empty());
    assert!(!effects.inventory_changed && !effects.gold_changed);
    assert!(effects.system_messages.is_empty());
    assert_eq!(
        (
            format!("{:?}", player.inventory),
            player.wallet.gold,
            player.progress.numen
        ),
        before
    );
}

#[test]
fn an_empty_life_skill_box_only_opens_the_window() {
    // Arrange
    let cats = Catalogues::load();
    let mut player = cats.enhance_player();
    player.inventory.craft[0] = None;

    // Act
    let (_, effects) = ask_to_enhance(&cats, player);

    // Assert: EnhanceItem returns before ShowMessage without a craft item.
    assert_eq!(effects.enhance_prompt.as_deref(), Some(""));
}

#[test]
fn prompt_sentence_matches_the_original_wording() {
    // Arrange
    let prompt = crate::crafting::SourceEnhancementPrompt {
        step: 3,
        gem_quantity: 2,
        gold: 12_000,
        numen: 600,
        success_percent: 70,
        failure_regress: 1,
    };

    // Act
    let sentence = prompt.sentence();

    // Assert
    assert_eq!(
        sentence,
        "第3步强化需要消耗：强化宝石2颗；金钱12000两；元神600个；成功概率70％，若失败倒退1步；确定开始强化吗？"
    );
}

#[test]
fn ok_script_enhances_at_once_at_the_prompted_cost() {
    // Arrange
    let cats = Catalogues::load();
    let mut player = cats.enhance_player();
    let prompt = cats
        .crafting
        .enhance_source_equipment_prompt(&player, &cats.items)
        .expect("prompt")
        .expect("craft item");
    let (gold_before, numen_before) = (player.wallet.gold, player.progress.numen);
    let script = cats
        .ir
        .script(ouyezi_enhance::CONFIRM_SCRIPT)
        .expect("confirm script");
    let mut session = TaskDialogueSession::new_detached_script(
        script,
        crate::crafting::ENHANCE_INTERACTION.into(),
        &player,
    )
    .expect("detached confirm script");

    // Act: no Sleep(75) 读条 any more.
    let resumed = session
        .start_inner(&mut player, cats.runtime())
        .expect("start confirm script");

    // Assert
    assert!(session.source_sleep_deadline().is_none());
    assert!(resumed.complete);
    assert_eq!(resumed.effects.craft_results.len(), 1);
    assert_eq!(resumed.effects.craft_results[0].reason, "enhanced");
    assert_eq!(resumed.effects.system_messages[0], "恭喜你，强化成功！");
    assert_eq!(player.inventory.craft[0].as_ref().unwrap().enchant, 1);
    assert_eq!(gold_before - player.wallet.gold, prompt.gold);
    assert_eq!(numen_before - player.progress.numen, prompt.numen);
    assert_eq!(
        player.inventory.bag[0].as_ref().map(|gem| gem.quantity),
        Some(5 - prompt.gem_quantity)
    );
}

#[test]
fn ok_script_with_two_items_reports_the_source_gate_without_enhancing() {
    // Arrange
    let cats = Catalogues::load();
    let mut player = cats.enhance_player();
    player.inventory.craft[1] = Some(cats.items.new_slot("玄铁剑", 1).expect("second item"));
    let before = (
        format!("{:?}", player.inventory),
        player.wallet.gold,
        player.progress.numen,
    );
    let script = cats
        .ir
        .script(ouyezi_enhance::CONFIRM_SCRIPT)
        .expect("confirm script");
    let mut session = TaskDialogueSession::new_detached_script(
        script,
        crate::crafting::ENHANCE_INTERACTION.into(),
        &player,
    )
    .expect("detached confirm script");

    // Act
    let resumed = session
        .start_inner(&mut player, cats.runtime())
        .expect("start confirm script");

    // Assert
    assert!(resumed.complete);
    assert!(resumed.effects.craft_results.is_empty());
    assert_eq!(resumed.effects.system_messages, ["一次只能强化一件物品"]);
    assert_eq!(
        (
            format!("{:?}", player.inventory),
            player.wallet.gold,
            player.progress.numen
        ),
        before
    );
}
