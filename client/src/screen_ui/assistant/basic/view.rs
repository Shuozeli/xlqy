use crate::{assistant, screen_ui::frame::ScreenFrame};
use bevy_egui::egui;

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    server: &assistant::AssistantServerStatus,
    show_life: bool,
    learning_discipline: xlqy_core::assistant::basic::LearningDiscipline,
    exchange_kind: xlqy_core::assistant::basic::ExchangeKind,
) {
    let origin = ui.max_rect().min;
    let s = frame.plane.scale;
    let rect =
        |x, y, w, h| egui::Rect::from_min_size(origin + egui::vec2(x, y) * s, egui::vec2(w, h) * s);
    ui.painter().rect_stroke(
        rect(8.0, 8.0, 409.0, 129.0),
        0.0,
        egui::Stroke::new(s, egui::Color32::GRAY),
        egui::StrokeKind::Inside,
    );
    ui.put(rect(20.0, 2.0, 64.0, 14.0), egui::Label::new(xlqy_core::tr!("基本功能")));
    ui.add_enabled_ui(server.config_editor.editable(), |ui| {
        // Original GroupBox1 child positions. Unimplemented functions are not
        // presented as working checkboxes.
        for (kind, name, x, y) in [
            (4, xlqy_core::tr!("自动打怪"), 32.0, 32.0),
            (0, xlqy_core::tr!("自动拾取"), 120.0, 32.0),
            (2, xlqy_core::tr!("自动采集"), 32.0, 56.0),
            (3, xlqy_core::tr!("自动挖矿"), 120.0, 56.0),
            (1, xlqy_core::tr!("自动剥取"), 208.0, 56.0),
        ] {
            let mut checked = server.config_editor.activity_enabled(kind);
            let source_rect = rect(x, y, 81.0, 17.0);
            let response = super::super::source_controls::source_checkbox(
                ui,
                source_rect,
                &format!("assistant.activity.{kind}.toggle.control"),
                &mut checked,
                name,
                s,
            );
            super::super::source_controls::observe_at(
                frame,
                &format!("assistant.activity.{kind}.toggle"),
                source_rect,
                if checked { xlqy_core::tr!("开") } else { xlqy_core::tr!("关") },
                ui.is_enabled(),
            );
            if response.changed() {
                frame
                    .events
                    .push(xlqy_core::UiEvent::AssistantActivityEnabled {
                        kind,
                        enabled: checked,
                    });
            }
        }
        super::super::medicine::master(
            ui,
            frame,
            rect(208.0, 32.0, 81.0, 17.0),
            server.config_editor.draft.medicine.enabled,
        );
        super::super::protection::masters(ui, frame, origin, &server.config_editor.draft);
        super::super::chat::master(
            ui,
            frame,
            rect(120.0, 80.0, 73.0, 17.0),
            server.config_editor.draft.chat.enabled,
        );
        let mut auto_team = server.config_editor.draft.auto_team;
        let source_rect = rect(208.0, 80.0, 73.0, 17.0);
        let response = super::super::source_controls::source_checkbox(
            ui,
            source_rect,
            "assistant.auto-team.master.control",
            &mut auto_team,
            xlqy_core::tr!("自动组队"),
            s,
        );
        super::super::source_controls::observe_at(
            frame,
            "assistant.auto-team.master",
            source_rect,
            if auto_team { xlqy_core::tr!("开") } else { xlqy_core::tr!("关") },
            ui.is_enabled(),
        );
        if response.changed() {
            frame.events.push(xlqy_core::UiEvent::AssistantBasic(
                xlqy_core::assistant::basic::Edit::AutoTeam(auto_team),
            ));
        }
        let mut auto_open_package = server.config_editor.draft.auto_open_package;
        let source_rect = rect(296.0, 80.0, 73.0, 17.0);
        let response = super::super::source_controls::source_checkbox(
            ui,
            source_rect,
            "assistant.auto-open-package.master.control",
            &mut auto_open_package,
            xlqy_core::tr!("自动开包"),
            s,
        );
        super::super::source_controls::observe_at(
            frame,
            "assistant.auto-open-package.master",
            source_rect,
            if auto_open_package { xlqy_core::tr!("开") } else { xlqy_core::tr!("关") },
            ui.is_enabled(),
        );
        if response.changed() {
            frame.events.push(xlqy_core::UiEvent::AssistantBasic(
                xlqy_core::assistant::basic::Edit::AutoOpenPackage(auto_open_package),
            ));
        }
        let mut auto_repair = server.config_editor.draft.auto_repair;
        let source_rect = rect(32.0, 104.0, 81.0, 17.0);
        let response = super::super::source_controls::source_checkbox(
            ui,
            source_rect,
            "assistant.auto-repair.master.control",
            &mut auto_repair,
            xlqy_core::tr!("自动修理"),
            s,
        );
        super::super::source_controls::observe_at(
            frame,
            "assistant.auto-repair.master",
            source_rect,
            if auto_repair { xlqy_core::tr!("开") } else { xlqy_core::tr!("关") },
            ui.is_enabled(),
        );
        if response.changed() {
            frame.events.push(xlqy_core::UiEvent::AssistantBasic(
                xlqy_core::assistant::basic::Edit::AutoRepair(auto_repair),
            ));
        }
        let mut auto_identify = server.config_editor.draft.auto_identify;
        let source_rect = rect(120.0, 104.0, 73.0, 17.0);
        let response = super::super::source_controls::source_checkbox(
            ui,
            source_rect,
            "assistant.auto-identify.master.control",
            &mut auto_identify,
            xlqy_core::tr!("自动鉴定"),
            s,
        );
        super::super::source_controls::observe_at(
            frame,
            "assistant.auto-identify.master",
            source_rect,
            if auto_identify { xlqy_core::tr!("开") } else { xlqy_core::tr!("关") },
            ui.is_enabled(),
        );
        if response.changed() {
            frame.events.push(xlqy_core::UiEvent::AssistantBasic(
                xlqy_core::assistant::basic::Edit::AutoIdentify(auto_identify),
            ));
        }
        // Remake-only 自动捕捉 (no original control): the free GroupBox1 cell
        // (288, 96) right of 生命显示, i.e. page (296, 104).
        let mut auto_capture = server.config_editor.draft.auto_capture;
        let source_rect = rect(296.0, 104.0, 73.0, 17.0);
        let response = super::super::source_controls::source_checkbox(
            ui,
            source_rect,
            "assistant.auto-capture.master.control",
            &mut auto_capture,
            xlqy_core::tr!("自动捕捉"),
            s,
        );
        super::super::source_controls::observe_at(
            frame,
            "assistant.auto-capture.master",
            source_rect,
            if auto_capture { xlqy_core::tr!("开") } else { xlqy_core::tr!("关") },
            ui.is_enabled(),
        );
        if response.changed() {
            frame.events.push(xlqy_core::UiEvent::AssistantBasic(
                xlqy_core::assistant::basic::Edit::AutoCapture(auto_capture),
            ));
        }
    });
    // Assistant.dfm CheckBox15: GroupBox1 child (200, 96), which resolves to
    // page coordinates (208, 104). Assistant.cpp copies CheckBox15 into
    // GpOption->m_DrawLifeNum only on ApplyToIniFile; the checkbox remains a
    // local form draft while server settings are loading or conflicted.
    let mut checked = show_life;
    let source_rect = rect(208.0, 104.0, 73.0, 17.0);
    let response = super::super::source_controls::source_checkbox(
        ui,
        source_rect,
        "assistant.show-life.control",
        &mut checked,
        xlqy_core::tr!("生命显示"),
        s,
    );
    super::super::source_controls::observe_at(
        frame,
        "assistant.show-life",
        source_rect,
        if checked { xlqy_core::tr!("开") } else { xlqy_core::tr!("关") },
        true,
    );
    if response.changed() {
        frame.events.push(xlqy_core::UiEvent::AssistantSetting(
            xlqy_core::AssistantSetting::ShowLife,
        ));
    }

    group(ui, rect(8.0, 144.0, 201.0, 65.0), xlqy_core::tr!("学习助手"), s);
    let learning_rect = rect(32.0, 170.0, 153.0, 20.0);
    let mut selected = learning_discipline;
    let parent_layer = ui.layer_id();
    ui.scope_builder(egui::UiBuilder::new().max_rect(learning_rect), |ui| {
        ui.set_min_size(learning_rect.size());
        egui::ComboBox::from_id_salt("assistant.learning.discipline.combo")
            .width(145.0 * s)
            .selected_text(xlqy_core::i18n::tr_ui(selected.label()))
            .show_ui(ui, |ui| {
                // egui only nests layers of the same order (debug assert otherwise).
                if parent_layer.order == ui.layer_id().order {
                    ui.ctx().set_sublayer(parent_layer, ui.layer_id());
                }
                for (index, discipline) in xlqy_core::assistant::basic::LearningDiscipline::ALL
                    .into_iter()
                    .enumerate()
                {
                    let response =
                        ui.selectable_value(&mut selected, discipline, xlqy_core::i18n::tr_ui(discipline.label()));
                    super::super::source_controls::observe(
                        frame,
                        &format!("assistant.learning.discipline.choice.{index}"),
                        &response,
                        xlqy_core::i18n::tr_ui(discipline.label()),
                        ui.is_enabled(),
                    );
                }
            });
    });
    super::super::source_controls::observe_at(
        frame,
        "assistant.learning.discipline",
        learning_rect,
        xlqy_core::i18n::tr_ui(selected.label()),
        true,
    );
    if selected != learning_discipline {
        frame
            .events
            .push(xlqy_core::UiEvent::AssistantLearning(selected));
    }

    group(ui, rect(216.0, 144.0, 201.0, 65.0), xlqy_core::tr!("设置助手"), s);
    source_button(
        ui,
        frame,
        "assistant.settings.reload",
        rect(232.0, 168.0, 75.0, 25.0),
        xlqy_core::tr!("读取设置"),
        server.config_editor.initialized && !server.config_editor.saving,
        xlqy_core::assistant::window::WindowCommand::ImportFile,
    );
    source_button(
        ui,
        frame,
        "assistant.settings.save",
        rect(320.0, 168.0, 75.0, 25.0),
        xlqy_core::tr!("保存设置"),
        server.config_editor.initialized && !server.config_editor.saving,
        xlqy_core::assistant::window::WindowCommand::ExportFile,
    );

    group(ui, rect(8.0, 216.0, 409.0, 65.0), xlqy_core::tr!("兑换助手"), s);
    let exchange_rect = rect(32.0, 242.0, 153.0, 20.0);
    let mut selected_exchange = exchange_kind;
    let parent_layer = ui.layer_id();
    ui.scope_builder(egui::UiBuilder::new().max_rect(exchange_rect), |ui| {
        ui.set_min_size(exchange_rect.size());
        egui::ComboBox::from_id_salt("assistant.exchange.kind.combo")
            .width(145.0 * s)
            .selected_text(xlqy_core::i18n::tr_ui(selected_exchange.label()))
            .show_ui(ui, |ui| {
                // egui only nests layers of the same order (debug assert otherwise).
                if parent_layer.order == ui.layer_id().order {
                    ui.ctx().set_sublayer(parent_layer, ui.layer_id());
                }
                for (index, kind) in xlqy_core::assistant::basic::ExchangeKind::ALL
                    .into_iter()
                    .enumerate()
                {
                    let response = ui.selectable_value(&mut selected_exchange, kind, xlqy_core::i18n::tr_ui(kind.label()));
                    super::super::source_controls::observe(
                        frame,
                        &format!("assistant.exchange.kind.choice.{index}"),
                        &response,
                        xlqy_core::i18n::tr_ui(kind.label()),
                        ui.is_enabled(),
                    );
                }
            });
    });
    super::super::source_controls::observe_at(
        frame,
        "assistant.exchange.kind",
        exchange_rect,
        xlqy_core::i18n::tr_ui(selected_exchange.label()),
        true,
    );
    if selected_exchange != exchange_kind {
        frame
            .events
            .push(xlqy_core::UiEvent::AssistantExchangeSelection(
                selected_exchange,
            ));
    }
    exchange_button(
        ui,
        frame,
        "assistant.exchange.start",
        rect(232.0, 240.0, 75.0, 25.0),
        xlqy_core::tr!("开始兑换"),
        xlqy_core::assistant::basic::ExchangeCommand::Start(selected_exchange),
    );
    exchange_button(
        ui,
        frame,
        "assistant.exchange.stop",
        rect(320.0, 240.0, 75.0, 25.0),
        xlqy_core::tr!("停止兑换"),
        xlqy_core::assistant::basic::ExchangeCommand::Stop,
    );
    ui.allocate_rect(rect(0.0, 0.0, 427.0, 281.0), egui::Sense::hover());
}

fn group(ui: &mut egui::Ui, rect: egui::Rect, title: &str, scale: f32) {
    ui.painter().rect_stroke(
        rect,
        0.0,
        egui::Stroke::new(scale, egui::Color32::GRAY),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.min + egui::vec2(12.0, -6.0) * scale,
        egui::Align2::LEFT_TOP,
        title,
        crate::screen_ui::fonts::source(scale),
        egui::Color32::BLACK,
    );
}

#[allow(clippy::too_many_arguments)]
fn source_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: egui::Rect,
    label: &str,
    enabled: bool,
    command: xlqy_core::assistant::window::WindowCommand,
) {
    let response = ui.put(
        rect,
        egui::Button::new(label).sense(if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        }),
    );
    super::super::source_controls::observe(frame, id, &response, label, enabled);
    if enabled && response.clicked() {
        frame.events.push(xlqy_core::UiEvent::AssistantWindow(
            xlqy_core::assistant::window::WindowEvent::Command(command),
        ));
    }
}

fn exchange_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: egui::Rect,
    label: &str,
    command: xlqy_core::assistant::basic::ExchangeCommand,
) {
    let response = ui.put(rect, egui::Button::new(label));
    super::super::source_controls::observe(frame, id, &response, label, true);
    if response.clicked() {
        frame
            .events
            .push(xlqy_core::UiEvent::AssistantExchange(command));
    }
}
