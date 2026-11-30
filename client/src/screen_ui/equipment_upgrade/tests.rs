use super::view::cells;
use super::*;
use crate::screen_ui::root::SourcePlane;
use crate::ui::UiEvent;
use bevy_egui::egui;
use xlqy_core::equipment_upgrade::{
    EquipmentUpgradeStatRow, EquipmentUpgradeUiEvent, EquipmentUpgradeView,
};
use xlqy_testkit::{UiPaintTrace, UiRenderTree};

fn upgradable() -> EquipmentUpgradeView {
    EquipmentUpgradeView {
        mode: xlqy_core::equipment_upgrade::EquipmentUpgradeMode::Upgrade,
        title: "装备升级",
        target_label: "升级为",
        current_name: "霜冥刃（60级）".into(),
        target_name: "古锭刀（70级）".into(),
        rows: vec![EquipmentUpgradeStatRow {
            label: "物攻",
            before: 118,
            after: 294,
        }],
        cost_lines: vec![
            "升级宝石：完美升级宝石×5（现有7个）".into(),
            "金钱：1200（现有5000）".into(),
            "元神：30（现有100）".into(),
        ],
        message: String::new(),
        confirm_enabled: true,
        target_template_id: "item/古锭刀".into(),
    }
}

fn run_frame(
    context: &egui::Context,
    view: &EquipmentUpgradeView,
    pointer_events: Vec<egui::Event>,
) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let mut trace = UiRenderTree::default();
    let mut interactive = Vec::new();
    let mut events = Vec::new();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: pointer_events,
            ..Default::default()
        },
        |ui| {
            draw(
                ui.ctx(),
                plane,
                view,
                &mut interactive,
                &mut events,
                &mut trace,
            )
        },
    );
    (trace, events)
}

fn centre(trace: &UiRenderTree, id: &str) -> egui::Pos2 {
    let rect = trace
        .nodes
        .iter()
        .find(|node| node.id == id)
        .and_then(|node| node.rect)
        .unwrap_or_else(|| panic!("missing {id}"));
    egui::pos2(
        (rect.x + rect.width / 2) as f32 / 100.0,
        (rect.y + rect.height / 2) as f32 / 100.0,
    )
}

fn click(context: &egui::Context, view: &EquipmentUpgradeView, id: &str) -> Vec<UiEvent> {
    let (trace, _) = run_frame(context, view, Vec::new());
    let at = centre(&trace, id);
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = run_frame(context, view, vec![egui::Event::PointerMoved(at)]);
    let _ = run_frame(context, view, vec![press(true)]);
    run_frame(context, view, vec![press(false)]).1
}

fn painted_text(trace: &UiRenderTree) -> Vec<String> {
    trace
        .nodes
        .iter()
        .flat_map(|node| node.paint.iter())
        .filter_map(|paint| match paint {
            UiPaintTrace::Text { value, .. } => Some(value.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_window_paints_names_stat_comparison_and_gem_cost() {
    // Arrange
    let context = egui::Context::default();
    let view = upgradable();

    // Act
    let (trace, _) = run_frame(&context, &view, Vec::new());

    // Assert
    assert_eq!(
        painted_text(&trace),
        [
            "当前装备：霜冥刃（60级）",
            "升级为：古锭刀（70级）",
            "物攻 118→294",
            "升级宝石：完美升级宝石×5（现有7个）",
            "金钱：1200（现有5000）",
            "元神：30（现有100）",
        ]
    );
    let confirm = trace
        .nodes
        .iter()
        .find(|node| node.id == "equipment-upgrade.confirm")
        .expect("confirm button");
    assert_eq!(confirm.interaction.as_deref(), Some("typed_ui_event"));
}

#[test]
fn confirm_emits_the_previewed_target() {
    // Arrange
    let context = egui::Context::default();
    let view = upgradable();

    // Act
    let events = click(&context, &view, "equipment-upgrade.confirm");

    // Assert
    assert!(events.iter().any(|event| matches!(
        event,
        UiEvent::EquipmentUpgrade(EquipmentUpgradeUiEvent::Confirm { target_template_id, .. })
            if target_template_id == "item/古锭刀"
    )));
}

#[test]
fn the_mode_button_switches_to_forging_and_the_refine_button_opens_the_refine_view() {
    // Arrange
    let context = egui::Context::default();
    let view = upgradable();

    // Act
    let switched = click(&context, &view, "equipment-upgrade.mode");
    let refine = click(&context, &view, "equipment-upgrade.refine");

    // Assert
    assert!(switched.iter().any(|event| matches!(
        event,
        UiEvent::EquipmentUpgrade(EquipmentUpgradeUiEvent::SwitchMode(
            xlqy_core::equipment_upgrade::EquipmentUpgradeMode::ForgeArtifact
        ))
    )));
    assert!(refine.iter().any(|event| matches!(
        event,
        UiEvent::EquipmentRefine(xlqy_core::equipment_refine::EquipmentRefineUiEvent::Open)
    )));
}

#[test]
fn a_disabled_confirm_shows_the_reject_message_and_never_emits() {
    // Arrange
    let context = egui::Context::default();
    let view = EquipmentUpgradeView {
        message: "完美升级宝石不足5个".into(),
        confirm_enabled: false,
        ..upgradable()
    };

    // Act
    let events = click(&context, &view, "equipment-upgrade.confirm");

    // Assert
    assert!(events.is_empty());
    let (trace, _) = run_frame(&context, &view, Vec::new());
    assert!(painted_text(&trace).contains(&"完美升级宝石不足5个".to_string()));
    let confirm = trace
        .nodes
        .iter()
        .find(|node| node.id == "equipment-upgrade.confirm")
        .expect("confirm button");
    assert_eq!(confirm.interaction, None);
}

#[test]
fn cancel_emits_close() {
    // Arrange
    let context = egui::Context::default();
    let view = upgradable();

    // Act
    let events = click(&context, &view, "equipment-upgrade.cancel");

    // Assert
    assert!(events.iter().any(|event| matches!(
        event,
        UiEvent::EquipmentUpgrade(EquipmentUpgradeUiEvent::Close)
    )));
}

const STATS: [&str; 11] = [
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
    "需求等级",
];

/// A 神器 weapon preview with `count` stats, 需求等级 last, and a reject message.
fn with_stats(count: usize) -> EquipmentUpgradeView {
    let mut labels: Vec<&'static str> = STATS[..10].iter().copied().take(count - 1).collect();
    labels.push("需求等级");
    EquipmentUpgradeView {
        rows: labels
            .into_iter()
            .enumerate()
            .map(|(index, label)| EquipmentUpgradeStatRow {
                label,
                before: index as i32 * 10 + 60,
                after: index as i32 * 10 + 70,
            })
            .collect(),
        message: "完美升级宝石不足5个".into(),
        ..upgradable()
    }
}

fn painted_frame(view: &EquipmentUpgradeView) -> Vec<String> {
    let context = egui::Context::default();
    let (trace, _) = run_frame(&context, view, Vec::new());
    painted_text(&trace)
}

#[test]
fn nine_stats_paint_in_two_columns_within_the_source_rows() {
    // Arrange
    let view = with_stats(9);

    // Act
    let painted = painted_frame(&view);
    let layout = cells(&view);

    // Assert
    for row in &view.rows {
        let value = format!("{} {}→{}", row.label, row.before, row.after);
        assert!(painted.contains(&value), "missing {value}");
    }
    assert_eq!(painted[1], "升级为：古锭刀（70级）");
    assert!(layout.iter().all(|cell| cell.row < 11));
    assert_eq!(layout.iter().filter(|cell| cell.column == 1).count(), 4);
}

#[test]
fn eleven_stats_move_the_required_level_onto_the_target_row() {
    // Arrange
    let view = with_stats(11);

    // Act
    let painted = painted_frame(&view);
    let layout = cells(&view);

    // Assert
    assert_eq!(painted[1], "升级为：古锭刀（70级，需求等级 170）");
    for row in view.rows.iter().filter(|row| row.label != "需求等级") {
        let value = format!("{} {}→{}", row.label, row.before, row.after);
        assert!(painted.contains(&value), "missing {value}");
    }
    assert!(layout.iter().all(|cell| cell.row < 11));
    assert_eq!(
        layout.last().map(|cell| cell.value.as_str()),
        Some("完美升级宝石不足5个")
    );
}

#[test]
fn a_preview_that_fits_keeps_the_required_level_as_a_stat() {
    // Arrange
    let view = with_stats(10);

    // Act
    let painted = painted_frame(&view);

    // Assert
    assert_eq!(painted[1], "升级为：古锭刀（70级）");
    assert!(painted.contains(&"需求等级 150→160".to_string()));
}

#[test]
fn a_not_upgradable_view_omits_the_target_and_cost_lines() {
    // Arrange
    let view = EquipmentUpgradeView {
        current_name: "蓝钻戒指（90级）".into(),
        message: "该装备无法升级".into(),
        ..Default::default()
    };

    // Act
    let lines: Vec<_> = cells(&view).into_iter().map(|cell| cell.value).collect();

    // Assert
    assert_eq!(lines, ["当前装备：蓝钻戒指（90级）", "该装备无法升级"]);
}

#[test]
fn a_mount_upgrade_preview_paints_both_gem_and_feather_costs() {
    // Arrange
    let view = EquipmentUpgradeView {
        mode: xlqy_core::equipment_upgrade::EquipmentUpgradeMode::Upgrade,
        title: "装备升级",
        target_label: "升级为",
        current_name: "灵风（60级神器）".into(),
        target_name: "锦簇（70级神器）".into(),
        rows: vec![EquipmentUpgradeStatRow {
            label: "物防",
            before: 120,
            after: 180,
        }],
        cost_lines: vec![
            "升级宝石：完美升级宝石×5（现有10个）".into(),
            "坐骑材料：坐骑灵羽×20（现有25个）".into(),
            "金钱：0（现有5000）".into(),
            "元神：0（现有100）".into(),
        ],
        message: String::new(),
        confirm_enabled: true,
        target_template_id: "item/锦簇".into(),
    };

    // Act
    let painted = painted_frame(&view);

    // Assert
    assert!(painted.contains(&"当前装备：灵风（60级神器）".to_string()));
    assert!(painted.contains(&"升级为：锦簇（70级神器）".to_string()));
    assert!(painted.contains(&"升级宝石：完美升级宝石×5（现有10个）".to_string()));
    assert!(painted.contains(&"坐骑材料：坐骑灵羽×20（现有25个）".to_string()));
}
