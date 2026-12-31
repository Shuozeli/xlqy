use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use super::super::{assets, HudFrame};
use super::X;
use crate::ui;

pub(super) const ROW_HEIGHT: f32 = 36.0;
const PANEL: (f32, f32) = (135.0, 37.0);
const LIFE: (f32, f32, f32, f32) = (4.0, 27.0, 95.0, 7.0);
/// `GpDotFont->DrawText(..., 0xfff0)` for `m_TeamHeader`, RGB565 → RGB888.
const LEADER_COLOR: egui::Color32 = egui::Color32::from_rgb(255, 255, 131);
const OFFLINE_COLOR: egui::Color32 = egui::Color32::from_rgb(160, 160, 160);

pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    index: usize,
    row: &ui::TeamHudRow,
    y: f32,
) {
    let id = format!("hud.team-list.{index}");
    let rect = frame.rect(X, y, PANEL.0, PANEL.1);
    let uri = assets::frame_uri("team-list", usize::from(row.frame));
    let state = assets::paint(ui, uri.clone(), rect);
    frame.record(
        id.clone(),
        "hud.team-list",
        UiNodeKind::Button,
        (X, y, PANEL.0, PANEL.1),
        vec![UiPaintTrace::Image {
            asset_id: format!("team-list#{}", row.frame),
            mode: UiImageMode::Exact,
        }],
        Some("typed_ui_event"),
    );
    frame.observe_image(&id, uri, state);
    let response = frame.interact(ui, &id, rect);
    if response.secondary_clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            // The menu anchor is a plane point (the player menu places
            // itself there), not a point in the team list's placement.
            let (x, y) = frame.plane.base().source_point(pointer);
            let (x, y) = (x.round() as i16, y.round() as i16);
            frame
                .events
                .push(ui::UiEvent::PlayerMenuOpened(ui::PlayerMenu {
                    source: ui::PlayerMenuSource::TeamHud {
                        member_index: index,
                    },
                    name: row.name.clone(),
                    anchor: [x, y],
                }));
        }
    }
    name(ui, frame, &id, row, y);
    life(ui, frame, &id, row, y);
}

fn name(ui: &egui::Ui, frame: &mut HudFrame<'_>, parent: &str, row: &ui::TeamHudRow, y: f32) {
    let (role, color) = match (row.offline, row.leader) {
        (true, _) => ("team-offline", OFFLINE_COLOR),
        (false, true) => ("team-leader", LEADER_COLOR),
        (false, false) => ("team-member", egui::Color32::WHITE),
    };
    let label = if row.offline {
        format!("{} {}", row.name, xlqy_core::tr!("离线"))
    } else {
        row.name.clone()
    };
    ui.painter().text(
        frame.rect(X + 5.0, y + 10.0, 120.0, 12.0).left_top(),
        egui::Align2::LEFT_TOP,
        &label,
        crate::screen_ui::fonts::source(frame.plane.scale),
        color,
    );
    frame.record(
        format!("{parent}.name"),
        parent,
        UiNodeKind::Text,
        (X + 5.0, y + 10.0, 120.0, 12.0),
        vec![UiPaintTrace::Text {
            value: label,
            role: role.into(),
            font_size_centi: 1200,
            color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
        }],
        None,
    );
}

fn life(ui: &egui::Ui, frame: &mut HudFrame<'_>, parent: &str, row: &ui::TeamHudRow, y: f32) {
    let fraction = row.life_fraction();
    let (x, y) = (X + LIFE.0, y + LIFE.1);
    let uri = assets::frame_uri("team-life", 0);
    let state = assets::paint_cropped(ui, uri.clone(), frame.rect(x, y, LIFE.2, LIFE.3), fraction);
    let id = format!("{parent}.life");
    frame.record(
        id.clone(),
        parent,
        UiNodeKind::Image,
        (x, y, LIFE.2 * fraction, LIFE.3),
        vec![UiPaintTrace::Image {
            asset_id: "team-life".into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image(&id, uri, state);
}
