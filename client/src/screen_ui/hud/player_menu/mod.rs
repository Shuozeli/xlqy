//! Player cursor menu (world Ctrl+right-click PopMenu, team list row menu),
//! drawn like the source ChatMenu/PopMenu: black, 40 wide, 15 per item.

use bevy_egui::egui;
use xlqy_testkit::UiNodeKind;

use super::HudFrame;
use crate::ui;

#[cfg(test)]
mod tests;

const ITEM: (f32, f32) = (40.0, 15.0);

pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    world: &ui::WorldSnapshot,
    model: &ui::UiModel,
) {
    let Some(open) = &model.player_menu else {
        return;
    };
    let actions = ui::player_menu_actions(world, open);
    let source = (
        f32::from(open.anchor[0]),
        f32::from(open.anchor[1]),
        ITEM.0,
        ITEM.1 * actions.len() as f32,
    );
    // The anchor is a plane point (world or team-list cursor); the menu opens
    // there at the 界面缩放 size and stays inside the plane.
    let plane = frame.plane.base().place_at(source);
    let settled = was_on_screen(ui, open);
    frame.with_plane(plane, |frame| {
        draw_menu(ui, frame, actions, source, settled)
    });
}

/// Whether the previous pass already showed `open`. The world opens its menu
/// on the press itself, so the menu's first pass still sees that press; the
/// rounded anchor (or an edge the menu is kept inside) can leave the cursor
/// just outside the panel, which must not close it again at once.
fn was_on_screen(ui: &egui::Ui, open: &ui::PlayerMenu) -> bool {
    let id = egui::Id::new("hud.player-menu.shown");
    let pass = ui.ctx().cumulative_pass_nr();
    let shown = ui.data_mut(|data| {
        let shown = data.get_temp::<(u64, ui::PlayerMenu)>(id);
        data.insert_temp(id, (pass, open.clone()));
        shown
    });
    shown.is_some_and(|(last, menu)| last + 1 >= pass && menu == *open)
}

fn draw_menu(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    actions: Vec<ui::PlayerMenuAction>,
    source: (f32, f32, f32, f32),
    settled: bool,
) {
    let panel = frame.rect(source.0, source.1, source.2, source.3);
    ui.painter().rect_filled(
        panel,
        0.0,
        egui::Color32::from_rgba_unmultiplied(0, 0, 0, 220),
    );
    frame.record(
        "hud.player-menu",
        "ui.screen-tree",
        UiNodeKind::Panel,
        source,
        Vec::new(),
        Some("source_chat_menu"),
    );
    for (index, action) in actions.into_iter().enumerate() {
        let item = (source.0, source.1 + index as f32 * ITEM.1, ITEM.0, ITEM.1);
        let id = format!("hud.player-menu.{index}");
        let rect = frame.rect(item.0, item.1, item.2, item.3);
        let response = frame.interact(ui, &id, rect);
        let color = if response.hovered() {
            egui::Color32::YELLOW
        } else {
            egui::Color32::from_rgb(250, 250, 250)
        };
        ui.painter().text(
            frame
                .rect(item.0 + 8.0, item.1 + 1.0, 24.0, 12.0)
                .left_top(),
            egui::Align2::LEFT_TOP,
            action.label(),
            crate::screen_ui::fonts::source(frame.plane.scale),
            color,
        );
        if response.clicked() {
            frame.events.push(ui::UiEvent::PlayerMenuAction(action));
        }
        frame.record(
            id,
            "hud.player-menu",
            UiNodeKind::Button,
            item,
            vec![xlqy_testkit::UiPaintTrace::Text {
                value: action.label().into(),
                role: "menu-item".into(),
                font_size_centi: 1200,
                color: "ui.text".into(),
            }],
            Some("typed_ui_event"),
        );
    }
    let pressed_outside = ui.input(|input| {
        input.pointer.any_pressed()
            && input
                .pointer
                .interact_pos()
                .is_some_and(|position| !panel.contains(position))
    });
    if settled && pressed_outside {
        frame.events.push(ui::UiEvent::PlayerMenuClosed);
    }
}
