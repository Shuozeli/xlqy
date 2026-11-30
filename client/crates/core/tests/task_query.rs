//! 任务查询弹窗：列表 / 选行 / 自动寻找关窗+本地 typed navigation。
mod common;
use common::sim;
use xlqy_core::WindowId;

#[test]
fn query_lists_all_tasks_with_taken_flag() {
    let mut s = sim();
    s.dispatch("open:Task");
    s.dispatch("task:Query");

    let q = s.view().task_query.unwrap();
    assert_eq!(q.rows.len(), 3);
    assert_eq!(q.rows[0].npc, "刘香");
    assert_eq!(q.rows[0].task, "水草之患");
    assert_eq!(q.rows[0].level, 5);
    assert!(!q.rows[0].taken);
    assert!(q.rows[1].taken, "胡猎人的请求 已接");
}

#[test]
fn select_row_then_autofind_sends_action_and_closes() {
    let mut s = sim();
    s.dispatch("open:Task");
    s.dispatch("task:Query");
    s.dispatch("queryrow:2");
    assert!(s.view().task_query.unwrap().rows[2].selected, "第 3 行选中");
    s.clear_sent();

    s.dispatch("autofind");
    assert_eq!(s.verbs_sent(), vec!["navigate-task-npc"]);
    let xlqy_core::ServerAction::NavigateTaskNpc { query_index } = &s.actions_sent()[0] else {
        panic!("task query must emit typed local navigation")
    };
    assert_eq!(*query_index, 2);
    assert!(
        !s.view().windows_open.contains(&WindowId::TaskQuery),
        "自动寻找后关窗"
    );
}
