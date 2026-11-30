use bevy_egui::egui;
use xlqy_core::equipment_inlay::{
    EquipmentInlayReject, EquipmentInlayRowSnapshot, EquipmentInlaySnapshot, EquipmentInlayState,
    EquipmentInlayUiEvent, EquipmentInlayView,
};
use xlqy_core::equipment_progression::InlayStat;
use xlqy_testkit::UiRenderTree;

use super::draw;
use crate::screen_ui::root::SourcePlane;
use crate::ui::UiEvent;

fn row(stat: InlayStat, tier: u8, gems_available: u32, next_cost: u32) -> EquipmentInlayRowSnapshot {
    EquipmentInlayRowSnapshot {
        stat,
        tier,
        gem: "宝石".into(),
        stacks: 2,
        total_bonus: 200,
        next_bonus: 100,
        next_cost,
        gems_available,
    }
}

fn panel(rows: Vec<EquipmentInlayRowSnapshot>) -> EquipmentInlayView {
    let mut state = EquipmentInlayState::default();
    state.apply_ui(EquipmentInlayUiEvent::Open);
    state.receive(EquipmentInlaySnapshot {
        reject: EquipmentInlayReject::None,
        message: "镶嵌成功！霜冥刃 的火系攻击提升至 +24（第3层）".into(),
        item_name: "霜冥刃".into(),
        item_class: 3,
        total_stacks: 5,
        rows,
    });
    xlqy_core::equipment_inlay::view(&state).expect("inlay view")
}

/// Every one of the 19 stats, as the server lists them.
fn full_panel() -> EquipmentInlayView {
    let rows = InlayStat::ALL
        .iter()
        .enumerate()
        .map(|(index, stat)| row(*stat, (index / 4 + 1).min(5) as u8, 6, 4))
        .collect();
    panel(rows)
}

struct Frame {
    rects: Vec<egui::Rect>,
    events: Vec<UiEvent>,
    trace: UiRenderTree,
}

/// One pass with the 生活技能 window and the bag drawn underneath, as in play.
fn pass(ctx: &egui::Context, size: egui::Vec2, view: &EquipmentInlayView, input: Vec<egui::Event>) -> Frame {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let plane = SourcePlane::from_viewport(bounds);
    let mut frame = Frame { rects: Vec::new(), events: Vec::new(), trace: UiRenderTree::default() };
    let raw = egui::RawInput { screen_rect: Some(bounds), events: input, ..Default::default() };
    let _ = ctx.run_ui(raw, |ui| {
        crate::screen_ui::fonts::apply_text_styles(ui.ctx(), plane.scale);
        for (id, (x, y, w, h)) in [
            ("xlqy.screen.life-skill", (0.0, 18.0, 309.0, 376.0)),
            ("xlqy.screen.inventory", (490.0, 18.0, 309.0, 408.0)),
        ] {
            let rect = plane.rect(x, y, w, h);
            egui::Area::new(id.into())
                .order(egui::Order::Foreground)
                .fixed_pos(rect.min)
                .show(ui.ctx(), |ui| {
                    ui.allocate_exact_size(rect.size(), egui::Sense::click());
                });
        }
        draw(ui.ctx(), plane, view, &mut frame.rects, &mut frame.events, &mut frame.trace);
    });
    frame
}

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::screen_ui::fonts::definitions());
    ctx
}

fn node_rect(frame: &Frame, size: egui::Vec2, id: &str) -> Option<egui::Rect> {
    let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(egui::Pos2::ZERO, size));
    let node = frame.trace.nodes.iter().find(|node| node.id == id)?;
    let r = node.rect.as_ref()?;
    let source = |v: i32| v as f32 / 100.0;
    Some(plane.rect(source(r.x), source(r.y), source(r.width), source(r.height)))
}

/// Draw twice (egui sizes windows on the first pass), then press and release
/// the pointer on a traced control.
fn click(size: egui::Vec2, view: &EquipmentInlayView, id: &str) -> Vec<UiEvent> {
    let ctx = context();
    pass(&ctx, size, view, Vec::new());
    let frame = pass(&ctx, size, view, Vec::new());
    let target = node_rect(&frame, size, id).unwrap_or_else(|| panic!("{id} not traced"));
    let pos = target.center();
    let mut events = Vec::new();
    for pressed in [true, false] {
        let input = vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            },
        ];
        events.extend(pass(&ctx, size, view, input).events);
    }
    events
}

const SOURCE_SIZE: egui::Vec2 = egui::vec2(800.0, 600.0);
fn is_close(events: &[UiEvent]) -> bool {
    matches!(events, [UiEvent::EquipmentInlay(EquipmentInlayUiEvent::Close)])
}

#[test]
fn the_header_close_button_closes_the_panel_over_the_bag() {
    // Arrange
    let view = full_panel();

    // Act
    let events = click(SOURCE_SIZE, &view, "inlay.title-close");

    // Assert
    assert!(is_close(&events));
}

#[test]
fn the_bottom_close_button_closes_the_panel() {
    // Arrange
    let view = full_panel();

    // Act
    let events = click(SOURCE_SIZE, &view, "inlay.close");

    // Assert
    assert!(is_close(&events));
}

#[test]
fn an_inlay_row_button_sends_its_stat() {
    // Arrange
    let view = full_panel();
    let id = format!("inlay.row.{}", InlayStat::Life.wire());

    // Act
    let events = click(SOURCE_SIZE, &view, &id);

    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::EquipmentInlay(EquipmentInlayUiEvent::Inlay(InlayStat::Life))]
    ));
}

#[test]
fn the_close_controls_stay_on_screen_in_a_short_or_large_viewport() {
    for size in [egui::vec2(800.0, 360.0), egui::vec2(1000.0, 433.0), egui::vec2(1920.0, 1080.0)] {
        // Arrange
        let view = full_panel();
        let ctx = context();
        pass(&ctx, size, &view, Vec::new());

        // Act
        let frame = pass(&ctx, size, &view, Vec::new());

        // Assert
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        for id in ["inlay.title-close", "inlay.close"] {
            let rect = node_rect(&frame, size, id).unwrap_or_else(|| panic!("{id} at {size:?}"));
            assert!(screen.contains_rect(rect), "{id} {rect:?} off screen {size:?}");
            assert_eq!(
                ctx.layer_id_at(rect.center()).map(|layer| layer.id),
                Some(egui::Id::new("equipment-inlay-window")),
                "{id} covered at {size:?}"
            );
        }
    }
}

#[test]
fn the_trace_marks_rows_without_enough_gems_disabled() {
    // Arrange: enough 生命宝石, too few 火攻宝石.
    let view = panel(vec![row(InlayStat::Life, 1, 6, 4), row(InlayStat::FireAttack, 5, 2, 5)]);
    let ctx = context();
    pass(&ctx, SOURCE_SIZE, &view, Vec::new());

    // Act
    let frame = pass(&ctx, SOURCE_SIZE, &view, Vec::new());

    // Assert
    let interaction = |id: String| {
        frame.trace.nodes.iter().find(|n| n.id == id).and_then(|n| n.interaction.clone())
    };
    assert_eq!(interaction(format!("inlay.row.{}", InlayStat::Life.wire())).as_deref(), Some("typed_ui_event"));
    assert_eq!(interaction(format!("inlay.row.{}", InlayStat::FireAttack.wire())).as_deref(), Some("disabled"));
    assert!(frame.trace.nodes.iter().any(|n| n.id == super::view::WINDOW));
    assert!(frame.events.is_empty());
}

fn drawn(view: &EquipmentInlayView) -> Frame {
    let ctx = context();
    pass(&ctx, SOURCE_SIZE, view, Vec::new());
    pass(&ctx, SOURCE_SIZE, view, Vec::new())
}

fn node<'a>(frame: &'a Frame, id: &str) -> &'a xlqy_testkit::UiRenderNode {
    frame.trace.nodes.iter().find(|n| n.id == id).unwrap_or_else(|| panic!("{id} not traced"))
}

fn paint_text(frame: &Frame, id: &str) -> Vec<(String, String)> {
    node(frame, id)
        .paint
        .iter()
        .filter_map(|paint| match paint {
            xlqy_testkit::UiPaintTrace::Text { value, role, .. } => Some((value.clone(), role.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn the_panel_is_an_activity_hub_glass_sheet_with_the_shared_close_place() {
    // Arrange
    let view = full_panel();

    // Act
    let frame = drawn(&view);

    // Assert
    let sheet = super::view::SHEET;
    let rect = |id: &str| {
        let r = node(&frame, id).rect.expect("rect");
        let f = |v: i32| v as f32 / 100.0;
        (f(r.x), f(r.y), f(r.width), f(r.height))
    };
    assert_eq!(rect(super::view::WINDOW), sheet);
    assert_eq!(rect("inlay.title-close"), crate::screen_ui::glass::close_rect(sheet));
    assert_eq!(paint_text(&frame, "inlay.title-close"), vec![("×".to_owned(), "inlay.title-close".to_owned())]);
    let close = rect("inlay.close");
    assert!(close.0 + close.2 <= sheet.0 + sheet.2 && close.1 + close.3 <= sheet.1 + sheet.3, "{close:?}");
}

#[test]
fn the_inlay_confirmation_is_shown_in_the_message_card() {
    // Arrange
    let view = full_panel();

    // Act
    let frame = drawn(&view);

    // Assert
    assert_eq!(
        paint_text(&frame, "inlay.message"),
        vec![("镶嵌成功！霜冥刃 的火系攻击提升至 +24（第3层）".to_owned(), "inlay.message".to_owned())]
    );
}

#[test]
fn a_row_without_enough_gems_names_the_reason_on_its_disabled_button() {
    // Arrange
    let view = panel(vec![row(InlayStat::Life, 1, 6, 4), row(InlayStat::FireAttack, 5, 2, 5)]);

    // Act
    let frame = drawn(&view);

    // Assert
    let short = format!("inlay.row.{}", InlayStat::FireAttack.wire());
    let ready = format!("inlay.row.{}", InlayStat::Life.wire());
    assert_eq!(paint_text(&frame, &short)[0].0, "宝石不足");
    assert_eq!(paint_text(&frame, &ready)[0].0, "镶嵌");
}

#[test]
fn a_refusal_shows_its_reason_and_disables_every_row() {
    // Arrange
    let mut state = EquipmentInlayState::default();
    state.apply_ui(EquipmentInlayUiEvent::Open);
    state.receive(EquipmentInlaySnapshot {
        reject: EquipmentInlayReject::NotInlayable,
        message: "该装备未鉴定，不能镶嵌".into(),
        item_name: "金鳞刀".into(),
        item_class: 1,
        total_stacks: 0,
        rows: vec![row(InlayStat::Life, 1, 6, 4)],
    });
    let view = xlqy_core::equipment_inlay::view(&state).expect("inlay view");

    // Act
    let frame = drawn(&view);

    // Assert
    assert_eq!(paint_text(&frame, "inlay.message")[0].1, "inlay.message.error");
    let id = format!("inlay.row.{}", InlayStat::Life.wire());
    assert_eq!(node(&frame, &id).interaction.as_deref(), Some("disabled"));
    assert_eq!(paint_text(&frame, &id)[0].0, "不可镶嵌");
}

#[test]
fn the_mouse_wheel_scrolls_the_last_rows_into_view() {
    // Arrange: 19 rows overflow the list; the last one starts out of view.
    let view = full_panel();
    let ctx = context();
    pass(&ctx, SOURCE_SIZE, &view, Vec::new());
    let first = pass(&ctx, SOURCE_SIZE, &view, Vec::new());
    let last = format!("inlay.row.{}", InlayStat::ALL.last().expect("stats").wire());
    assert!(first.trace.nodes.iter().all(|n| n.id != last), "{last} already visible");
    let pos = node_rect(&first, SOURCE_SIZE, &format!("inlay.row.{}", InlayStat::Life.wire())).expect("life row").center();

    // Act: wheel down like the browser test (several notches, then settle).
    let mut frame = first;
    for step in 0..30 {
        let mut input = vec![egui::Event::PointerMoved(pos)];
        if step < 10 {
            input.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -240.0),
                phase: egui::TouchPhase::Move,
                modifiers: Default::default(),
            });
        }
        frame = pass(&ctx, SOURCE_SIZE, &view, input);
    }

    // Assert
    assert!(frame.trace.nodes.iter().any(|n| n.id == last), "{last} never scrolled into view");
}
