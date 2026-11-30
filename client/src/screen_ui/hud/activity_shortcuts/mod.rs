//! Modernized HUD 活动 shortcuts beside the minimap: six zero-blur Apple iOS
//! Control Center translucent dark glass capsules with SF-style vector icons,
//! a live Apple Watch green Activity Ring on 每日, and `#FF453A` iOS badges.

#[cfg(test)]
mod tests;

use bevy_egui::egui::{self, Align2, Color32};
use xlqy_core::activity_hub::{ActivityHubBadges, ActivityTab};
use xlqy_core::activity_shortcuts::ActivityShortcut;
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::{tooltip, HudFrame};
use crate::screen_ui::activity_hub::{fx, theme};

pub(super) const WIDTH: f32 = 68.0;
pub(super) const HEIGHT: f32 = 18.0;
pub(super) const GAP: f32 = 2.0;
/// First row: just below the 18-pixel top panel, level with the minimap.
pub(super) const TOP: f32 = 19.0;
const PARENT: &str = "hud.activity-shortcuts";

/// Left edge the column hugs: the minimap's (`Some(width)`) or, with the
/// minimap hidden, the team list's.
pub(super) fn anchor_left(minimap_width: Option<f32>) -> f32 {
    match minimap_width {
        Some(width) => 800.0 - width,
        None => super::team_list::X,
    }
}

/// Width of the drawn minimap: 4:3 of its height, or the selected size while
/// its image is still loading.
pub(super) fn minimap_width(visible: bool, height: Option<f32>, state: u8) -> Option<f32> {
    if !visible {
        return None;
    }
    Some(match height {
        Some(height) => height * 4.0 / 3.0,
        None if state == 0 => 160.0,
        None => 320.0,
    })
}

/// Source rect of button `index`.
pub(super) fn button_rect(index: usize, anchor_left: f32) -> (f32, f32, f32, f32) {
    (
        anchor_left - GAP - WIDTH,
        TOP + index as f32 * (HEIGHT + GAP),
        WIDTH,
        HEIGHT,
    )
}

pub(crate) fn draw(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    anchor_left: f32,
    badges: &ActivityHubBadges,
    now: f64,
) {
    let first = button_rect(0, anchor_left);
    let count = ActivityShortcut::ALL.len();
    let s = frame.plane.scale;
    frame.record(
        PARENT,
        "ui.screen-tree",
        UiNodeKind::Container,
        (first.0, first.1, WIDTH, count as f32 * (HEIGHT + GAP) - GAP),
        Vec::new(),
        None,
    );
    for (index, shortcut) in ActivityShortcut::ALL.into_iter().enumerate() {
        let source = button_rect(index, anchor_left);
        let rect = frame.rect(source.0, source.1, source.2, source.3);
        let semantic = format!("{PARENT}.{}", shortcut.id());
        let response = frame.interact(ui, &semantic, rect);
        let pressed = response.is_pointer_button_down_on();
        let active = badges.hub_open
            && shortcut != ActivityShortcut::Main
            && ActivityTab::from_shortcut(shortcut) == badges.active_tab;

        let (fill, edge, spec) = if pressed || active {
            (theme::HUD_GLASS_ACTIVE, theme::GLASS_SPECULAR, theme::GLASS_SPECULAR)
        } else if response.hovered() {
            (theme::HUD_GLASS_HOVER, theme::GLASS_EDGE, theme::GLASS_SPECULAR)
        } else {
            (theme::HUD_GLASS, theme::GLASS_EDGE, theme::CARD_SPECULAR)
        };
        let rad = rect.height() * 0.5;
        fx::paint_drop_shadow(ui.painter(), rect, rad, 2.0 * s);
        fx::paint_glass_surface(ui.painter(), rect, rad, fill, edge, spec, 0.9);

        let icon_center = egui::pos2(rect.left() + 10.5 * s, rect.center().y);
        let is_daily = shortcut == ActivityShortcut::Daily;
        if is_daily {
            theme::paint_activity_ring(
                ui.painter(),
                icon_center,
                6.2 * s,
                badges.points_ratio(),
                (1.5 * s).max(1.2),
                if active { Color32::WHITE } else { theme::IOS_GREEN },
            );
        }
        let icon_color = if active || response.hovered() {
            Color32::WHITE
        } else if is_daily {
            theme::IOS_GREEN
        } else {
            theme::LABEL_2
        };
        theme::paint_shortcut_icon(
            ui.painter(),
            shortcut,
            icon_center,
            if is_daily { 3.8 * s } else { 4.5 * s },
            icon_color,
        );

        ui.painter().text(
            egui::pos2(rect.left() + 21.0 * s, rect.center().y),
            Align2::LEFT_CENTER,
            shortcut.label(),
            crate::screen_ui::fonts::modern((10.2 * s).max(9.2)),
            if active || response.hovered() {
                Color32::WHITE
            } else {
                theme::LABEL
            },
        );

        let badge = badges.count_for(shortcut);
        if badge > 0 {
            let bpos = egui::pos2(rect.right() - 5.0 * s, rect.top() + 4.5 * s);
            theme::paint_badge(ui.painter(), bpos, badge, s * 0.8);
        }
        let _ = now;

        if response.clicked() {
            frame.events.push(UiEvent::ActivityShortcut(shortcut));
        }
        frame.record(
            &semantic,
            PARENT,
            UiNodeKind::Button,
            source,
            vec![UiPaintTrace::Text {
                value: shortcut.label().into(),
                role: "hud.activity-shortcut.label".into(),
                font_size_centi: 1020,
                color: "ui.text".into(),
            }],
            Some("typed_ui_event"),
        );
        tooltip::show(
            ui,
            frame,
            &semantic,
            PARENT,
            shortcut.hint(),
            &response,
            false,
        );
    }
}
