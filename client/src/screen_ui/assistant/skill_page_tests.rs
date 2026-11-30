use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_core::{AssistantModel, AssistantTab};
use xlqy_testkit::{UiPaintTrace, UiRenderTree};

fn render(
    context: &egui::Context,
    input: Vec<egui::Event>,
    initialized: bool,
) -> (UiRenderTree, Vec<xlqy_core::UiEvent>) {
    let mut server = crate::assistant::AssistantServerStatus::default();
    server.config_editor.initialized = initialized;
    render_with(context, input, &server)
}

fn render_with(
    context: &egui::Context,
    input: Vec<egui::Event>,
    server: &crate::assistant::AssistantServerStatus,
) -> (UiRenderTree, Vec<xlqy_core::UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut model = AssistantModel::default();
    model.runtime.selected_tab = AssistantTab::Skills;
    let data = xlqy_core::project_assistant(&model);
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let _ = context.run_ui(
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
            super::window::draw(context, &mut frame, &Default::default(), &data, server);
            context.move_to_top(crate::screen_ui::root::window_layer_id(
                xlqy_core::WindowId::Assistant,
            ));
        },
    );
    (trace, events)
}

fn click(context: &egui::Context, id: &str, initialized: bool) -> Vec<xlqy_core::UiEvent> {
    render(context, Vec::new(), initialized);
    let trace = render(context, Vec::new(), initialized).0;
    let r = trace
        .nodes
        .iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .rect
        .as_ref()
        .unwrap();
    let pos = egui::pos2(
        (r.x + r.width / 2) as f32 / 100.0,
        (r.y + r.height / 2) as f32 / 100.0,
    );
    render(context, vec![egui::Event::PointerMoved(pos)], initialized);
    let mut events = Vec::new();
    for pressed in [true, false] {
        events.extend(
            render(
                context,
                vec![egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Default::default(),
                }],
                initialized,
            )
            .1,
        );
    }
    events
}

#[test]
fn source_skill_page_every_row_dropdown_delivers_each_of_ten_actual_pointer_choices() {
    use xlqy_core::{assistant::AssistantSkillEdit as Edit, AssistantQuickSlot, UiEvent};
    for (support, group, count) in [(false, "attack", 6), (true, "buff", 4)] {
        for index in 0..count {
            for key in AssistantQuickSlot::ALL {
                // Arrange: same complete window, including its fixed footer.
                let context = egui::Context::default();
                click(
                    &context,
                    &format!("assistant.skill.{group}.{index}.select"),
                    true,
                );
                // Act: real egui pointer events, not a semantic dispatch shortcut.
                let events = click(
                    &context,
                    &format!("assistant.skill.{group}.{index}.choice.{}", key.index()),
                    true,
                );
                // Assert
                assert!(
                    matches!(events.as_slice(), [UiEvent::AssistantSkill(actual)] if *actual == Edit::Select { support, index, key }),
                    "{group}/{index}/{}",
                    key.index()
                );
            }
        }
    }
}

#[test]
fn source_interval_dropdowns_match_each_dfm_choice_list() {
    let attack = (1..=10).map(|value| value.to_string()).collect::<Vec<_>>();
    let long_support = (1..=6)
        .map(|value| (value * 100).to_string())
        .collect::<Vec<_>>();
    for (group, index, expected) in [
        ("attack", 0, &attack),
        ("buff", 0, &long_support),
        ("buff", 1, &long_support),
        ("buff", 2, &long_support),
        ("buff", 3, &long_support),
    ] {
        // Arrange
        let context = egui::Context::default();
        let id = format!("assistant.skill.{group}.{index}.interval");
        click(&context, &format!("{id}.choices"), true);

        // Act
        let trace = render(&context, Vec::new(), true).0;
        let mut choices = trace
            .nodes
            .iter()
            .filter_map(|node| {
                let suffix = node.id.strip_prefix(&format!("{id}.choice."))?;
                let index = suffix.parse::<usize>().ok()?;
                let value = node.paint.iter().find_map(|paint| match paint {
                    UiPaintTrace::Text { value, .. } => Some(value.clone()),
                    _ => None,
                })?;
                Some((index, value))
            })
            .collect::<Vec<_>>();
        choices.sort_by_key(|(index, _)| *index);

        // Assert: Assistant.dfm ComboBox61..66 list 1..10 and ComboBox81..84
        // (including the fourth support row, Assistant.dfm:865-882) 100..600.
        assert_eq!(
            choices
                .into_iter()
                .map(|(_, value)| value)
                .collect::<Vec<_>>(),
            *expected,
            "{group}/{index} diverged from Assistant.dfm"
        );
    }
}

#[test]
fn source_skill_page_each_checkbox_emits_its_own_enabled_row() {
    use xlqy_core::{assistant::AssistantSkillEdit as Edit, UiEvent};
    for (support, group, count) in [(false, "attack", 6), (true, "buff", 4)] {
        for index in 0..count {
            // Arrange
            let context = egui::Context::default();
            // Act
            let events = click(
                &context,
                &format!("assistant.skill.{group}.{index}.toggle"),
                true,
            );
            // Assert
            assert!(
                matches!(events.as_slice(), [UiEvent::AssistantSkill(actual)] if *actual == Edit::Enabled { support, index, enabled:true })
            );
        }
    }
}

#[test]
fn source_skill_checkbox_hit_regions_match_the_dfm_and_never_overlap() {
    // Arrange: render the complete source-sized skill page so the check uses
    // the same font, scale and enclosing window as the browser runtime.
    let context = egui::Context::default();

    // Act
    let trace = render(&context, Vec::new(), true).0;

    // Assert: Assistant.dfm CheckBox5..10 and CheckBox23..26 are all exactly
    // 81x17.  A wrapped egui label must not enlarge the click target into the
    // next 24-pixel row, where one pointer press could select the wrong slot.
    for (group, count) in [("attack", 6), ("buff", 4)] {
        let mut previous_bottom = None;
        for index in 0..count {
            let id = format!("assistant.skill.{group}.{index}.toggle");
            let rect = trace
                .nodes
                .iter()
                .find(|node| node.id == id)
                .unwrap_or_else(|| panic!("missing {id}"))
                .rect
                .as_ref()
                .unwrap();
            assert_eq!(
                (rect.width, rect.height),
                (8100, 1700),
                "{id} diverged from Assistant.dfm"
            );
            if let Some(bottom) = previous_bottom {
                assert!(rect.y >= bottom, "overlapping source rows at {id}");
            }
            previous_bottom = Some(rect.y + rect.height);
        }
    }
}

#[test]
fn source_skill_selectors_keep_their_distinct_dfm_widths() {
    // Arrange
    let context = egui::Context::default();
    render(&context, Vec::new(), true);

    // Act
    let trace = render(&context, Vec::new(), true).0;

    // Assert: ComboBox51..56 are 90x20, while ComboBox71..74 are 89x20.
    for (group, count, width) in [("attack", 6, 9_000), ("buff", 4, 8_900)] {
        for index in 0..count {
            let id = format!("assistant.skill.{group}.{index}.select");
            let rect = trace
                .nodes
                .iter()
                .find(|node| node.id == id)
                .unwrap_or_else(|| panic!("missing {id}"))
                .rect
                .as_ref()
                .unwrap();
            assert_eq!((rect.width, rect.height), (width, 2_000), "{id}");
        }
    }
}

#[test]
fn last_support_key_choice_does_not_overlap_its_combo_button() {
    // Arrange: the last source row opens upward near the fixed footer.
    let context = egui::Context::default();
    click(&context, "assistant.skill.buff.3.select", true);

    // Act
    let trace = render(&context, Vec::new(), true).0;
    let rect = |id: &str| {
        trace
            .nodes
            .iter()
            .find(|node| node.id == id)
            .unwrap_or_else(|| panic!("missing {id}"))
            .rect
            .as_ref()
            .unwrap()
    };
    let choice = rect("assistant.skill.buff.3.choice.9");
    let button = rect("assistant.skill.buff.3.select");

    // Assert: the center of a real F10 menu item must not also activate the
    // owner button and close the popup without selecting anything.
    assert!(
        choice.y + choice.height <= button.y || choice.y >= button.y + button.height,
        "F10 choice overlaps owner button: choice={choice:?}, button={button:?}"
    );
}

#[test]
fn source_interval_dropdown_semantic_target_uses_the_unobstructed_arrow() {
    // Arrange
    let context = egui::Context::default();

    // Act
    let trace = render(&context, Vec::new(), true).0;
    let rect = |id: &str| {
        trace
            .nodes
            .iter()
            .find(|node| node.id == id)
            .unwrap_or_else(|| panic!("missing {id}"))
            .rect
            .as_ref()
            .unwrap()
    };
    let choices = rect("assistant.skill.attack.0.interval.choices");
    let editor = rect("assistant.skill.attack.0.interval");
    let choices_center_x = choices.x + choices.width / 2;

    // Assert: a semantic center click must reach the dropdown arrow instead
    // of the numeric editor that is layered over the rest of the combobox.
    assert!(
        choices_center_x >= editor.x + editor.width,
        "interval dropdown target overlaps editor: choices={choices:?}, editor={editor:?}"
    );
}

#[test]
fn source_skill_page_uninitialized_checkbox_cannot_edit() {
    // Arrange
    let context = egui::Context::default();
    // Act
    let events = click(&context, "assistant.skill.attack.0.toggle", false);
    // Assert
    assert!(events.is_empty());
}

#[test]
fn source_skill_page_exposes_all_ten_key_and_interval_controls_inside_page() {
    // Arrange: the actual source-sized tool window and a fresh empty profile.
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut model = AssistantModel::default();
    model.runtime.selected_tab = AssistantTab::Skills;
    let data = xlqy_core::project_assistant(&model);
    let mut server = crate::assistant::AssistantServerStatus::default();
    server.config_editor.initialized = true;
    let mut trace = UiRenderTree::default();
    // Act
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |_| {
            let mut interactive = Vec::new();
            let mut events = Vec::new();
            let mut frame = ScreenFrame::new(
                SourcePlane::from_viewport(bounds),
                &mut interactive,
                &mut events,
                &mut trace,
            );
            super::window::draw(&context, &mut frame, &Default::default(), &data, &server);
        },
    );
    // Assert: controls must be usable without scrolling under the fixed footer.
    let page = trace
        .nodes
        .iter()
        .find(|n| n.id == "assistant.page")
        .unwrap()
        .rect
        .as_ref()
        .unwrap();
    for (group, count) in [("attack", 6), ("buff", 4)] {
        for index in 0..count {
            for suffix in ["select", "interval"] {
                let id = format!("assistant.skill.{group}.{index}.{suffix}");
                let node = trace
                    .nodes
                    .iter()
                    .find(|n| n.id == id)
                    .unwrap_or_else(|| panic!("missing {id}"));
                let r = node.rect.as_ref().unwrap();
                assert!(
                    r.x >= page.x
                        && r.y >= page.y
                        && r.x + r.width <= page.x + page.width
                        && r.y + r.height <= page.y + page.height,
                    "clipped {id}"
                );
            }
        }
    }
}

fn select_labels(trace: &UiRenderTree, group: &str, count: usize) -> Vec<String> {
    (0..count)
        .map(|index| {
            let id = format!("assistant.skill.{group}.{index}.select");
            let node = trace
                .nodes
                .iter()
                .find(|node| node.id == id)
                .unwrap_or_else(|| panic!("missing {id}"));
            node.paint
                .iter()
                .find_map(|paint| match paint {
                    UiPaintTrace::Text { value, .. } => Some(value.clone()),
                    _ => None,
                })
                .unwrap_or_default()
        })
        .collect()
}

#[test]
fn unstored_rows_show_the_source_first_open_keys_f1_to_f10() {
    // Arrange: no skill row has ever been stored for this character.
    let context = egui::Context::default();
    render(&context, Vec::new(), true);

    // Act
    let trace = render(&context, Vec::new(), true).0;

    // Assert: Assistant.cpp:139-148 ItemIndex 0..5 and 6..9.
    assert_eq!(
        select_labels(&trace, "attack", 6),
        ["F1", "F2", "F3", "F4", "F5", "F6"]
    );
    assert_eq!(select_labels(&trace, "buff", 4), ["F7", "F8", "F9", "F10"]);
}

#[test]
fn stored_rows_keep_their_saved_key_and_a_keyless_legacy_row_reads_unconfigured() {
    // Arrange
    let context = egui::Context::default();
    let mut server = crate::assistant::AssistantServerStatus::default();
    server.config_editor.initialized = true;
    let slot = |quick_slot| xlqy_wire::AssistantSkillSlotState {
        disabled: false,
        quick_slot,
        skill_id: String::new(),
        min_interval_ms: 3_000,
        condition: Default::default(),
    };
    server.config_editor.draft.attack_skills = vec![slot(Some(4)), slot(None)];
    render_with(&context, Vec::new(), &server);

    // Act
    let trace = render_with(&context, Vec::new(), &server).0;

    // Assert: saved F5 kept, keyless row 未配置, unstored rows use defaults.
    assert_eq!(
        select_labels(&trace, "attack", 6),
        ["F5", "未配置", "F3", "F4", "F5", "F6"]
    );
}
