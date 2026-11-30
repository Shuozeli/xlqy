use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_core::{
    assistant::protection::{Color, Edit, Resource},
    AssistantModel, AssistantTab, UiEvent,
};
use xlqy_testkit::UiRenderTree;

fn render(
    ctx: &egui::Context,
    tab: AssistantTab,
    enabled: bool,
    input: Vec<egui::Event>,
) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut model = AssistantModel::default();
    model.window.position = [182, 117];
    model.runtime.selected_tab = tab;
    let data = xlqy_core::project_assistant(&model);
    let mut server = crate::assistant::AssistantServerStatus::default();
    server.config_editor.initialized = enabled;
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let _ = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: input,
            ..Default::default()
        },
        |_| {
            let mut interactive = Vec::new();
            let mut frame = ScreenFrame::new(
                SourcePlane::from_viewport(bounds),
                &mut interactive,
                &mut events,
                &mut trace,
            );
            super::super::window::draw(ctx, &mut frame, &Default::default(), &data, &server);
            ctx.move_to_top(crate::screen_ui::root::window_layer_id(
                xlqy_core::WindowId::Assistant,
            ));
        },
    );
    (trace, events)
}

fn point(trace: &UiRenderTree, id: &str, arrow: bool) -> egui::Pos2 {
    let r = trace
        .nodes
        .iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .rect
        .as_ref()
        .unwrap();
    egui::pos2(
        (r.x + if arrow { r.width - 800 } else { r.width / 2 }) as f32 / 100.0,
        (r.y + r.height / 2) as f32 / 100.0,
    )
}

fn click_at(
    ctx: &egui::Context,
    tab: AssistantTab,
    enabled: bool,
    pos: egui::Pos2,
) -> Vec<UiEvent> {
    render(ctx, tab, enabled, vec![egui::Event::PointerMoved(pos)]);
    let mut events = Vec::new();
    for pressed in [true, false] {
        events.extend(
            render(
                ctx,
                tab,
                enabled,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
            )
            .1,
        );
    }
    events
}

fn controls() -> Vec<(AssistantTab, String, Edit)> {
    let mut out = vec![
        (
            AssistantTab::Basic,
            "assistant.meditation.master".into(),
            Edit::MeditationMaster(true),
        ),
        (
            AssistantTab::Basic,
            "assistant.escape.master".into(),
            Edit::EscapeMaster(true),
        ),
        (
            AssistantTab::Basic,
            "assistant.auto-mount.master".into(),
            Edit::AutoMount(true),
        ),
        (
            AssistantTab::Protection,
            "assistant.efficiency.enabled".into(),
            Edit::EfficiencyEnabled(true),
        ),
    ];
    for (r, key) in [
        (Resource::Life, "life"),
        (Resource::Thew, "thew"),
        (Resource::Mana, "mana"),
        (Resource::PetLife, "pet-life"),
    ] {
        out.push((
            AssistantTab::Protection,
            format!("assistant.meditation.{key}.enabled"),
            Edit::MeditationEnabled(r, true),
        ));
    }
    for (c, key) in [
        (Color::Green, "green"),
        (Color::Blue, "blue"),
        (Color::Purple, "purple"),
        (Color::Gold, "gold"),
    ] {
        out.push((
            AssistantTab::Protection,
            format!("assistant.escape.{key}.enabled"),
            Edit::EscapeColor(c, true),
        ));
    }
    out
}

#[test]
fn every_source_checkbox_click_emits_exactly_its_own_edit_and_no_gameplay_command() {
    for (tab, id, edit) in controls() {
        // Arrange
        let ctx = egui::Context::default();
        render(&ctx, tab, true, vec![]);
        let trace = render(&ctx, tab, true, vec![]).0;
        // Act
        let events = click_at(&ctx, tab, true, point(&trace, &id, false));
        // Assert
        assert!(
            matches!(events.as_slice(), [UiEvent::AssistantProtection(actual)] if *actual == edit),
            "{id}"
        );
    }
}

#[test]
fn every_protection_checkbox_keeps_the_source_seventeen_pixel_hit_height() {
    // Arrange
    let ctx = egui::Context::default();

    // Act
    let trace = render(&ctx, AssistantTab::Protection, true, vec![]).0;

    // Assert
    for (_, id, _) in controls()
        .into_iter()
        .filter(|(tab, _, _)| *tab == AssistantTab::Protection)
    {
        let rect = trace
            .nodes
            .iter()
            .find(|node| node.id == id)
            .unwrap_or_else(|| panic!("missing {id}"))
            .rect
            .as_ref()
            .unwrap();
        assert_eq!(rect.height, 17 * 100, "{id}");
    }
    let green = trace
        .nodes
        .iter()
        .find(|node| node.id == "assistant.escape.green.enabled")
        .unwrap()
        .rect
        .as_ref()
        .unwrap();
    assert_eq!(green.width, 92 * 100);
    for key in ["life", "thew", "mana", "pet-life"] {
        let source = trace
            .nodes
            .iter()
            .find(|node| node.id == format!("assistant.meditation.{key}.enabled.source"))
            .unwrap_or_else(|| panic!("missing meditation {key} source geometry"))
            .rect
            .as_ref()
            .unwrap();
        assert_eq!(
            (source.width, source.height),
            (201 * 100, 17 * 100),
            "{key}"
        );
    }
}

#[test]
fn meditation_source_caption_area_toggles_each_checkbox_outside_the_safe_target() {
    for (index, (resource, key)) in [
        (Resource::Life, "life"),
        (Resource::Thew, "thew"),
        (Resource::Mana, "mana"),
        (Resource::PetLife, "pet-life"),
    ]
    .into_iter()
    .enumerate()
    {
        // Arrange: x=180 is inside CheckBox11..14, outside the left 72 px
        // semantic target and outside ComboBox41..44.
        let ctx = egui::Context::default();
        render(&ctx, AssistantTab::Protection, true, Vec::new());
        let point = egui::pos2(186.0 + 180.0, 141.0 + 164.0 + index as f32 * 25.0 + 8.5);

        // Act
        let events = click_at(&ctx, AssistantTab::Protection, true, point);

        // Assert
        assert!(
            matches!(events.as_slice(),[UiEvent::AssistantProtection(Edit::MeditationEnabled(actual,true))] if *actual==resource),
            "{key}"
        );
    }
}

#[test]
fn unloaded_settings_disable_all_new_controls() {
    for (tab, id, _) in controls() {
        // Arrange
        let ctx = egui::Context::default();
        render(&ctx, tab, false, vec![]);
        let trace = render(&ctx, tab, false, vec![]).0;
        // Act
        let events = click_at(&ctx, tab, false, point(&trace, &id, false));
        // Assert
        assert!(events.is_empty(), "{id}");
    }
}

#[test]
fn meditation_percentage_dropdowns_emit_each_resource_without_touching_medicine() {
    for (resource, key) in [
        (Resource::Life, "life"),
        (Resource::Thew, "thew"),
        (Resource::Mana, "mana"),
        (Resource::PetLife, "pet-life"),
    ] {
        // Arrange
        let ctx = egui::Context::default();
        let tab = AssistantTab::Protection;
        render(&ctx, tab, true, vec![]);
        let trace = render(&ctx, tab, true, vec![]).0;
        let id = format!("assistant.meditation.{key}.threshold");
        click_at(
            &ctx,
            tab,
            true,
            point(&trace, &format!("{id}.choices"), true),
        );
        let trace = render(&ctx, tab, true, vec![]).0;
        // Act
        let events = click_at(
            &ctx,
            tab,
            true,
            point(&trace, &format!("{id}.choice.1"), false),
        );
        // Assert
        assert!(
            matches!(events.as_slice(), [UiEvent::AssistantProtection(Edit::MeditationThreshold(actual,20))] if *actual == resource)
        );
    }
}

#[test]
fn meditation_dropdown_preserves_source_geometry_and_has_an_unobstructed_arrow() {
    // Arrange
    let ctx = egui::Context::default();
    // Act
    let trace = render(&ctx, AssistantTab::Protection, true, vec![]).0;
    // Assert
    for (i, key) in ["life", "thew", "mana", "pet-life"].into_iter().enumerate() {
        let id = format!("assistant.meditation.{key}.threshold");
        let editor = trace
            .nodes
            .iter()
            .find(|n| n.id == id)
            .unwrap()
            .rect
            .as_ref()
            .unwrap();
        let choices = trace
            .nodes
            .iter()
            .find(|n| n.id == format!("{id}.choices"))
            .unwrap()
            .rect
            .as_ref()
            .unwrap();
        assert_eq!(editor.x, (186 + 96) * 100);
        assert_eq!(editor.y, (141 + 163 + i as i32 * 25) * 100);
        assert_eq!(editor.x + editor.width, choices.x);
        assert_eq!(choices.x + choices.width, (186 + 96 + 49) * 100);
        assert_eq!(choices.width, 16 * 100);
        assert!(choices.x + choices.width / 2 >= editor.x + editor.width);
    }
    assert!(!trace
        .nodes
        .iter()
        .any(|n| n.id.starts_with("assistant.meditation.")
            && (n.id.contains(".item") || n.id.contains(".interval"))));
}

#[test]
fn efficiency_interval_preserves_source_geometry_and_emits_typed_edit() {
    // Arrange
    let ctx = egui::Context::default();
    let tab = AssistantTab::Protection;
    render(&ctx, tab, true, vec![]);
    let trace = render(&ctx, tab, true, vec![]).0;
    let editor = trace
        .nodes
        .iter()
        .find(|node| node.id == "assistant.efficiency.interval")
        .unwrap()
        .rect
        .as_ref()
        .unwrap();
    let choices = trace
        .nodes
        .iter()
        .find(|node| node.id == "assistant.efficiency.interval.choices")
        .unwrap()
        .rect
        .as_ref()
        .unwrap();
    assert_eq!(editor.x, (186 + 96) * 100);
    assert_eq!(editor.y, (141 + 273) * 100);
    assert_eq!(editor.x + editor.width, choices.x);
    assert_eq!(choices.x + choices.width, (186 + 96 + 49) * 100);
    assert_eq!(choices.width, 16 * 100);
    assert!(choices.x + choices.width / 2 >= editor.x + editor.width);
    click_at(
        &ctx,
        tab,
        true,
        point(&trace, "assistant.efficiency.interval.choices", true),
    );
    let trace = render(&ctx, tab, true, vec![]).0;

    // Act: source choice index 1 is 20 seconds.
    let events = click_at(
        &ctx,
        tab,
        true,
        point(&trace, "assistant.efficiency.interval.choice.1", false),
    );

    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::AssistantProtection(Edit::EfficiencyInterval(20))]
    ));
}
