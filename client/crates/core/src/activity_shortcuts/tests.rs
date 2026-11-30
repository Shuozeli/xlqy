use super::ActivityShortcut;
use crate::welfare::WelfareAction;

#[test]
fn every_shortcut_opens_a_distinct_ambassador_page() {
    // Arrange
    let shortcuts = ActivityShortcut::ALL;

    // Act
    let pages: Vec<_> = shortcuts.iter().map(|shortcut| shortcut.page()).collect();

    // Assert
    assert_eq!(
        pages,
        ["main", "daily", "welfare", "weekly", "tower", "calendar"]
    );
}

#[test]
fn a_shortcut_request_is_the_open_ambassador_wire_action() {
    // Arrange
    let shortcut = ActivityShortcut::Welfare;

    // Act
    let request = shortcut.request();

    // Assert
    assert_eq!(request, WelfareAction::OpenAmbassador("welfare".into()));
    assert_eq!(request.wire_value(), 6);
    assert_eq!(request.key(), "welfare");
    assert_eq!(request.tier(), 0);
}

#[test]
fn labels_hints_and_ids_are_present_for_every_shortcut() {
    // Arrange
    let shortcuts = ActivityShortcut::ALL;

    // Act
    let rows: Vec<_> = shortcuts
        .iter()
        .map(|shortcut| (shortcut.id(), shortcut.label(), shortcut.hint()))
        .collect();

    // Assert
    assert_eq!(
        rows,
        [
            ("activity", "活动", "活动大使：全部活动"),
            ("daily", "每日", "今日日常"),
            ("welfare", "福利", "活跃度与福利"),
            ("weekly", "周常", "本周周常"),
            ("dungeon", "副本", "进入通天塔"),
            ("calendar", "日历", "活动日历"),
        ]
    );
}
