//! Bottom grouped inset cards & shared full-capsule Apple iOS pill button helper.

use bevy_egui::egui::{self, Align2, Color32, Pos2, Stroke};
use xlqy_core::activity_hub::{ActivityHubEvent, ActivityHubView};
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::fx;
use super::theme::{
    IOS_BLUE, IOS_BLUE_SOFT, IOS_GREEN, IOS_GREEN_SOFT, IOS_RED, IOS_RED_SOFT, LABEL,
    LABEL_2, SEPARATOR,
};
use crate::screen_ui::frame::ScreenFrame;

const PARENT: &str = "activity-hub.daily";

pub(super) fn draw_bottom_sections(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    data: &ActivityHubView,
    ox: f32,
    bot_y: f32,
    ow: f32,
    now: f64,
) {
    let s = frame.plane.scale;
    let font_sm = crate::screen_ui::fonts::modern((9.8 * s).max(9.0));
    let font_md = crate::screen_ui::fonts::modern((11.5 * s).max(10.0));
    let bot_h = 98.0;
    let left_w = ow * 0.58;
    let right_x = ox + left_w + 8.0;
    let right_w = ow - left_w - 8.0;

    // Left: iOS Grouped Inset List for Custom Activity Quests (indented hairlines, zero box clutter)
    let q_rect = frame.rect(ox, bot_y, left_w, bot_h);
    fx::paint_ios_card(ui.painter(), q_rect, 12.0 * s, false);
    ui.painter().text(
        frame.rect(ox + 12.0, bot_y + 8.0, 180.0, 14.0).left_center(),
        Align2::LEFT_CENTER,
        xlqy_core::tr!("活动专项任务（独立）"),
        font_md.clone(),
        super::theme::GOLD_TITLE,
    );
    draw_ios_pill(
        ui,
        frame,
        "activity-hub.daily.more-offers",
        (ox + left_w - 68.0, bot_y + 6.0, 58.0, 18.0),
        xlqy_core::tr!("专项大厅"),
        IOS_BLUE_SOFT,
        IOS_BLUE,
        now,
        ActivityHubEvent::ToggleSpecialHall,
    );

    if data.activity_quests.is_empty() {
        ui.painter().text(
            frame.rect(ox + 12.0, bot_y + 48.0, left_w - 24.0, 18.0).center(),
            Align2::CENTER_CENTER,
            xlqy_core::tr!("暂无进行中的专项活动任务"),
            font_sm.clone(),
            LABEL_2,
        );
    } else {
        for (i, q) in data.activity_quests.iter().take(2).enumerate() {
            let ry = bot_y + 30.0 + i as f32 * 31.0;
            if i > 0 {
                let sep_y = frame.rect(ox, ry - 2.0, left_w, 1.0).top();
                ui.painter().line_segment(
                    [Pos2::new(q_rect.left() + 12.0 * s, sep_y), Pos2::new(q_rect.right() - 12.0 * s, sep_y)],
                    Stroke::new(0.8, SEPARATOR),
                );
            }
            let dot = Pos2::new(q_rect.left() + 15.0 * s, frame.rect(ox, ry, left_w, 24.0).center().y);
            ui.painter().circle_filled(dot, 3.0 * s, if q.completed { IOS_GREEN } else { IOS_BLUE });
            let title = format!("{} ({}/{})", truncate_chars(&q.title, 11), q.progress, q.required);
            ui.painter().text(
                frame.rect(ox + 24.0, ry + 4.0, left_w - 86.0, 16.0).left_center(),
                Align2::LEFT_CENTER,
                &title,
                font_sm.clone(),
                LABEL,
            );
            if q.completed {
                let chip = frame.rect(ox + left_w - 58.0, ry + 4.0, 48.0, 16.0);
                ui.painter().rect_filled(chip, 8.0 * s, IOS_GREEN_SOFT);
                ui.painter().text(chip.center(), Align2::CENTER_CENTER, xlqy_core::tr!("已达标"), font_sm.clone(), IOS_GREEN);
            } else {
                draw_ios_pill(
                    ui,
                    frame,
                    &format!("{PARENT}.activity.{i}.abandon"),
                    (ox + left_w - 50.0, ry + 3.0, 40.0, 18.0),
                    xlqy_core::tr!("放弃"),
                    IOS_RED_SOFT,
                    IOS_RED,
                    now,
                    ActivityHubEvent::AbandonActivity {
                        task_id: q.id.clone(),
                        revision: q.revision,
                    },
                );
            }
        }
    }

    // Right: Cycle Progress + Real iOS Toggle Switch for Offline AFK
    let afk_rect = frame.rect(right_x, bot_y, right_w, bot_h);
    fx::paint_ios_card(ui.painter(), afk_rect, 12.0 * s, false);
    ui.painter().text(
        frame.rect(right_x + 12.0, bot_y + 8.0, right_w - 24.0, 14.0).left_center(),
        Align2::LEFT_CENTER,
        xlqy_core::tr!("日常循环与三轨"),
        font_md,
        super::theme::GOLD_TITLE,
    );
    let cyc = xlqy_core::tr!(
        "今日循环 {}/{} (+5活跃)",
        data.afk.cycle_done_today,
        data.afk.cycle_max.max(10)
    );
    ui.painter().text(
        frame.rect(right_x + 12.0, bot_y + 29.0, right_w - 24.0, 14.0).left_center(),
        Align2::LEFT_CENTER,
        &cyc,
        font_sm.clone(),
        LABEL_2,
    );
    let cyc_ratio = f32::from(data.afk.cycle_done_today) / f32::from(data.afk.cycle_max.max(10));
    fx::paint_ios_bar(
        ui.painter(),
        frame.rect(right_x + 12.0, bot_y + 47.0, right_w - 24.0, 5.0),
        cyc_ratio,
        IOS_GREEN,
    );

    // Indented hairline + 3.0 Map-Policy Status Pill (no dead offline-AFK toggle)
    let sep_y = frame.rect(right_x, bot_y + 60.0, right_w, 1.0).top();
    ui.painter().line_segment(
        [Pos2::new(afk_rect.left() + 12.0 * s, sep_y), Pos2::new(afk_rect.right() - 12.0 * s, sep_y)],
        Stroke::new(0.8, SEPARATOR),
    );
    let rule_src = (right_x + 10.0, bot_y + 67.0, right_w - 20.0, 22.0);
    let rule_rect = frame.rect(rule_src.0, rule_src.1, rule_src.2, rule_src.3);
    let rule_label = xlqy_core::tr!("华东/秘境可挂机 · 华中手打");
    ui.painter().rect_filled(
        rule_rect,
        egui::CornerRadius::same((8.0 * s) as u8),
        super::theme::IOS_ORANGE_SOFT,
    );
    ui.painter().rect_stroke(
        rule_rect,
        egui::CornerRadius::same((8.0 * s) as u8),
        Stroke::new(0.8, super::theme::CARD_EDGE),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rule_rect.center(),
        Align2::CENTER_CENTER,
        rule_label,
        font_sm,
        super::theme::GOLD_TITLE,
    );
    frame.record(
        "activity-hub.daily.track-rule",
        PARENT,
        UiNodeKind::Text,
        rule_src,
        vec![UiPaintTrace::Text {
            value: rule_label.into(),
            role: "activity-hub.track-rule".into(),
            font_size_centi: 980,
            color: "text".into(),
        }],
        None,
    );
}

/// Full-capsule Apple iOS Pill Button (`r = h/2`, subtle specular highlight, tactile click).
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_ios_pill(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    src: (f32, f32, f32, f32),
    label: &str,
    bg: Color32,
    text_color: Color32,
    now: f64,
    event: ActivityHubEvent,
) {
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let resp = frame.interact(ui, id, rect);
    let s = frame.plane.scale;
    if bg == super::theme::CTA_BG {
        fx::paint_gold_cta(ui.painter(), rect, rect.height() * 0.5, resp.hovered());
    } else {
        let draw_bg = if resp.hovered() {
            Color32::from_rgba_premultiplied(
                bg.r().saturating_add(16),
                bg.g().saturating_add(16),
                bg.b().saturating_add(16),
                bg.a(),
            )
        } else {
            bg
        };
        crate::screen_ui::glass::paint_capsule(ui.painter(), rect, rect.height() * 0.5, draw_bg);
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        crate::screen_ui::fonts::modern((10.2 * s).max(9.2)),
        text_color,
    );
    if resp.clicked() {
        match &event {
            ActivityHubEvent::SignIn => super::trigger_burst(
                ui.ctx(),
                rect.center(),
                now,
                true,
                xlqy_core::tr!("今日签到成功！"),
            ),
            ActivityHubEvent::ClaimSeasonAll => super::trigger_burst(
                ui.ctx(),
                rect.center(),
                now,
                false,
                xlqy_core::tr!("已领取赛季奖励！"),
            ),
            ActivityHubEvent::AcceptAllCommissions => super::trigger_burst(
                ui.ctx(),
                rect.center(),
                now,
                true,
                xlqy_core::tr!("已一键接取今日委托！"),
            ),
            ActivityHubEvent::AcceptCommission(_) => super::trigger_burst(
                ui.ctx(),
                rect.center(),
                now,
                true,
                xlqy_core::tr!("已接取每日委托！"),
            ),
            ActivityHubEvent::AcceptActivityOffer(_) => super::trigger_burst(
                ui.ctx(),
                rect.center(),
                now,
                true,
                xlqy_core::tr!("已接取专项活动任务！"),
            ),
            _ => {}
        }
        frame.events.push(UiEvent::ActivityHub(event));
    }
    frame.record(
        id,
        PARENT,
        UiNodeKind::Button,
        src,
        vec![UiPaintTrace::Text {
            value: label.to_owned(),
            role: "activity-hub.action".into(),
            font_size_centi: 1020,
            color: "text".into(),
        }],
        Some("typed_ui_event"),
    );
}

pub(super) fn draw_special_hall(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    data: &ActivityHubView,
    origin: (f32, f32, f32, f32),
    now: f64,
) {
    let (ox, oy, ow, oh) = origin;
    let s = frame.plane.scale;
    let font_sm = crate::screen_ui::fonts::modern((9.8 * s).max(9.0));
    let font_md = crate::screen_ui::fonts::modern((11.8 * s).max(10.2));

    let shell = frame.rect(ox, oy, ow, oh);
    fx::paint_ios_card(ui.painter(), shell, 12.0 * s, false);

    ui.painter().text(
        frame.rect(ox + 14.0, oy + 12.0, ow - 130.0, 16.0).left_center(),
        Align2::LEFT_CENTER,
        xlqy_core::tr!("专项任务大厅 · 一键直领（无需跑腿找大使）"),
        font_md.clone(),
        super::theme::GOLD_TITLE,
    );
    draw_ios_pill(
        ui,
        frame,
        "activity-hub.daily.special-hall.back",
        (ox + ow - 86.0, oy + 10.0, 74.0, 22.0),
        xlqy_core::tr!("返回日常"),
        IOS_BLUE_SOFT,
        IOS_BLUE,
        now,
        ActivityHubEvent::ToggleSpecialHall,
    );

    let row_h = 66.0;
    let gap = 7.0;
    for (idx, offer) in data.special_offers.iter().enumerate() {
        let ry = oy + 42.0 + idx as f32 * (row_h + gap);
        let r_src = (ox + 12.0, ry, ow - 24.0, row_h);
        let r_rect = frame.rect(r_src.0, r_src.1, r_src.2, r_src.3);
        fx::paint_ios_card(ui.painter(), r_rect, 10.0 * s, false);

        let is_weekly = offer.key.starts_with("weekly/");
        let tag_rect = frame.rect(ox + 22.0, ry + 11.0, 34.0, 16.0);
        ui.painter().rect_filled(
            tag_rect,
            8.0 * s,
            if is_weekly {
                super::theme::IOS_PURPLE_SOFT
            } else {
                super::theme::IOS_TEAL_SOFT
            },
        );
        ui.painter().text(
            tag_rect.center(),
            Align2::CENTER_CENTER,
            offer.period_tag,
            font_sm.clone(),
            if is_weekly {
                super::theme::IOS_PURPLE
            } else {
                super::theme::IOS_TEAL
            },
        );

        ui.painter().text(
            frame.rect(ox + 62.0, ry + 11.0, 140.0, 16.0).left_center(),
            Align2::LEFT_CENTER,
            offer.title,
            font_md.clone(),
            LABEL,
        );
        ui.painter().text(
            frame.rect(ox + 206.0, ry + 11.0, ow - 320.0, 16.0).left_center(),
            Align2::LEFT_CENTER,
            offer.goal,
            font_sm.clone(),
            LABEL_2,
        );
        ui.painter().text(
            frame.rect(ox + 22.0, ry + 34.0, ow - 140.0, 15.0).left_center(),
            Align2::LEFT_CENTER,
            &xlqy_core::tr!("奖励：{}  （进度 {}/{}）", offer.reward, offer.progress, offer.required),
            font_sm.clone(),
            IOS_GREEN,
        );
        let ratio = offer.progress as f32 / offer.required.max(1) as f32;
        fx::paint_ios_bar(
            ui.painter(),
            frame.rect(ox + 22.0, ry + 53.0, ow - 140.0, 4.0),
            ratio,
            if offer.completed { IOS_GREEN } else { IOS_BLUE },
        );

        let act_src = (ox + ow - 104.0, ry + 21.0, 78.0, 24.0);
        if offer.completed {
            let chip = frame.rect(act_src.0, act_src.1, act_src.2, act_src.3);
            ui.painter().rect_filled(chip, 12.0 * s, IOS_GREEN_SOFT);
            ui.painter().text(
                chip.center(),
                Align2::CENTER_CENTER,
                xlqy_core::tr!("已达标"),
                font_sm.clone(),
                IOS_GREEN,
            );
        } else if offer.accepted {
            draw_ios_pill(
                ui,
                frame,
                &format!("{PARENT}.special.{idx}.abandon"),
                act_src,
                xlqy_core::tr!("放弃"),
                IOS_RED_SOFT,
                IOS_RED,
                now,
                ActivityHubEvent::AbandonActivity {
                    task_id: offer.task_id.clone(),
                    revision: offer.revision,
                },
            );
        } else {
            draw_ios_pill(
                ui,
                frame,
                &format!("{PARENT}.special.{idx}.accept"),
                act_src,
                xlqy_core::tr!("接取任务"),
                super::theme::CTA_BG,
                super::theme::CTA_TEXT,
                now,
                ActivityHubEvent::AcceptActivityOffer(offer.key.to_owned()),
            );
        }
    }
}

pub(super) fn truncate_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        text.to_owned()
    } else {
        let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
