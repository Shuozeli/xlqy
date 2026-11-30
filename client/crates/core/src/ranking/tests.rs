use super::*;

fn row(name: &str) -> RankingRow {
    RankingRow {
        cells: [name.into(), "男".into(), "释家".into(), "80".into()],
    }
}

#[test]
fn source_categories_and_guild_columns_are_not_invented() {
    assert_eq!(
        RankingCategory::ALL.map(|c| c.title()),
        [
            "等级排行榜",
            "元神排行榜",
            "财富排行榜",
            "好感排行榜",
            "杀手排行榜",
            "帮派排行榜"
        ]
    );
    assert_eq!(
        RankingCategory::Guild.columns(),
        ["名称", "等级", "人数", "帮主"]
    );
    assert_eq!(RankingCategory::Killer.columns()[3], "PK值");
    for value in 0..=u8::MAX {
        assert_eq!(RankingCategory::from_source(value).is_some(), value < 6);
    }
}

#[test]
fn empty_cache_requests_once_while_pending() {
    // Arrange
    let mut state = RankingState::default();
    assert_eq!(
        state.select(RankingCategory::Level),
        Some(RankingCategory::Level)
    );
    // Act
    let repeated = state.select(RankingCategory::Level);
    // Assert
    assert_eq!(repeated, None);
    assert!(state.view().loading);
}

#[test]
fn received_nonempty_source_list_is_reused() {
    // Arrange
    let mut state = RankingState::default();
    state
        .receive(RankingCategory::Level, vec![row("仙甲")])
        .unwrap();
    // Act
    let request = state.select(RankingCategory::Level);
    // Assert
    assert_eq!(request, None);
    assert_eq!(state.view().rows, vec![row("仙甲")]);
}

#[test]
fn empty_reply_and_failure_allow_future_request() {
    for empty_reply in [true, false] {
        // Arrange
        let mut state = RankingState::default();
        state.select(RankingCategory::Guild);
        if empty_reply {
            state.receive(RankingCategory::Guild, vec![]).unwrap();
        } else {
            state.failed(RankingCategory::Guild);
        }
        // Act
        let request = state.select(RankingCategory::Guild);
        // Assert
        assert_eq!(request, Some(RankingCategory::Guild));
    }
}

#[test]
fn delayed_level_reply_does_not_overwrite_visible_guild_rows() {
    // Arrange
    let mut state = RankingState::default();
    state.select(RankingCategory::Level);
    state.select(RankingCategory::Guild);
    state
        .receive(RankingCategory::Guild, vec![row("帮派甲")])
        .unwrap();
    // Act
    state
        .receive(RankingCategory::Level, vec![row("玩家甲")])
        .unwrap();
    // Assert
    assert_eq!(state.view().selected, RankingCategory::Guild);
    assert_eq!(state.view().rows[0].cells[0], "帮派甲");
}

#[test]
fn invalid_reply_preserves_cache_and_pending_state() {
    for rows in [vec![row("")], vec![row("过多"); 11]] {
        // Arrange
        let mut state = RankingState::default();
        state.select(RankingCategory::Level);
        let before = state.clone();
        // Act
        let result = state.receive(RankingCategory::Level, rows);
        // Assert
        assert!(result.is_err());
        assert_eq!(state, before);
    }
}

#[test]
fn row_selection_uses_column_zero_and_rejects_invalid_row() {
    // Arrange
    let mut state = RankingState::default();
    state.select(RankingCategory::Guild);
    state
        .receive(
            RankingCategory::Guild,
            vec![RankingRow {
                cells: ["帮派甲".into(), "3".into(), "9".into(), "帮主乙".into()],
            }],
        )
        .unwrap();
    // Act
    let name = state.select_row(0);
    // Assert
    assert_eq!(name.as_deref(), Some("帮派甲"));
    assert_eq!(state.selected_row, Some(0));
    assert_eq!(state.select_row(10), None);
    assert_eq!(state.selected_row, Some(0));
}
