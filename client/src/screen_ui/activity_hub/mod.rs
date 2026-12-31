//! Dedicated modern standalone Daily Activity Center (`WindowId::ActivityHub`).
//!
//! Zero-blur Apple iOS / iPadOS Dark Vibrancy ("Liquid Glass Lite") sheet:
//! concentric squircle rounding, 1px specular glass catchlights, spring-sliding
//! iOS Segmented Control, real iOS Toggle Switches, Apple Watch Activity Ring,
//! and Dynamic Island top notification pill — zero PNGs, ultra-low GPU cost.

mod daily_sections;
mod daily_tab;
mod dungeon_calendar_tab;
pub(crate) mod fx;
mod fx_ornaments;
mod guide_layout;
mod guide_tab;
pub(crate) mod theme;
mod welfare_tab;
mod weekly_tab;

#[cfg(test)]
mod dsl_tests;
#[cfg(test)]
mod guide_tests;
#[cfg(test)]
pub(crate) mod snapshot_tests;

use bevy_egui::egui::{self, Align2, Color32, Pos2};
use xlqy_core::activity_hub::{ActivityHubEvent, ActivityHubView, ActivityTab};
use xlqy_core::activity_shortcuts::ActivityShortcut;
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiPaintTrace, UiRenderTree};

use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};

/// Standalone iPadOS-style floating sheet inside the 800×600 source plane,
/// clear of the 18px top bar, 535px bottom HUD, and the right-side minimap /
/// shortcuts / live-activity tracker cluster.
pub(crate) const WINDOW: (f32, f32, f32, f32) = (16.0, 52.0, 548.0, 434.0);
const PARENT: &str = "window.ActivityHub";

#[derive(Clone, Default)]
pub(super) struct FxBurstState {
    pub origin: Pos2,
    pub started_at: f64,
    pub is_green: bool,
    pub toast: String,
    pub active: bool,
}

pub(super) fn trigger_burst(
    ctx: &egui::Context,
    origin: Pos2,
    now: f64,
    is_green: bool,
    toast: impl Into<String>,
) {
    let id = egui::Id::new("xlqy.activity-hub.fx-burst");
    ctx.data_mut(|d| {
        d.insert_temp(
            id,
            FxBurstState {
                origin,
                started_at: now,
                is_green,
                toast: toast.into(),
                active: true,
            },
        );
    });
}

#[cfg(test)]
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    data: &ActivityHubView,
    now: f64,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    draw_with_v3(context, plane, data, now, None, interactive, events, trace);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_with_v3(
    context: &egui::Context,
    plane: SourcePlane,
    data: &ActivityHubView,
    now: f64,
    mut v3_hud: Option<&mut crate::screen_ui::v3_panels::V3HudState>,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(WINDOW);
    let mut frame = ScreenFrame::new(plane, interactive, events, trace);
    let rect = frame.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3);
    egui::Area::new("xlqy.screen.activity-hub".into())
        .order(egui::Order::Foreground)
        .interactable(false)
        .fixed_pos(rect.min)
        .default_size(rect.size())
        .show(context, |ui| {
            ui.set_min_size(rect.size());
            draw_inside_with_v3(ui, &mut frame, data, now, v3_hud.as_deref_mut());
        });
}

#[cfg(test)]
pub(crate) fn draw_inside(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    data: &ActivityHubView,
    now: f64,
) {
    draw_inside_with_v3(ui, frame, data, now, None);
}

pub(crate) fn draw_inside_with_v3(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    data: &ActivityHubView,
    now: f64,
    mut v3_hud: Option<&mut crate::screen_ui::v3_panels::V3HudState>,
) {
    let (wx, wy, ww, wh) = WINDOW;
    let s = frame.plane.scale;
    let panel_rect = frame.rect(wx, wy, ww, wh);
    let _ = frame.interact(ui, PARENT, panel_rect);
    frame.record(PARENT, "ui.screen-tree", UiNodeKind::Window, WINDOW, Vec::new(), None);

    // 1-2. The shared glass sheet, header (titanium app icon) and × (`glass`).
    crate::screen_ui::glass::paint_sheet(ui, frame, WINDOW);
    let sub_text = if data.notice.is_empty() {
        xlqy_core::tr!("每日委托与活动")
    } else {
        data.notice.as_str()
    };
    let sub_text = daily_tab::truncate_chars(sub_text, 24);
    crate::screen_ui::glass::header(
        ui,
        frame,
        crate::screen_ui::glass::Header {
            parent: PARENT,
            window: WINDOW,
            icon: Some(|p, c, r, ink| theme::paint_shortcut_icon(p, ActivityShortcut::Main, c, r, ink)),
            title: xlqy_core::tr!("仙途活动"),
            subtitle: (&sub_text, if data.notice.is_empty() { theme::LABEL_2 } else { theme::IOS_GREEN }),
            close_id: "activity-hub.close",
            close: UiEvent::ActivityHub(ActivityHubEvent::Close),
            guide: Some(xlqy_core::guide_links::topic_of_activity(data.active_tab)),
        },
    );

    // Header shortcuts for 天时灵气 / 通天榜 / 万兽坛 (replacing retired right-side v3.widget).
    if let Some(v3) = v3_hud.as_deref_mut() {
        let pills: [(&str, &str, f32, u8); 3] = [
            ("activity-hub.v3.sky", xlqy_core::tr!("灵气"), 48.0, 0),
            ("activity-hub.v3.tower", xlqy_core::tr!("通天榜"), 56.0, 1),
            ("activity-hub.v3.gacha", xlqy_core::tr!("万兽坛"), 56.0, 2),
        ];
        let mut px = wx + ww - 212.0;
        for (id, lbl, pw, kind) in pills {
            let active = match kind {
                0 => v3.sky_board_open,
                1 => v3.tower_ranking_open,
                _ => v3.gacha_open,
            };
            if crate::screen_ui::v3_panels::glass_pill_button(
                ui,
                frame,
                PARENT,
                id,
                (px, wy + 13.0, pw, 22.0),
                lbl,
                active,
                true,
            ) {
                match kind {
                    0 => v3.open_sky_board(),
                    1 => v3.open_tower_ranking(),
                    _ => v3.open_gacha(),
                }
                frame
                    .events
                    .push(UiEvent::ActivityHub(ActivityHubEvent::Close));
            }
            px += pw + 6.0;
        }
    }

    // 3. Full-Width Apple iOS Segmented Control (6 tabs + animated sliding thumb!)
    let seg_x = wx + 14.0;
    let seg_y = wy + 48.0;
    let seg_w = ww - 28.0;
    let seg_h = 28.0;
    let seg_rect = frame.rect(seg_x, seg_y, seg_w, seg_h);
    fx::paint_glass_surface(
        ui.painter(),
        seg_rect,
        9.0 * s,
        theme::WELL_BG,
        theme::CARD_EDGE,
        Color32::TRANSPARENT,
        0.8,
    );

    // 玩法介绍 has no minimap shortcut and so no badge.
    let tab_shortcuts = [
        (ActivityTab::Daily, Some(ActivityShortcut::Daily)),
        (ActivityTab::Welfare, Some(ActivityShortcut::Welfare)),
        (ActivityTab::Weekly, Some(ActivityShortcut::Weekly)),
        (ActivityTab::Dungeon, Some(ActivityShortcut::Dungeon)),
        (ActivityTab::Calendar, Some(ActivityShortcut::Calendar)),
        (ActivityTab::Guide, None),
    ];
    let active_idx = tab_shortcuts
        .iter()
        .position(|(t, _)| *t == data.active_tab)
        .unwrap_or(0);
    let anim_pos = fx::animate_segment(ui.ctx(), active_idx, now);

    let pad = 2.5;
    let slot_w = (seg_w - pad * 2.0) / tab_shortcuts.len() as f32;
    let thumb_x = seg_x + pad + anim_pos * slot_w;
    let thumb_rect = frame.rect(thumb_x, seg_y + pad, slot_w, seg_h - pad * 2.0);
    fx::paint_drop_shadow(ui.painter(), thumb_rect, 7.0 * s, 2.0 * s);
    fx::paint_glass_surface(
        ui.painter(),
        thumb_rect,
        7.0 * s,
        theme::THUMB_BG,
        theme::GLASS_EDGE,
        theme::GLASS_SPECULAR,
        1.0,
    );

    for (idx, (tab, icon)) in tab_shortcuts.into_iter().enumerate() {
        let tx = seg_x + pad + idx as f32 * slot_w;
        let t_src = (tx, seg_y + pad, slot_w, seg_h - pad * 2.0);
        let t_rect = frame.rect(t_src.0, t_src.1, t_src.2, t_src.3);
        let id = format!("activity-hub.tab.{}", tab.id());
        let resp = frame.interact(ui, &id, t_rect);
        let active = data.active_tab == tab;

        let badge = icon.map_or(0, |icon| data.badges.count_for(icon));
        let text_x = if badge > 0 {
            t_rect.center().x - 5.0 * s
        } else {
            t_rect.center().x
        };
        ui.painter().text(
            Pos2::new(text_x, t_rect.center().y),
            Align2::CENTER_CENTER,
            tab.label(),
            crate::screen_ui::fonts::modern((11.0 * s).max(10.0)),
            if active {
                theme::GOLD_BRIGHT
            } else if resp.hovered() {
                theme::LABEL
            } else {
                theme::LABEL_2
            },
        );
        if badge > 0 {
            let bpos = Pos2::new(t_rect.right() - 10.0 * s, t_rect.center().y);
            theme::paint_badge(ui.painter(), bpos, badge, s * 0.85);
        }
        if resp.clicked() {
            // 今日日常 and 活动日历 moved to the 每日日常 panel
            // (docs/design/daily-panel.md); the hub keeps the other tabs.
            let daily = match tab {
                ActivityTab::Daily => Some(xlqy_core::daily_panel::DailyTab::Today),
                ActivityTab::Calendar => Some(xlqy_core::daily_panel::DailyTab::Calendar),
                _ => None,
            };
            match daily {
                Some(daily) => {
                    frame.events.push(UiEvent::ActivityHub(ActivityHubEvent::Close));
                    frame.events.push(UiEvent::DailyPanel(xlqy_core::daily_panel::DailyEvent::Open(daily)));
                }
                None => frame
                    .events
                    .push(UiEvent::ActivityHub(ActivityHubEvent::SelectTab(tab))),
            }
        }
        frame.record(
            &id,
            PARENT,
            UiNodeKind::Button,
            t_src,
            vec![UiPaintTrace::Text {
                value: tab.label().to_owned(),
                role: "activity-hub.tab".into(),
                font_size_centi: 1100,
                color: "text".into(),
            }],
            Some("typed_ui_event"),
        );
    }

    // 4. Full-Width Spacious Content Canvas (520×334)
    let content_origin = (wx + 14.0, wy + 86.0, ww - 28.0, wh - 98.0);
    match data.active_tab {
        ActivityTab::Daily => daily_tab::draw(ui, frame, data, content_origin, now),
        ActivityTab::Welfare => welfare_tab::draw(ui, frame, data, content_origin, now),
        ActivityTab::Weekly => weekly_tab::draw(ui, frame, data, content_origin, now),
        ActivityTab::Dungeon => {
            dungeon_calendar_tab::draw_dungeon(ui, frame, data, content_origin, now, v3_hud)
        }
        ActivityTab::Calendar => dungeon_calendar_tab::draw_calendar(ui, frame, data, content_origin, now),
        ActivityTab::Guide => guide_tab::draw(ui, frame, data, content_origin),
    }

    // 5. Tactile Press Ripple + iPhone Dynamic Island Top Notification Pill
    let burst_id = egui::Id::new("xlqy.activity-hub.fx-burst");
    if let Some(burst) = ui.ctx().data(|d| d.get_temp::<FxBurstState>(burst_id)) {
        if burst.active {
            let age = (now - burst.started_at) as f32;
            fx::paint_touch_ripple(ui.painter(), burst.origin, age, burst.is_green);
            fx::paint_dynamic_island_toast(
                ui.painter(),
                Pos2::new(panel_rect.center().x, panel_rect.top() + 4.0 * s),
                &burst.toast,
                age,
                burst.is_green,
                s,
            );
        }
    }
}
