//! Source team list HUD (`Team.cpp` `KmTeam::DrawList`, `GameMain.cpp`
//! `m_Team.DrawList(664, 18)`): one 135x37 `组队列表.Img` frame per member,
//! the name at (+5, +10) and the 95-pixel `组队血值.Img` life bar at (+4, +27),
//! 36 pixels apart, pushed below the minimap when it is shown.

mod rows;

#[cfg(test)]
mod tests;

use bevy_egui::egui;
use xlqy_testkit::UiNodeKind;

use super::HudFrame;
use crate::ui;

pub(super) const X: f32 = 664.0;
const TOP: f32 = 18.0;

/// `DrawList` Y origin: 18, plus the minimap height when it is visible
/// (120 small, 240 large; ours draws the whole-map state at 240 as well).
pub(super) fn top(minimap_visible: bool, minimap_height: Option<f32>, state: u8) -> f32 {
    if !minimap_visible {
        return TOP;
    }
    TOP + minimap_height.unwrap_or(if state == 0 { 120.0 } else { 240.0 })
}

pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    world: &ui::WorldSnapshot,
    top: f32,
) {
    let rows = ui::team_hud_rows(world);
    if rows.is_empty() {
        return;
    }
    frame.record(
        "hud.team-list",
        "ui.screen-tree",
        UiNodeKind::Container,
        (X, top, 135.0, rows::ROW_HEIGHT * rows.len() as f32 + 1.0),
        Vec::new(),
        None,
    );
    for (index, row) in rows.iter().enumerate() {
        rows::draw(ui, frame, index, row, top + rows::ROW_HEIGHT * index as f32);
    }
}
