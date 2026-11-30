use super::*;

fn fixture() -> Snapshot {
    Snapshot {
        sequence: 7,
        running_ms: 3_661_000,
        experience: -11,
        numen: 22,
        kills: 3,
        pickup_attempts: 1,
        gather_attempts: 2,
        mining_attempts: 4,
        skinning_attempts: 5,
        named_items: vec![
            NamedCount {
                name: "铁矿".into(),
                amount: 2,
            },
            NamedCount {
                name: "药草".into(),
                amount: 8,
            },
        ],
        named_kills: vec![NamedCount {
            name: "山贼".into(),
            amount: 3,
        }],
        named_uses: vec![NamedCount {
            name: "回春丹".into(),
            amount: 1,
        }],
        ..Default::default()
    }
}

#[test]
fn memo6_exact_source_order_signed_rates_and_named_quantities() {
    // Arrange
    let stats = fixture();
    // Act
    let view = project(&stats, true, false, "");
    // Assert: pickup1 and item2 must never be conflated.
    assert_eq!(
        view.lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>(),
        vec![
            "----------基本统计----------",
            "运行时间：1小时1分1秒",
            "获得经验：-11",
            "获得元神：22",
            "平均每小时获得经验：-10",
            "平均每小时获得元神：21",
            "杀怪数量：3",
            "拾取数量：1",
            "采集数量：2",
            "挖矿数量：4",
            "剥取数量：5",
            "----------物品统计----------",
            "铁矿：2个",
            "药草：8个",
            "----------杀怪统计----------",
            "山贼：3个",
            "----------使用物品----------",
            "回春丹：1个",
        ]
    );
    assert!(view.controls_enabled);
}

#[test]
fn zero_runtime_omits_averages_but_keeps_every_empty_group() {
    // Arrange
    let stats = Snapshot::default();
    // Act
    let view = project(&stats, false, false, "尚未同步");
    // Assert
    assert!(!view.lines.iter().any(|line| line.id.ends_with("hourly")));
    assert_eq!(view.lines.len(), 12);
    assert_eq!(
        view.lines.last().unwrap().text,
        "----------使用物品----------"
    );
    assert!(!view.controls_enabled);
    assert_eq!(view.feedback, "尚未同步");
}

#[test]
fn wide_signed_rates_do_not_overflow_or_round_toward_negative_infinity() {
    // Arrange
    let stats = Snapshot {
        running_ms: 1000,
        experience: i64::MAX,
        numen: i64::MIN,
        ..Default::default()
    };
    // Act
    let view = project(&stats, true, true, "");
    // Assert
    assert_eq!(
        view.lines[4].text,
        format!("平均每小时获得经验：{}", i128::from(i64::MAX) * 3600)
    );
    assert_eq!(
        view.lines[5].text,
        format!("平均每小时获得元神：{}", i128::from(i64::MIN) * 3600)
    );
    assert!(!view.controls_enabled);
}

#[test]
fn first_zero_sequence_snapshot_initializes_but_duplicates_and_stale_cannot_mutate() {
    // Arrange
    let mut current = Snapshot::default();
    let mut ready = false;
    assert!(apply_snapshot(
        &mut current,
        &mut ready,
        Snapshot::default()
    ));
    assert!(apply_snapshot(&mut current, &mut ready, fixture()));
    // Act
    let duplicate = apply_snapshot(
        &mut current,
        &mut ready,
        Snapshot {
            sequence: 7,
            kills: 999,
            ..Default::default()
        },
    );
    let stale = apply_snapshot(
        &mut current,
        &mut ready,
        Snapshot {
            sequence: 6,
            ..Default::default()
        },
    );
    // Assert
    assert!(!duplicate && !stale);
    assert_eq!(current, fixture());
}

#[test]
fn authoritative_clear_replaces_all_values_only_at_newer_sequence() {
    // Arrange
    let mut current = fixture();
    let mut ready = true;
    let cleared = Snapshot {
        sequence: 8,
        ..Default::default()
    };
    // Act
    let applied = apply_snapshot(&mut current, &mut ready, cleared.clone());
    // Assert
    assert!(applied);
    assert_eq!(current, cleared);
}

#[test]
fn ui_controls_emit_distinct_typed_intents_without_local_clear() {
    for action in [Action::Refresh, Action::Clear] {
        // Arrange
        let mut model = crate::UiModel::default();
        // Act
        let commands = crate::reduce(&mut model, crate::UiEvent::AssistantStatistics(action));
        // Assert
        assert_eq!(
            commands,
            vec![crate::ServerAction::AssistantStatistics(action)]
        );
    }
}
