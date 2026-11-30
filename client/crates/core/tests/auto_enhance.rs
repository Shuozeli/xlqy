//! 自动强化: one normal server 强化 step at a time until the target star.

use xlqy_core::auto_enhance::{AutoEnhanceState, AutoEnhanceUiEvent, STEP_PAUSE_MS};
use xlqy_core::craft_start::ENHANCE_ACTION;
use xlqy_core::{CraftPhase, CraftResult, ItemInstance};

fn armor(star: i64) -> Vec<ItemInstance> {
    vec![ItemInstance {
        name: "暗龙冠".into(),
        enchant: star,
        equippable: true,
        ..Default::default()
    }]
}

fn result(reason: &str, gems: u32) -> CraftResult {
    CraftResult {
        phase: CraftPhase::Completed,
        ok: reason == "enhanced",
        action: ENHANCE_ACTION,
        reason: reason.into(),
        consumed: vec![format!("强化宝石×{gems}")],
        ..Default::default()
    }
}

fn started(star: i64, target: u8) -> AutoEnhanceState {
    let mut state = AutoEnhanceState {
        available: true,
        ..Default::default()
    };
    state.apply_ui(AutoEnhanceUiEvent::SetTarget(target), &armor(star), 0);
    state.apply_ui(AutoEnhanceUiEvent::Start, &armor(star), 0);
    state
}

#[test]
fn start_sends_one_step_and_waits_for_its_result() {
    // Arrange
    let mut state = started(0, 2);

    // Act
    let first = state.tick(0, &armor(0), 0, None);
    let while_waiting = state.tick(5_000, &armor(0), 0, None);

    // Assert: never a second request before the first result.
    assert!(first.step);
    assert!(!while_waiting.step);
}

#[test]
fn steps_repeat_until_the_target_star_and_report_a_summary() {
    // Arrange
    let mut state = started(0, 2);
    let mut steps = 0;
    let mut serial = 0;
    let mut star = 0;
    let mut now = 0;
    let mut lines = Vec::new();

    // Act: the server answers each step with success; the box item follows.
    for _ in 0..20 {
        let tick = state.tick(now, &armor(star), serial, Some(&result("enhanced", 1)));
        lines.extend(tick.lines);
        if tick.step {
            steps += 1;
            serial += 1;
            star += 1;
        }
        now += STEP_PAUSE_MS;
        if state.run.is_none() {
            break;
        }
    }

    // Assert
    assert_eq!(steps, 2);
    assert!(state.run.is_none());
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("共强化2次"), "{}", lines[0]);
    assert!(lines[0].contains("消耗强化宝石2颗"), "{}", lines[0]);
    assert!(lines[0].contains("+0 → +2"), "{}", lines[0]);
}

#[test]
fn a_failed_step_is_not_terminal() {
    // Arrange
    let mut state = started(3, 5);
    state.tick(0, &armor(3), 0, None);

    // Act
    let reply = state.tick(10, &armor(3), 1, Some(&result("enhancement-failed", 2)));
    let next = state.tick(10 + STEP_PAUSE_MS, &armor(2), 1, None);

    // Assert
    assert!(reply.lines.is_empty());
    assert!(next.step);
    let run = state.run.expect("still running");
    assert_eq!((run.attempts, run.successes, run.gems_used, run.star), (1, 0, 2, 2));
}

#[test]
fn a_refused_step_stops_without_counting_an_attempt() {
    // Arrange: e.g. 强化宝石数量不足 ends the script without a result.
    let mut state = started(1, 5);
    state.tick(0, &armor(1), 7, None);

    // Act
    let reply = state.tick(10, &armor(1), 8, Some(&result("enhancement-not-started", 0)));

    // Assert
    assert!(state.run.is_none());
    assert_eq!(reply.lines.len(), 1);
    assert!(reply.lines[0].contains("共强化0次"), "{}", reply.lines[0]);
}

#[test]
fn removing_the_item_from_the_box_stops_the_run() {
    // Arrange
    let mut state = started(0, 3);

    // Act
    let tick = state.tick(0, &[], 0, None);

    // Assert
    assert!(!tick.step);
    assert!(state.run.is_none());
    assert_eq!(tick.lines.len(), 1);
}

#[test]
fn stop_ends_the_run_with_a_summary() {
    // Arrange
    let mut state = started(0, 3);

    // Act
    let line = state.stop();

    // Assert
    assert!(state.run.is_none());
    assert!(line.expect("summary").contains("手动停止"));
}

#[test]
fn start_needs_the_ouyezi_prompt_and_one_equipment_below_the_target() {
    // Arrange
    let mut not_offered = AutoEnhanceState::default();
    let mut at_target = AutoEnhanceState {
        available: true,
        target_star: 2,
        ..Default::default()
    };

    // Act
    not_offered.apply_ui(AutoEnhanceUiEvent::Start, &armor(0), 0);
    at_target.apply_ui(AutoEnhanceUiEvent::Start, &armor(2), 0);

    // Assert
    assert!(not_offered.run.is_none());
    assert!(at_target.run.is_none());
}

#[test]
fn a_lost_reply_times_out() {
    // Arrange
    let mut state = started(0, 3);
    state.tick(0, &armor(0), 0, None);

    // Act
    let tick = state.tick(xlqy_core::auto_enhance::REPLY_TIMEOUT_MS, &armor(0), 0, None);

    // Assert
    assert!(state.run.is_none());
    assert_eq!(tick.lines.len(), 1);
}

#[test]
fn gems_are_counted_from_an_english_consumed_line_too() {
    // Arrange: the server translates 强化宝石×{} per recipient.
    let mut state = started(0, 1);
    state.tick(0, &armor(0), 0, None);
    let mut english = result("enhanced", 0);
    english.consumed = vec!["Enhance Gem x3".into(), "Enhance Luck Charm x1".into()];

    // Act
    let mut lines = state.tick(10, &armor(1), 1, Some(&english)).lines;
    lines.extend(state.tick(10 + STEP_PAUSE_MS, &armor(1), 1, Some(&english)).lines);

    // Assert
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("消耗强化宝石3颗"), "{}", lines[0]);
}

#[test]
fn the_enhance_script_result_after_the_pending_start_counts_as_the_reply() {
    // Arrange: OK answers with the Pending start (action 21), then the
    // `\task\活动\装备强化.txt` EnhanceItem result, which the server sends as a
    // script craft result (action u8::MAX), exactly as session.rs emits it.
    let mut state = started(0, 1);
    state.tick(0, &armor(0), 0, None);
    let pending = CraftResult {
        phase: CraftPhase::Pending,
        ok: true,
        action: ENHANCE_ACTION,
        ..Default::default()
    };
    state.tick(10, &armor(0), 1, Some(&pending));
    let mut script = result("enhanced", 1);
    script.action = u8::MAX;

    // Act
    let mut lines = state.tick(20, &armor(1), 2, Some(&script)).lines;
    lines.extend(state.tick(20 + STEP_PAUSE_MS, &armor(1), 2, Some(&script)).lines);

    // Assert
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("已达到目标"), "{}", lines[0]);
    assert!(lines[0].contains("共强化1次，成功1次"), "{}", lines[0]);
    assert!(lines[0].contains("+0 → +1"), "{}", lines[0]);
}

#[test]
fn an_unrelated_script_result_is_not_the_reply() {
    // Arrange: a script craft result of some other operation.
    let mut state = started(0, 1);
    state.tick(0, &armor(0), 0, None);
    let mut other = result("crafted", 0);
    other.action = u8::MAX;

    // Act
    state.tick(10, &armor(0), 1, Some(&other));

    // Assert: still waiting for the 强化 reply.
    assert!(state.run.as_ref().is_some_and(|run| run.awaiting_since_ms.is_some()));
}
