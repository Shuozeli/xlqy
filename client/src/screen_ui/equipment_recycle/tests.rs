use bevy_egui::egui;
use xlqy_core::equipment_recycle::{
    AutoRecycleSettings, EquipmentRecycleSnapshot, EquipmentRecycleState, EquipmentRecycleUiEvent,
    EquipmentRecycleView, DEFAULT_AUTO_RECYCLE,
};
use xlqy_testkit::UiRenderTree;

use super::draw;
use crate::screen_ui::root::SourcePlane;
use crate::ui::UiEvent;

const SIZE: egui::Vec2 = egui::vec2(800.0, 600.0);

fn view(snapshot: Option<EquipmentRecycleSnapshot>) -> EquipmentRecycleView {
    let mut state = EquipmentRecycleState::default();
    state.apply_ui(EquipmentRecycleUiEvent::Open);
    if let Some(snapshot) = snapshot {
        state.receive(snapshot);
    }
    xlqy_core::equipment_recycle::view(&state).expect("recycle view")
}

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::screen_ui::fonts::definitions());
    ctx
}

struct Pass {
    rects: Vec<egui::Rect>,
    events: Vec<UiEvent>,
    trace: UiRenderTree,
}

/// One pass with the bag that opened the window drawn underneath (a
/// Foreground Area over the right side, where the window's × sits).
fn pass(ctx: &egui::Context, view: &EquipmentRecycleView, input: Vec<egui::Event>) -> Pass {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE);
    let plane = SourcePlane::from_viewport(bounds);
    let mut out = Pass { rects: Vec::new(), events: Vec::new(), trace: UiRenderTree::default() };
    let raw = egui::RawInput { screen_rect: Some(bounds), events: input, ..Default::default() };
    let _ = ctx.run_ui(raw, |ui| {
        crate::screen_ui::fonts::apply_text_styles(ui.ctx(), plane.scale);
        egui::Area::new("xlqy.screen.inventory".into())
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(490.0, 18.0))
            .show(ui.ctx(), |ui| {
                ui.allocate_exact_size(egui::vec2(309.0, 408.0), egui::Sense::click());
            });
        draw(ui.ctx(), plane, view, &mut out.rects, &mut out.events, &mut out.trace);
    });
    out
}

fn node_rect(trace: &UiRenderTree, id: &str) -> egui::Rect {
    let node = trace.nodes.iter().find(|node| node.id == id);
    let r = node.and_then(|node| node.rect).unwrap_or_else(|| panic!("{id} not traced"));
    let f = |v: i32| v as f32 / 100.0;
    egui::Rect::from_min_size(egui::pos2(f(r.x), f(r.y)), egui::vec2(f(r.width), f(r.height)))
}

fn click(view: &EquipmentRecycleView, id: &str) -> Vec<UiEvent> {
    let ctx = context();
    pass(&ctx, view, Vec::new());
    let pos = node_rect(&pass(&ctx, view, Vec::new()).trace, id).center();
    let mut events = Vec::new();
    for pressed in [true, false] {
        let input = vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() },
        ];
        events.extend(pass(&ctx, view, input).events);
    }
    events
}

#[test]
fn recycle_panel_claims_its_sheet_and_sends_nothing_unclicked() {
    // Arrange
    let view = view(Some(EquipmentRecycleSnapshot {
        class_mask: 0b0011,
        count_class1: 14,
        count_class2: 3,
        count_class3: 1,
        preview_items: 17,
        preview_gold: 23_000,
        preview_numen: 29,
        message: "已回收 5 件装备，获得：铜钱×9000、元神×13".into(),
        decompose_items: 4,
        ..Default::default()
    }));
    assert!(view.can_recycle);
    let ctx = context();
    pass(&ctx, &view, Vec::new());

    // Act
    let frame = pass(&ctx, &view, Vec::new());

    // Assert
    let (x, y, w, h) = super::view::SHEET;
    let sheet = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
    assert_eq!(frame.rects.first(), Some(&sheet));
    assert_eq!(node_rect(&frame.trace, super::view::WINDOW), sheet);
    assert!(frame.events.is_empty());
}

#[test]
fn recycle_window_stays_above_the_open_bag_so_its_close_button_takes_clicks() {
    // Arrange: the header × sits over the bag (490,18,309,408).
    let view = view(None);
    let ctx = context();
    pass(&ctx, &view, Vec::new());
    let close_x = node_rect(&pass(&ctx, &view, Vec::new()).trace, "recycle.title-close").center();
    assert!(egui::Rect::from_min_size(egui::pos2(490.0, 18.0), egui::vec2(309.0, 408.0)).contains(close_x));

    // Act
    let layer = ctx.layer_id_at(close_x).expect("a layer under the close button");

    // Assert
    assert_eq!(layer.id, egui::Id::new("equipment-recycle-window"));
}

#[test]
fn both_close_controls_close_the_window() {
    for id in ["recycle.title-close", "recycle.close"] {
        // Arrange
        let view = view(None);

        // Act
        let events = click(&view, id);

        // Assert
        assert!(matches!(events.as_slice(), [UiEvent::EquipmentRecycle(EquipmentRecycleUiEvent::Close)]), "{id}");
    }
}

#[test]
fn decompose_button_sends_the_typed_decompose_event_with_the_mask() {
    // Arrange
    let view = view(Some(EquipmentRecycleSnapshot { class_mask: 0b0011, decompose_items: 3, ..Default::default() }));

    // Act
    let events = click(&view, "recycle.decompose");

    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::EquipmentRecycle(EquipmentRecycleUiEvent::Decompose(0b0011))]
    ));
}

#[test]
fn a_class_toggle_previews_the_new_mask() {
    // Arrange
    let view = view(Some(EquipmentRecycleSnapshot { class_mask: 0b0011, ..Default::default() }));

    // Act
    let events = click(&view, "recycle.class.2");

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::EquipmentRecycle(EquipmentRecycleUiEvent::SetMask(0b0111))]));
}

fn auto_after(id: &str) -> AutoRecycleSettings {
    let view = view(Some(EquipmentRecycleSnapshot { class_mask: 0b0011, ..Default::default() }));
    match click(&view, id).as_slice() {
        [UiEvent::EquipmentRecycle(EquipmentRecycleUiEvent::SetAuto(0b0011, auto))] => *auto,
        other => panic!("{id}: {} events", other.len()),
    }
}

#[test]
fn auto_recycle_toggle_stores_the_filter_on_the_server() {
    // Arrange: never configured, so the default filter is shown, off.
    let expected = AutoRecycleSettings { enabled: true, ..DEFAULT_AUTO_RECYCLE };

    // Act
    let auto = auto_after("recycle.auto.enabled");

    // Assert
    assert_eq!(auto, expected);
}

#[test]
fn the_level_stepper_lowers_the_auto_level_by_five() {
    // Act
    let auto = auto_after("recycle.auto.level.minus");

    // Assert
    assert_eq!(auto.max_level, DEFAULT_AUTO_RECYCLE.max_level - 5);
}

#[test]
fn the_level_stepper_raises_the_auto_level_by_five() {
    // Act
    let auto = auto_after("recycle.auto.level.plus");

    // Assert
    assert_eq!(auto.max_level, DEFAULT_AUTO_RECYCLE.max_level + 5);
}

#[test]
fn a_class_chip_adds_its_class_to_the_auto_filter() {
    // Act
    let auto = auto_after("recycle.auto.class.3");

    // Assert
    assert_eq!(auto.class_mask, DEFAULT_AUTO_RECYCLE.class_mask | 0b1000);
}

#[test]
fn every_control_is_traced_inside_the_window_and_disabled_ones_say_so() {
    // Arrange: nothing to recycle or decompose yet.
    let view = view(None);
    let ctx = context();
    pass(&ctx, &view, Vec::new());

    // Act
    let frame = pass(&ctx, &view, Vec::new());

    // Assert
    let window = node_rect(&frame.trace, super::view::WINDOW);
    for id in ["recycle.decompose", "recycle.auto.enabled", "recycle.recycle", "recycle.close", "recycle.title-close"] {
        assert!(window.contains_rect(node_rect(&frame.trace, id)), "{id} outside {window:?}");
    }
    let interaction = |id: &str| frame.trace.nodes.iter().find(|n| n.id == id).and_then(|n| n.interaction.clone());
    assert_eq!(interaction("recycle.recycle").as_deref(), Some("disabled"));
    assert_eq!(interaction("recycle.close").as_deref(), Some("typed_ui_event"));
}
