//! 窗口状态机：开关 / 多窗 z 序 / 查询弹独立窗 / 热键=点击一致。
mod common;
use common::sim;
use xlqy_core::WindowId::*;

#[test]
fn toggle_opens_and_closes() {
    let mut s = sim();
    s.dispatch("toggle:Inventory");
    assert_eq!(s.view().windows_open, vec![Inventory]);
    assert!(s.view().inventory.is_some());
    s.dispatch("toggle:Inventory");
    assert!(s.view().windows_open.is_empty());
    assert!(s.view().inventory.is_none(), "关窗后子视图为 None");
}

#[test]
fn left_and_right_docks_coexist_while_same_side_replaces() {
    let mut s = sim();
    s.dispatch("open:Character");
    s.dispatch("open:Skill");
    s.dispatch("open:Inventory");
    assert_eq!(s.view().windows_open, vec![Character, Inventory]);
    s.dispatch("open:Task");
    assert_eq!(s.view().windows_open, vec![Inventory, Task]);
    s.dispatch("close:Task");
    assert_eq!(s.view().windows_open, vec![Inventory]);
}

#[test]
fn every_fixed_dock_member_replaces_its_same_side_peer() {
    let mut s = sim();
    for id in [Character, LifeSkill, Task, Trade, Storage, Shop] {
        s.dispatch(&format!("open:{id:?}"));
        assert_eq!(s.view().windows_open, vec![id]);
    }
    s.dispatch("open:Character");
    for id in [Inventory, Skill, TaskQuery, Nearby, Team, System, NpcSearch] {
        s.dispatch(&format!("open:{id:?}"));
        assert_eq!(s.view().windows_open, vec![Character, id]);
    }
}

#[test]
fn original_assistant_tool_window_does_not_replace_game_windows() {
    let mut s = sim();
    for id in [Character, Inventory, Friend, UserData, Guild] {
        s.dispatch(&format!("open:{id:?}"));
    }
    assert_eq!(
        s.view().windows_open,
        vec![Character, Inventory, Friend, UserData, Guild]
    );
    s.dispatch("open:Assistant");
    assert_eq!(
        s.view().windows_open,
        vec![Character, Inventory, Friend, UserData, Guild, Assistant]
    );
}

#[test]
fn query_button_opens_separate_window_locally() {
    let mut s = sim();
    s.dispatch("open:Task");
    s.dispatch("open:Inventory");
    s.dispatch("task:Query");
    assert!(s.view().windows_open.contains(&TaskQuery), "查询弹出独立窗");
    assert!(
        !s.view().windows_open.contains(&Inventory),
        "查询替换右侧面板"
    );
    assert!(
        s.view().windows_open.contains(&Task),
        "左侧任务面板保持打开"
    );
    assert!(s.view().task_query.is_some());
    assert!(
        s.actions_sent().is_empty(),
        "打开查询窗是本地行为，不发服务器"
    );
}

#[test]
fn opening_a_window_replaces_only_windows_at_the_same_source_origin() {
    // Arrange
    let mut model = xlqy_core::UiModel::default();
    xlqy_core::reduce(
        &mut model,
        xlqy_core::UiEvent::OpenWindow(xlqy_core::WindowId::Character),
    );
    xlqy_core::reduce(
        &mut model,
        xlqy_core::UiEvent::OpenWindow(xlqy_core::WindowId::Inventory),
    );

    // Act
    xlqy_core::reduce(
        &mut model,
        xlqy_core::UiEvent::OpenWindow(xlqy_core::WindowId::Task),
    );

    // Assert
    assert!(!model.is_open(xlqy_core::WindowId::Character));
    assert!(model.is_open(xlqy_core::WindowId::Inventory));
    assert!(model.is_open(xlqy_core::WindowId::Task));
    assert_eq!(
        xlqy_core::WindowId::Character.replacement_origin(),
        xlqy_core::WindowId::Task.replacement_origin()
    );
}

/// Which of 角色 and 技能 are open after one click on their common button.
fn after_common_button(open: &[xlqy_core::WindowId]) -> (bool, bool) {
    let mut model = xlqy_core::UiModel::default();
    for window in open {
        xlqy_core::reduce(&mut model, xlqy_core::UiEvent::ToggleWindow(*window));
    }
    xlqy_core::reduce(&mut model, xlqy_core::UiEvent::ToggleCharacterAndSkill);
    (model.is_open(Character), model.is_open(Skill))
}

#[test]
fn one_button_opens_character_and_skill_and_closes_them_together() {
    // Arrange
    let before: [&[xlqy_core::WindowId]; 4] = [&[], &[Character], &[Skill], &[Character, Skill]];

    // Act
    let after = before.map(after_common_button);

    // Assert
    assert_eq!(after, [(true, true), (true, true), (true, true), (false, false)]);
}
