use super::*;

fn item(name: &str, tier: u8) -> EquipmentUpgradeItem {
    EquipmentUpgradeItem {
        template_id: format!("item/{name}"),
        name: name.into(),
        line_id: "weapon/释/男/main".into(),
        tier,
        item_class: 3,
    }
}

fn upgradable() -> EquipmentUpgradePreview {
    EquipmentUpgradePreview {
        reject: EquipmentUpgradeReject::None,
        message: String::new(),
        current: Some(item("霜冥刃", 60)),
        target: Some(item("古锭刀", 70)),
        gem: "完美升级宝石".into(),
        gem_count: 5,
        gem_available: 7,
        stats: vec![EquipmentUpgradeStatChange {
            stat: EquipmentUpgradeStat::PhysicalAttack,
            before: 118,
            after: 294,
        }],
        gold_cost: 1_200,
        gold_available: 5_000,
        numen_cost: 30,
        numen_available: 100,
        mode: EquipmentUpgradeMode::Upgrade,
        ..EquipmentUpgradePreview::default()
    }
}

fn open_state() -> EquipmentUpgradeState {
    let mut state = EquipmentUpgradeState::default();
    state.receive(EquipmentUpgradeReply::Preview(upgradable()));
    state
}

fn result(ok: bool, reject: EquipmentUpgradeReject, message: &str) -> EquipmentUpgradeReply {
    EquipmentUpgradeReply::Result(EquipmentUpgradeResult {
        ok,
        reject,
        message: message.into(),
        item: ok.then(|| item("古锭刀", 70)),
        gem: "完美升级宝石".into(),
        gem_count: 5,
        gold_spent: if ok { 1_200 } else { 0 },
        numen_spent: if ok { 30 } else { 0 },
        mode: EquipmentUpgradeMode::Upgrade,
    })
}

#[test]
fn a_preview_opens_the_window_with_an_enabled_confirm() {
    // Arrange
    let mut state = EquipmentUpgradeState::default();

    // Act
    let changed = state.receive(EquipmentUpgradeReply::Preview(upgradable()));

    // Assert
    let view = view(&state).expect("open window");
    assert!(changed);
    assert_eq!(view.current_name, "霜冥刃（60级仙器）");
    assert_eq!(view.target_name, "古锭刀（70级仙器）");
    assert_eq!(
        view.cost_lines,
        [
            "升级宝石：完美升级宝石×5（现有7个）",
            "金钱：1200（现有5000）",
            "元神：30（现有100）",
        ]
    );
    assert_eq!(
        view.rows,
        vec![EquipmentUpgradeStatRow {
            label: "物攻",
            before: 118,
            after: 294
        }]
    );
    assert!(view.confirm_enabled);
    assert_eq!(view.target_template_id, "item/古锭刀");
}

#[test]
fn a_closed_window_has_no_view() {
    // Arrange
    let state = EquipmentUpgradeState::default();

    // Act
    let view = view(&state);

    // Assert
    assert!(view.is_none());
}

#[test]
fn a_rejected_preview_disables_confirm_and_shows_the_source_message() {
    // Arrange
    let mut state = EquipmentUpgradeState::default();
    let preview = EquipmentUpgradePreview {
        reject: EquipmentUpgradeReject::GemShort,
        message: "完美升级宝石不足5个".into(),
        gem_available: 4,
        ..upgradable()
    };

    // Act
    state.receive(EquipmentUpgradeReply::Preview(preview));

    // Assert
    let view = view(&state).expect("open window");
    assert!(!view.confirm_enabled);
    assert_eq!(view.message, "完美升级宝石不足5个");
    assert_eq!(view.cost_lines[0], "升级宝石：完美升级宝石×5（现有4个）");
}

#[test]
fn a_preview_without_a_target_disables_confirm_and_hides_the_cost_lines() {
    // Arrange
    let mut state = EquipmentUpgradeState::default();
    let preview = EquipmentUpgradePreview {
        reject: EquipmentUpgradeReject::NotUpgradable,
        message: "该装备无法升级".into(),
        target: None,
        gem: String::new(),
        gem_count: 0,
        stats: Vec::new(),
        ..upgradable()
    };

    // Act
    state.receive(EquipmentUpgradeReply::Preview(preview));

    // Assert
    let view = view(&state).expect("open window");
    assert!(!view.confirm_enabled);
    assert_eq!(view.message, "该装备无法升级");
    assert!(view.cost_lines.is_empty() && view.target_name.is_empty());
}

#[test]
fn not_open_preview_closes_the_window() {
    // Arrange
    let mut state = open_state();
    let preview = EquipmentUpgradePreview {
        reject: EquipmentUpgradeReject::NotOpen,
        ..Default::default()
    };

    // Act
    state.receive(EquipmentUpgradeReply::Preview(preview));

    // Assert
    assert_eq!(state, EquipmentUpgradeState::default());
}

#[test]
fn not_open_result_closes_the_window() {
    // Arrange
    let mut state = open_state();

    // Act
    state.receive(result(false, EquipmentUpgradeReject::NotOpen, ""));

    // Assert
    assert!(view(&state).is_none());
}

#[test]
fn confirm_marks_the_window_pending_and_maps_to_a_confirm_command() {
    // Arrange
    let mut state = open_state();
    let event = EquipmentUpgradeUiEvent::Confirm {
        target_template_id: "item/古锭刀".into(),
        mode: EquipmentUpgradeMode::Upgrade,
    };

    // Act
    state.apply_ui(&event);

    // Assert
    assert!(state.pending_confirm);
    assert!(!view(&state).expect("open").confirm_enabled);
    assert_eq!(
        event.request(),
        EquipmentUpgradeRequest::Confirm {
            target_template_id: "item/古锭刀".into(),
            mode: EquipmentUpgradeMode::Upgrade,
        }
    );
}

#[test]
fn close_resets_the_window_and_maps_to_a_close_command() {
    // Arrange
    let mut state = open_state();
    let event = EquipmentUpgradeUiEvent::Close;

    // Act
    state.apply_ui(&event);

    // Assert
    assert!(view(&state).is_none());
    assert_eq!(event.request(), EquipmentUpgradeRequest::Close);
}

#[test]
fn inventory_change_while_open_requests_one_refresh() {
    // Arrange
    let mut state = open_state();
    state.inventory_changed();

    // Act
    let first = state.take_refresh();
    let second = state.take_refresh();

    // Assert
    assert_eq!(
        first,
        Some(EquipmentUpgradeRequest::Preview {
            mode: EquipmentUpgradeMode::Upgrade
        })
    );
    assert_eq!(second, None);
}

#[test]
fn inventory_change_while_closed_requests_nothing() {
    // Arrange
    let mut state = EquipmentUpgradeState::default();

    // Act
    state.inventory_changed();

    // Assert
    assert_eq!(state.take_refresh(), None);
}

#[test]
fn the_inventory_after_a_result_waits_for_the_server_preview() {
    // Arrange
    let mut state = open_state();
    state.apply_ui(&EquipmentUpgradeUiEvent::Confirm {
        target_template_id: "item/古锭刀".into(),
        mode: EquipmentUpgradeMode::Upgrade,
    });
    state.inventory_changed();
    state.receive(result(true, EquipmentUpgradeReject::None, ""));

    // Act
    state.inventory_changed();

    // Assert
    assert_eq!(state.take_refresh(), None);
    assert!(state.awaiting_preview && !state.pending_confirm);
    assert!(!view(&state).expect("open").confirm_enabled);
}

#[test]
fn a_failed_result_message_replaces_the_preview_message_until_the_next_preview() {
    // Arrange
    let mut state = open_state();
    state.receive(result(false, EquipmentUpgradeReject::Stale, "装备已变化"));
    let shown = view(&state).expect("open").message;

    // Act
    state.receive(EquipmentUpgradeReply::Preview(upgradable()));

    // Assert
    assert_eq!(shown, "装备已变化");
    let view = view(&state).expect("open");
    assert!(view.confirm_enabled);
}

#[test]
fn a_result_for_a_closed_window_is_ignored() {
    // Arrange
    let mut state = EquipmentUpgradeState::default();

    // Act
    let changed = state.receive(result(true, EquipmentUpgradeReject::None, ""));

    // Assert
    assert!(!changed);
    assert_eq!(state, EquipmentUpgradeState::default());
}

#[test]
fn an_open_window_without_a_preview_projects_an_empty_disabled_view() {
    // Arrange
    let state = EquipmentUpgradeState {
        open: true,
        ..Default::default()
    };

    // Act
    let view = view(&state).expect("open");

    // Assert
    assert_eq!(
        view,
        EquipmentUpgradeView {
            title: "装备升级",
            target_label: "升级为",
            ..EquipmentUpgradeView::default()
        }
    );
}

#[test]
fn every_stat_has_its_source_label() {
    // Arrange
    let stats = [
        EquipmentUpgradeStat::PhysicalAttack,
        EquipmentUpgradeStat::MagicAttack,
        EquipmentUpgradeStat::PhysicalDefense,
        EquipmentUpgradeStat::MagicDefense,
        EquipmentUpgradeStat::Accuracy,
        EquipmentUpgradeStat::Dodge,
        EquipmentUpgradeStat::Life,
        EquipmentUpgradeStat::Thew,
        EquipmentUpgradeStat::Mana,
        EquipmentUpgradeStat::Durability,
        EquipmentUpgradeStat::RequiredLevel,
    ];

    // Act
    let labels: Vec<_> = stats.iter().map(|stat| stat.label()).collect();

    // Assert
    assert_eq!(
        labels,
        [
            "物攻",
            "法攻",
            "物防",
            "法防",
            "命中",
            "躲避",
            "生命",
            "体力",
            "法力",
            "耐久",
            "需求等级"
        ]
    );
}

#[test]
fn gold_and_numen_shortfalls_disable_confirm_with_their_source_messages() {
    // Arrange
    let cases = [
        (EquipmentUpgradeReject::GoldShort, "升级所需金钱不足"),
        (EquipmentUpgradeReject::NumenShort, "升级所需元神不足"),
    ];

    // Act
    let views: Vec<_> = cases
        .iter()
        .map(|(reject, message)| {
            let mut state = EquipmentUpgradeState::default();
            state.receive(EquipmentUpgradeReply::Preview(EquipmentUpgradePreview {
                reject: *reject,
                message: (*message).into(),
                gold_available: 10,
                numen_available: 5,
                ..upgradable()
            }));
            view(&state).expect("open window")
        })
        .collect();

    // Assert
    for (view, (_, message)) in views.iter().zip(cases) {
        assert!(!view.confirm_enabled);
        assert_eq!(view.message, message);
    }
    assert_eq!(views[0].cost_lines[1], "金钱：1200（现有10）");
    assert_eq!(views[1].cost_lines[2], "元神：30（现有5）");
}

#[test]
fn a_zero_gold_and_numen_cost_still_shows_both_lines() {
    // Arrange
    let mut state = EquipmentUpgradeState::default();
    let preview = EquipmentUpgradePreview {
        gold_cost: 0,
        numen_cost: 0,
        ..upgradable()
    };

    // Act
    state.receive(EquipmentUpgradeReply::Preview(preview));

    // Assert
    let view = view(&state).expect("open window");
    assert_eq!(
        view.cost_lines[1..],
        ["金钱：0（现有5000）", "元神：0（现有100）"]
    );
    assert!(view.confirm_enabled);
}

#[test]
fn switching_to_forge_asks_for_the_forge_preview_and_retitles_the_window() {
    // Arrange
    let mut state = open_state();
    let event = EquipmentUpgradeUiEvent::SwitchMode(EquipmentUpgradeMode::ForgeArtifact);
    let mut forge = upgradable();
    forge.mode = EquipmentUpgradeMode::ForgeArtifact;
    forge.target = Some(EquipmentUpgradeItem {
        item_class: 4,
        ..item("霜冥刃", 60)
    });
    forge.gem = "神器碎片".into();
    forge.gem_count = 10;

    // Act
    state.apply_ui(&event);
    state.receive(EquipmentUpgradeReply::Preview(forge));

    // Assert
    assert_eq!(
        event.request(),
        EquipmentUpgradeRequest::Preview {
            mode: EquipmentUpgradeMode::ForgeArtifact
        }
    );
    let view = view(&state).expect("open");
    assert_eq!((view.title, view.target_label), ("锻造神器", "锻造为"));
    assert_eq!(view.current_name, "霜冥刃（60级仙器）");
    assert_eq!(view.target_name, "霜冥刃（60级神器）");
    assert_eq!(view.cost_lines[0], "神器碎片：神器碎片×10（现有7个）");
}

#[test]
fn a_mount_upgrade_lists_the_feather_cost_after_the_gem() {
    // Arrange
    let mut state = EquipmentUpgradeState::default();
    let preview = EquipmentUpgradePreview {
        current: Some(item("灵风", 60)),
        target: Some(item("锦簇", 70)),
        material: "坐骑灵羽".into(),
        material_count: 20,
        material_available: 7,
        reject: EquipmentUpgradeReject::MaterialShort,
        message: "坐骑灵羽不足20个".into(),
        ..upgradable()
    };
    state.receive(EquipmentUpgradeReply::Preview(preview));

    // Act
    let view = view(&state).expect("open window");

    // Assert
    assert_eq!(view.cost_lines.len(), 4);
    assert_eq!(view.cost_lines[1], "坐骑材料：坐骑灵羽×20（现有7个）");
    assert_eq!(view.message, "坐骑灵羽不足20个");
    assert!(!view.confirm_enabled);
}

#[test]
fn cost_lines_name_the_items_through_the_given_display() {
    // Arrange
    let preview = EquipmentUpgradePreview {
        material: "坐骑灵羽".into(),
        material_count: 20,
        material_available: 7,
        ..upgradable()
    };
    let display = |name: &str| format!("<{name}>");

    // Act
    let lines = cost_lines(&preview, EquipmentUpgradeMode::Upgrade, display);

    // Assert
    assert_eq!(
        lines[..2],
        [
            "升级宝石：<完美升级宝石>×5（现有7个）",
            "坐骑材料：<坐骑灵羽>×20（现有7个）",
        ]
    );
}
