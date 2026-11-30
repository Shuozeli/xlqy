use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use crate::ui;

use super::{assets, HudFrame};

const ACTION_LABELS: [&str; 10] = [
    "抱拳",
    "跪拜",
    "睡觉",
    "吹笛子",
    "吹萧",
    "弹琴",
    "坐椅子",
    "打伞",
    "提灯笼",
    "打坐[Z]",
];
const PK_LABELS: [&str; 3] = ["和平", "切磋", "仇杀"];
/// `KmHelp` text page panel and the `KmExit` box (source rects).
const HELP_PANEL: (f32, f32, f32, f32) = (150.0, 160.0, 480.0, 224.0);
const EXIT_PANEL: (f32, f32, f32, f32) = (318.0, 180.0, 164.0, 190.0);
const HELP_LABELS: [&str; 4] = ["界面说明", "键盘说明", "五行说明", "更新公告"];

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    model: &ui::UiModel,
    world: &ui::WorldSnapshot,
) {
    // 界面缩放: PK/action menus pop from the bottom panel (its placement);
    // help/exit boxes are centred windows; full-plane sheets keep the plane.
    let base = frame.plane.base();
    let pk = |index| ui::UiEvent::Pk(xlqy_core::pk_mode::PkUiEvent::Select(index));
    match model.hud_popup {
        Some(ui::HudPopup::Battle) => frame.with_plane(base.place_bottom_bar(), |frame| {
            draw_menu(ui, frame, "hud.pk-menu", (665.0, 491.0, 60.0, 45.0), &PK_LABELS, pk)
        }),
        Some(ui::HudPopup::Action) => frame.with_plane(base.place_bottom_bar(), |frame| {
            let action = ui::UiEvent::SelectHudAction;
            draw_menu(ui, frame, "hud.action-menu", (715.0, 386.0, 48.0, 150.0), &ACTION_LABELS, action)
        }),
        Some(ui::HudPopup::Help) => {
            let window = if model.help_index < 3 { (0.0, 0.0, 800.0, 600.0) } else { HELP_PANEL };
            frame.with_plane(base.place_window(window), |frame| draw_help(ui, frame, model.help_index))
        }
        Some(ui::HudPopup::Exit) => frame.with_plane(base.place_window(EXIT_PANEL), |frame| draw_exit(ui, frame)),
        Some(ui::HudPopup::WorldMap) => draw_world_map(ui, frame, &world.char.map),
        None => {}
    }
}

fn draw_world_map(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, map_name: &str) {
    let source = (0.0, 0.0, 800.0, 600.0);
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, "hud.world-map", rect);
    let uri = assets::runtime_uri("assets/ui/items/panel-world-map_f000.png");
    let state = assets::paint(ui, uri.clone(), rect);
    let any_key_pressed = ui.input(|input| {
        input
            .events
            .iter()
            .any(|event| matches!(event, egui::Event::Key { pressed: true, .. }))
    });
    if response.clicked() || any_key_pressed {
        frame.events.push(ui::UiEvent::CloseHudPopup);
    }
    frame.record(
        "hud.world-map",
        "hud",
        UiNodeKind::Button,
        source,
        vec![UiPaintTrace::Image {
            asset_id: "panel-world-map".into(),
            mode: UiImageMode::Exact,
        }],
        Some("typed_ui_event"),
    );
    frame.observe_image("hud.world-map", uri, state);

    let (x, y) = world_map_position(map_name);
    let marker_source = (x, y, 14.0, 14.0);
    let marker_rect = frame.rect(x, y, 14.0, 14.0);
    let marker_uri = assets::runtime_uri("assets/ui/items/world-map-position_f000.png");
    let marker_state = assets::paint(ui, marker_uri.clone(), marker_rect);
    frame.record(
        "hud.world-map.position",
        "hud.world-map",
        UiNodeKind::Image,
        marker_source,
        vec![UiPaintTrace::Image {
            asset_id: "world-map-position".into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image("hud.world-map.position", marker_uri, marker_state);
}

fn world_map_position(map_name: &str) -> (f32, f32) {
    // Selected-client WorldMap.ini; unknown maps use its [Init] fallback.
    match map_name {
        "杭州城" => (617.0, 324.0),
        "太湖" | "太湖湖底" => (617.0, 302.0),
        "天目山" | "花雨洞" | "花雨洞二层" => (588.0, 323.0),
        "仙霞岭" | "仙霞岭秘道" => (572.0, 359.0),
        "天台山" | "七星洞" | "七星洞二层" => (650.0, 341.0),
        "雁荡山" | "奇石洞" => (631.0, 370.0),
        "武夷山" | "武夷山秘道" => (585.0, 400.0),
        "江陵府" => (503.0, 344.0),
        "武陵源" => (446.0, 369.0),
        "桐柏山" | "桐柏山秘道" => (519.0, 307.0),
        "巫山" | "巫山秘道" => (454.0, 325.0),
        "洞庭湖" | "洞庭湖底" => (522.0, 367.0),
        "武当山" | "武当山洞" => (440.0, 292.0),
        "衡山" | "衡山山洞" => (501.0, 414.0),
        "泰山" | "泰山山洞" => (559.0, 207.0),
        "万邪岭" => (531.0, 117.0),
        "苗疆竹林" | "竹林沼泽" => (398.0, 445.0),
        "滇池" | "滇池池底" => (342.0, 476.0),
        // WorldMap.cpp:28-36 GetInteger(Map, "X"/"Y", 0): an unlisted map
        // falls back to (0, 0); the [Init] section is never read.
        _ => (0.0, 0.0),
    }
}

fn draw_menu<const N: usize>(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    id: &str,
    source: (f32, f32, f32, f32),
    labels: &[&str; N],
    event: impl Fn(u8) -> ui::UiEvent,
) {
    let panel = frame.rect(source.0, source.1, source.2, source.3);
    ui.painter()
        .rect_filled(panel, 0.0, egui::Color32::from_black_alpha(136));
    frame.record(id, "hud", UiNodeKind::Panel, source, Vec::new(), None);
    for (index, label) in labels.iter().enumerate() {
        // The labels are source keys (compared by the reducer as indices);
        // they are translated only here, at display.
        let shown = display_label(label);
        let label = &shown.as_str();
        let row_source = (source.0, source.1 + index as f32 * 15.0, source.2, 15.0);
        let row_id = format!("{id}.row.{index}");
        let rect = frame.rect(row_source.0, row_source.1, row_source.2, row_source.3);
        let response = frame.interact(ui, &row_id, rect);
        ui.painter().line_segment(
            [rect.left_top(), rect.right_top()],
            egui::Stroke::new(1.0, egui::Color32::from_gray(80)),
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            *label,
            crate::screen_ui::fonts::source(frame.plane.scale),
            if response.hovered() {
                egui::Color32::YELLOW
            } else {
                egui::Color32::from_rgb(250, 250, 250)
            },
        );
        if response.clicked() {
            frame.events.push(event(index as u8));
        }
        frame.record(
            row_id,
            id,
            UiNodeKind::Button,
            row_source,
            vec![UiPaintTrace::Text {
                value: (*label).into(),
                role: "source-menu-row".into(),
                font_size_centi: 1200,
                color: if response.hovered() {
                    "source.menu.hover"
                } else {
                    "source.menu.normal"
                }
                .into(),
            }],
            Some("typed_ui_event"),
        );
    }
}

fn draw_help(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, index: u8) {
    if index < 3 {
        let asset = ["help-interface", "help-keyboard", "help-wuxing"][index as usize];
        let source = (0.0, 0.0, 800.0, 600.0);
        let rect = frame.rect(source.0, source.1, source.2, source.3);
        let response = frame.interact(ui, "hud.help.fullscreen", rect);
        let uri = assets::runtime_uri(&format!("assets/ui/items/{asset}_f000.png"));
        let state = assets::paint(ui, uri.clone(), rect);
        // English: the sheet's clean variant plus its translated text.
        let lines = crate::screen_ui::image_locale::paint_runtime_labels(
            ui,
            frame.plane,
            &format!("ui/items/{asset}_f000.png"),
            rect,
        );
        if response.clicked() {
            frame.events.push(ui::UiEvent::SelectHelpPage(3));
        }
        let mut paint = vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: UiImageMode::Exact,
        }];
        paint.extend(lines.into_iter().map(|line| UiPaintTrace::Text {
            value: line.text,
            role: "image-label".into(),
            font_size_centi: 1200,
            color: "source.help.image-label".into(),
        }));
        frame.record(
            "hud.help.fullscreen",
            "hud",
            UiNodeKind::Button,
            source,
            paint,
            Some("typed_ui_event"),
        );
        frame.observe_image("hud.help.fullscreen", uri, state);
        return;
    }

    let source = HELP_PANEL;
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    frame.interactive_rects.push(rect);
    let uri = assets::runtime_uri("assets/ui/items/panel-game-help_f000.png");
    let state = assets::paint(ui, uri.clone(), rect);
    frame.record(
        "hud.help",
        "hud",
        UiNodeKind::Panel,
        source,
        vec![UiPaintTrace::Image {
            asset_id: "panel-game-help".into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image("hud.help", uri, state);

    let close_source = (613.0, 170.0, 15.0, 15.0);
    let close_rect = frame.rect(
        close_source.0,
        close_source.1,
        close_source.2,
        close_source.3,
    );
    let close = frame.interact(ui, "hud.help.close", close_rect);
    let close_uri = assets::runtime_uri(&format!(
        "assets/ui/items/button-close_f{:03}.png",
        usize::from(close.is_pointer_button_down_on())
    ));
    let close_state = assets::paint(ui, close_uri.clone(), close_rect);
    if close.clicked() {
        frame.events.push(ui::UiEvent::CloseHudPopup);
    }
    frame.record(
        "hud.help.close",
        "hud.help",
        UiNodeKind::Button,
        close_source,
        vec![UiPaintTrace::Image {
            asset_id: "button-close".into(),
            mode: UiImageMode::Exact,
        }],
        Some("typed_ui_event"),
    );
    frame.observe_image("hud.help.close", close_uri, close_state);

    for (row, label) in HELP_LABELS.iter().enumerate() {
        let translated = display_label(label);
        let row_source = (168.0, 209.0 + row as f32 * 14.0, 116.0, 14.0);
        let row_id = format!("hud.help.row.{row}");
        let row_rect = frame.rect(row_source.0, row_source.1, row_source.2, row_source.3);
        let response = frame.interact(ui, &row_id, row_rect);
        ui.painter().text(
            row_rect.left_center(),
            egui::Align2::LEFT_CENTER,
            &translated,
            crate::screen_ui::fonts::source(frame.plane.scale),
            if row == index as usize || response.hovered() {
                egui::Color32::YELLOW
            } else {
                egui::Color32::from_rgb(250, 250, 10)
            },
        );
        if response.clicked() {
            frame.events.push(ui::UiEvent::SelectHelpPage(row as u8));
        }
        frame.record(
            row_id,
            "hud.help",
            UiNodeKind::Button,
            row_source,
            vec![UiPaintTrace::Text {
                value: translated,
                role: "help-row".into(),
                font_size_centi: 1200,
                color: "source.help.row".into(),
            }],
            Some("typed_ui_event"),
        );
    }

    // Right memo pane (`GameHelp.cpp:81-142`): the source pane stays empty
    // until a help.ini topic is chosen. The invented controls memo listed
    // hotkeys that matched neither the original nor the remake (SYS-04).
}

fn draw_exit(ui: &mut egui::Ui, frame: &mut HudFrame<'_>) {
    let source = EXIT_PANEL;
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    frame.interactive_rects.push(rect);
    let panel_uri = assets::runtime_uri("assets/ui/items/panel-exit_f000.png");
    let panel_state = assets::paint(ui, panel_uri.clone(), rect);
    frame.record(
        "hud.exit",
        "hud",
        UiNodeKind::Panel,
        source,
        vec![UiPaintTrace::Image {
            asset_id: "panel-exit".into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image("hud.exit", panel_uri, panel_state);
    let rows = [
        ("system", xlqy_core::tr!("系统选项"), ui::ExitChoice::SystemOptions),
        ("trust", xlqy_core::tr!("离线托管"), ui::ExitChoice::OfflineTrust),
        ("login", xlqy_core::tr!("返回登录"), ui::ExitChoice::ReturnToLogin),
        ("quit", xlqy_core::tr!("退出游戏"), ui::ExitChoice::Quit),
        ("return", xlqy_core::tr!("返回游戏"), ui::ExitChoice::Return),
    ];
    for (index, (id, label, choice)) in rows.into_iter().enumerate() {
        let button_source = (352.0, 214.0 + index as f32 * 26.0, 98.0, 20.0);
        let semantic = format!("hud.exit.{id}");
        let button_rect = frame.rect(
            button_source.0,
            button_source.1,
            button_source.2,
            button_source.3,
        );
        let response = frame.interact(ui, &semantic, button_rect);
        let uri = assets::runtime_uri(&format!(
            "assets/ui/items/button-crafting_f{:03}.png",
            usize::from(response.is_pointer_button_down_on())
        ));
        let state = assets::paint(ui, uri.clone(), button_rect);
        ui.painter().text(
            button_rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            crate::screen_ui::fonts::source(frame.plane.scale),
            egui::Color32::WHITE,
        );
        if response.clicked() {
            frame.events.push(ui::UiEvent::ExitChoice(choice));
        }
        frame.record(
            semantic.clone(),
            "hud.exit",
            UiNodeKind::Button,
            button_source,
            vec![UiPaintTrace::Image {
                asset_id: "source-guild-button".into(),
                mode: UiImageMode::Exact,
            }],
            Some("typed_ui_event"),
        );
        frame.observe_image(&semantic, uri, state);
    }
}

/// A menu label in the UI language: a `ui.client` entry, else a glossary
/// name (map names of the 地图 menu), else the label itself.
fn display_label(label: &str) -> String {
    let translated = xlqy_core::i18n::tr_ui(label);
    if translated != label {
        translated.to_owned()
    } else {
        xlqy_core::i18n::display_name(label)
    }
}

#[cfg(test)]
#[path = "popups_tests.rs"]
mod tests;
