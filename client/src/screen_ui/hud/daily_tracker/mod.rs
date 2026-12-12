//! Standalone floating "日常追踪" iOS Live Activity Widget anchored cleanly
//! below the minimap. Tracks only custom daily commissions & activity goals —
//! never normal NPC main/side quests.

use bevy_egui::egui::{self, Align2, Pos2};
use xlqy_core::activity_hub::{ActivityHubEvent, DailyTrackerView};
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::HudFrame;
use crate::screen_ui::activity_hub::{self, fx, theme};

const PARENT: &str = "hud.daily-tracker";
const WIDTH: f32 = 166.0;
const RIGHT_EDGE: f32 = 796.0;

pub(crate) fn top(minimap_visible: bool, minimap_height: Option<f32>, minimap_state: u8) -> f32 {
    if !minimap_visible {
        return 19.0;
    }
    let h = minimap_height.unwrap_or(if minimap_state == 0 { 120.0 } else { 240.0 });
    17.0 + h + 4.0
}

pub(crate) fn draw(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    top_y: f32,
    tracker: &DailyTrackerView,
    now: f64,
) {
    let s = frame.plane.scale;
    let x = RIGHT_EDGE - WIDTH;
    let header_h = 24.0;
    let visible_rows = tracker.rows.len().min(3);
    let body_h = if tracker.expanded {
        let rows_h = if visible_rows == 0 {
            24.0
        } else {
            visible_rows as f32 * 30.0 + 4.0
        };
        let extra_h = if tracker.unaccepted_commissions > 0 { 20.0 } else { 0.0 };
        rows_h + extra_h + 30.0
    } else {
        0.0
    };
    let total_h = (header_h + body_h).min(super::BOTTOM_Y - top_y - 6.0);
    if total_h < header_h {
        return;
    }

    let panel_src = (x, top_y, WIDTH, total_h);
    let panel_rect = frame.rect(panel_src.0, panel_src.1, panel_src.2, panel_src.3);
    fx::paint_drop_shadow(ui.painter(), panel_rect, 12.0 * s, 6.0 * s);
    fx::paint_glass_surface(
        ui.painter(),
        panel_rect,
        12.0 * s,
        theme::SHEET_BG,
        theme::GLASS_EDGE,
        theme::GLASS_SPECULAR,
        1.0,
    );
    frame.record(PARENT, "ui.screen-tree", UiNodeKind::Container, panel_src, Vec::new(), None);

    let font_sm = crate::screen_ui::fonts::modern((9.4 * s).max(8.5));
    let font_md = crate::screen_ui::fonts::modern((10.5 * s).max(9.5));

    // Header row (no separate boxed bar — pure clean iOS widget header)
    let head_center_y = frame.rect(x, top_y, WIDTH, header_h).center().y;
    let dot_pos = Pos2::new(panel_rect.left() + 10.0 * s, head_center_y);
    ui.painter().circle_filled(dot_pos, 2.5 * s, theme::IOS_BLUE);

    // Click title to toggle expand/collapse (vector chevron)
    let toggle_src = (x + 2.0, top_y + 1.0, 82.0, header_h - 2.0);
    let toggle_rect = frame.rect(toggle_src.0, toggle_src.1, toggle_src.2, toggle_src.3);
    let toggle_resp = frame.interact(ui, "hud.daily-tracker.toggle", toggle_rect);
    ui.painter().text(
        Pos2::new(panel_rect.left() + 17.0 * s, head_center_y),
        Align2::LEFT_CENTER,
        xlqy_core::tr!("日常追踪"),
        font_md,
        theme::LABEL,
    );
    let chev = Pos2::new(panel_rect.left() + 68.0 * s, head_center_y);
    let cs = egui::Stroke::new((1.3 * s).max(1.0), theme::LABEL_2);
    if tracker.expanded {
        ui.painter().line_segment([Pos2::new(chev.x - 3.0 * s, chev.y - 1.5 * s), Pos2::new(chev.x, chev.y + 2.0 * s)], cs);
        ui.painter().line_segment([Pos2::new(chev.x, chev.y + 2.0 * s), Pos2::new(chev.x + 3.0 * s, chev.y - 1.5 * s)], cs);
    } else {
        ui.painter().line_segment([Pos2::new(chev.x - 1.5 * s, chev.y - 3.0 * s), Pos2::new(chev.x + 2.0 * s, chev.y)], cs);
        ui.painter().line_segment([Pos2::new(chev.x + 2.0 * s, chev.y), Pos2::new(chev.x - 1.5 * s, chev.y + 3.0 * s)], cs);
    }
    if toggle_resp.clicked() {
        frame
            .events
            .push(UiEvent::ActivityHub(ActivityHubEvent::ToggleTracker));
    }
    frame.record(
        "hud.daily-tracker.toggle",
        PARENT,
        UiNodeKind::Button,
        toggle_src,
        vec![UiPaintTrace::Text {
            value: xlqy_core::tr!("日常追踪").into(),
            role: "hud.daily-tracker.title".into(),
            font_size_centi: 1050,
            color: "text".into(),
        }],
        Some("typed_ui_event"),
    );

    if !tracker.expanded {
        return;
    }

    // Body rows inside elevated iOS rounded tiles
    let mut cursor_y = top_y + header_h + 2.0;
    if visible_rows == 0 {
        ui.painter().text(
            frame.rect(x + 8.0, cursor_y, WIDTH - 16.0, 20.0).center(),
            Align2::CENTER_CENTER,
            xlqy_core::tr!("点击打开每日日常"),
            font_sm.clone(),
            theme::LABEL_2,
        );
        cursor_y += 22.0;
    } else {
        for (i, row) in tracker.rows.iter().take(3).enumerate() {
            let r_src = (x + 6.0, cursor_y, WIDTH - 12.0, 26.0);
            let r_rect = frame.rect(r_src.0, r_src.1, r_src.2, r_src.3);
            fx::paint_ios_card(ui.painter(), r_rect, 8.0 * s, false);
            let head_txt = format!("[{}] {}", row.kind_tag, row.title);
            ui.painter().text(
                frame.rect(x + 11.0, cursor_y + 2.0, WIDTH - 56.0, 12.0).left_center(),
                Align2::LEFT_CENTER,
                &head_txt,
                font_sm.clone(),
                if row.completed { theme::IOS_GREEN } else { theme::LABEL },
            );
            let count_txt = if row.completed {
                xlqy_core::tr!("完成").to_owned()
            } else {
                format!("{}/{}", row.progress, row.required)
            };
            ui.painter().text(
                frame.rect(x + WIDTH - 50.0, cursor_y + 2.0, 39.0, 12.0).right_center(),
                Align2::RIGHT_CENTER,
                &count_txt,
                font_sm.clone(),
                if row.completed { theme::IOS_GREEN } else { theme::LABEL_2 },
            );
            let ratio = (row.progress as f32 / row.required.max(1) as f32).clamp(0.0, 1.0);
            fx::paint_ios_bar(
                ui.painter(),
                frame.rect(x + 11.0, cursor_y + 17.0, WIDTH - 22.0, 3.8),
                ratio,
                if row.completed { theme::IOS_GREEN } else { theme::IOS_BLUE },
            );
            frame.record(
                &format!("{PARENT}.row.{i}"),
                PARENT,
                UiNodeKind::Text,
                r_src,
                vec![UiPaintTrace::Text {
                    value: format!("{head_txt} {count_txt}"),
                    role: "hud.daily-tracker.row".into(),
                    font_size_centi: 940,
                    color: "text".into(),
                }],
                None,
            );
            cursor_y += 30.0;
        }
    }

    if tracker.unaccepted_commissions > 0 {
        let offer_src = (x + 6.0, cursor_y, WIDTH - 12.0, 17.0);
        let offer_rect = frame.rect(offer_src.0, offer_src.1, offer_src.2, offer_src.3);
        let resp = frame.interact(ui, "hud.daily-tracker.offers", offer_rect);
        ui.painter().rect_filled(offer_rect, 8.5 * s, theme::IOS_BLUE_SOFT);
        let txt = xlqy_core::tr!("+ {}项委托待接取", tracker.unaccepted_commissions);
        ui.painter().text(offer_rect.center(), Align2::CENTER_CENTER, &txt, font_sm.clone(), theme::IOS_BLUE);
        if resp.clicked() {
            frame
                .events
                .push(UiEvent::DailyPanel(xlqy_core::daily_panel::DailyEvent::Open(
                    xlqy_core::daily_panel::DailyTab::Today,
                )));
        }
        cursor_y += 20.0;
    }

    // Footer: 活跃度 slim capsule bar + iOS capsule CTA
    let foot_y = cursor_y + 2.0;
    let pts_txt = xlqy_core::tr!("活跃 {}/{}", tracker.points, tracker.points_cap.max(1));
    ui.painter().text(
        frame.rect(x + 8.0, foot_y, 82.0, 11.0).left_center(),
        Align2::LEFT_CENTER,
        &pts_txt,
        font_sm.clone(),
        theme::LABEL_2,
    );
    let ratio = (f32::from(tracker.points) / f32::from(tracker.points_cap.max(1))).clamp(0.0, 1.0);
    fx::paint_ios_bar(
        ui.painter(),
        frame.rect(x + 8.0, foot_y + 13.0, 90.0, 4.5),
        ratio,
        theme::IOS_GREEN,
    );
    let claim_src = (x + WIDTH - 60.0, foot_y + 1.0, 54.0, 19.0);
    let claim_rect = frame.rect(claim_src.0, claim_src.1, claim_src.2, claim_src.3);
    let claim_resp = frame.interact(ui, "hud.daily-tracker.claim", claim_rect);
    let ready = tracker.claimable_chests > 0;
    let (btn_bg, btn_fg) = if ready {
        (theme::CTA_BG, theme::CTA_TEXT)
    } else {
        (theme::PILL_NEUTRAL, theme::LABEL)
    };
    fx::paint_glass_surface(
        ui.painter(),
        claim_rect,
        9.5 * s,
        btn_bg,
        if ready { fx::claimable_rim(now) } else { theme::CARD_EDGE },
        theme::GLASS_SPECULAR,
        0.9,
    );
    let claim_txt = if ready {
        xlqy_core::tr!("领宝箱({})", tracker.claimable_chests)
    } else {
        xlqy_core::tr!("每日日常").to_owned()
    };
    ui.painter().text(claim_rect.center(), Align2::CENTER_CENTER, &claim_txt, font_sm, btn_fg);
    if claim_resp.clicked() {
        frame
            .events
            .push(UiEvent::DailyPanel(xlqy_core::daily_panel::DailyEvent::Open(
                    xlqy_core::daily_panel::DailyTab::Today,
                )));
    }
    frame.record(
        "hud.daily-tracker.claim",
        PARENT,
        UiNodeKind::Button,
        claim_src,
        vec![UiPaintTrace::Text {
            value: claim_txt,
            role: "hud.daily-tracker.claim".into(),
            font_size_centi: 940,
            color: "text".into(),
        }],
        Some("typed_ui_event"),
    );
}
