use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use super::{assets, model::TopHudProjection, tooltip, HudFrame};

const METER_WIDTH: f32 = 111.0;

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    view: &TopHudProjection,
    npc_placements: &[crate::ui::MapNpcPlacement],
) {
    let panel = frame.rect(0.0, 0.0, 800.0, 18.0);
    frame.interactive_rects.push(panel);
    let panel_uri = assets::frame_uri("status-panel", 0);
    let panel_state = assets::paint(ui, panel_uri.clone(), panel);
    frame.record(
        "hud.top",
        "ui.screen-tree",
        UiNodeKind::Panel,
        (0.0, 0.0, 800.0, 18.0),
        vec![UiPaintTrace::Image {
            asset_id: "status-panel".into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image("hud.top", panel_uri, panel_state);

    // Menu.cpp m_Server: click cycles 服务器 → 时间 → 网速.
    super::server_label::draw(ui, frame);
    text_with_tip(ui, frame, "hud.top.level", &view.level, 96.0, 2.0, 18.0, xlqy_core::tr!("当前等级"));
    text_with_tip(ui, frame, "hud.top.state", &view.state, 119.0, 3.0, 55.0, xlqy_core::tr!("当前状态"));
    for (id, asset, x, resource, hint) in [
        ("life", "life-bar", 181.0, &view.life, xlqy_core::tr!("生命/最大生命")),
        ("thew", "thew-bar", 295.0, &view.thew, xlqy_core::tr!("体力/最大体力")),
        ("mana", "mana-bar", 409.0, &view.mana, xlqy_core::tr!("内力/最大内力")),
        ("dander", "dander-bar", 523.0, &view.dander, xlqy_core::tr!("怒气/最大怒气")),
    ] {
        let source = (x, 2.0, METER_WIDTH * resource.fraction, 12.0);
        let uri = assets::frame_uri(asset, 0);
        let state = assets::paint_cropped(
            ui,
            uri.clone(),
            frame.rect(x, 2.0, METER_WIDTH, 12.0),
            resource.fraction,
        );
        frame.record(
            format!("hud.top.{id}"),
            "hud.top",
            UiNodeKind::Image,
            source,
            vec![UiPaintTrace::Image {
                asset_id: asset.into(),
                mode: UiImageMode::Exact,
            }],
            None,
        );
        frame.observe_image(&format!("hud.top.{id}"), uri, state);
        text_with_tip(
            ui,
            frame,
            &format!("hud.top.{id}.label"),
            &resource.label,
            x,
            3.0,
            METER_WIDTH,
            hint,
        );
    }
    text_with_tip(
        ui,
        frame,
        "hud.top.map",
        &view.map_and_position,
        637.0,
        3.0,
        116.0,
        xlqy_core::tr!("当前所在地图及坐标"),
    );

    for (id, asset, x, hint, event) in [
        (
            "resize",
            "resize",
            757.0,
            xlqy_core::tr!("放大/缩小"),
            Some(crate::ui::UiEvent::CycleMinimapSize),
        ),
        (
            "world-map",
            "world",
            772.0,
            xlqy_core::tr!("世界地图"),
            Some(crate::ui::UiEvent::ToggleHudPopup(
                crate::ui::HudPopup::WorldMap,
            )),
        ),
        (
            "npc-search",
            "locate",
            787.0,
            xlqy_core::tr!("查询NPC坐标"),
            // Menu.cpp OnMinimize -> KmSmallMap::Search input prompt; built
            // on click so the NPC list is not copied every frame.
            None,
        ),
    ] {
        let source = (x, 4.0, 10.0, 10.0);
        let rect = frame.rect(source.0, source.1, source.2, source.3);
        let semantic = format!("hud.top.minimap.{id}");
        let response = frame.interact(ui, &semantic, rect);
        let uri = assets::runtime_uri(&format!(
            "assets/ui/minimap/{asset}_f{:03}.png",
            usize::from(response.is_pointer_button_down_on())
        ));
        let state = assets::paint(ui, uri.clone(), rect);
        if response.clicked() {
            frame.events.push(
                event.unwrap_or_else(|| crate::ui::UiEvent::OpenNpcLocatePrompt {
                    npcs: npc_placements.to_vec(),
                }),
            );
        }
        frame.record(
            &semantic,
            "hud.top",
            UiNodeKind::Button,
            source,
            vec![UiPaintTrace::Image {
                asset_id: format!("minimap-{asset}"),
                mode: UiImageMode::Exact,
            }],
            Some("typed_ui_event"),
        );
        frame.observe_image(&semantic, uri, state);
        tooltip::show(ui, frame, &semantic, "hud.top", hint, &response, false);
    }

    // Original `KmMenu::DrawSelNpc` (`Menu.cpp:117-128, 432-466`): target
    // panel `(345, 20, 114, 17)`, life fill `(347, 22, 110, 12)`, `%s[%d级]`.
    if let Some(target) = &view.target {
        let panel_rect = frame.rect(345.0, 20.0, 114.0, 17.0);
        let panel_uri = assets::frame_uri("target-panel", 0);
        let panel_state = assets::paint(ui, panel_uri.clone(), panel_rect);
        frame.record(
            "hud.top.target",
            "hud.top",
            UiNodeKind::Panel,
            (345.0, 20.0, 114.0, 17.0),
            vec![UiPaintTrace::Image {
                asset_id: "target-panel".into(),
                mode: UiImageMode::Exact,
            }],
            None,
        );
        frame.observe_image("hud.top.target", panel_uri, panel_state);

        let life_uri = assets::frame_uri("life-bar", 0);
        let life_state = assets::paint_cropped(
            ui,
            life_uri.clone(),
            frame.rect(347.0, 22.0, 110.0, 12.0),
            target.fraction,
        );
        frame.record(
            "hud.top.target.life",
            "hud.top.target",
            UiNodeKind::Image,
            (347.0, 22.0, 110.0 * target.fraction, 12.0),
            vec![UiPaintTrace::Image {
                asset_id: "life-bar".into(),
                mode: UiImageMode::Exact,
            }],
            None,
        );
        frame.observe_image("hud.top.target.life", life_uri, life_state);
        text(
            ui,
            frame,
            "hud.top.target.name",
            &target.label,
            347.0,
            22.0,
            110.0,
        );
        if let Some(subline) = &target.subline {
            let s = frame.plane.scale;
            let sub_rect = frame.rect(310.0, 38.0, 184.0, 15.0);
            ui.painter().rect_filled(
                sub_rect,
                egui::CornerRadius::same((4.0 * s) as u8),
                egui::Color32::from_rgba_unmultiplied(16, 18, 28, 215),
            );
            ui.painter().rect_stroke(
                sub_rect,
                egui::CornerRadius::same((4.0 * s) as u8),
                egui::Stroke::new(0.8 * s, egui::Color32::from_rgba_unmultiplied(216, 166, 255, 180)),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                sub_rect.center(),
                egui::Align2::CENTER_CENTER,
                subline,
                egui::FontId::proportional(9.5 * s),
                egui::Color32::from_rgb(238, 198, 255),
            );
            frame.record(
                "hud.top.target.subline",
                "hud.top.target",
                UiNodeKind::Text,
                (310.0, 38.0, 184.0, 15.0),
                vec![UiPaintTrace::Text {
                    value: subline.clone(),
                    role: "hud.top.target.subline".into(),
                    font_size_centi: 950,
                    color: "ui.transmog".into(),
                }],
                None,
            );
        }
    }
}

fn text_with_tip(
    ui: &egui::Ui,
    frame: &mut HudFrame<'_>,
    id: &str,
    value: &str,
    x: f32,
    y: f32,
    width: f32,
    hint: &str,
) {
    let rect = frame.rect(x, y, width, 12.0);
    let response = ui.interact(rect, egui::Id::new(id), egui::Sense::hover());
    text(ui, frame, id, value, x, y, width);
    tooltip::show(ui, frame, id, "hud.top", hint, &response, false);
}

fn text(
    ui: &egui::Ui,
    frame: &mut HudFrame<'_>,
    id: &str,
    value: &str,
    x: f32,
    y: f32,
    width: f32,
) {
    let rect = frame.rect(x, y, width, 12.0);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        value,
        crate::screen_ui::fonts::source(frame.plane.scale),
        egui::Color32::WHITE,
    );
    frame.record(
        id,
        "hud.top",
        UiNodeKind::Text,
        (x, y, width, 12.0),
        vec![UiPaintTrace::Text {
            value: value.into(),
            role: id.into(),
            font_size_centi: 1200,
            color: "ui.text".into(),
        }],
        None,
    );
}
