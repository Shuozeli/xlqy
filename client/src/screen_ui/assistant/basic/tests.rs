use super::draw;
use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_core::{AssistantSetting, UiEvent};
use xlqy_testkit::{UiPaintTrace, UiRenderTree};

fn render(
    context: &egui::Context,
    show_life: bool,
    events: Vec<egui::Event>,
    server_ready: bool,
) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut trace = UiRenderTree::default();
    let mut ui_events = Vec::new();
    let mut server = crate::assistant::AssistantServerStatus::default();
    if server_ready {
        server.config_editor.apply_server(
            xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
            1,
            Default::default(),
        );
    }
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events,
            ..Default::default()
        },
        |ui| {
            let mut interactive = Vec::new();
            let mut frame = ScreenFrame::new(
                SourcePlane::from_viewport(bounds),
                &mut interactive,
                &mut ui_events,
                &mut trace,
            );
            draw(
                ui,
                &mut frame,
                &server,
                show_life,
                Default::default(),
                Default::default(),
            );
        },
    );
    (trace, ui_events)
}

fn center(trace: &UiRenderTree, id: &str) -> egui::Pos2 {
    let rect = trace
        .nodes
        .iter()
        .find(|node| node.id == id)
        .and_then(|node| node.rect.as_ref())
        .unwrap_or_else(|| panic!("missing {id}"));
    egui::pos2(
        (rect.x + rect.width / 2) as f32 / 100.0,
        (rect.y + rect.height / 2) as f32 / 100.0,
    )
}

fn traced_text<'a>(trace: &'a UiRenderTree, id: &str) -> Option<&'a str> {
    trace
        .nodes
        .iter()
        .find(|node| node.id == id)?
        .paint
        .iter()
        .find_map(|paint| match paint {
            UiPaintTrace::Text { value, .. } => Some(value.as_str()),
            _ => None,
        })
}

#[test]
fn source_basic_checkboxes_publish_their_current_state() {
    // Arrange
    let context = egui::Context::default();

    // Act
    let trace = render(&context, false, vec![], true).0;

    // Assert
    for id in [
        "assistant.activity.0.toggle",
        "assistant.activity.1.toggle",
        "assistant.activity.2.toggle",
        "assistant.activity.3.toggle",
        "assistant.activity.4.toggle",
        "assistant.auto-team.master",
        "assistant.auto-open-package.master",
        "assistant.auto-repair.master",
    ] {
        assert!(
            matches!(traced_text(&trace, id), Some("开" | "关")),
            "missing state for {id}: {:?}",
            traced_text(&trace, id)
        );
    }
    assert_eq!(traced_text(&trace, "assistant.show-life"), Some("关"));
}

#[test]
fn source_life_checkbox_keeps_the_delphi_geometry() {
    // Arrange
    let context = egui::Context::default();

    // Act
    let trace = render(&context, false, vec![], false).0;
    let rect = trace
        .nodes
        .iter()
        .find(|node| node.id == "assistant.show-life")
        .and_then(|node| node.rect.as_ref())
        .expect("show-life semantic control");

    // Assert: Assistant.dfm GroupBox1 (8, 8) + CheckBox15 (200, 96).
    assert_eq!(
        (rect.x, rect.y, rect.width, rect.height),
        (20_800, 10_400, 7_300, 1_700)
    );
}

#[test]
fn source_life_checkbox_emits_a_local_setting_while_server_config_is_unloaded() {
    // Arrange
    let context = egui::Context::default();
    render(&context, false, vec![], false);
    let trace = render(&context, false, vec![], false).0;
    let point = center(&trace, "assistant.show-life");
    render(
        &context,
        false,
        vec![egui::Event::PointerMoved(point)],
        false,
    );

    // Act
    let mut emitted = Vec::new();
    for pressed in [true, false] {
        emitted.extend(
            render(
                &context,
                false,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
                false,
            )
            .1,
        );
    }

    // Assert
    assert!(matches!(
        emitted.as_slice(),
        [UiEvent::AssistantSetting(AssistantSetting::ShowLife)]
    ));
}

#[test]
fn source_auto_team_checkbox_uses_server_config_and_delphi_geometry() {
    // Arrange
    let context = egui::Context::default();
    render(&context, false, vec![], true);
    let trace = render(&context, false, vec![], true).0;
    let point = center(&trace, "assistant.auto-team.master");
    render(
        &context,
        false,
        vec![egui::Event::PointerMoved(point)],
        true,
    );

    // Act
    let mut emitted = Vec::new();
    for pressed in [true, false] {
        emitted.extend(
            render(
                &context,
                false,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
                true,
            )
            .1,
        );
    }

    // Assert: GroupBox1 (8, 8) + CheckBox27 (200, 72).
    let rect = trace
        .nodes
        .iter()
        .find(|node| node.id == "assistant.auto-team.master")
        .and_then(|node| node.rect.as_ref())
        .expect("auto-team semantic control");
    assert_eq!(
        (rect.x, rect.y, rect.width, rect.height),
        (20_800, 8_000, 7_300, 1_700)
    );
    assert!(matches!(
        emitted.as_slice(),
        [UiEvent::AssistantBasic(
            xlqy_core::assistant::basic::Edit::AutoTeam(true)
        )]
    ));
}

#[test]
fn source_maintenance_checkboxes_keep_geometry_and_emit_typed_edits() {
    // Arrange
    let context = egui::Context::default();
    render(&context, false, vec![], true);
    let trace = render(&context, false, vec![], true).0;

    for (id, geometry, expected) in [
        (
            "assistant.auto-repair.master",
            (3_200, 10_400, 8_100, 1_700),
            xlqy_core::assistant::basic::Edit::AutoRepair(true),
        ),
    ] {
        let point = center(&trace, id);
        render(
            &context,
            false,
            vec![egui::Event::PointerMoved(point)],
            true,
        );

        // Act
        let mut emitted = Vec::new();
        for pressed in [true, false] {
            emitted.extend(
                render(
                    &context,
                    false,
                    vec![egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    }],
                    true,
                )
                .1,
            );
        }

        // Assert: GroupBox1 (8, 8) + source CheckBox53/44.
        let rect = trace
            .nodes
            .iter()
            .find(|node| node.id == id)
            .and_then(|node| node.rect.as_ref())
            .unwrap();
        assert_eq!((rect.x, rect.y, rect.width, rect.height), geometry);
        assert!(matches!(
            emitted.as_slice(),
            [UiEvent::AssistantBasic(actual)] if *actual == expected
        ));
    }
}

#[test]
fn source_auto_open_checkbox_keeps_geometry_and_emits_a_typed_edit() {
    // Arrange
    let context = egui::Context::default();
    render(&context, false, vec![], true);
    let trace = render(&context, false, vec![], true).0;
    let point = center(&trace, "assistant.auto-open-package.master");
    render(
        &context,
        false,
        vec![egui::Event::PointerMoved(point)],
        true,
    );

    // Act
    let mut emitted = Vec::new();
    for pressed in [true, false] {
        emitted.extend(
            render(
                &context,
                false,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
                true,
            )
            .1,
        );
    }

    // Assert: GroupBox1 (8, 8) + source CheckBox16 (288, 72).
    let rect = trace
        .nodes
        .iter()
        .find(|node| node.id == "assistant.auto-open-package.master")
        .and_then(|node| node.rect.as_ref())
        .unwrap();
    assert_eq!(
        (rect.x, rect.y, rect.width, rect.height),
        (29_600, 8_000, 7_300, 1_700)
    );
    assert!(matches!(
        emitted.as_slice(),
        [UiEvent::AssistantBasic(
            xlqy_core::assistant::basic::Edit::AutoOpenPackage(true)
        )]
    ));
}

#[test]
fn source_learning_and_settings_controls_keep_the_dfm_geometry() {
    // Arrange
    let context = egui::Context::default();

    // Act
    let trace = render(&context, false, vec![], true).0;

    // Assert: Assistant.dfm GroupBox9/GroupBox15 child coordinates.
    for (id, geometry) in [
        (
            "assistant.learning.discipline",
            (3_200, 17_000, 15_300, 2_000),
        ),
        ("assistant.settings.reload", (23_200, 16_800, 7_500, 2_500)),
        ("assistant.settings.save", (32_000, 16_800, 7_500, 2_500)),
        ("assistant.exchange.kind", (3_200, 24_200, 15_300, 2_000)),
        ("assistant.exchange.start", (23_200, 24_000, 7_500, 2_500)),
        ("assistant.exchange.stop", (32_000, 24_000, 7_500, 2_500)),
    ] {
        let rect = trace
            .nodes
            .iter()
            .find(|node| node.id == id)
            .and_then(|node| node.rect.as_ref())
            .unwrap_or_else(|| panic!("missing source control {id}"));
        assert_eq!((rect.x, rect.y, rect.width, rect.height), geometry);
    }
}

#[test]
fn source_learning_settings_and_exchange_controls_publish_their_visible_labels() {
    // Arrange
    let context = egui::Context::default();

    // Act
    let trace = render(&context, false, vec![], true).0;

    // Assert
    for (id, expected) in [
        ("assistant.learning.discipline", "学习释家技能"),
        ("assistant.settings.reload", "读取设置"),
        ("assistant.settings.save", "保存设置"),
        ("assistant.exchange.kind", "自动兑换谪仙露"),
        ("assistant.exchange.start", "开始兑换"),
        ("assistant.exchange.stop", "停止兑换"),
    ] {
        assert_eq!(
            traced_text(&trace, id),
            Some(expected),
            "missing label for {id}"
        );
    }
}

#[test]
fn source_settings_buttons_emit_file_import_and_export_not_server_commands() {
    // Arrange
    let context = egui::Context::default();
    render(&context, false, vec![], true);
    let trace = render(&context, false, vec![], true).0;

    for (id, expected) in [
        (
            "assistant.settings.reload",
            xlqy_core::assistant::window::WindowCommand::ImportFile,
        ),
        (
            "assistant.settings.save",
            xlqy_core::assistant::window::WindowCommand::ExportFile,
        ),
    ] {
        let point = center(&trace, id);
        render(
            &context,
            false,
            vec![egui::Event::PointerMoved(point)],
            true,
        );

        // Act
        let mut emitted = Vec::new();
        for pressed in [true, false] {
            emitted.extend(
                render(
                    &context,
                    false,
                    vec![egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    }],
                    true,
                )
                .1,
            );
        }

        // Assert
        assert!(matches!(
            emitted.as_slice(),
            [UiEvent::AssistantWindow(
                xlqy_core::assistant::window::WindowEvent::Command(actual)
            )] if *actual == expected
        ));
    }
}

#[test]
fn source_learning_combo_opens_and_emits_the_selected_discipline() {
    // Arrange
    let context = egui::Context::default();
    render(&context, false, vec![], true);
    let trace = render(&context, false, vec![], true).0;
    let combo = center(&trace, "assistant.learning.discipline");
    render(
        &context,
        false,
        vec![egui::Event::PointerMoved(combo)],
        true,
    );
    for pressed in [true, false] {
        render(
            &context,
            false,
            vec![egui::Event::PointerButton {
                pos: combo,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }],
            true,
        );
    }
    let choice_trace = render(&context, false, vec![], true).0;
    let taoist = center(&choice_trace, "assistant.learning.discipline.choice.2");
    render(
        &context,
        false,
        vec![egui::Event::PointerMoved(taoist)],
        true,
    );

    // Act
    let mut emitted = Vec::new();
    for pressed in [true, false] {
        emitted.extend(
            render(
                &context,
                false,
                vec![egui::Event::PointerButton {
                    pos: taoist,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
                true,
            )
            .1,
        );
    }

    // Assert
    assert!(matches!(
        emitted.as_slice(),
        [UiEvent::AssistantLearning(
            xlqy_core::assistant::basic::LearningDiscipline::Taoist
        )]
    ));
}

#[test]
fn source_exchange_combo_opens_and_emits_the_selected_kind() {
    // Arrange
    let context = egui::Context::default();
    render(&context, false, vec![], true);
    let trace = render(&context, false, vec![], true).0;
    let combo = center(&trace, "assistant.exchange.kind");
    render(
        &context,
        false,
        vec![egui::Event::PointerMoved(combo)],
        true,
    );
    for pressed in [true, false] {
        render(
            &context,
            false,
            vec![egui::Event::PointerButton {
                pos: combo,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }],
            true,
        );
    }
    let choices = render(&context, false, vec![], true).0;
    let demon_soul = center(&choices, "assistant.exchange.kind.choice.1");
    render(
        &context,
        false,
        vec![egui::Event::PointerMoved(demon_soul)],
        true,
    );

    // Act
    let mut emitted = Vec::new();
    for pressed in [true, false] {
        emitted.extend(
            render(
                &context,
                false,
                vec![egui::Event::PointerButton {
                    pos: demon_soul,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
                true,
            )
            .1,
        );
    }

    // Assert
    assert!(matches!(
        emitted.as_slice(),
        [UiEvent::AssistantExchangeSelection(
            xlqy_core::assistant::basic::ExchangeKind::DemonSoul
        )]
    ));
}

#[test]
fn source_exchange_buttons_emit_start_and_stop_commands() {
    for (id, expected) in [
        (
            "assistant.exchange.start",
            xlqy_core::assistant::basic::ExchangeCommand::Start(
                xlqy_core::assistant::basic::ExchangeKind::ImmortalDew,
            ),
        ),
        (
            "assistant.exchange.stop",
            xlqy_core::assistant::basic::ExchangeCommand::Stop,
        ),
    ] {
        // Arrange
        let context = egui::Context::default();
        render(&context, false, vec![], true);
        let trace = render(&context, false, vec![], true).0;
        let point = center(&trace, id);
        render(
            &context,
            false,
            vec![egui::Event::PointerMoved(point)],
            true,
        );

        // Act
        let mut emitted = Vec::new();
        for pressed in [true, false] {
            emitted.extend(
                render(
                    &context,
                    false,
                    vec![egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    }],
                    true,
                )
                .1,
            );
        }

        // Assert
        assert!(matches!(
            emitted.as_slice(),
            [UiEvent::AssistantExchange(actual)] if *actual == expected
        ));
    }
}

#[test]
fn auto_capture_checkbox_sits_right_of_auto_repair_and_emits_a_typed_edit() {
    // Arrange
    let context = egui::Context::default();
    render(&context, false, vec![], true);
    let trace = render(&context, false, vec![], true).0;
    let point = center(&trace, "assistant.auto-capture.master");
    render(
        &context,
        false,
        vec![egui::Event::PointerMoved(point)],
        true,
    );

    // Act
    let mut emitted = Vec::new();
    for pressed in [true, false] {
        emitted.extend(
            render(
                &context,
                false,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
                true,
            )
            .1,
        );
    }

    // Assert: the GroupBox1 cell that 自动鉴定 had, page (120, 104).
    let rect = trace
        .nodes
        .iter()
        .find(|node| node.id == "assistant.auto-capture.master")
        .and_then(|node| node.rect.as_ref())
        .unwrap();
    assert_eq!(
        (rect.x, rect.y, rect.width, rect.height),
        (12_000, 10_400, 7_300, 1_700)
    );
    assert!(matches!(
        emitted.as_slice(),
        [UiEvent::AssistantBasic(
            xlqy_core::assistant::basic::Edit::AutoCapture(true)
        )]
    ));
}

#[test]
fn auto_open_treasure_checkbox_sits_right_of_show_life_and_emits_a_typed_edit() {
    let context = egui::Context::default();
    render(&context, false, vec![], true);
    let trace = render(&context, false, vec![], true).0;
    let point = center(&trace, "assistant.auto-open-treasure.master");
    render(
        &context,
        false,
        vec![egui::Event::PointerMoved(point)],
        true,
    );

    let mut emitted = Vec::new();
    for pressed in [true, false] {
        emitted.extend(
            render(
                &context,
                false,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
                true,
            )
            .1,
        );
    }

    let rect = trace
        .nodes
        .iter()
        .find(|node| node.id == "assistant.auto-open-treasure.master")
        .and_then(|node| node.rect.as_ref())
        .unwrap();
    assert_eq!(
        (rect.x, rect.y, rect.width, rect.height),
        (29_600, 10_400, 8_900, 1_700)
    );
    assert!(matches!(
        emitted.as_slice(),
        [UiEvent::AssistantBasic(
            xlqy_core::assistant::basic::Edit::AutoOpenTreasure(true)
        )]
    ));
}
