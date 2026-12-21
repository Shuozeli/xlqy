//! Daily tab — Apple Fitness Activity Ring, 5 clean iOS milestone reward chips,
//! 3 airy iOS Widget commission cards, and grouped bottom inset cards.

use bevy_egui::egui::{self, Align2, Color32, Pos2};
use xlqy_core::activity_hub::{ActivityHubEvent, ActivityHubView};
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::fx;
use super::theme::{
    self, CARD_EDGE, CARD_SPECULAR, IOS_BLUE, IOS_BLUE_SOFT, IOS_GREEN, IOS_GREEN_RING,
    IOS_GREEN_SOFT, IOS_ORANGE, IOS_ORANGE_SOFT, IOS_TEAL, IOS_TEAL_SOFT, LABEL, LABEL_2, LABEL_3,
    WELL_BG,
};
use crate::screen_ui::frame::ScreenFrame;

const PARENT: &str = "activity-hub.daily";

pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    data: &ActivityHubView,
    origin: (f32, f32, f32, f32),
    now: f64,
) {
    if data.special_hall_open {
        super::daily_sections::draw_special_hall(ui, frame, data, origin, now);
        return;
    }
    let (ox, oy, ow, _oh) = origin;
    let s = frame.plane.scale;
    let font_sm = crate::screen_ui::fonts::modern((9.8 * s).max(9.0));
    let font_md = crate::screen_ui::fonts::modern((11.5 * s).max(10.0));
    let font_lg = crate::screen_ui::fonts::modern((15.0 * s).max(13.0));

    // 1. Apple Activity Summary Card (Watch Ring left + 5 milestone reward tiles right)
    let gauge_rect = frame.rect(ox, oy, ow, 96.0);
    fx::paint_ios_card(ui.painter(), gauge_rect, 12.0 * s, false);

    // Apple Watch Activity Ring on left
    let ring_center = frame.rect(ox + 12.0, oy + 14.0, 68.0, 68.0).center();
    theme::paint_activity_ring(
        ui.painter(),
        ring_center,
        24.0 * s,
        data.badges.points_ratio(),
        (5.5 * s).max(4.5),
        IOS_GREEN,
    );
    ui.painter().text(
        Pos2::new(ring_center.x, ring_center.y - 4.0 * s),
        Align2::CENTER_CENTER,
        data.welfare.points.to_string(),
        font_lg,
        theme::GOLD_BRIGHT,
    );
    ui.painter().text(
        Pos2::new(ring_center.x, ring_center.y + 9.0 * s),
        Align2::CENTER_CENTER,
        format!("/{}", data.welfare.points_cap.max(1)),
        crate::screen_ui::fonts::modern((8.5 * s).max(8.0)),
        LABEL_2,
    );

    // Right of ring: title + slim capsule progress bar + 5 iOS reward chips
    let rx = ox + 88.0;
    let rw = ow - 100.0;
    ui.painter().text(
        frame.rect(rx, oy + 8.0, 140.0, 15.0).left_center(),
        Align2::LEFT_CENTER,
        xlqy_core::tr!("今日活跃度"),
        font_md.clone(),
        theme::GOLD_TITLE,
    );
    ui.painter().text(
        frame.rect(rx + rw - 240.0, oy + 8.0, 240.0, 15.0).right_center(),
        Align2::RIGHT_CENTER,
        xlqy_core::tr!("凑满100点领强化宝石·天兽令·强化保护"),
        font_sm.clone(),
        LABEL_2,
    );

    fx::paint_ios_bar(
        ui.painter(),
        frame.rect(rx, oy + 26.0, rw, 5.0),
        data.badges.points_ratio(),
        IOS_GREEN,
    );

    let chest_gap = 6.0;
    let chest_w = (rw - chest_gap * 4.0) / 5.0;
    for idx in 0..5 {
        let cx = rx + idx as f32 * (chest_w + chest_gap);
        let cy = oy + 38.0;
        let c_src = (cx, cy, chest_w, 48.0);
        let c_rect = frame.rect(c_src.0, c_src.1, c_src.2, c_src.3);
        let chest = data.welfare.chests.get(idx);
        let req = chest.map_or((idx as u16 + 1) * 20, |c| c.points_required);
        let claimed = chest.is_some_and(|c| c.claimed);
        let claimable = chest.is_some_and(|c| c.claimable && !c.claimed);
        let tier = chest.map_or(idx as u8, |c| c.tier);

        let id = format!("{PARENT}.chest.{tier}");
        let resp = frame.interact(ui, &id, c_rect);
        let (fill, edge, spec) = if claimed {
            (IOS_GREEN_SOFT, IOS_GREEN_RING, CARD_SPECULAR)
        } else if claimable {
            (IOS_ORANGE_SOFT, fx::claimable_rim(now + idx as f64 * 0.35), CARD_SPECULAR)
        } else {
            (WELL_BG, CARD_EDGE, Color32::TRANSPARENT)
        };
        fx::paint_glass_surface(ui.painter(), c_rect, 9.0 * s, fill, edge, spec, if claimable { 1.2 } else { 0.8 });

        let glyph_pos = Pos2::new(c_rect.left() + 13.0 * s, c_rect.top() + 15.0 * s);
        fx::paint_reward_glyph(ui.painter(), glyph_pos, 6.2 * s, claimed, claimable);

        let req_label = xlqy_core::tr!("{}点", req);
        ui.painter().text(
            frame.rect(cx + 24.0, cy + 5.0, chest_w - 28.0, 12.0).left_center(),
            Align2::LEFT_CENTER,
            &req_label,
            crate::screen_ui::fonts::modern((10.5 * s).max(9.5)),
            if claimable { IOS_ORANGE } else { LABEL },
        );
        let state_label = if claimed {
            xlqy_core::tr!("已领")
        } else if claimable {
            xlqy_core::tr!("领取")
        } else {
            xlqy_core::tr!("未达")
        };
        ui.painter().text(
            frame.rect(cx + 24.0, cy + 17.0, chest_w - 28.0, 11.0).left_center(),
            Align2::LEFT_CENTER,
            state_label,
            crate::screen_ui::fonts::modern((8.8 * s).max(8.2)),
            if claimed { IOS_GREEN } else if claimable { IOS_ORANGE } else { LABEL_3 },
        );
        let desc = chest
            .map(|c| c.contents.as_str())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| xlqy_core::tr!("活跃宝箱奖励"));
        ui.painter().text(
            frame.rect(cx + 6.0, cy + 32.0, chest_w - 12.0, 12.0).left_center(),
            Align2::LEFT_CENTER,
            &truncate_chars(desc, 7),
            crate::screen_ui::fonts::modern((8.5 * s).max(8.0)),
            LABEL_2,
        );
        // The card shows a truncated line; hovering shows every reward.
        let resp = resp.on_hover_text(desc);
        if resp.clicked() && claimable {
            super::trigger_burst(
                ui.ctx(),
                c_rect.center(),
                now,
                false,
                xlqy_core::tr!("已领{}点宝箱！", req),
            );
            frame
                .events
                .push(UiEvent::ActivityHub(ActivityHubEvent::ClaimChest(tier)));
        }
        frame.record(
            &id,
            PARENT,
            UiNodeKind::Button,
            c_src,
            vec![UiPaintTrace::Text {
                value: format!("{req_label} {state_label}"),
                role: "activity-hub.chest".into(),
                font_size_centi: 1050,
                color: "text".into(),
            }],
            Some("typed_ui_event"),
        );
    }

    // 2. Daily Commissions Header + 3 Airy iOS Widget Cards
    let comm_y = oy + 104.0;
    ui.painter().text(
        frame.rect(ox + 2.0, comm_y, 340.0, 16.0).left_center(),
        Align2::LEFT_CENTER,
        xlqy_core::tr!("每日委托 · 产属性宝石 · 每项+10活跃（须先接取）"),
        font_md.clone(),
        theme::GOLD_TITLE,
    );
    let has_unaccepted = data.commissions.iter().any(|c| !c.accepted && !c.completed);
    if has_unaccepted || data.commissions.is_empty() {
        draw_ios_pill(
            ui,
            frame,
            "activity-hub.daily.accept-commissions",
            (ox + ow - 96.0, comm_y - 2.0, 96.0, 20.0),
            xlqy_core::tr!("一键接取委托"),
            IOS_BLUE_SOFT,
            IOS_BLUE,
            now,
            ActivityHubEvent::AcceptAllCommissions,
        );
    } else {
        let done_src = (ox + ow - 96.0, comm_y - 2.0, 96.0, 20.0);
        let done_rect = frame.rect(done_src.0, done_src.1, done_src.2, done_src.3);
        ui.painter().rect_filled(done_rect, 10.0 * s, IOS_GREEN_SOFT);
        ui.painter().text(
            done_rect.center(),
            Align2::CENTER_CENTER,
            xlqy_core::tr!("今日已全接"),
            font_sm.clone(),
            IOS_GREEN,
        );
    }

    let card_y = comm_y + 23.0;
    let card_gap = 8.0;
    let card_w = (ow - card_gap * 2.0) / 3.0;
    for idx in 0..3 {
        let cx = ox + idx as f32 * (card_w + card_gap);
        let c_rect = frame.rect(cx, card_y, card_w, 106.0);
        fx::paint_ios_card(ui.painter(), c_rect, 12.0 * s, false);

        if let Some(comm) = data.commissions.get(idx) {
            let tag = if comm.is_gather {
                xlqy_core::tr!("采集")
            } else {
                xlqy_core::tr!("清剿")
            };
            let tag_rect = frame.rect(cx + 10.0, card_y + 9.0, 34.0, 16.0);
            let (tag_bg, tag_fg) = if comm.is_gather {
                (IOS_TEAL_SOFT, IOS_TEAL)
            } else {
                (IOS_ORANGE_SOFT, IOS_ORANGE)
            };
            ui.painter().rect_filled(tag_rect, 8.0 * s, tag_bg);
            ui.painter().text(tag_rect.center(), Align2::CENTER_CENTER, tag, font_sm.clone(), tag_fg);

            let prog = format!("{}/{}", comm.progress, comm.required);
            ui.painter().text(
                frame.rect(cx + 48.0, card_y + 9.0, card_w - 58.0, 16.0).right_center(),
                Align2::RIGHT_CENTER,
                &prog,
                font_sm.clone(),
                if comm.completed { IOS_GREEN } else { LABEL_2 },
            );
            ui.painter().text(
                frame.rect(cx + 10.0, card_y + 29.0, card_w - 20.0, 16.0).left_center(),
                Align2::LEFT_CENTER,
                &truncate_chars(&comm.target, 11),
                font_md.clone(),
                LABEL,
            );
            let place = format!("{} · {}", comm.map, truncate_chars(&comm.reward, 9));
            ui.painter().text(
                frame.rect(cx + 10.0, card_y + 46.0, card_w - 20.0, 13.0).left_center(),
                Align2::LEFT_CENTER,
                &place,
                font_sm.clone(),
                LABEL_2,
            );
            let ratio = f32::from(comm.progress) / f32::from(comm.required.max(1));
            fx::paint_ios_bar(
                ui.painter(),
                frame.rect(cx + 10.0, card_y + 64.0, card_w - 20.0, 4.5),
                ratio,
                if comm.completed { IOS_GREEN } else { IOS_BLUE },
            );
            let btn_src = (cx + 10.0, card_y + 76.0, card_w - 20.0, 22.0);
            if comm.completed {
                let r = frame.rect(btn_src.0, btn_src.1, btn_src.2, btn_src.3);
                ui.painter().rect_filled(r, 11.0 * s, IOS_GREEN_SOFT);
                theme::paint_checkmark(ui.painter(), Pos2::new(r.center().x - 22.0 * s, r.center().y), 3.6 * s, IOS_GREEN);
                ui.painter().text(
                    Pos2::new(r.center().x + 5.0 * s, r.center().y),
                    Align2::CENTER_CENTER,
                    xlqy_core::tr!("已完成"),
                    font_sm.clone(),
                    IOS_GREEN,
                );
            } else if !comm.accepted {
                draw_ios_pill(
                    ui,
                    frame,
                    &format!("{PARENT}.commission.{idx}.accept"),
                    btn_src,
                    xlqy_core::tr!("接取委托"),
                    theme::CTA_BG,
                    theme::CTA_TEXT,
                    now,
                    ActivityHubEvent::AcceptCommission(idx),
                );
            } else {
                // Accepted: the player hunts it by hand or with the normal
                // 仙侣助手 挂机 (任务挂机 was removed on 2026-11-23).
                let r = frame.rect(btn_src.0, btn_src.1, btn_src.2, btn_src.3);
                ui.painter().rect_filled(r, 11.0 * s, theme::PILL_NEUTRAL);
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    xlqy_core::tr!("进行中"),
                    font_sm.clone(),
                    LABEL_2,
                );
            }
        } else {
            ui.painter().text(
                c_rect.center(),
                Align2::CENTER_CENTER,
                xlqy_core::tr!("今日委托待刷新"),
                font_sm.clone(),
                LABEL_2,
            );
        }
    }

    // 3. Bottom Split: iOS Grouped Inset Lists
    super::daily_sections::draw_bottom_sections(ui, frame, data, ox, card_y + 114.0, ow, now);
}

pub(super) use super::daily_sections::{draw_ios_pill, truncate_chars};
