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

/// XLQY 3.0 4-Capsule Minimap HUD (`活动 / 打宝 / 工坊 / 仙坛`).
/// Consolidates the 6 redundant ActivityHub tab pills into 4 clear top-level
/// pillars so players can reach Activity, Map Guide/Bosses, Unified Workshop
/// (Equip + Pets/Mounts + Alchemy + Filter), and Gacha/Titles in one click.
pub(crate) fn draw_v3_four_capsules(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    anchor_left: f32,
    badges: &ActivityHubBadges,
    v3_hud: &mut crate::screen_ui::v3_panels::V3HudState,
    now: f64,
) {
    let first = button_rect(0, anchor_left);
    let s = frame.plane.scale;
    frame.record(
        PARENT,
        "ui.screen-tree",
        UiNodeKind::Container,
        (first.0, first.1, WIDTH, 4.0 * (HEIGHT + GAP) - GAP),
        Vec::new(),
        None,
    );

    struct CapsuleDef {
        id: &'static str,
        label: &'static str,
        hint: &'static str,
        accent: Color32,
        active: bool,
        badge: u8,
        shortcut_icon: ActivityShortcut,
    }

    let farm_active = v3_hud.map_guide_open || v3_hud.sky_board_open || v3_hud.tower_ranking_open;
    let workshop_active = v3_hud.alchemy_open;
    let altar_active = v3_hud.gacha_open || v3_hud.titles_open;

    let defs = [
        CapsuleDef {
            id: "activity",
            label: xlqy_core::tr!("活动"),
            hint: xlqy_core::tr!("日常委托 · 福利签到 · 周常赛季 · 副本"),
            accent: theme::IOS_GREEN,
            active: badges.hub_open,
            badge: badges.count_for(ActivityShortcut::Main),
            shortcut_icon: ActivityShortcut::Daily,
        },
        CapsuleDef {
            id: "farm",
            label: xlqy_core::tr!("打宝"),
            hint: xlqy_core::tr!("战力找图 · 天时灵气 · 通天榜"),
            accent: theme::IOS_ORANGE,
            active: farm_active,
            badge: 0,
            shortcut_icon: ActivityShortcut::Dungeon,
        },
        CapsuleDef {
            id: "workshop",
            label: xlqy_core::tr!("工坊"),
            hint: xlqy_core::tr!("装备强化 · 宠骑养成 · 炼丹制符 · 滤鼎提纯"),
            accent: theme::IOS_TEAL,
            active: workshop_active,
            badge: 0,
            shortcut_icon: ActivityShortcut::Main,
        },
        CapsuleDef {
            id: "altar",
            label: xlqy_core::tr!("仙坛"),
            hint: xlqy_core::tr!("万兽仙坛 · 称号殿"),
            accent: theme::IOS_PURPLE,
            active: altar_active,
            badge: 0,
            shortcut_icon: ActivityShortcut::Welfare,
        },
    ];

    let _ = now;
    for (index, def) in defs.into_iter().enumerate() {
        let source = button_rect(index, anchor_left);
        let rect = frame.rect(source.0, source.1, source.2, source.3);
        let semantic = if index == 0 {
            format!("{PARENT}.{}", def.id)
        } else {
            format!("hud.v3-shortcuts.{}", def.id)
        };
        let response = frame.interact(ui, &semantic, rect);
        let pressed = response.is_pointer_button_down_on();
        let (fill, edge, spec) = if pressed || def.active {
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
        if index == 0 {
            theme::paint_activity_ring(
                ui.painter(),
                icon_center,
                6.2 * s,
                badges.points_ratio(),
                (1.5 * s).max(1.2),
                if def.active { Color32::WHITE } else { def.accent },
            );
        }
        let icon_color = if def.active || response.hovered() {
            Color32::WHITE
        } else {
            def.accent
        };
        theme::paint_shortcut_icon(
            ui.painter(),
            def.shortcut_icon,
            icon_center,
            if index == 0 { 3.8 * s } else { 4.5 * s },
            icon_color,
        );

        ui.painter().text(
            egui::pos2(rect.left() + 21.0 * s, rect.center().y),
            Align2::LEFT_CENTER,
            def.label,
            crate::screen_ui::fonts::modern((10.2 * s).max(9.2)),
            if def.active || response.hovered() {
                Color32::WHITE
            } else {
                theme::LABEL
            },
        );
        if def.badge > 0 {
            let bpos = egui::pos2(rect.right() - 5.0 * s, rect.top() + 4.5 * s);
            theme::paint_badge(ui.painter(), bpos, def.badge, s * 0.8);
        }

        if response.clicked() {
            match index {
                0 => frame
                    .events
                    .push(UiEvent::ActivityShortcut(ActivityShortcut::Main)),
                1 => {
                    if farm_active {
                        v3_hud.map_guide_open = false;
                        v3_hud.sky_board_open = false;
                        v3_hud.tower_ranking_open = false;
                    } else {
                        v3_hud.open_farm_tab(0);
                    }
                }
                2 => {
                    if workshop_active {
                        v3_hud.alchemy_open = false;
                    } else {
                        v3_hud.open_workshop(3);
                    }
                }
                _ => {
                    if altar_active {
                        v3_hud.gacha_open = false;
                        v3_hud.titles_open = false;
                    } else {
                        v3_hud.open_altar_tab(0);
                    }
                }
            }
        }
        frame.record(
            &semantic,
            PARENT,
            UiNodeKind::Button,
            source,
            vec![UiPaintTrace::Text {
                value: def.label.into(),
                role: "hud.activity-shortcut.label".into(),
                font_size_centi: 1020,
                color: "ui.text".into(),
            }],
            Some("typed_ui_event"),
        );
        tooltip::show(ui, frame, &semantic, PARENT, def.hint, &response, false);
    }
}
