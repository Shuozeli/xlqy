//! The special offers of the day.

use super::*;
use crate::screen_ui::activity_hub::theme;

pub(crate) fn draw_special_hall(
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
        theme::GOLD_TITLE,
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
                theme::IOS_PURPLE_SOFT
            } else {
                theme::IOS_TEAL_SOFT
            },
        );
        ui.painter().text(
            tag_rect.center(),
            Align2::CENTER_CENTER,
            offer.period_tag,
            font_sm.clone(),
            if is_weekly {
                theme::IOS_PURPLE
            } else {
                theme::IOS_TEAL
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
        } else if offer.accepted && !xlqy_core::can_give_up(&offer.task_id) {
            ui.painter().text(
                frame.rect(act_src.0, act_src.1, act_src.2, act_src.3).center(),
                Align2::CENTER_CENTER,
                xlqy_core::tr!("进行中"),
                font_sm.clone(),
                LABEL_2,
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
                theme::CTA_BG,
                theme::CTA_TEXT,
                now,
                ActivityHubEvent::AcceptActivityOffer(offer.key.to_owned()),
            );
        }
    }
}
