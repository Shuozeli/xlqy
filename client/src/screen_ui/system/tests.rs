//! Structure and click tests of the redesigned 系统设置 sheet, rendered by
//! the activity hub's software egui rasterizer (no GPU, no browser).

use bevy_egui::egui::{self, Pos2};
use xlqy_core::system_settings::{SettingsSection, SystemSettingsEvent, UiScale, WorldZoom};
use xlqy_core::{build_view, reduce, SystemOption, UiEvent, UiModel, WindowId};
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use super::WINDOW;
use crate::screen_ui::activity_hub::snapshot_tests::{save_png, EguiSoftwareRenderer};

fn open_model(section: SettingsSection) -> UiModel {
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::System));
    reduce(&mut model, UiEvent::SystemSettings(SystemSettingsEvent::SelectSection(section)));
    model
}

fn render(
    renderer: &mut EguiSoftwareRenderer,
    model: &UiModel,
    input: Vec<egui::Event>,
) -> (Vec<u8>, UiRenderTree, Vec<UiEvent>) {
    let view = build_view(model, &Default::default());
    let system = view.system.expect("system view while the window is open");
    let ui_scale = model.settings.ui_scale.factor();
    renderer.render_frame(input, None, |ctx, plane, events, trace| {
        let mut interactive = Vec::new();
        super::draw(ctx, plane.with_ui_scale(ui_scale), &system, &mut interactive, events, trace);
    })
}

fn rect(trace: &UiRenderTree, id: &str) -> (f32, f32, f32, f32) {
    let node = trace.nodes.iter().find(|node| node.id == id);
    let r = node.and_then(|node| node.rect.as_ref()).unwrap_or_else(|| panic!("{id} not drawn"));
    let f = |v: i32| v as f32 / 100.0;
    (f(r.x), f(r.y), f(r.width), f(r.height))
}

fn inside(inner: (f32, f32, f32, f32), outer: (f32, f32, f32, f32)) -> bool {
    inner.0 >= outer.0 - 0.01
        && inner.1 >= outer.1 - 0.01
        && inner.0 + inner.2 <= outer.0 + outer.2 + 0.01
        && inner.1 + inner.3 <= outer.1 + outer.3 + 0.01
}

fn overlap(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    a.0 < b.0 + b.2 - 0.01 && b.0 < a.0 + a.2 - 0.01 && a.1 < b.1 + b.3 - 0.01 && b.1 < a.1 + a.3 - 0.01
}

/// Click the centre of `id`: hover, press and release across frames.
fn click(renderer: &mut EguiSoftwareRenderer, model: &UiModel, id: &str) -> Vec<UiEvent> {
    let (_, trace, _) = render(renderer, model, Vec::new());
    let r = rect(&trace, id);
    let pos = Pos2::new(r.0 + r.2 * 0.5, r.1 + r.3 * 0.5);
    let _ = render(renderer, model, vec![egui::Event::PointerMoved(pos)]);
    let mut emitted = Vec::new();
    for pressed in [true, false] {
        let button = egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        emitted.extend(render(renderer, model, vec![button]).2);
    }
    emitted
}

#[test]
fn every_control_of_every_section_is_drawn_inside_the_sheet_without_overlap() {
    let mut renderer = EguiSoftwareRenderer::new();
    let mut drawn_options = Vec::new();
    for section in SettingsSection::ALL {
        // Arrange
        let model = open_model(section);

        // Act
        let _ = render(&mut renderer, &model, Vec::new());
        let (pixels, trace, _) = render(&mut renderer, &model, Vec::new());

        // Assert: every node of the sheet sits inside it.
        let sheet = rect(&trace, "window.System");
        assert_eq!(sheet, WINDOW);
        let nodes: Vec<_> = trace
            .nodes
            .iter()
            .filter(|node| node.parent_id.as_deref() == Some("window.System"))
            .map(|node| (node.id.clone(), node.kind.clone(), rect(&trace, &node.id)))
            .collect();
        for (id, _, r) in &nodes {
            assert!(inside(*r, sheet), "{section:?}: {id} {r:?} leaves the sheet {sheet:?}");
        }
        // Interactive controls never overlap one another.
        let buttons: Vec<_> = nodes.iter().filter(|(_, kind, _)| *kind == UiNodeKind::Button).collect();
        for (i, (a, _, ra)) in buttons.iter().enumerate() {
            for (b, _, rb) in &buttons[i + 1..] {
                assert!(!overlap(*ra, *rb), "{section:?}: {a} {ra:?} overlaps {b} {rb:?}");
            }
        }
        for id in ["window.System.close", "system.reset", super::view::section_id(section)] {
            assert!(nodes.iter().any(|(node, _, _)| node == id), "{section:?}: {id} missing");
        }
        if section == SettingsSection::Display {
            for step in WorldZoom::ALL {
                let id = format!("system.zoom.{}", step.percent());
                assert!(nodes.iter().any(|(node, _, _)| *node == id), "{id} missing");
            }
            for step in xlqy_core::system_settings::FrameCap::ALL {
                let id = format!("system.frame-cap.{}", step.fps());
                assert!(nodes.iter().any(|(node, _, _)| *node == id), "{id} missing");
            }
        }
        drawn_options.extend(
            nodes
                .iter()
                .filter_map(|(id, _, _)| id.strip_prefix("system.option."))
                .map(|index| index.parse::<usize>().unwrap()),
        );
        if let Ok(dir) = std::env::var("XLQY_SYSTEM_SNAPSHOT_DIR") {
            save_png(&std::path::Path::new(&dir).join(format!("system-{section:?}.png")), &pixels);
        }
    }
    // Every Option.cpp checkbox is reachable in exactly one section.
    drawn_options.sort_unstable();
    let all: Vec<usize> = SystemOption::ALL.iter().map(|option| option.index()).collect();
    assert_eq!(drawn_options, all);
}

#[test]
fn every_toggle_row_shows_its_current_value() {
    // Arrange: 音效 off, 音乐 on.
    let mut model = open_model(SettingsSection::Sound);
    model.system_options[SystemOption::Sound.index()] = false;
    let mut renderer = EguiSoftwareRenderer::new();

    // Act
    let (_, trace, _) = render(&mut renderer, &model, Vec::new());

    // Assert
    let value_of = |option: SystemOption| {
        let id = format!("system.option.{}", option.index());
        let node = trace.nodes.iter().find(|node| node.id == id).expect("toggle row");
        node.paint
            .iter()
            .find_map(|paint| match paint {
                xlqy_testkit::UiPaintTrace::Text { value, role, .. } if role == "system.option.value" => {
                    Some(value.clone())
                }
                _ => None,
            })
            .expect("value text")
    };
    assert_eq!(value_of(SystemOption::Sound), "关");
    assert_eq!(value_of(SystemOption::Music), "开");
}

#[test]
fn clicking_fifty_percent_sets_and_persists_the_world_zoom() {
    // Arrange
    let mut model = open_model(SettingsSection::Display);
    let mut renderer = EguiSoftwareRenderer::new();

    // Act
    let events = click(&mut renderer, &model, "system.zoom.50");
    let emitted = events.len();
    for event in events {
        reduce(&mut model, event);
    }
    let stored = crate::runtime::options_pref::encode(&crate::runtime::options_pref::current(&model));

    // Assert
    assert_eq!(emitted, 1);
    assert_eq!(model.settings.world_zoom, WorldZoom::Fifty);
    assert!(stored.contains("world_zoom=50\n"), "{stored}");
    assert_eq!(crate::runtime::options_pref::decode(&stored).2, Some(WorldZoom::Fifty));
}

#[test]
fn the_zoom_steps_run_left_to_right_clear_of_the_card_title() {
    // Arrange
    let model = open_model(SettingsSection::Display);
    let mut renderer = EguiSoftwareRenderer::new();

    // Act
    let (_, trace, _) = render(&mut renderer, &model, Vec::new());

    // Assert: 100% .. 50% in order, all to the right of the title/value text.
    let steps: Vec<_> = WorldZoom::ALL
        .iter()
        .map(|step| rect(&trace, &format!("system.zoom.{}", step.percent())))
        .collect();
    for pair in steps.windows(2) {
        assert!(pair[0].0 + pair[0].2 <= pair[1].0 + 0.01, "{pair:?}");
    }
    let card = rect(&trace, "system.zoom");
    assert!(steps[0].0 >= card.0 + 12.0 + 150.0, "{:?} vs card {card:?}", steps[0]);
    assert!(steps[5].0 + steps[5].2 <= card.0 + card.2, "{:?} vs card {card:?}", steps[5]);
}

#[test]
fn clicking_a_toggle_row_toggles_its_option() {
    // Arrange
    let model = open_model(SettingsSection::Game);
    let mut renderer = EguiSoftwareRenderer::new();
    let id = format!("system.option.{}", SystemOption::TradeEnabled.index());

    // Act
    let events = click(&mut renderer, &model, &id);

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::ToggleSystemOption(SystemOption::TradeEnabled)]));
}

#[test]
fn clicking_a_section_tab_selects_that_section() {
    // Arrange
    let model = open_model(SettingsSection::Display);
    let mut renderer = EguiSoftwareRenderer::new();

    // Act
    let events = click(&mut renderer, &model, "system.section.sound");

    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::SystemSettings(SystemSettingsEvent::SelectSection(SettingsSection::Sound))]
    ));
}

#[test]
fn clicking_restore_defaults_emits_the_single_reset() {
    // Arrange
    let model = open_model(SettingsSection::Game);
    let mut renderer = EguiSoftwareRenderer::new();

    // Act
    let events = click(&mut renderer, &model, "system.reset");

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::SystemSettings(SystemSettingsEvent::ResetDefaults)]));
}

#[test]
fn clicking_eighty_percent_sets_and_persists_the_ui_scale_only() {
    // Arrange
    let mut model = open_model(SettingsSection::Display);
    let mut renderer = EguiSoftwareRenderer::new();

    // Act
    let events = click(&mut renderer, &model, "system.ui-scale.80");
    let emitted = events.len();
    for event in events {
        reduce(&mut model, event);
    }
    let stored = crate::runtime::options_pref::encode(&crate::runtime::options_pref::current(&model));

    // Assert
    assert_eq!(emitted, 1);
    assert_eq!(model.settings.ui_scale, UiScale::Eighty);
    assert_eq!(model.settings.world_zoom, WorldZoom::default());
    assert!(stored.contains("ui_scale=80\n") && !stored.contains("world_zoom="), "{stored}");
    assert_eq!(crate::runtime::options_pref::decode(&stored).3, Some(UiScale::Eighty));
}

#[test]
fn clicking_thirty_sets_and_persists_the_frame_cap_only() {
    // Arrange
    let mut model = open_model(SettingsSection::Display);
    let mut renderer = EguiSoftwareRenderer::new();

    // Act
    let events = click(&mut renderer, &model, "system.frame-cap.30");
    let emitted = events.len();
    for event in events {
        reduce(&mut model, event);
    }
    let stored = crate::runtime::options_pref::encode(&crate::runtime::options_pref::current(&model));

    // Assert
    assert_eq!(emitted, 1);
    assert_eq!(model.settings.frame_cap, xlqy_core::system_settings::FrameCap::Thirty);
    assert_eq!(model.settings.ui_scale, UiScale::default());
    assert!(stored.contains("frame_cap=30\n") && !stored.contains("ui_scale="), "{stored}");
}

#[test]
fn clicking_the_enlarged_pictures_shows_and_stores_them_only() {
    // Arrange: a package without enlarged pictures offers no choice.
    let mut model = open_model(SettingsSection::Display);
    let mut renderer = EguiSoftwareRenderer::new();
    if !crate::runtime_config::art_set::offered() {
        let (_, trace, _) = render(&mut renderer, &model, Vec::new());
        assert!(!trace.nodes.iter().any(|node| node.id.starts_with("system.art")));
        return;
    }

    // Act
    let events = click(&mut renderer, &model, "system.art.enlarged");
    let emitted = events.len();
    for event in events {
        reduce(&mut model, event);
    }
    let stored = crate::runtime::options_pref::encode(&crate::runtime::options_pref::current(&model));

    // Assert
    assert_eq!(emitted, 1);
    assert_eq!(model.settings.art, xlqy_core::system_settings::ArtSet::Enlarged);
    assert!(stored.contains("art=enlarged\n") && !stored.contains("frame_cap="), "{stored}");
}

#[test]
fn the_ui_scale_card_offers_seventy_to_one_hundred_twenty_in_order() {
    // Arrange
    let model = open_model(SettingsSection::Display);
    let mut renderer = EguiSoftwareRenderer::new();

    // Act
    let (_, trace, _) = render(&mut renderer, &model, Vec::new());

    // Assert: 70% .. 120% left to right, inside the card, below 画面缩放.
    let steps: Vec<_> = UiScale::ALL
        .iter()
        .map(|step| rect(&trace, &format!("system.ui-scale.{}", step.percent())))
        .collect();
    for pair in steps.windows(2) {
        assert!(pair[0].0 + pair[0].2 <= pair[1].0 + 0.01, "{pair:?}");
    }
    let card = rect(&trace, "system.ui-scale");
    assert!(steps.iter().all(|step| inside(*step, card)), "{steps:?} vs {card:?}");
    assert!(card.1 >= rect(&trace, "system.zoom").1 + 40.0);
}

#[test]
fn at_one_hundred_twenty_percent_the_sheet_stays_centred_and_on_screen() {
    // Arrange
    let mut model = open_model(SettingsSection::Display);
    model.settings.restore_ui_scale(Some(UiScale::OneTwenty));
    let mut renderer = EguiSoftwareRenderer::new();

    // Act
    let (_, trace, _) = render(&mut renderer, &model, Vec::new());

    // Assert: 600 x 600 around the source centre, inside the 800x600 plane.
    let sheet = rect(&trace, "window.System");
    assert!((sheet.2 - 600.0).abs() < 0.05 && (sheet.3 - 600.0).abs() < 0.05, "{sheet:?}");
    assert!((sheet.0 + sheet.2 * 0.5 - 400.0).abs() < 0.05, "{sheet:?}");
    assert!(sheet.1 >= -0.01 && sheet.1 + sheet.3 <= 600.01, "{sheet:?}");
    let layout = trace.source_layout();
    let source = layout.nodes.iter().find(|n| n.id == "window.System").and_then(|n| n.rect).unwrap();
    assert_eq!(source, xlqy_testkit::LogicalRect::from_f32(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3));
}

#[test]
fn every_control_stays_inside_the_sheet_at_seventy_and_one_hundred_twenty_percent() {
    for scale in [UiScale::Seventy, UiScale::OneTwenty] {
        // Arrange
        let mut model = open_model(SettingsSection::Display);
        model.settings.restore_ui_scale(Some(scale));
        let mut renderer = EguiSoftwareRenderer::new();

        // Act
        let (_, trace, _) = render(&mut renderer, &model, Vec::new());

        // Assert
        let sheet = rect(&trace, "window.System");
        let outside: Vec<_> = trace
            .nodes
            .iter()
            .filter(|n| n.parent_id.as_deref() == Some("window.System"))
            .filter(|n| !inside(rect(&trace, &n.id), sheet))
            .map(|n| n.id.clone())
            .collect();
        assert!(outside.is_empty(), "{scale:?}: {outside:?}");
    }
}

#[test]
fn a_click_on_a_drawn_control_hits_it_at_seventy_and_one_hundred_twenty_percent() {
    for scale in [UiScale::Seventy, UiScale::OneTwenty] {
        // Arrange: the trace rect is where the control is drawn.
        let mut model = open_model(SettingsSection::Display);
        model.settings.restore_ui_scale(Some(scale));
        let mut renderer = EguiSoftwareRenderer::new();

        // Act
        let events = click(&mut renderer, &model, "system.zoom.50");

        // Assert
        assert!(
            matches!(events.as_slice(), [UiEvent::SystemSettings(SystemSettingsEvent::SetWorldZoom(WorldZoom::Fifty))]),
            "{scale:?}: {} events",
            events.len()
        );
    }
}
