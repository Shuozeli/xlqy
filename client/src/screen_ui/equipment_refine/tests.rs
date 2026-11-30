use super::view::rows;
use super::*;
use crate::screen_ui::root::SourcePlane;
use crate::ui::UiEvent;
use bevy_egui::egui;
use xlqy_core::equipment_progression::RefineTier;
use xlqy_core::equipment_refine::{EquipmentRefineUiEvent, EquipmentRefineView};
use xlqy_testkit::UiRenderTree;
use xlqy_core::equipment_refine::EquipmentRefineRow;

fn view() -> EquipmentRefineView {
    EquipmentRefineView {
        item_name: "霜冥刃".into(),
        lock_mask: 0,
        rows: vec![
            EquipmentRefineRow {
                index: 0,
                current: "火系攻击 +30（稀有）".into(),
                current_tier: Some(RefineTier::Purple),
                candidate: String::new(),
                candidate_tier: None,
                locked: false,
                lockable: true,
                toggled_mask: 1,
            },
            EquipmentRefineRow {
                index: 1,
                current: "（空）".into(),
                current_tier: None,
                candidate: String::new(),
                candidate_tier: None,
                locked: false,
                lockable: false,
                toggled_mask: 2,
            },
        ],
        cost_line: "消耗：洗练石×1（现有5个）".into(),
        pity_line: "保底：3/20次必出稀有，3/100次必出传说".into(),
        message: String::new(),
        roll_enabled: true,
        choice_enabled: false,
    }
}

fn run_frame(
    context: &egui::Context,
    view: &EquipmentRefineView,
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

fn click(context: &egui::Context, view: &EquipmentRefineView, id: &str) -> Vec<UiEvent> {
    let (trace, _) = run_frame(context, view, Vec::new());
    let rect = trace
        .nodes
        .iter()
        .find(|node| node.id == id)
        .and_then(|node| node.rect)
        .unwrap_or_else(|| panic!("missing {id}"));
    let at = egui::pos2(
        (rect.x + rect.width / 2) as f32 / 100.0,
        (rect.y + rect.height / 2) as f32 / 100.0,
    );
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

#[test]
fn rows_list_each_line_with_its_candidate_slot_cost_and_pity() {
    // Arrange
    let view = view();

    // Act
    let rows = rows(&view);

    // Assert
    let texts = rows.iter().map(|row| row.value.as_str()).collect::<Vec<_>>();
    assert_eq!(
        texts,
        [
            "洗练：霜冥刃",
            "第1条：火系攻击 +30（稀有）",
            "",
            "第2条：（空）",
            "",
            "消耗：洗练石×1（现有5个）",
            "保底：3/20次必出稀有，3/100次必出传说",
        ]
    );
}

#[test]
fn roll_and_lock_emit_their_masks_and_back_closes() {
    // Arrange
    let context = egui::Context::default();
    let view = view();

    // Act
    let roll = click(&context, &view, "equipment-refine.roll");
    let lock = click(&context, &view, "equipment-refine.lock.0");
    let back = click(&context, &view, "equipment-refine.back");

    // Assert
    assert!(roll.iter().any(|event| matches!(
        event,
        UiEvent::EquipmentRefine(EquipmentRefineUiEvent::Roll(0))
    )));
    assert!(lock.iter().any(|event| matches!(
        event,
        UiEvent::EquipmentRefine(EquipmentRefineUiEvent::SetLocks(1))
    )));
    assert!(back.iter().any(|event| matches!(
        event,
        UiEvent::EquipmentRefine(EquipmentRefineUiEvent::Close)
    )));
}

#[test]
fn keep_and_discard_stay_disabled_without_a_candidate() {
    // Arrange
    let context = egui::Context::default();
    let view = view();

    // Act
    let keep = click(&context, &view, "equipment-refine.keep");

    // Assert
    assert!(keep.is_empty());
}
