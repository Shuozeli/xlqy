use super::*;
use crate::{MapNpcBehavior, MapNpcPlacement, QueryRow, ServerAction, WorldSnapshot};
use std::collections::BTreeMap;

fn placement(name: &str, x: i32, behavior: MapNpcBehavior) -> MapNpcPlacement {
    MapNpcPlacement {
        name: name.into(),
        x,
        y: 640,
        behavior,
    }
}
fn loaded() -> TaskPageModel {
    let mut model = TaskPageModel::default();
    observe_map(
        &mut model,
        "杭州城",
        "杭州城",
        &[
            placement("刘香", 128, MapNpcBehavior::Friendly),
            placement("山鸡", 256, MapNpcBehavior::PassiveEnemy),
            placement("山贼", 384, MapNpcBehavior::ActiveEnemy),
            placement("刘香", 999, MapNpcBehavior::Friendly),
        ],
        true,
    );
    model
}
fn choose(model: &mut TaskPageModel, name: &str) {
    update_tasks(
        model,
        TaskPageEvent::Select {
            map: "杭州城".into(),
            name: name.into(),
        },
    );
}
fn navigate(name: &str) -> TaskPageEvent {
    TaskPageEvent::Navigate {
        map: "杭州城".into(),
        name: name.into(),
    }
}

#[test]
fn source_npc_list_keeps_monsters_and_first_exact_name_without_autoselection() {
    // Arrange / Act
    let model = loaded();
    // Assert
    let list = model.listed.unwrap();
    assert_eq!(
        list.rows
            .iter()
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>(),
        ["刘香", "山鸡", "山贼"]
    );
    assert_eq!(list.rows[0].x, 128);
    assert_eq!(model.selected, None);
}
#[test]
fn selected_enemy_uses_normal_navigation_not_attack_or_task_command() {
    // Arrange
    let mut model = loaded();
    choose(&mut model, "山鸡");
    // Act
    let actions = update_tasks(&mut model, navigate("山鸡"));
    // Assert
    assert!(
        matches!(actions.as_slice(),[ServerAction::NavigateNpc{name,x:256,y:640}] if name=="山鸡")
    );
}
#[test]
fn refresh_replaces_cached_map_and_clears_selection() {
    // Arrange
    let mut model = loaded();
    choose(&mut model, "刘香");
    observe_map(
        &mut model,
        "江陵府",
        "江陵府",
        &[placement("东施", 888, MapNpcBehavior::Friendly)],
        true,
    );
    assert_eq!(model.listed.as_ref().unwrap().map, "杭州城");
    // Act
    update_tasks(&mut model, TaskPageEvent::Refresh);
    // Assert
    assert_eq!(model.listed.as_ref().unwrap().map, "江陵府");
    assert_eq!(model.selected, None);
    assert_eq!(model.list_revision, 2);
}
#[test]
fn cached_name_resolves_current_map_not_old_coordinates() {
    // Arrange
    let mut model = loaded();
    choose(&mut model, "刘香");
    observe_map(
        &mut model,
        "江陵府",
        "江陵府",
        &[placement("刘香", 888, MapNpcBehavior::Friendly)],
        true,
    );
    // Act
    let actions = update_tasks(&mut model, navigate("刘香"));
    // Assert
    assert!(matches!(
        actions.as_slice(),
        [ServerAction::NavigateNpc { x: 888, .. }]
    ));
}
#[test]
fn missing_current_name_does_not_reuse_previous_search_destination() {
    // Arrange
    let mut model = loaded();
    choose(&mut model, "刘香");
    observe_map(&mut model, "江陵府", "江陵府", &[], true);
    // Act
    let actions = update_tasks(&mut model, navigate("刘香"));
    // Assert
    assert!(actions.is_empty());
    assert!(model.feedback.contains("当前地图没有"));
}
#[test]
fn delayed_previous_map_response_cannot_navigate() {
    // Arrange
    let mut model = loaded();
    choose(&mut model, "刘香");
    observe_map(&mut model, "江陵府", "杭州城", &[], true);
    // Act
    let actions = update_tasks(&mut model, navigate("刘香"));
    // Assert
    assert!(actions.is_empty());
    assert!(model.available.is_none());
}
#[test]
fn unselected_or_stale_intent_cannot_navigate() {
    for name in ["刘香", "不存在"] {
        // Arrange
        let mut model = loaded();
        // Act
        let actions = update_tasks(&mut model, navigate(name));
        // Assert
        assert!(actions.is_empty());
    }
}
#[test]
fn invalid_coordinates_fail_closed() {
    // Arrange
    let mut model = TaskPageModel::default();
    observe_map(
        &mut model,
        "杭州城",
        "杭州城",
        &[placement("坏点", -1, MapNpcBehavior::Friendly)],
        true,
    );
    choose(&mut model, "坏点");
    // Act
    let actions = update_tasks(&mut model, navigate("坏点"));
    // Assert
    assert!(actions.is_empty());
}
#[test]
fn task_table_preserves_source_order_and_repeated_completion_count() {
    // Arrange
    let world = WorldSnapshot {
        task_query: vec![
            QueryRow {
                task: "高阶循环".into(),
                level: 200,
                npc: "甲".into(),
                taken: false,
                ..Default::default()
            },
            QueryRow {
                task: "新手任务".into(),
                level: 1,
                npc: "乙".into(),
                taken: true,
                ..Default::default()
            },
        ],
        task_completion_counts: Some(BTreeMap::from([("高阶循环".into(), 7)])),
        ..Default::default()
    };
    // Act
    let view = project_tasks(&TaskPageModel::default(), &world);
    // Assert
    assert_eq!(
        view.rows
            .iter()
            .map(|r| (r.name.as_str(), r.completed))
            .collect::<Vec<_>>(),
        [("高阶循环", Some(7)), ("新手任务", Some(0))]
    );
}
#[test]
fn absent_task_snapshot_is_not_reported_as_zero_completions() {
    // Arrange
    let world = WorldSnapshot {
        task_query: vec![QueryRow::default()],
        ..Default::default()
    };
    // Act
    let view = project_tasks(&TaskPageModel::default(), &world);
    // Assert
    assert_eq!(view.rows[0].completed, None);
}

#[test]
fn same_character_world_baseline_keeps_typed_counters() {
    // Arrange
    let previous = WorldSnapshot {
        char: crate::CharSnap {
            name: "甲".into(),
            ..Default::default()
        },
        task_completion_counts: Some(BTreeMap::from([("循环".into(), 4)])),
        ..Default::default()
    };
    let mut next = WorldSnapshot {
        char: previous.char.clone(),
        ..Default::default()
    };
    // Act
    retain_completion_counts(&previous, &mut next);
    // Assert
    assert_eq!(next.task_completion_counts, previous.task_completion_counts);
}

#[test]
fn character_change_does_not_inherit_another_characters_completion_counts() {
    // Arrange
    let previous = WorldSnapshot {
        char: crate::CharSnap {
            name: "甲".into(),
            ..Default::default()
        },
        task_completion_counts: Some(BTreeMap::new()),
        ..Default::default()
    };
    let mut next = WorldSnapshot {
        char: crate::CharSnap {
            name: "乙".into(),
            ..Default::default()
        },
        ..Default::default()
    };
    // Act
    retain_completion_counts(&previous, &mut next);
    // Assert
    assert_eq!(next.task_completion_counts, None);
}
#[test]
fn afk_status_is_kept_for_the_activity_hub() {
    // Arrange
    let mut model = TaskPageModel::default();
    let status = crate::afk::AfkStatus {
        cycle_done_today: 4,
        cycle_max: 10,
        ..Default::default()
    };
    // Act
    let actions = update_tasks(&mut model, TaskPageEvent::AfkStatus(Box::new(status.clone())));
    // Assert
    assert!(actions.is_empty());
    assert_eq!(model.afk, Some(status));
}
#[test]
fn opening_the_task_page_sends_nothing() {
    // Arrange
    let mut model = crate::UiModel::default();
    // Act
    let actions = crate::reduce(
        &mut model,
        crate::UiEvent::AssistantTab(crate::AssistantTab::Tasks),
    );
    // Assert
    assert!(actions.is_empty());
}
