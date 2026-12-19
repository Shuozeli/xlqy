//! Welfare & monthly sign-in tab — Apple Calendar–style day grid, clean iOS
//! summary banner, and soft green checkmark status chips.

use bevy_egui::egui::{self, Align2, Pos2};
use xlqy_core::activity_hub::{ActivityHubEvent, ActivityHubView};
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::daily_tab::{draw_ios_pill, truncate_chars};
use super::fx;
use super::theme::{
    self, IOS_BLUE, IOS_GREEN, IOS_GREEN_RING, IOS_GREEN_SOFT, LABEL, LABEL_2, LABEL_3,
    PILL_NEUTRAL,
};
use crate::screen_ui::frame::ScreenFrame;

const PARENT: &str = "activity-hub.welfare";

pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    data: &ActivityHubView,
    origin: (f32, f32, f32, f32),
    now: f64,
) {
    let (ox, oy, ow, _oh) = origin;
    let s = frame.plane.scale;
    let font_sm = crate::screen_ui::fonts::modern((9.8 * s).max(9.0));
    let font_md = crate::screen_ui::fonts::modern((11.5 * s).max(10.0));
    let w = &data.welfare;
    let signed_count = w.sign_mask.count_ones() as u8;

    // 1. Top iOS Summary Banner
    let top_rect = frame.rect(ox, oy, ow, 52.0);
    fx::paint_ios_card(ui.painter(), top_rect, 12.0 * s, false);
    ui.painter().text(
        frame.rect(ox + 14.0, oy + 9.0, 260.0, 16.0).left_center(),
        Align2::LEFT_CENTER,
        xlqy_core::tr!("每月签到 · 本月已签 {} 天", signed_count),
        font_md.clone(),
        theme::GOLD_TITLE,
    );
    let daily_hint = if w.sign_daily_contents.is_empty() {
        xlqy_core::tr!("每日签到可得钱与元神，累签解锁天兽令与强化宝石")
    } else {
        w.sign_daily_contents.as_str()
    };
    let hint_rect = frame.rect(ox + 14.0, oy + 29.0, ow - 140.0, 14.0);
    ui.painter().text(
        hint_rect.left_center(),
        Align2::LEFT_CENTER,
        &truncate_chars(daily_hint, 32),
        font_sm.clone(),
        LABEL_2,
    );
    // Truncated lines show every reward on hover (hover only, no action).
    ui.interact(hint_rect, egui::Id::new(format!("{PARENT}.daily-hint")), egui::Sense::hover())
        .on_hover_text(daily_hint);

    let sign_src = (ox + ow - 110.0, oy + 13.0, 96.0, 26.0);
    if w.signed_today {
        let r = frame.rect(sign_src.0, sign_src.1, sign_src.2, sign_src.3);
        ui.painter().rect_filled(r, 13.0 * s, IOS_GREEN_SOFT);
        theme::paint_checkmark(ui.painter(), Pos2::new(r.center().x - 24.0 * s, r.center().y), 3.8 * s, IOS_GREEN);
        ui.painter().text(
            Pos2::new(r.center().x + 6.0 * s, r.center().y),
            Align2::CENTER_CENTER,
            xlqy_core::tr!("今日已签"),
            font_md.clone(),
            IOS_GREEN,
        );
    } else {
        draw_ios_pill(
            ui,
            frame,
            "activity-hub.welfare.sign-in",
            sign_src,
            xlqy_core::tr!("立即签到"),
            theme::CTA_BG,
            theme::CTA_TEXT,
            now,
            ActivityHubEvent::SignIn,
        );
    }

    // 2. Cumulative Milestones (7 / 14 / 21 / 28)
    let mile_y = oy + 60.0;
    let gap = 8.0;
    let mw = (ow - gap * 3.0) / 4.0;
    for (idx, default_d) in [7u8, 14, 21, 28].into_iter().enumerate() {
        let mx = ox + idx as f32 * (mw + gap);
        let m_rect = frame.rect(mx, mile_y, mw, 50.0);
        let m = w.sign_milestones.get(idx);
        let days = m.map_or(default_d, |v| v.days);
        let reached = m.map_or(signed_count >= days, |v| v.reached);
        if reached {
            fx::paint_glass_surface(
                ui.painter(),
                m_rect,
                10.0 * s,
                IOS_GREEN_SOFT,
                IOS_GREEN_RING,
                theme::CARD_SPECULAR,
                0.9,
            );
        } else {
            fx::paint_ios_card(ui.painter(), m_rect, 10.0 * s, false);
        }
        ui.painter().text(
            frame.rect(mx + 10.0, mile_y + 8.0, mw - 20.0, 14.0).left_center(),
            Align2::LEFT_CENTER,
            xlqy_core::tr!("累签{}天", days),
            font_md.clone(),
            if reached { IOS_GREEN } else { LABEL },
        );
        let status_txt = if reached {
            xlqy_core::tr!("已达").to_owned()
        } else {
            format!("{signed_count}/{days}")
        };
        ui.painter().text(
            frame.rect(mx + 10.0, mile_y + 8.0, mw - 20.0, 14.0).right_center(),
            Align2::RIGHT_CENTER,
            &status_txt,
            font_sm.clone(),
            if reached { IOS_GREEN } else { LABEL_2 },
        );
        let desc = m
            .map(|v| v.contents.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| xlqy_core::tr!("钱与天兽令"));
        ui.painter().text(
            frame.rect(mx + 10.0, mile_y + 27.0, mw - 20.0, 16.0).left_center(),
            Align2::LEFT_CENTER,
            &truncate_chars(desc, 10),
            font_sm.clone(),
            LABEL_2,
        );
        ui.interact(m_rect, egui::Id::new(format!("{PARENT}.milestone.{days}")), egui::Sense::hover())
            .on_hover_text(desc);
    }

    // 3. Apple Calendar App–style 30-Day Grid (circular/squircle chips, no heavy boxes)
    let grid_y = mile_y + 58.0;
    let grid_rect = frame.rect(ox, grid_y, ow, 168.0);
    fx::paint_ios_card(ui.painter(), grid_rect, 12.0 * s, false);
    ui.painter().text(
        frame.rect(ox + 14.0, grid_y + 9.0, 160.0, 14.0).left_center(),
        Align2::LEFT_CENTER,
        xlqy_core::tr!("本月签到日历"),
        font_md.clone(),
        theme::GOLD_TITLE,
    );

    let total_days = w.sign_month_days.clamp(28, 31);
    let cols = 10usize;
    let cell_w = (ow - 28.0) / cols as f32;
    let cell_h = 42.0;
    for day in 1..=total_days {
        let idx = usize::from(day - 1);
        let col = idx % cols;
        let row = idx / cols;
        if row >= 3 {
            break;
        }
        let cx = ox + 14.0 + col as f32 * cell_w;
        let cy = grid_y + 30.0 + row as f32 * cell_h;
        let c_src = (cx + 3.0, cy + 2.0, cell_w - 6.0, cell_h - 6.0);
        let c_rect = frame.rect(c_src.0, c_src.1, c_src.2, c_src.3);
        let signed = (w.sign_mask & (1u32 << (day - 1))) != 0;
        let is_today = day == w.sign_today;

        let circle_center = Pos2::new(c_rect.center().x, c_rect.top() + 13.5 * s);
        let circle_r = 12.0 * s;
        if is_today && !signed {
            ui.painter().circle_filled(circle_center, circle_r, theme::CTA_BG);
            ui.painter().circle_stroke(circle_center, circle_r + 1.5 * s, egui::Stroke::new(1.2, fx::claimable_rim(now)));
        } else if signed {
            ui.painter().circle_filled(circle_center, circle_r, IOS_GREEN_SOFT);
        } else {
            ui.painter().circle_filled(circle_center, circle_r, theme::rgba(PILL_NEUTRAL.r(), PILL_NEUTRAL.g(), PILL_NEUTRAL.b(), 110));
        }

        ui.painter().text(
            circle_center,
            Align2::CENTER_CENTER,
            day.to_string(),
            font_md.clone(),
            if is_today && !signed {
                theme::CTA_TEXT
            } else if signed {
                IOS_GREEN
            } else {
                LABEL_2
            },
        );
        if signed {
            // Subtle iOS green dot under signed day (just like Apple Calendar event dot)
            ui.painter().circle_filled(
                Pos2::new(c_rect.center().x, c_rect.bottom() - 4.0 * s),
                2.1 * s,
                IOS_GREEN,
            );
        } else if is_today {
            ui.painter().text(
                Pos2::new(c_rect.center().x, c_rect.bottom() - 4.0 * s),
                Align2::CENTER_CENTER,
                xlqy_core::tr!("今"),
                crate::screen_ui::fonts::modern((8.2 * s).max(7.8)),
                IOS_BLUE,
            );
        }

        if is_today && !signed {
            let id = format!("{PARENT}.day.{day}");
            let resp = frame.interact(ui, &id, c_rect);
            if resp.clicked() {
                super::trigger_burst(
                    ui.ctx(),
                    c_rect.center(),
                    now,
                    true,
                    xlqy_core::tr!("今日签到成功！"),
                );
                frame.events.push(UiEvent::ActivityHub(ActivityHubEvent::SignIn));
            }
            frame.record(
                &id,
                PARENT,
                UiNodeKind::Button,
                c_src,
                vec![UiPaintTrace::Text {
                    value: day.to_string(),
                    role: "activity-hub.sign-day".into(),
                    font_size_centi: 1100,
                    color: "text".into(),
                }],
                Some("typed_ui_event"),
            );
        }
    }

    // 4. Clean iOS Footnote Line
    let foot_y = grid_y + 174.0;
    let gold_info = xlqy_core::tr!(
        "本周活动元宝 {}/{}   ·   账号领奖角色 {}/{}",
        w.week_item_gold,
        w.week_item_gold_cap.max(500),
        w.account_claimers,
        w.account_claimers_max.max(2)
    );
    ui.painter().text(
        frame.rect(ox + 6.0, foot_y, ow - 12.0, 18.0).left_center(),
        Align2::LEFT_CENTER,
        &gold_info,
        font_sm,
        LABEL_3,
    );
}
