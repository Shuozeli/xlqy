//! Weekly activity milestones, season battle-pass track, and iOS grouped
//! inset achievements list.

use bevy_egui::egui::{self, Align2, Color32, Pos2, Stroke};
use xlqy_core::activity_hub::{ActivityHubEvent, ActivityHubView};
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::daily_tab::{draw_ios_pill, truncate_chars};
use super::fx;
use super::theme::{
    CARD_EDGE, CARD_SPECULAR, IOS_BLUE, IOS_GREEN, IOS_GREEN_RING, IOS_GREEN_SOFT, IOS_ORANGE,
    IOS_ORANGE_SOFT, LABEL, LABEL_2, LABEL_3, PILL_NEUTRAL, SEPARATOR, WELL_BG,
};
use crate::screen_ui::frame::ScreenFrame;

const PARENT: &str = "activity-hub.weekly";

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

    // 1. Weekly Activity Card + 3 Milestone Reward Tiles (300 / 500 / 700)
    let top_rect = frame.rect(ox, oy, ow, 102.0);
    fx::paint_ios_card(ui.painter(), top_rect, 12.0 * s, false);
    ui.painter().text(
        frame.rect(ox + 14.0, oy + 8.0, 190.0, 16.0).left_center(),
        Align2::LEFT_CENTER,
        xlqy_core::tr!("本周活跃度  {} / 700", w.week_points),
        font_md.clone(),
        super::theme::GOLD_TITLE,
    );
    ui.painter().text(
        frame.rect(ox + ow - 170.0, oy + 8.0, 156.0, 16.0).right_center(),
        Align2::RIGHT_CENTER,
        xlqy_core::tr!("每周一 00:00 重置"),
        font_sm.clone(),
        LABEL_2,
    );
    fx::paint_ios_bar(
        ui.painter(),
        frame.rect(ox + 14.0, oy + 27.0, ow - 28.0, 5.0),
        (w.week_points as f32 / 700.0).clamp(0.0, 1.0),
        IOS_BLUE,
    );

    let gap = 8.0;
    let cw = (ow - 28.0 - gap * 2.0) / 3.0;
    for (idx, default_req) in [300u16, 500, 700].into_iter().enumerate() {
        let cx = ox + 14.0 + idx as f32 * (cw + gap);
        let cy = oy + 40.0;
        let src = (cx, cy, cw, 52.0);
        let rect = frame.rect(src.0, src.1, src.2, src.3);
        let ch = w.weekly_chests.get(idx);
        let req = ch.map_or(default_req, |c| c.points_required);
        let claimed = ch.is_some_and(|c| c.claimed);
        let claimable = ch.is_some_and(|c| c.claimable && !c.claimed);
        let tier = ch.map_or(idx as u8, |c| c.tier);

        let id = format!("{PARENT}.chest.{tier}");
        let resp = frame.interact(ui, &id, rect);
        let (fill, edge, spec) = if claimed {
            (IOS_GREEN_SOFT, IOS_GREEN_RING, CARD_SPECULAR)
        } else if claimable {
            (IOS_ORANGE_SOFT, fx::claimable_rim(now + idx as f64 * 0.3), CARD_SPECULAR)
        } else {
            (WELL_BG, CARD_EDGE, Color32::TRANSPARENT)
        };
        fx::paint_glass_surface(ui.painter(), rect, 9.0 * s, fill, edge, spec, if claimable { 1.2 } else { 0.8 });

        let glyph = Pos2::new(rect.left() + 14.0 * s, rect.top() + 15.0 * s);
        fx::paint_reward_glyph(ui.painter(), glyph, 6.5 * s, claimed, claimable);

        ui.painter().text(
            frame.rect(cx + 26.0, cy + 7.0, cw - 34.0, 14.0).left_center(),
            Align2::LEFT_CENTER,
            xlqy_core::tr!("{}点", req),
            font_md.clone(),
            if claimable { IOS_ORANGE } else { LABEL },
        );
        let state = if claimed {
            xlqy_core::tr!("已领")
        } else if claimable {
            xlqy_core::tr!("领取")
        } else {
            xlqy_core::tr!("未达到")
        };
        ui.painter().text(
            frame.rect(cx + 26.0, cy + 7.0, cw - 36.0, 14.0).right_center(),
            Align2::RIGHT_CENTER,
            state,
            font_sm.clone(),
            if claimed { IOS_GREEN } else if claimable { IOS_ORANGE } else { LABEL_3 },
        );
        let desc = ch
            .map(|c| c.contents.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| xlqy_core::tr!("元宝与强化洗练材料"));
        ui.painter().text(
            frame.rect(cx + 10.0, cy + 29.0, cw - 20.0, 16.0).left_center(),
            Align2::LEFT_CENTER,
            &truncate_chars(desc, 14),
            font_sm.clone(),
            LABEL_2,
        );
        if resp.clicked() && claimable {
            super::trigger_burst(
                ui.ctx(),
                rect.center(),
                now,
                false,
                xlqy_core::tr!("已领{}点周宝箱！", req),
            );
            frame
                .events
                .push(UiEvent::ActivityHub(ActivityHubEvent::ClaimWeekly(tier)));
        }
        frame.record(
            &id,
            PARENT,
            UiNodeKind::Button,
            src,
            vec![UiPaintTrace::Text {
                value: format!("{req} {state}"),
                role: "activity-hub.weekly-chest".into(),
                font_size_centi: 1050,
                color: "text".into(),
            }],
            Some("typed_ui_event"),
        );
    }

    // 2. Season Battle-Pass Track Card
    let sea_y = oy + 110.0;
    let sea_rect = frame.rect(ox, sea_y, ow, 100.0);
    fx::paint_ios_card(ui.painter(), sea_rect, 12.0 * s, false);
    let sname = if w.season_name.is_empty() {
        xlqy_core::tr!("第一赛季")
    } else {
        w.season_name.as_str()
    };
    let s_max = w.season_level_max.max(50);
    ui.painter().text(
        frame.rect(ox + 14.0, sea_y + 10.0, 260.0, 16.0).left_center(),
        Align2::LEFT_CENTER,
        xlqy_core::tr!("{} · 免费仙途战令 Lv.{}/{}", sname, w.season_level, s_max),
        font_md.clone(),
        super::theme::GOLD_TITLE,
    );
    let claimable_lv = data.badges.claimable_season_levels;
    let claim_all_src = (ox + ow - 110.0, sea_y + 7.0, 96.0, 22.0);
    if claimable_lv > 0 {
        draw_ios_pill(
            ui,
            frame,
            "activity-hub.weekly.season-claim-all",
            claim_all_src,
            &xlqy_core::tr!("一键领取({})", claimable_lv),
            super::theme::CTA_BG,
            super::theme::CTA_TEXT,
            now,
            ActivityHubEvent::ClaimSeasonAll,
        );
    } else {
        let r = frame.rect(claim_all_src.0, claim_all_src.1, claim_all_src.2, claim_all_src.3);
        ui.painter().rect_filled(r, 11.0 * s, PILL_NEUTRAL);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, xlqy_core::tr!("暂无待领"), font_sm.clone(), LABEL_2);
    }
    fx::paint_ios_bar(
        ui.painter(),
        frame.rect(ox + 14.0, sea_y + 34.0, ow - 28.0, 5.0),
        (f32::from(w.season_level) / f32::from(s_max)).clamp(0.0, 1.0),
        IOS_GREEN,
    );

    let mile_gap = 8.0;
    let mw = (ow - 28.0 - mile_gap * 3.0) / 4.0;
    // The fixed milestones (`major` levels) of the server's 赛季 track;
    // the declared defaults until the first status arrives.
    let mut milestones: Vec<(u8, String)> = w
        .season_levels
        .iter()
        .filter(|level| level.major)
        .take(4)
        .map(|level| (level.level, truncate_chars(&level.contents, 10)))
        .collect();
    if milestones.is_empty() {
        milestones = vec![
            (10, xlqy_core::tr!("升级宝石×10").to_owned()),
            (25, xlqy_core::tr!("70级神器碎片×5").to_owned()),
            (40, xlqy_core::tr!("强化保护×3").to_owned()),
            (50, xlqy_core::tr!("称号与碎片×10").to_owned()),
        ];
    }
    for (idx, (lv, reward)) in milestones.into_iter().enumerate() {
        let mx = ox + 14.0 + idx as f32 * (mw + mile_gap);
        let my = sea_y + 47.0;
        let reached = w.season_level >= lv;
        let mr = frame.rect(mx, my, mw, 41.0);
        fx::paint_glass_surface(
            ui.painter(),
            mr,
            9.0 * s,
            if reached { IOS_GREEN_SOFT } else { WELL_BG },
            if reached { IOS_GREEN_RING } else { CARD_EDGE },
            if reached { CARD_SPECULAR } else { Color32::TRANSPARENT },
            0.8,
        );
        ui.painter().text(
            frame.rect(mx + 8.0, my + 6.0, mw - 16.0, 13.0).left_center(),
            Align2::LEFT_CENTER,
            format!("Lv.{lv}"),
            font_md.clone(),
            if reached { IOS_GREEN } else { LABEL },
        );
        ui.painter().text(
            frame.rect(mx + 8.0, my + 22.0, mw - 16.0, 13.0).left_center(),
            Align2::LEFT_CENTER,
            &reward,
            font_sm.clone(),
            LABEL_2,
        );
    }

    // 3. iOS Grouped Inset Achievements List
    let ach_y = sea_y + 108.0;
    let ach_rect = frame.rect(ox, ach_y, ow, 114.0);
    fx::paint_ios_card(ui.painter(), ach_rect, 12.0 * s, false);
    ui.painter().text(
        frame.rect(ox + 14.0, ach_y + 8.0, 180.0, 14.0).left_center(),
        Align2::LEFT_CENTER,
        xlqy_core::tr!("仙途成就"),
        font_md,
        LABEL,
    );
    if w.achievements.is_empty() {
        ui.painter().text(
            frame.rect(ox + 14.0, ach_y + 52.0, ow - 28.0, 16.0).center(),
            Align2::CENTER_CENTER,
            xlqy_core::tr!("参与日常、通天塔与试炼自动解锁成就"),
            font_sm,
            LABEL_2,
        );
    } else {
        for (idx, a) in w.achievements.iter().take(3).enumerate() {
            let ry = ach_y + 28.0 + idx as f32 * 27.0;
            if idx > 0 {
                let sy = frame.rect(ox, ry - 1.0, ow, 1.0).top();
                ui.painter().line_segment(
                    [Pos2::new(ach_rect.left() + 14.0 * s, sy), Pos2::new(ach_rect.right() - 14.0 * s, sy)],
                    Stroke::new(0.8, SEPARATOR),
                );
            }
            let title = format!(
                "{} ({}/{}) · {}",
                truncate_chars(&a.name, 12),
                a.progress,
                a.target.max(1),
                truncate_chars(&a.contents, 18)
            );
            ui.painter().text(
                frame.rect(ox + 14.0, ry + 5.0, ow - 96.0, 15.0).left_center(),
                Align2::LEFT_CENTER,
                &title,
                font_sm.clone(),
                if a.claimed { IOS_GREEN } else { LABEL },
            );
            if a.achieved && !a.claimed {
                draw_ios_pill(
                    ui,
                    frame,
                    &format!("{PARENT}.ach.{idx}"),
                    (ox + ow - 66.0, ry + 3.0, 52.0, 19.0),
                    xlqy_core::tr!("领取"),
                    super::theme::CTA_BG,
                    super::theme::CTA_TEXT,
                    now,
                    ActivityHubEvent::ClaimAchievement(a.id.clone()),
                );
            } else {
                ui.painter().text(
                    frame.rect(ox + ow - 68.0, ry + 5.0, 54.0, 15.0).right_center(),
                    Align2::RIGHT_CENTER,
                    if a.claimed {
                        xlqy_core::tr!("已领")
                    } else {
                        xlqy_core::tr!("进行中")
                    },
                    font_sm.clone(),
                    if a.claimed { IOS_GREEN } else { LABEL_3 },
                );
            }
        }
    }
}
