use super::*;
use crate::item_catalogue::ScaledRestore;
use crate::ItemKind;

fn tooltip(life: i64, seconds: i64, restore: ScaledRestore) -> ItemTooltip {
    ItemTooltip {
        name: "金创药".into(),
        kind: ItemKind::Food,
        life,
        duration_seconds: seconds,
        food_restore: [restore, ScaledRestore::default(), ScaledRestore::default()],
        ..ItemTooltip::default()
    }
}

#[test]
fn scaled_potion_adds_the_effective_restore_line() {
    // Arrange: 金创药 for a 8616 life pool (4% → 344).
    let restore = ScaledRestore {
        flat: 60,
        pct_bp: 400,
        amount: 344,
    };
    // Act
    let lines = lines(&tooltip(60, 5, restore));
    // Assert
    assert_eq!(
        lines,
        vec![
            HintLine::new("每秒恢复生命 12", HintTone::White),
            HintLine::new("持续恢复时间 5秒", HintTone::White),
            HintLine::new("回复生命 max(60, 4%)", HintTone::Green),
            HintLine::new("当前约 344 点 / 5 秒", HintTone::Green),
        ]
    );
}

#[test]
fn flat_potion_keeps_only_the_source_lines() {
    // Arrange: 长白参王 is a cash item without a percentage.
    let restore = ScaledRestore {
        flat: 5_000,
        pct_bp: 0,
        amount: 5_000,
    };
    // Act
    let lines = lines(&tooltip(5_000, 1, restore));
    // Assert
    assert_eq!(
        lines,
        vec![
            HintLine::new("每秒恢复生命 5000", HintTone::White),
            HintLine::new("持续恢复时间 1秒", HintTone::White),
        ]
    );
}

#[test]
fn fractional_percentages_render_compactly() {
    // Arrange
    let cases = [(400, "4%"), (460, "4.6%"), (1_000, "10%"), (5, "0.05%")];
    for (basis_points, expected) in cases {
        // Act
        let text = percent(basis_points);
        // Assert
        assert_eq!(text, expected);
    }
}
