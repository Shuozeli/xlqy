use super::*;
use crate::screen_ui::root::SourcePlane;

#[test]
fn world_map_dismisses_on_any_key_press() {
    let ctx = egui::Context::default();
    let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(800.0, 600.0),
    ));
    let mut model = ui::UiModel::default();
    model.hud_popup = Some(ui::HudPopup::WorldMap);
    let world = ui::WorldSnapshot::default();
    let mut input = egui::RawInput::default();
    input.events.push(egui::Event::Key {
        key: egui::Key::Space,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });

    let mut interactive = Vec::new();
    let mut events = Vec::new();
    let mut trace = xlqy_testkit::UiRenderTree::default();
    let _ = ctx.run_ui(input, |ui| {
        let mut frame = HudFrame::new(plane, &mut interactive, &mut events, &mut trace);
        draw(ui, &mut frame, &model, &world);
    });

    assert!(matches!(events.as_slice(), [ui::UiEvent::CloseHudPopup]));
}

#[test]
fn game_help_claims_panel_pointer_capture_and_renders_topic_detail_text() {
    let ctx = egui::Context::default();
    let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(800.0, 600.0),
    ));
    let mut model = ui::UiModel::default();
    model.hud_popup = Some(ui::HudPopup::Help);
    model.help_index = 0;
    let world = ui::WorldSnapshot::default();

    let mut interactive = Vec::new();
    let mut events = Vec::new();
    let mut trace = xlqy_testkit::UiRenderTree::default();
    let output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let mut frame = HudFrame::new(plane, &mut interactive, &mut events, &mut trace);
        draw(ui, &mut frame, &model, &world);
    });

    assert!(
        interactive
            .iter()
            .any(|rect| rect.width() >= 400.0 && rect.height() >= 300.0),
        "GameHelp must claim its full panel rect against world click-through"
    );
    assert!(
        !output.shapes.is_empty(),
        "GameHelp should paint topic entries and right-pane detail text"
    );
}

#[test]
fn an_unlisted_map_marks_the_world_map_origin() {
    // Arrange
    let map_name = "未登记地图";

    // Act
    let position = world_map_position(map_name);

    // Assert: WorldMap.cpp:33-34 default 0.
    assert_eq!(position, (0.0, 0.0));
}

#[test]
fn exit_popup_renders_return_to_login_button_inside_panel_without_overlap() {
    let ctx = egui::Context::default();
    let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(800.0, 600.0),
    ));
    let mut model = ui::UiModel::default();
    model.hud_popup = Some(ui::HudPopup::Exit);
    let world = ui::WorldSnapshot::default();

    let mut interactive = Vec::new();
    let mut events = Vec::new();
    let mut trace = xlqy_testkit::UiRenderTree::default();
    let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
        let mut frame = HudFrame::new(plane, &mut interactive, &mut events, &mut trace);
        draw(ui, &mut frame, &model, &world);
    });

    let panel = trace
        .nodes
        .iter()
        .find(|n| n.id == "hud.exit")
        .and_then(|n| n.rect)
        .expect("hud.exit panel missing");
    let button_ids = [
        "hud.exit.system",
        "hud.exit.login",
        "hud.exit.quit",
        "hud.exit.return",
    ];
    let rects: Vec<_> = button_ids
        .iter()
        .map(|id| {
            trace
                .nodes
                .iter()
                .find(|n| n.id == *id)
                .and_then(|n| n.rect)
                .unwrap_or_else(|| panic!("{id} missing"))
        })
        .collect();
    for rect in &rects {
        assert!(rect.x >= panel.x && rect.x + rect.width <= panel.x + panel.width);
        assert!(rect.y >= panel.y && rect.y + rect.height <= panel.y + panel.height);
    }
    for pair in rects.windows(2) {
        assert!(pair[0].y + pair[0].height < pair[1].y);
    }
}

#[test]
fn fullscreen_popup_predicate_covers_world_map_and_help_sheets_only() {
    let mut model = ui::UiModel::default();
    assert!(!super::super::is_fullscreen_popup(&model));

    model.hud_popup = Some(ui::HudPopup::WorldMap);
    assert!(super::super::is_fullscreen_popup(&model));

    for idx in 0..3 {
        model.hud_popup = Some(ui::HudPopup::Help);
        model.help_index = idx;
        assert!(super::super::is_fullscreen_popup(&model));
    }

    model.hud_popup = Some(ui::HudPopup::Help);
    model.help_index = 3;
    assert!(!super::super::is_fullscreen_popup(&model));

    model.hud_popup = Some(ui::HudPopup::Exit);
    assert!(!super::super::is_fullscreen_popup(&model));
}

#[test]
fn help_lists_every_tutorial_and_a_click_opens_it() {
    // Arrange
    let topic = xlqy_core::guide_links::GuideTopic::Alchemy;
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::screen_ui::fonts::definitions());
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let mut model = ui::UiModel::default();
    model.hud_popup = Some(ui::HudPopup::Help);
    model.help_index = 3;
    let world = ui::WorldSnapshot::default();
    let pass = |events: Vec<egui::Event>| {
        let (mut rects, mut sent) = (Vec::new(), Vec::new());
        let mut trace = xlqy_testkit::UiRenderTree::default();
        let raw = egui::RawInput { screen_rect: Some(bounds), events, ..Default::default() };
        let _ = ctx.run_ui(raw, |ui| {
            crate::screen_ui::fonts::apply_text_styles(ui.ctx(), plane.scale);
            let mut frame = HudFrame::new(plane, &mut rects, &mut sent, &mut trace);
            draw(ui, &mut frame, &model, &world);
        });
        (trace, sent)
    };
    let (trace, _) = pass(Vec::new());
    let place = |id: &str| trace.nodes.iter().find(|node| node.id == id).and_then(|node| node.rect);
    let listed = xlqy_core::guide_links::GuideTopic::ALL.map(|topic| place(&format!("hud.help.guide.{}", topic.id())));
    let row = place(&format!("hud.help.guide.{}", topic.id())).expect("the row of the topic");
    let at = egui::pos2((row.x + row.width / 2) as f32 / 100.0, (row.y + row.height / 2) as f32 / 100.0);
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };

    // Act
    let inputs = [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]];
    let sent: Vec<_> = inputs.into_iter().flat_map(|input| pass(input).1).collect();

    // Assert
    assert!(listed.iter().all(Option::is_some));
    assert!(matches!(sent.as_slice(), [ui::UiEvent::OpenGuide(opened)] if *opened == topic));
}

#[test]
fn clicking_pk_feud_row_emits_pk_select_2_and_locked_banner_renders() {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::screen_ui::fonts::definitions());
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let mut model = ui::UiModel::default();
    model.hud_popup = Some(ui::HudPopup::Battle);
    let mut world = ui::WorldSnapshot::default();
    let pass = |w: &ui::WorldSnapshot, events: Vec<egui::Event>| {
        let (mut rects, mut sent) = (Vec::new(), Vec::new());
        let mut trace = xlqy_testkit::UiRenderTree::default();
        let raw = egui::RawInput { screen_rect: Some(bounds), events, ..Default::default() };
        let _ = ctx.run_ui(raw, |ui| {
            crate::screen_ui::fonts::apply_text_styles(ui.ctx(), plane.scale);
            let mut frame = HudFrame::new(plane, &mut rects, &mut sent, &mut trace);
            draw(ui, &mut frame, &model, w);
        });
        (trace, sent)
    };
    let (trace, _) = pass(&world, Vec::new());
    let row = trace
        .nodes
        .iter()
        .find(|n| n.id == "hud.pk-menu.row.2")
        .and_then(|n| n.rect)
        .expect("hud.pk-menu.row.2");
    let at = egui::pos2((row.x + row.width / 2) as f32 / 100.0, (row.y + row.height / 2) as f32 / 100.0);
    let btn = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let sent: Vec<_> = [vec![egui::Event::PointerMoved(at)], vec![btn(true)], vec![btn(false)]]
        .into_iter()
        .flat_map(|ev| pass(&world, ev).1)
        .collect();
    assert!(matches!(sent.as_slice(), [ui::UiEvent::Pk(xlqy_core::pk_mode::PkUiEvent::Select(2))]));

    // When feud_lock_remaining_ms > 0, panel expands and row 0/1 use disabled color.
    world.char.feud_lock_remaining_ms = 24 * 3600 * 1000;
    let (locked_trace, _) = pass(&world, Vec::new());
    let panel = locked_trace.nodes.iter().find(|n| n.id == "hud.pk-menu").and_then(|n| n.rect).unwrap();
    assert_eq!(panel.height, 6100);
}
