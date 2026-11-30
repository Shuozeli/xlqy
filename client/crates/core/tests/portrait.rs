//! 头像：角色窗换头像 (`<`/`>` 循环 0–50，State.cpp) + 用户资料窗显示好友头像。
mod common;
use common::sim;
use xlqy_core::Gender;

#[test]
fn character_shows_own_portrait() {
    let mut s = sim();
    s.dispatch("open:Character");
    let ch = s.view().character.unwrap();
    assert_eq!(ch.portrait, 3);
    assert_eq!(ch.gender, Gender::Male);
    assert_eq!(ch.gender.head_dir(), "男主角");
}

#[test]
fn next_prev_cycle_portrait_and_backend_writes_back() {
    let mut s = sim();
    s.dispatch("open:Character");
    s.dispatch("portrait:next"); // 3 → 4
    assert_eq!(s.verbs_sent(), vec!["portrait"]);
    let xlqy_core::ServerAction::Act { idx, .. } = &s.actions_sent()[0] else {
        panic!("portrait must emit an ordinary server action")
    };
    assert_eq!(*idx, 4);
    assert_eq!(s.view().character.unwrap().portrait, 4, "后端回写");

    s.dispatch("portrait:prev"); // 4 → 3
    assert_eq!(s.view().character.unwrap().portrait, 3);
}

#[test]
fn portrait_arrow_ignores_a_second_click_within_one_second() {
    // Arrange
    let mut s = sim();
    s.dispatch("open:Character");
    s.model.clock_ms = 5_000;
    s.dispatch("portrait:next"); // 3 → 4

    // Act: State.cpp:56-58 `Timer.Passed(1000)` per arrow.
    s.model.clock_ms = 5_999;
    s.dispatch("portrait:next");

    // Assert
    assert_eq!(s.view().character.unwrap().portrait, 4);
    assert_eq!(s.verbs_sent(), vec!["portrait"]);
}

#[test]
fn portrait_arrow_accepts_a_click_after_one_second() {
    // Arrange
    let mut s = sim();
    s.dispatch("open:Character");
    s.model.clock_ms = 5_000;
    s.dispatch("portrait:next"); // 3 → 4

    // Act
    s.model.clock_ms = 6_000;
    s.dispatch("portrait:next");

    // Assert
    assert_eq!(s.view().character.unwrap().portrait, 5);
}

#[test]
fn portrait_wraps_0_to_50() {
    let mut s = sim();
    s.dispatch("open:Character");
    s.dispatch("portrait:0");
    s.dispatch("portrait:prev"); // 0 → 50
    assert_eq!(s.view().character.unwrap().portrait, 50);
    s.dispatch("portrait:next"); // 50 → 0
    assert_eq!(s.view().character.unwrap().portrait, 0);
}

#[test]
fn userdata_shows_friend_portrait() {
    let mut s = sim();
    s.dispatch("open:好友");
    s.dispatch("friendrow:0");
    s.dispatch("seeuser");
    let u = s.view().user_data.unwrap();
    assert_eq!(u.portrait, 12, "好友选择的头像");
    assert_eq!(u.gender, Gender::Female);
    assert_eq!(u.gender.head_dir(), "女主角");
}
