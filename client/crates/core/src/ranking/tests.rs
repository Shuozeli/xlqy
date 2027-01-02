use super::*;

fn row(name: &str) -> RankingRow {
    RankingRow {
        cells: [name.into(), "男".into(), "释家".into(), "80".into()],
    }
}

#[test]
fn the_source_categories_without_the_wealth_page() {
    assert_eq!(
        RankingCategory::ALL.map(|c| c.title()),
        [
            "等级排行榜",
            "元神排行榜",
            "好感排行榜",
            "杀手排行榜",
            "帮派排行榜",
            "华中击杀榜",
            "装备收集榜",
        ]
    );
    assert_eq!(
        RankingCategory::Guild.columns(),
        ["名称", "等级", "人数", "帮主"]
    );
    assert_eq!(RankingCategory::Killer.columns()[3], "PK值");
    assert_eq!(RankingCategory::CentralChinaKills.columns()[3], "本周击杀");
    assert_eq!(RankingCategory::EquipCollection.columns()[3], "收集分");
    for value in 0..=u8::MAX {
        let expected = matches!(value, 0 | 1 | 3 | 4 | 5 | 7 | 8);
        assert_eq!(RankingCategory::from_source(value).is_some(), expected);
    }
}

#[test]
fn central_china_kills_and_equip_collection_cache_and_project_independently() {
    let mut state = RankingState::default();
    assert_eq!(
        state.select(RankingCategory::CentralChinaKills),
        Some(RankingCategory::CentralChinaKills)
    );
    state
        .receive(
            RankingCategory::CentralChinaKills,
            vec![RankingRow {
                cells: ["战神".into(), "男".into(), "释家".into(), "320 (精英40)".into()],
            }],
        )
        .unwrap();
    let kills_view = state.view();
    assert_eq!(kills_view.selected, RankingCategory::CentralChinaKills);
    assert_eq!(kills_view.columns[3], "本周击杀");
    assert_eq!(kills_view.rows[0].cells[0], "战神");

    assert_eq!(
        state.select(RankingCategory::EquipCollection),
        Some(RankingCategory::EquipCollection)
    );
    state
        .receive(
            RankingCategory::EquipCollection,
            vec![RankingRow {
                cells: ["移形换影".into(), "男".into(), "道家".into(), "760分 (4神/9件)".into()],
            }],
        )
        .unwrap();
    let equip_view = state.view();
    assert_eq!(equip_view.selected, RankingCategory::EquipCollection);
    assert_eq!(equip_view.columns[3], "收集分");
    assert_eq!(equip_view.rows[0].cells[0], "移形换影");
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
