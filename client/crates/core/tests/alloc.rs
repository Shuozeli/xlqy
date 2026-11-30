//! 加点暂存/确定/取消 — asserted on the structured ViewState (never on text).
mod common;
use common::sim;

#[test]
fn staging_does_not_touch_server() {
    let mut s = sim();
    s.dispatch("open:Character");
    s.dispatch("alloc:力");
    s.dispatch("alloc:力");
    s.dispatch("alloc:体");

    let ch = s.view().character.expect("角色窗应打开");
    assert_eq!(ch.stats[0].value, 30, "力真值不变（未提交）");
    assert_eq!(ch.stats[0].pending, 2, "力暂存 +2");
    assert_eq!(ch.stats[2].pending, 1, "体暂存 +1");
    assert_eq!(ch.staged, 3);
    assert_eq!(ch.potential, 2, "剩余潜能 5-3=2");
    assert!(ch.confirm_visible, "有暂存 → 显示 确定/取消");
    assert!(s.actions_sent().is_empty(), "暂存期间不发服务器");
}

#[test]
fn cancel_clears_staging() {
    let mut s = sim();
    s.dispatch("open:Character");
    s.dispatch("alloc:力");
    s.dispatch("cancelalloc");

    let ch = s.view().character.unwrap();
    assert_eq!(ch.stats[0].pending, 0);
    assert_eq!(ch.staged, 0);
    assert!(!ch.confirm_visible);
    assert!(s.actions_sent().is_empty());
}

#[test]
fn confirm_flushes_and_backend_writes_back() {
    let mut s = sim();
    s.dispatch("open:Character");
    s.dispatch("alloc:力");
    s.dispatch("alloc:力");
    s.dispatch("alloc:魂");
    s.clear_sent();

    s.dispatch("confirmalloc");

    // one alloc action per staged stat
    assert_eq!(s.verbs_sent(), vec!["alloc", "alloc"], "力+魂 各一条");

    let ch = s.view().character.unwrap();
    assert_eq!(ch.stats[0].value, 32, "力 30→32 (后端回写)");
    assert_eq!(ch.stats[3].value, 11, "魂 10→11");
    assert_eq!(ch.stats[0].pending, 0, "暂存清空");
    assert_eq!(ch.staged, 0);
    assert_eq!(ch.potential, 2, "潜能 5-3=2 (后端扣)");
    assert!(!ch.confirm_visible);
}
