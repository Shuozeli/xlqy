//! 界面缩放 on the HUD (design doc decision 37): every part keeps its edge,
//! the source-geometry HUD contract holds through `source_layout`, the drawn
//! controls take the pointer, and the carried-item cursor scales about it.
use bevy_egui::egui;
use xlqy_core::system_settings::UiScale;
use xlqy_testkit::{compare_ui_tree, LogicalRect, UiRenderTree};

use crate::screen_ui::activity_hub::snapshot_tests::EguiSoftwareRenderer;

/// A top-right HUD control drawn without map data (the minimap needs a map).
const SHORTCUT: &str = "hud.activity-shortcuts.activity";
/// The chat log's scroll-down arrow at its left edge.
const LOG: &str = "hud.chat-log.scroll.down";

fn world() -> crate::ui::WorldSnapshot {
    let mut world = crate::ui::WorldSnapshot::default();
    world.char.name = "hero".into();
    world.char.map = "杭州城".into();
    world
}

fn model(scale: UiScale) -> crate::ui::UiModel {
    let mut model = crate::ui::UiModel::default();
    model.settings.restore_ui_scale(Some(scale));
    model
}

fn render(
    renderer: &mut EguiSoftwareRenderer,
    scale: UiScale,
    input: Vec<egui::Event>,
) -> (UiRenderTree, Vec<crate::ui::UiEvent>) {
    let (world, model) = (world(), model(scale));
    let walker = crate::Walker::from(xlqy_movement::Walker {
        have_pos: true,
        last_map: world.char.map.clone(),
        ..Default::default()
    });
    let location = super::location::project(&world, &walker, 0);
    let (_, trace, events) = renderer.render_frame(input, None, |ctx, plane, events, trace| {
        super::draw(
            ctx,
            plane.with_ui_scale(scale.factor()),
            &world,
            &model,
            &Default::default(),
            0.0,
            &Default::default(),
            &location,
            &Default::default(),
            &mut Vec::new(),
            events,
            trace,
        );
    });
    (trace, events)
}

fn rect(trace: &UiRenderTree, id: &str) -> (f32, f32, f32, f32) {
    let r = trace
        .nodes
        .iter()
        .find(|node| node.id == id)
        .and_then(|node| node.rect)
        .unwrap_or_else(|| panic!("{id} not drawn"));
    let f = |v: i32| v as f32 / 100.0;
    (f(r.x), f(r.y), f(r.width), f(r.height))
}

fn near(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    [(a.0, b.0), (a.1, b.1), (a.2, b.2), (a.3, b.3)].iter().all(|(x, y)| (x - y).abs() < 0.05)
}

fn contract_diffs(trace: &UiRenderTree) -> Vec<String> {
    let contract = crate::game_ui::screens::hud::reference_contract_for(&world());
    let mut diffs: Vec<String> =
        compare_ui_tree(&contract, trace, 100).diffs.iter().map(|diff| format!("{diff:?}")).collect();
    diffs.sort();
    diffs
}

#[test]
fn the_hud_contract_holds_in_source_layout_at_eighty_and_one_hundred_twenty_percent() {
    // Arrange: the 100% diffs (decoder-dependent image states) are the baseline.
    let mut renderer = EguiSoftwareRenderer::new();
    let (source, _) = render(&mut renderer, UiScale::Full, Vec::new());
    let baseline = contract_diffs(&source);

    for scale in [UiScale::Eighty, UiScale::OneTwenty] {
        // Act
        let (trace, _) = render(&mut renderer, scale, Vec::new());

        // Assert: 界面缩放 adds no contract difference once mapped back.
        assert_eq!(contract_diffs(&trace.source_layout()), baseline, "{scale:?}");
    }
}

#[test]
fn the_drawn_trace_moves_with_the_scale_while_the_layout_does_not() {
    // Arrange
    let mut renderer = EguiSoftwareRenderer::new();

    // Act
    let (trace, _) = render(&mut renderer, UiScale::Eighty, Vec::new());

    // Assert: the raw trace is where the bar is drawn, the layout is source.
    assert!(near(rect(&trace, "hud"), (80.0, 548.0, 640.0, 52.0)), "{:?}", rect(&trace, "hud"));
    assert!(near(rect(&trace.source_layout(), "hud"), (0.0, 535.0, 800.0, 65.0)));
}

#[test]
fn at_seventy_percent_each_hud_part_keeps_its_edge() {
    // Arrange
    let mut renderer = EguiSoftwareRenderer::new();

    // Act
    let (trace, _) = render(&mut renderer, UiScale::Seventy, Vec::new());

    // Assert
    let (top, bottom) = (rect(&trace, "hud.top"), rect(&trace, "hud"));
    assert!(near(top, (120.0, 0.0, 560.0, 12.6)), "top {top:?}");
    assert!(near(bottom, (120.0, 554.5, 560.0, 45.5)), "bottom {bottom:?}");
    // The top-right group (minimap, activity shortcuts, team list, tracker)
    // keeps its distance to the right edge, scaled, under the scaled bar.
    let layout = trace.source_layout();
    let (shortcut, source) = (rect(&trace, SHORTCUT), rect(&layout, SHORTCUT));
    let gap = |r: (f32, f32, f32, f32)| 800.0 - (r.0 + r.2);
    assert!((gap(shortcut) - gap(source) * 0.7).abs() < 0.05, "{shortcut:?} vs {source:?}");
    assert!((shortcut.1 - (12.6 + (source.1 - 18.0) * 0.7)).abs() < 0.05, "{shortcut:?}");
    let (log, log_source) = (rect(&trace, LOG), rect(&layout, LOG));
    assert!(log.0.abs() < 0.05, "chat log left edge {log:?}");
    assert!((log.1 - (bottom.1 + (log_source.1 - 535.0) * 0.7)).abs() < 0.05, "chat log on the bar {log:?}");
    let slot = rect(&trace, "hud.quick-item.0");
    assert!(near(slot, (121.4, 556.6, 25.9, 25.9)), "slot {slot:?}");
}

#[test]
fn at_one_hundred_twenty_percent_the_bars_keep_the_source_size_and_corners_grow() {
    // Arrange
    let mut renderer = EguiSoftwareRenderer::new();

    // Act
    let (trace, _) = render(&mut renderer, UiScale::OneTwenty, Vec::new());

    // Assert
    assert!(near(rect(&trace, "hud.top"), (0.0, 0.0, 800.0, 18.0)));
    assert!(near(rect(&trace, "hud"), (0.0, 535.0, 800.0, 65.0)));
    let (shortcut, source) = (rect(&trace, SHORTCUT), rect(&trace.source_layout(), SHORTCUT));
    let gap = |r: (f32, f32, f32, f32)| 800.0 - (r.0 + r.2);
    assert!((gap(shortcut) - gap(source) * 1.2).abs() < 0.05, "{shortcut:?} vs {source:?}");
    assert!((shortcut.2 - source.2 * 1.2).abs() < 0.05, "{shortcut:?} vs {source:?}");
    let (log, log_source) = (rect(&trace, LOG), rect(&trace.source_layout(), LOG));
    assert!(log.0.abs() < 0.05 && (log.1 - (535.0 + (log_source.1 - 535.0) * 1.2)).abs() < 0.05, "{log:?}");
    for node in &trace.nodes {
        let r = node.rect.expect("rect");
        assert!(r.x >= -1 && r.y >= -1 && r.x + r.width <= 80_001 && r.y + r.height <= 60_001, "{} {r:?}", node.id);
    }
}

#[test]
fn a_click_on_a_drawn_quick_slot_hits_it_at_eighty_percent() {
    // Arrange: press and release at the drawn centre of the first slot.
    let mut renderer = EguiSoftwareRenderer::new();
    let (trace, _) = render(&mut renderer, UiScale::Eighty, Vec::new());
    let slot = rect(&trace, "hud.quick-item.0");
    let pos = egui::pos2(slot.0 + slot.2 * 0.5, slot.1 + slot.3 * 0.5);
    let _ = render(&mut renderer, UiScale::Eighty, vec![egui::Event::PointerMoved(pos)]);

    // Act
    let mut events = Vec::new();
    for pressed in [true, false] {
        let button = egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        events.extend(render(&mut renderer, UiScale::Eighty, vec![button]).1);
    }

    // Assert
    assert!(events.iter().any(|event| matches!(
        event,
        crate::ui::UiEvent::SlotClicked { slot: crate::ui::SlotRef::QuickItem(0), .. }
    )));
}

fn carried_cursor(renderer: &mut EguiSoftwareRenderer, scale: UiScale, at: egui::Pos2) -> UiRenderTree {
    let cursor = crate::ui::CursorView {
        name: "金创药".into(),
        icon: "items/1.png".into(),
        qty: 3,
        source: crate::ui::SlotRef::Bag(0),
    };
    let _ = renderer.render_frame(vec![egui::Event::PointerMoved(at)], None, |_, _, _, _| {});
    renderer
        .render_frame(Vec::new(), None, |ctx, plane, events, trace| {
            crate::screen_ui::cursor::draw(ctx, plane.with_ui_scale(scale.factor()), &cursor, &mut Vec::new(), events, trace);
        })
        .1
}

#[test]
fn the_carried_item_cursor_scales_about_the_pointer_at_eighty_and_one_hundred_twenty_percent() {
    for (scale, size) in [(UiScale::Eighty, 27.2), (UiScale::OneTwenty, 40.8)] {
        // Arrange
        let mut renderer = EguiSoftwareRenderer::new();
        let at = egui::pos2(300.0, 200.0);

        // Act
        let trace = carried_cursor(&mut renderer, scale, at);

        // Assert: centred on the pointer, scaled; the layout is the 34x34 icon.
        let drawn = rect(&trace, "cursor.carried-item");
        assert!(near(drawn, (300.0 - size / 2.0, 200.0 - size / 2.0, size, size)), "{scale:?}: {drawn:?}");
        let layout = trace.source_layout();
        let node = layout.nodes.iter().find(|n| n.id == "cursor.carried-item").unwrap();
        assert_eq!(node.rect, Some(LogicalRect::from_f32(283.0, 183.0, 34.0, 34.0)));
    }
}
