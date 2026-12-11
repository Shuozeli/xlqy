//! Free guild creation through the 智者 / 聚义碑 NPC scripts
//! (user decision 2026-11-17).

use super::free_guild_creation::SAGE_FREE_TEXT;
use super::*;

struct Catalogues {
    ir: TaskIrCatalogue,
    objectives: crate::task_objectives::TaskObjectiveCatalogue,
    items: crate::items::ItemCatalogue,
    skills: crate::skills::SkillCatalogue,
    online: crate::world::SourceConnectionSnapshot,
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
            online: crate::world::SourceConnectionSnapshot::default(),
        }
    }

    fn runtime(&self) -> TaskRuntime<'_> {
        TaskRuntime {
            objectives: Some(&self.objectives),
            items: Some(&self.items),
            skills: Some(&self.skills),
            ir: Some(&self.ir),
            online_players: Some(&self.online),
            ..TaskRuntime::default()
        }
    }
}

struct FounderRun {
    player: PlayerState,
    effects: TaskMutationEffects,
    world_actions: Vec<TaskWorldAction>,
    texts: Vec<String>,
}

/// Talk to one founder NPC, accept every founding prompt and enter `name`.
fn found_through(cats: &Catalogues, npc: &str, mut player: PlayerState, name: &str) -> FounderRun {
    let script = cats
        .ir
        .script(&format!(r"talk\杭州城\{npc}.txt"))
        .expect("founder talk");
    let mut session = TaskDialogueSession::new(script, format!("source/founder/{npc}"), &player)
        .expect("founder session");
    let mut effects = TaskMutationEffects::default();
    let mut world_actions = Vec::new();
    let mut texts = Vec::new();
    let mut advance = session
        .start_inner(&mut player, cats.runtime())
        .expect("start founder");
    for _ in 0..32 {
        effects.merge(std::mem::take(&mut advance.effects));
        world_actions.append(&mut advance.world_actions);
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
            panic!("unexpected founder step: {:#?}", advance.message);
        };
        texts.push(text.clone());
        let (response, choice, input) = match kind {
            DialogueNodeKind::Choice | DialogueNodeKind::ChoiceTable => {
                let choice = choices
                    .iter()
                    .find(|choice| ["我想建立帮派", "接受"].contains(&choice.label.as_str()))
                    .unwrap_or_else(|| panic!("no founding answer in {choices:#?}"));
                (DialogueResponseKind::Choose, choice.id.clone(), "")
            }
            DialogueNodeKind::Input => (DialogueResponseKind::SubmitInput, String::new(), name),
            _ => (DialogueResponseKind::Continue, String::new(), ""),
        };
        advance = session
            .respond_inner(
                interaction_id,
                node_id,
                response,
                &choice,
                input,
                &mut player,
                cats.runtime(),
            )
            .expect("answer founder");
    }
    assert!(advance.complete, "founder session did not finish");
    FounderRun {
        player,
        effects,
        world_actions,
        texts,
    }
}

fn newcomer() -> PlayerState {
    PlayerState {
        name: "新人甲".into(),
        progress: xlqy3_shared::models::PlayerProgress {
            level: 1,
            ..Default::default()
        },
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 0,
            ..Default::default()
        },
        standing: xlqy3_shared::models::PlayerStanding {
            fame: 0,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

#[test]
fn sage_founds_a_guild_for_a_level_one_player_and_charges_nothing() {
    // Arrange
    let cats = Catalogues::load();
    let player = newcomer();
    let bag_before = format!("{:?}", player.inventory.bag);

    // Act
    let run = found_through(&cats, "智者", player, "青云会");

    // Assert
    assert_eq!(run.player.relations.guild_name, "青云会");
    assert_eq!(run.player.conn.guild_place, "帮主");
    assert_eq!(
        (
            run.player.wallet.gold,
            run.player.progress.level,
            run.player.standing.fame
        ),
        (0, 1, 0)
    );
    assert_eq!(format!("{:?}", run.player.inventory.bag), bag_before);
    assert!(run.texts.iter().any(|text| text == SAGE_FREE_TEXT));
    assert!(
        run.effects.system_messages.is_empty(),
        "{:?}",
        run.effects.system_messages
    );
    assert!(run.world_actions.iter().any(|action| matches!(
        action,
        TaskWorldAction::GuildCreate { name, master, level: 1 }
            if name == "青云会" && master == "新人甲"
    )));
    assert!(run.world_actions.iter().any(|action| matches!(
        action,
        TaskWorldAction::ActorEffect(effect) if effect.skill_id.starts_with("效果/烟花/")
    )));
}

#[test]
fn stele_founds_a_guild_without_the_token() {
    // Arrange
    let cats = Catalogues::load();

    // Act
    let run = found_through(&cats, "聚义碑", newcomer(), "聚义堂");

    // Assert
    assert_eq!(run.player.relations.guild_name, "聚义堂");
    assert_eq!(run.player.wallet.gold, 0);
    assert!(!run
        .texts
        .iter()
        .any(|text| text.contains("奉天令") && text.contains("需置")));
}

#[test]
fn script_creation_still_rejects_a_too_short_name() {
    // Arrange
    let cats = Catalogues::load();

    // Act
    let run = found_through(&cats, "智者", newcomer(), "青");

    // Assert
    assert!(run.player.relations.guild_name.is_empty());
    assert_eq!(run.effects.system_messages, ["帮派名称太短"]);
    assert!(!run
        .world_actions
        .iter()
        .any(|action| matches!(action, TaskWorldAction::GuildCreate { .. })));
}

#[test]
fn create_script_keeps_only_the_name_check_creation_and_firework() {
    // Arrange
    let cats = Catalogues::load();
    let script = cats.ir.script(r"task\杭州城\创建帮派.txt").unwrap();

    // Act
    let hosts: Vec<_> = script
        .instructions
        .iter()
        .filter(|instruction| instruction.op == "host_call")
        .map(|instruction| instruction.raw.as_str())
        .collect();

    // Assert
    assert_eq!(
        hosts,
        [
            "CheckGroupName($帮派,$temp)",
            "CreateGroup($帮派)",
            "AddFirework(8)"
        ]
    );
}
