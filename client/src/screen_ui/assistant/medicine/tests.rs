use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_core::{
    assistant::medicine::{Edit, Resource},
    AssistantModel, AssistantTab, UiEvent,
};
use xlqy_testkit::UiRenderTree;

fn render(
    ctx: &egui::Context,
    tab: AssistantTab,
    initialized: bool,
    input: Vec<egui::Event>,
) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut model = AssistantModel::default();
    model.window.position = [182, 117];
    model.runtime.selected_tab = tab;
    model.medicine_choices[0] = vec!["小还丹".into(), "大还丹".into()];
    let data = xlqy_core::project_assistant(&model);
    let mut server = crate::assistant::AssistantServerStatus::default();
    server.config_editor.initialized = initialized;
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

fn center(trace: &UiRenderTree, id: &str) -> egui::Pos2 {
    let r = trace
        .nodes
        .iter()
        .find(|n| n.id == id)
        .unwrap()
        .rect
        .as_ref()
        .unwrap();
    egui::pos2(
        (r.x + r.width / 2) as f32 / 100.0,
        (r.y + r.height / 2) as f32 / 100.0,
    )
}

fn click(ctx: &egui::Context, tab: AssistantTab, initialized: bool, id: &str) -> Vec<UiEvent> {
    render(ctx, tab, initialized, Vec::new());
    let trace = render(ctx, tab, initialized, Vec::new()).0;
    let point = center(&trace, id);
    render(
        ctx,
        tab,
        initialized,
        vec![egui::Event::PointerMoved(point)],
    );
    let mut events = Vec::new();
    for pressed in [true, false] {
        events.extend(
            render(
                ctx,
                tab,
                initialized,
                vec![egui::Event::PointerButton {
                    pos: point,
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

fn click_at(
    ctx: &egui::Context,
    tab: AssistantTab,
    initialized: bool,
    point: egui::Pos2,
) -> Vec<UiEvent> {
    render(
        ctx,
        tab,
        initialized,
        vec![egui::Event::PointerMoved(point)],
    );
    let mut events = Vec::new();
    for pressed in [true, false] {
        events.extend(
            render(
                ctx,
                tab,
                initialized,
                vec![egui::Event::PointerButton {
                    pos: point,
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

#[test]
fn medicine_four_rows_preserve_source_geometry_with_unobstructed_dropdown_arrows() {
    // Arrange
    let ctx = egui::Context::default();
    // Act
    let (trace, _) = render(&ctx, AssistantTab::Protection, true, Vec::new());
    // Assert: page starts (186,141), group child y starts 32, step 24.
    for (index, key) in ["life", "thew", "mana", "pet-life"].into_iter().enumerate() {
        for (field, x, width) in [
            ("threshold", 96, 49),
            ("item", 224, 73),
            ("interval", 333, 41),
        ] {
            let id = format!("assistant.medicine.{key}.{field}");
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
            assert_eq!(editor.x, (186 + x) * 100, "{id}");
            assert_eq!(editor.y, (141 + 32 + index as i32 * 24) * 100, "{id}");
            assert_eq!(editor.x + editor.width, choices.x, "{id}");
            assert_eq!(choices.x + choices.width, (186 + x + width) * 100, "{id}");
            assert_eq!(choices.width, 16 * 100, "{id}");
            assert!(
                choices.x + choices.width / 2 >= editor.x + editor.width,
                "{id}: dropdown center overlaps editor"
            );
        }
    }
    assert!(!trace
        .nodes
        .iter()
        .any(|n| n.id.starts_with("assistant.activity.")));
}

#[test]
fn medicine_checkbox_rows_keep_the_source_seventeen_pixel_hit_height() {
    // Arrange
    let ctx = egui::Context::default();

    // Act
    let trace = render(&ctx, AssistantTab::Protection, true, Vec::new()).0;

    // Assert
    for key in ["life", "thew", "mana", "pet-life"] {
        let id = format!("assistant.medicine.{key}.enabled");
        let rect = trace
            .nodes
            .iter()
            .find(|node| node.id == id)
            .unwrap_or_else(|| panic!("missing {id}"))
            .rect
            .as_ref()
            .unwrap();
        assert_eq!(rect.height, 17 * 100, "{id}");
        let source = trace
            .nodes
            .iter()
            .find(|node| node.id == format!("{id}.source"))
            .unwrap_or_else(|| panic!("missing {id}.source"))
            .rect
            .as_ref()
            .unwrap();
        assert_eq!((source.width, source.height), (377 * 100, 17 * 100), "{id}");
    }
}

#[test]
fn medicine_source_caption_area_toggles_each_checkbox_outside_the_safe_target() {
    for (index, (resource, key)) in [
        (Resource::Life, "life"),
        (Resource::Thew, "thew"),
        (Resource::Mana, "mana"),
        (Resource::PetLife, "pet-life"),
    ]
    .into_iter()
    .enumerate()
    {
        // Arrange: x=180 is inside CheckBox1..4, outside the left 72 px
        // semantic target and outside every overlaid source ComboBox.
        let ctx = egui::Context::default();
        render(&ctx, AssistantTab::Protection, true, Vec::new());
        let point = egui::pos2(186.0 + 180.0, 141.0 + 32.0 + index as f32 * 24.0 + 8.5);

        // Act
        let events = click_at(&ctx, AssistantTab::Protection, true, point);

        // Assert
        assert!(
            matches!(events.as_slice(),[UiEvent::AssistantMedicine(Edit::Enabled(actual,true))] if *actual==resource),
            "{key}"
        );
    }
}

#[test]
fn each_protection_checkbox_emits_only_its_own_typed_edit() {
    for (resource, key) in [
        (Resource::Life, "life"),
        (Resource::Thew, "thew"),
        (Resource::Mana, "mana"),
        (Resource::PetLife, "pet-life"),
    ] {
        // Arrange
        let ctx = egui::Context::default();
        // Act
        let events = click(
            &ctx,
            AssistantTab::Protection,
            true,
            &format!("assistant.medicine.{key}.enabled"),
        );
        // Assert
        assert!(
            matches!(events.as_slice(),[UiEvent::AssistantMedicine(Edit::Enabled(r,true))] if *r==resource)
        );
    }
}

#[test]
fn basic_master_is_a_local_edit_and_not_a_run_command() {
    // Arrange
    let ctx = egui::Context::default();
    // Act
    let events = click(&ctx, AssistantTab::Basic, true, "assistant.medicine.master");
    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::AssistantMedicine(Edit::Master(true))]
    ));
}

#[test]
fn unloaded_configuration_cannot_be_edited() {
    // Arrange
    let ctx = egui::Context::default();
    // Act
    let events = click(
        &ctx,
        AssistantTab::Protection,
        false,
        "assistant.medicine.life.enabled",
    );
    // Assert
    assert!(events.is_empty());
}

#[test]
fn medicine_name_accepts_free_text_not_in_inventory_without_trim_or_fallback() {
    // Arrange
    let ctx = egui::Context::default();
    click(
        &ctx,
        AssistantTab::Protection,
        true,
        "assistant.medicine.life.item",
    );
    // Act
    let (_, events) = render(
        &ctx,
        AssistantTab::Protection,
        true,
        vec![egui::Event::Text(" 自定义符 ".into())],
    );
    // Assert
    assert!(
        matches!(events.as_slice(),[UiEvent::AssistantMedicine(Edit::ItemName(Resource::Life,name))] if name==" 自定义符 ")
    );
}

#[test]
fn editable_dropdown_suggestions_remain_clickable_above_the_owner_window() {
    for (field, index) in [("threshold", 5), ("interval", 3), ("item", 1)] {
        // Arrange
        let ctx = egui::Context::default();
        render(&ctx, AssistantTab::Protection, true, Vec::new());
        let trace = render(&ctx, AssistantTab::Protection, true, Vec::new()).0;
        let id = format!("assistant.medicine.life.{field}");
        let r = trace
            .nodes
            .iter()
            .find(|n| n.id == format!("{id}.choices"))
            .unwrap()
            .rect
            .as_ref()
            .unwrap();
        let point = egui::pos2(
            (r.x + r.width - 800) as f32 / 100.0,
            (r.y + r.height / 2) as f32 / 100.0,
        );
        render(
            &ctx,
            AssistantTab::Protection,
            true,
            vec![egui::Event::PointerMoved(point)],
        );
        for pressed in [true, false] {
            render(
                &ctx,
                AssistantTab::Protection,
                true,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
            );
        }
        let trace = render(&ctx, AssistantTab::Protection, true, Vec::new()).0;
        let point = center(&trace, &format!("{id}.choice.{index}"));
        render(
            &ctx,
            AssistantTab::Protection,
            true,
            vec![egui::Event::PointerMoved(point)],
        );
        // Act
        let mut events = Vec::new();
        for pressed in [true, false] {
            events.extend(
                render(
                    &ctx,
                    AssistantTab::Protection,
                    true,
                    vec![egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    }],
                )
                .1,
            );
        }
        // Assert
        let expected = match field {
            "threshold" => Edit::Threshold(Resource::Life, 60),
            "interval" => Edit::Interval(Resource::Life, 5),
            _ => Edit::ItemName(Resource::Life, "大还丹".into()),
        };
        assert!(
            matches!(events.as_slice(),[UiEvent::AssistantMedicine(edit)] if *edit==expected),
            "{field}"
        );
    }
}

#[test]
fn editable_dropdown_arrow_accepts_pointer_input_at_both_source_edges() {
    for (edge, offset) in [("top", 25), ("bottom", 1_975)] {
        // Arrange: use a fresh context for each edge and target 0.25 px inside
        // the source-sized 20 px arrow strip rather than its forgiving center.
        let ctx = egui::Context::default();
        render(&ctx, AssistantTab::Protection, true, Vec::new());
        let trace = render(&ctx, AssistantTab::Protection, true, Vec::new()).0;
        let id = "assistant.medicine.life.threshold";
        let rect = trace
            .nodes
            .iter()
            .find(|node| node.id == format!("{id}.choices"))
            .expect("missing editable dropdown arrow")
            .rect
            .as_ref()
            .unwrap();
        let point = egui::pos2(
            (rect.x + rect.width / 2) as f32 / 100.0,
            (rect.y + offset) as f32 / 100.0,
        );

        // Act
        click_at(&ctx, AssistantTab::Protection, true, point);
        let trace = render(&ctx, AssistantTab::Protection, true, Vec::new()).0;

        // Assert: the real egui response, not only the semantic trace
        // rectangle, spans the original Delphi control's full 20 px height.
        assert!(
            trace
                .nodes
                .iter()
                .any(|node| node.id == format!("{id}.choice.0")),
            "{edge}-edge click did not open editable dropdown"
        );
    }
}
