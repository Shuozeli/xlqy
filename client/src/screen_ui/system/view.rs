//! The redesigned 系统设置 sheet (活动中心 glass style, `screen_ui::glass`). Sections: 画面
//! (画面缩放, 界面缩放, 显示模式 and the display checkboxes), 声音, 游戏 (gameplay
//! and chat tip checkboxes) and 语言. Every `Option.cpp` checkbox keeps its
//! `system.option.<index>` semantic id and its typed toggle event.

use bevy_egui::egui::{self, Align2};
use xlqy_core::i18n::Locale;
use xlqy_core::system_settings::{FrameCap, SettingsSection, SystemSettingsEvent, UiScale, WorldZoom};
use xlqy_core::{ScreenMode, SystemView, UiEvent};
use xlqy_testkit::UiNodeKind;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::glass::{self as controls, Capsule, Place, Segment, SourceRect};
use crate::screen_ui::frame::ScreenFrame;

/// The sheet in the 800x600 source plane, clear of the top bar and bottom HUD
/// (taller since 界面缩放 added a third card to 画面).
/// 500 tall (exactly the 600-pixel screen at 120% 界面缩放): the 画面
/// section holds four control rows (画面缩放, 界面缩放, 显示模式, 帧率上限)
/// above its twelve checkboxes.
pub(crate) const WINDOW: SourceRect = (150.0, 36.0, 500.0, 500.0);
const PARENT: &str = "window.System";
const PAD: f32 = 16.0;
const CONTENT_Y: f32 = WINDOW.1 + 84.0;
/// Space between two control cards.
const CARD_GAP: f32 = 6.0;
const ROW_H: f32 = 26.0;
const ROW_GAP: f32 = 4.0;
const COLUMN_GAP: f32 = 10.0;

pub(crate) fn section_id(section: SettingsSection) -> &'static str {
    match section {
        SettingsSection::Display => "system.section.display",
        SettingsSection::Sound => "system.section.sound",
        SettingsSection::Game => "system.section.game",
        SettingsSection::Language => "system.section.language",
    }
}

pub fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, data: &SystemView) {
    let (wx, wy, ww, wh) = WINDOW;
    let sheet = frame.rect(wx, wy, ww, wh);
    frame.claim_surface(ui, PARENT, sheet);
    frame.record(PARENT, "ui.screen-tree", UiNodeKind::Window, WINDOW, Vec::new(), Some("screen_input_capture"));
    controls::paint_sheet(ui, frame, WINDOW);
    let title = xlqy_core::tr!("系统设置");
    controls::header(
        ui,
        frame,
        controls::Header {
            parent: PARENT,
            window: WINDOW,
            icon: None,
            title,
            subtitle: (xlqy_core::tr!("设置只保存在这台设备上"), theme::LABEL_2),
            close_id: "window.System.close",
            close: UiEvent::CloseWindow(xlqy_core::WindowId::System),
        },
    );
    frame.record(
        "system.title",
        PARENT,
        UiNodeKind::Text,
        (wx + PAD, wy + 11.0, 200.0, 16.0),
        vec![controls::text_trace(title, "system.title", 14.0, theme::LABEL)],
        None,
    );

    let tabs = SettingsSection::ALL
        .into_iter()
        .map(|section| Segment {
            id: section_id(section).to_owned(),
            label: section.label(),
            selected: data.section == section,
            event: UiEvent::SystemSettings(SystemSettingsEvent::SelectSection(section)),
        })
        .collect();
    controls::segmented(ui, frame, (PARENT, "system.segment"), (wx + PAD, wy + 50.0, ww - PAD * 2.0, 28.0), tabs);

    let mut y = CONTENT_Y;
    match data.section {
        SettingsSection::Display => {
            y = zoom_row(ui, frame, data.world_zoom, y);
            y = ui_scale_row(ui, frame, data.ui_scale, y);
            y = screen_mode_row(ui, frame, data.screen_mode, y);
            y = frame_cap_row(ui, frame, data.frame_cap, y);
        }
        SettingsSection::Language => {
            language_row(ui, frame, data.locale, y);
        }
        SettingsSection::Sound | SettingsSection::Game => {}
    }
    option_grid(ui, frame, data, y);

    let footer_y = wy + wh - 40.0;
    ui.painter().line_segment(
        [
            frame.rect(wx + PAD, footer_y - 8.0, 0.0, 0.0).min,
            frame.rect(wx + ww - PAD, footer_y - 8.0, 0.0, 0.0).min,
        ],
        egui::Stroke::new(1.0, theme::SEPARATOR),
    );
    let hint = xlqy_core::tr!("画面缩放调整游戏世界，界面缩放调整界面大小");
    controls::label(ui, frame, (wx + PAD, footer_y, 252.0, 26.0), hint, 9.0, theme::LABEL_3);
    if super::asset_pack::offered() {
        controls::capsule_button(
            ui,
            frame,
            Place { parent: PARENT, id: "system.asset-pack", src: (wx + ww - PAD - 200.0, footer_y, 96.0, 26.0) },
            (xlqy_core::tr!("资源包"), "system.action", Capsule::Neutral),
            true,
            UiEvent::SystemSettings(SystemSettingsEvent::OpenAssetPack),
        );
    }
    controls::capsule_button(
        ui,
        frame,
        Place { parent: PARENT, id: "system.reset", src: (wx + ww - PAD - 96.0, footer_y, 96.0, 26.0) },
        (xlqy_core::tr!("恢复默认"), "system.action", Capsule::Neutral),
        true,
        UiEvent::SystemSettings(SystemSettingsEvent::ResetDefaults),
    );
}

/// A labelled card holding one segmented control; returns the next row's y.
fn control_card(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    (id, title, value): (&str, &str, &str),
    y: f32,
    segments: Vec<Segment<'_>>,
) -> f32 {
    let (wx, _, ww, _) = WINDOW;
    let src = (wx + PAD, y, ww - PAD * 2.0, 40.0);
    let s = frame.plane.scale;
    fx::paint_ios_card(ui.painter(), frame.rect(src.0, src.1, src.2, src.3), 9.0 * s, false);
    controls::label(ui, frame, (src.0 + 12.0, y + 6.0, 150.0, 14.0), title, 11.0, theme::LABEL);
    let value_rect = frame.rect(src.0 + 12.0, y + 21.0, 150.0, 13.0);
    ui.painter().text(
        value_rect.left_center(),
        Align2::LEFT_CENTER,
        value,
        controls::font(frame, 9.5),
        theme::IOS_BLUE,
    );
    frame.record(
        id,
        PARENT,
        UiNodeKind::Text,
        src,
        vec![
            controls::text_trace(title, "system.row", 11.0, theme::LABEL),
            controls::text_trace(value, "system.row.value", 9.5, theme::IOS_BLUE),
        ],
        None,
    );
    // Six 画面缩放 / 界面缩放 steps share the room the title and value text leave.
    let segment_w = if segments.len() > 4 { 48.0 } else { 56.0 };
    let width = segment_w * segments.len() as f32;
    let well = (src.0 + src.2 - width - 8.0, y + 7.0, width, 26.0);
    controls::segmented(ui, frame, (PARENT, "system.segment"), well, segments);
    y + 40.0 + CARD_GAP
}

fn zoom_row(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, zoom: WorldZoom, y: f32) -> f32 {
    let labels: Vec<String> = WorldZoom::ALL.iter().map(|step| format!("{}%", step.percent())).collect();
    let segments = WorldZoom::ALL
        .into_iter()
        .zip(labels.iter())
        .map(|(step, label)| Segment {
            id: format!("system.zoom.{}", step.percent()),
            label,
            selected: step == zoom,
            event: UiEvent::SystemSettings(SystemSettingsEvent::SetWorldZoom(step)),
        })
        .collect();
    let value = format!("{} {}%", xlqy_core::tr!("当前"), zoom.percent());
    control_card(ui, frame, ("system.zoom", xlqy_core::tr!("画面缩放"), &value), y, segments)
}

/// 界面缩放 (decision 37): the HUD, windows, cursor and tooltips, independent
/// of the world zoom.
fn ui_scale_row(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, scale: UiScale, y: f32) -> f32 {
    let labels: Vec<String> = UiScale::ALL.iter().map(|step| format!("{}%", step.percent())).collect();
    let segments = UiScale::ALL
        .into_iter()
        .zip(labels.iter())
        .map(|(step, label)| Segment {
            id: format!("system.ui-scale.{}", step.percent()),
            label,
            selected: step == scale,
            event: UiEvent::SystemSettings(SystemSettingsEvent::SetUiScale(step)),
        })
        .collect();
    let value = format!("{} {}%", xlqy_core::tr!("当前"), scale.percent());
    control_card(ui, frame, ("system.ui-scale", xlqy_core::tr!("界面缩放"), &value), y, segments)
}

/// 帧率上限: the most frames a second the game draws.
fn frame_cap_row(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, cap: FrameCap, y: f32) -> f32 {
    let segments = FrameCap::ALL
        .into_iter()
        .map(|step| Segment {
            id: format!("system.frame-cap.{}", step.fps()),
            label: step.label(),
            selected: step == cap,
            event: UiEvent::SystemSettings(SystemSettingsEvent::SetFrameCap(step)),
        })
        .collect();
    let value = format!("{} {}", xlqy_core::tr!("当前"), cap.label());
    control_card(ui, frame, ("system.frame-cap", xlqy_core::tr!("帧率上限"), &value), y, segments)
}

fn screen_mode_row(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, mode: ScreenMode, y: f32) -> f32 {
    let modes = [
        ("system.screen.windowed", xlqy_core::tr!("窗口"), ScreenMode::Windowed),
        ("system.screen.fullscreen", xlqy_core::tr!("全屏"), ScreenMode::Fullscreen),
    ];
    let value = modes.iter().find(|(_, _, m)| *m == mode).map_or("", |(_, label, _)| *label);
    let segments = modes
        .into_iter()
        .map(|(id, label, m)| Segment {
            id: id.to_owned(),
            label,
            selected: m == mode,
            event: UiEvent::SetScreenMode(m),
        })
        .collect();
    let value = format!("{} {value}", xlqy_core::tr!("当前"));
    control_card(ui, frame, ("system.screen", xlqy_core::tr!("显示模式"), &value), y, segments)
}

/// 语言 / Language: each language is named in itself and switches at once
/// (`C2sSetLocale`; the server re-sends the localized catalogue).
fn language_row(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, locale: Locale, y: f32) -> f32 {
    let languages = [("system.locale.zh", "中文", Locale::ZhCn), ("system.locale.en", "English", Locale::En)];
    let value = languages.iter().find(|(_, _, l)| *l == locale).map_or("", |(_, label, _)| *label);
    let segments = languages
        .into_iter()
        .map(|(id, label, l)| Segment {
            id: id.to_owned(),
            label,
            selected: l == locale,
            event: UiEvent::SetLocale(l),
        })
        .collect();
    let value = format!("{} {value}", xlqy_core::tr!("当前"));
    control_card(ui, frame, ("system.locale", xlqy_core::tr!("界面语言"), &value), y, segments)
}

/// The section's checkboxes as two columns of labelled toggle rows.
fn option_grid(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, data: &SystemView, top: f32) {
    let (wx, _, ww, _) = WINDOW;
    let column_w = (ww - PAD * 2.0 - COLUMN_GAP) * 0.5;
    let options = data.section.options();
    let rows = options.len().div_ceil(2);
    for (slot, option) in options.iter().enumerate() {
        let Some(entry) = data.options.iter().find(|entry| entry.option == *option) else {
            continue;
        };
        let (column, row) = (slot / rows, slot % rows);
        let x = wx + PAD + column as f32 * (column_w + COLUMN_GAP);
        let y = top + row as f32 * (ROW_H + ROW_GAP);
        let id = format!("system.option.{}", option.index());
        controls::toggle_row(
            ui,
            frame,
            Place { parent: PARENT, id: &id, src: (x, y, column_w, ROW_H) },
            (entry.label, entry.checked, "system.option"),
            UiEvent::ToggleSystemOption(*option),
        );
    }
}
