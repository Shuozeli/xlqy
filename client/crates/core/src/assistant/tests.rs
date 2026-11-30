use crate::{Entity, EntityInteraction, WorldSnapshot};

use super::*;

fn enemy(id: &str, name: &str, x: i64, y: i64, hp: i64) -> Entity {
    Entity {
        id: id.into(),
        name: name.into(),
        kind: "enemy".into(),
        interaction: EntityInteraction::PassiveAttack,
        x,
        y,
        hp,
        ..Default::default()
    }
}

#[test]
fn source_distance_counts_vertical_distance_twice() {
    assert_eq!(source_distance(0, 0, &enemy("a", "甲", 3, 2, 1)), 5);
}

#[test]
fn nearest_target_is_live_attackable_and_filterable() {
    let entities = vec![
        enemy("dead", "花蝴蝶", 1, 0, 0),
        enemy("far", "花蝴蝶", 30, 0, 10),
        enemy("near", "花蝴蝶", 10, 0, 10),
        enemy("other", "蓝蝴蝶", 2, 0, 10),
    ];
    assert_eq!(
        nearest_attack_candidate(0, 0, &entities, &[]).unwrap().id,
        "other"
    );
    assert_eq!(
        nearest_attack_candidate(0, 0, &entities, &["花蝴蝶".into()])
            .unwrap()
            .id,
        "near"
    );
}

#[test]
fn attack_filter_uses_source_exact_name_matching() {
    let butterfly = enemy("flower", "花蝴蝶", 10, 0, 10);
    assert!(is_attack_candidate(&butterfly, &["花蝴蝶".into()]));
    assert!(!is_attack_candidate(&butterfly, &["花".into()]));
}

#[test]
fn target_is_sticky_and_a_dead_target_consumes_one_tick() {
    let mut model = AssistantModel::default();
    model.toggle_running();
    let mut world = WorldSnapshot::default();
    world.entities = vec![
        enemy("near", "花蝴蝶", 10, 0, 10),
        enemy("far", "花蝴蝶", 20, 0, 10),
    ];
    assert_eq!(
        assistant_tick(&mut model, &world),
        AssistantAction::Engage {
            id: "near".into(),
            x: 10,
            y: 0
        }
    );
    assert_eq!(assistant_tick(&mut model, &world), AssistantAction::None);
    world.entities[0].hp = 0;
    assert_eq!(assistant_tick(&mut model, &world), AssistantAction::None);
    assert_eq!(model.runtime.kills, 1);
    assert_eq!(model.runtime.target_id, None);
    assert_eq!(
        assistant_tick(&mut model, &world),
        AssistantAction::Engage {
            id: "far".into(),
            x: 20,
            y: 0
        }
    );
}

#[test]
fn stopping_clears_target_and_never_emits_an_action() {
    let mut model = AssistantModel::default();
    model.toggle_running();
    model.runtime.target_id = Some("enemy".into());
    model.runtime.target_name = Some("花蝴蝶".into());
    model.toggle_running();
    let mut world = WorldSnapshot::default();
    world.entities.push(enemy("enemy", "花蝴蝶", 1, 1, 10));
    assert_eq!(assistant_tick(&mut model, &world), AssistantAction::None);
    assert_eq!(model.runtime.target_id, None);
    assert_eq!(model.runtime.activity, AssistantActivity::Stopped);
}

#[test]
fn assistant_settings_are_local_and_projected() {
    let mut ui = crate::UiModel::default();
    ui.assistant.config.show_life = false;
    assert!(crate::reduce(&mut ui, crate::UiEvent::AssistantTab(AssistantTab::Skills),).is_empty());
    assert!(crate::reduce(
        &mut ui,
        crate::UiEvent::AssistantSetting(AssistantSetting::AutoAttack),
    )
    .is_empty());
    let view = project_assistant(&ui.assistant);
    assert!(!view.running);
    assert_eq!(view.selected_tab, AssistantTab::Skills);
    assert!(!view.auto_attack);

    // Act: Assistant.cpp CheckBox15 changes the form control, but only
    // ApplyToIniFile writes GpOption->m_DrawLifeNum.
    assert!(crate::reduce(
        &mut ui,
        crate::UiEvent::AssistantSetting(AssistantSetting::ShowLife),
    )
    .is_empty());

    // Assert
    assert!(project_assistant(&ui.assistant).show_life);
    assert!(!ui.assistant.config.show_life);
}

#[test]
fn source_learning_selection_is_projected_and_emits_one_typed_command() {
    // Arrange
    let mut ui = crate::UiModel::default();

    // Act
    let commands = crate::reduce(
        &mut ui,
        crate::UiEvent::AssistantLearning(basic::LearningDiscipline::Taoist),
    );

    // Assert
    assert_eq!(
        commands,
        vec![crate::ServerAction::AssistantLearning(
            basic::LearningDiscipline::Taoist
        )]
    );
    assert_eq!(
        project_assistant(&ui.assistant).learning_discipline,
        basic::LearningDiscipline::Taoist
    );
}

#[test]
fn source_exchange_selection_is_local_and_start_is_a_closed_typed_command() {
    // Arrange
    let mut ui = crate::UiModel::default();

    // Act: selecting the DFM combo does not contact the server.
    let selection = crate::reduce(
        &mut ui,
        crate::UiEvent::AssistantExchangeSelection(basic::ExchangeKind::DemonSoul),
    );
    let commands = crate::reduce(
        &mut ui,
        crate::UiEvent::AssistantExchange(basic::ExchangeCommand::Start(
            basic::ExchangeKind::DemonSoul,
        )),
    );

    // Assert
    assert!(selection.is_empty());
    assert_eq!(
        project_assistant(&ui.assistant).exchange_kind,
        basic::ExchangeKind::DemonSoul
    );
    assert_eq!(
        commands,
        vec![crate::ServerAction::AssistantExchange(
            basic::ExchangeCommand::Start(basic::ExchangeKind::DemonSoul)
        )]
    );
}

#[test]
fn assistant_shortcut_dispatches_without_opening_or_toggling_local_state() {
    for open in [false, true] {
        for local_running in [false, true] {
            // Arrange: obsolete local state must never decide server run state.
            let mut ui = crate::UiModel::default();
            if open {
                crate::reduce(
                    &mut ui,
                    crate::UiEvent::OpenWindow(crate::WindowId::Assistant),
                );
            }
            if local_running {
                ui.assistant.toggle_running();
            }
            // Act
            let commands = crate::reduce(&mut ui, crate::UiEvent::Autoplay);
            // Assert
            assert_eq!(
                commands,
                vec![crate::ServerAction::AssistantWindow(
                    window::WindowCommand::ToggleRun,
                )]
            );
            assert_eq!(ui.is_open(crate::WindowId::Assistant), open);
            assert_eq!(project_assistant(&ui.assistant).running, local_running);
        }
    }
}

#[test]
fn monster_life_numbers_are_shown_by_default() {
    // Arrange / Act
    let ui = crate::UiModel::default();

    // Assert
    assert!(ui.assistant.config.show_life);
}
