use super::super::source_controls::{
    editable, observe, observe_composite_checkbox, source_checkbox,
};
use crate::screen_ui::frame::ScreenFrame;
use bevy_egui::egui;
use xlqy_core::{
    assistant::protection::{Color, Edit, Resource},
    UiEvent,
};
use xlqy_wire::AssistantConfigState;

fn checkbox(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    rect: egui::Rect,
    key: &str,
    label: &str,
    value: bool,
    edit: impl FnOnce(bool) -> Edit,
) {
    let mut checked = value;
    let response = source_checkbox(
        ui,
        rect,
        &format!("{key}.control"),
        &mut checked,
        label,
        frame.plane.scale,
    );
    observe(
        frame,
        key,
        &response,
        if checked { xlqy_core::tr!("开") } else { xlqy_core::tr!("关") },
        ui.is_enabled(),
    );
    if response.changed() {
        frame
            .events
            .push(UiEvent::AssistantProtection(edit(checked)));
    }
}

fn composite_checkbox(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    source_rect: egui::Rect,
    target_rect: egui::Rect,
    key: &str,
    label: &str,
    value: bool,
    edit: impl FnOnce(bool) -> Edit,
) {
    let mut checked = value;
    let response = source_checkbox(
        ui,
        source_rect,
        &format!("{key}.control"),
        &mut checked,
        label,
        frame.plane.scale,
    );
    observe_composite_checkbox(
        frame,
        key,
        &response,
        target_rect,
        if checked { xlqy_core::tr!("开") } else { xlqy_core::tr!("关") },
        ui.is_enabled(),
    );
    if response.changed() {
        frame
            .events
            .push(UiEvent::AssistantProtection(edit(checked)));
    }
}

pub fn masters(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    origin: egui::Pos2,
    config: &AssistantConfigState,
) {
    let s = frame.plane.scale;
    for (key, label, x, y, enabled, edit) in [
        (
            "meditation",
            xlqy_core::tr!("自动打坐"),
            296.0,
            32.0,
            config.meditation.enabled,
            Edit::MeditationMaster as fn(bool) -> Edit,
        ),
        (
            "escape",
            xlqy_core::tr!("自动逃跑"),
            296.0,
            56.0,
            config.escape.enabled,
            Edit::EscapeMaster,
        ),
        (
            "auto-mount",
            xlqy_core::tr!("自动坐骑"),
            32.0,
            80.0,
            config.auto_mount,
            Edit::AutoMount,
        ),
    ] {
        checkbox(
            ui,
            frame,
            egui::Rect::from_min_size(origin + egui::vec2(x, y) * s, egui::vec2(73.0, 17.0) * s),
            &format!("assistant.{key}.master"),
            label,
            enabled,
            edit,
        );
    }
}

pub fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, config: &AssistantConfigState) {
    let origin = ui.max_rect().min;
    let s = frame.plane.scale;
    let rect =
        |x, y, w, h| egui::Rect::from_min_size(origin + egui::vec2(x, y) * s, egui::vec2(w, h) * s);
    // Assistant.dfm GroupBox3 and GroupBox4, coordinates relative to protection page.
    for (x, w, label) in [(8.0, 265.0, xlqy_core::tr!("自动打坐")), (280.0, 137.0, xlqy_core::tr!("自动逃跑"))] {
        super::super::source_controls::glass_group_box(ui, rect(x, 144.0, w, 121.0), s);
        ui.put(rect(x + 12.0, 138.0, 64.0, 14.0), egui::Label::new(label));
    }
    let choices = (1..10).map(|v| (v * 10).to_string()).collect::<Vec<_>>();
    for (index, (resource, key, label, rule)) in [
        (Resource::Life, "life", "生命", &config.meditation.life),
        (Resource::Thew, "thew", "体力", &config.meditation.thew),
        (Resource::Mana, "mana", xlqy_core::tr!("法力"), &config.meditation.mana),
        (
            Resource::PetLife,
            "pet-life",
            xlqy_core::tr!("宠血"),
            &config.meditation.pet_life,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 164.0 + index as f32 * 25.0;
        composite_checkbox(
            ui,
            frame,
            rect(24.0, y, 201.0, 17.0),
            rect(24.0, y, 72.0, 17.0),
            &format!("assistant.meditation.{key}.enabled"),
            &xlqy_core::tr!(fmt "{label}少于"),
            rule.enabled,
            |v| Edit::MeditationEnabled(resource, v),
        );
        // Assistant.dfm places this label inside CheckBox11..14. Keep it
        // paint-only so the exposed caption remains part of the checkbox hit
        // region while ComboBox41..44 retain their own interaction.
        let label_rect = rect(145.0, y - 1.0, 110.0, 20.0);
        ui.painter().text(
            label_rect.left_center(),
            egui::Align2::LEFT_CENTER,
            xlqy_core::tr!("% 时自动打坐"),
            crate::screen_ui::fonts::source(s),
            ui.visuals().text_color(),
        );
        if let Some(value) = editable(
            ui,
            frame,
            &format!("assistant.meditation.{key}.threshold"),
            rect(96.0, y - 1.0, 49.0, 20.0),
            &rule.threshold_percent.to_string(),
            &choices,
            Some(rule.threshold_percent),
        ) {
            if let Ok(value) = value.parse() {
                frame
                    .events
                    .push(UiEvent::AssistantProtection(Edit::MeditationThreshold(
                        resource, value,
                    )));
            }
        }
    }
    ui.put(
        rect(282.0, 252.0, 133.0, 13.0),
        egui::Label::new(egui::RichText::new(xlqy_core::tr!("关掉逃跑仍跳过勾选色")).size(10.0 * s)),
    )
    .on_hover_text(xlqy_core::tr!("关闭自动逃跑后，仍会跳过这里勾选的颜色。想打该颜色，请取消勾选。"));
    for (index, (color, key, label, width, value)) in [
        (
            Color::Green,
            "green",
            xlqy_core::tr!("遇绿怪逃跑"),
            92.0,
            config.escape.green,
        ),
        (Color::Blue, "blue", xlqy_core::tr!("遇蓝怪逃跑"), 97.0, config.escape.blue),
        (
            Color::Purple,
            "purple",
            xlqy_core::tr!("遇紫怪逃跑"),
            97.0,
            config.escape.purple,
        ),
        (Color::Gold, "gold", xlqy_core::tr!("遇金怪逃跑"), 97.0, config.escape.gold),
    ]
    .into_iter()
    .enumerate()
    {
        checkbox(
            ui,
            frame,
            rect(296.0, 163.0 + index as f32 * 24.0, width, 17.0),
            &format!("assistant.escape.{key}.enabled"),
            label,
            value,
            |v| Edit::EscapeColor(color, v),
        );
    }
    checkbox(
        ui,
        frame,
        rect(24.0, 275.0, 65.0, 17.0),
        "assistant.efficiency.enabled",
        xlqy_core::tr!("效率保护"),
        config.efficiency.enabled,
        Edit::EfficiencyEnabled,
    );
    let choices = [10, 20, 30, 60, 90, 120, 180, 300]
        .into_iter()
        .map(|value| value.to_string())
        .collect::<Vec<_>>();
    if let Some(value) = editable(
        ui,
        frame,
        "assistant.efficiency.interval",
        rect(96.0, 273.0, 49.0, 20.0),
        &config.efficiency.interval_seconds.to_string(),
        &choices,
        Some(config.efficiency.interval_seconds),
    ) {
        if let Ok(value) = value.parse() {
            frame
                .events
                .push(UiEvent::AssistantProtection(Edit::EfficiencyInterval(
                    value,
                )));
        }
    }
    // Assistant.dfm Label3 (152,277,240,12) explains the interval box. It
    // names the 卷轴 too, which 3.0 uses before a 符; more than 20 characters
    // do not fit.
    ui.put(
        rect(152.0, 277.0, 240.0, 12.0),
        egui::Label::new(xlqy_core::tr!("秒没有移动或有效行动就用随机传送卷轴或符")),
    );
}
