//! Dungeon (通天塔 / 灵兽谷 / 御风台) with mini iOS Segmented Controls and
//! Apple Calendar–style Timed Event Schedule tab.

use bevy_egui::egui::{self, Align2, Color32, Pos2};
use xlqy_core::activity_hub::{ActivityHubEvent, ActivityHubView, CalendarStatus};
use xlqy_core::activity_shortcuts::ActivityShortcut;
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::daily_tab::{draw_ios_pill, truncate_chars};
use super::fx;
use super::theme::{
    self, CARD_EDGE, GLASS_EDGE, GLASS_SPECULAR, IOS_BLUE, IOS_BLUE_SOFT, IOS_GREEN,
    IOS_GREEN_SOFT, IOS_INDIGO, IOS_ORANGE, IOS_PURPLE, IOS_PURPLE_SOFT, IOS_TEAL, LABEL, LABEL_2,
    LABEL_3, PILL_NEUTRAL, THUMB_BG, WELL_BG,
};
use crate::screen_ui::frame::ScreenFrame;

pub(super) fn draw_dungeon(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    data: &ActivityHubView,
    origin: (f32, f32, f32, f32),
    now: f64,
    v3_hud: Option<&mut crate::screen_ui::v3_panels::V3HudState>,
) {
    let (ox, oy, ow, _oh) = origin;
    let s = frame.plane.scale;
    let font_sm = crate::screen_ui::fonts::modern((9.8 * s).max(9.0));
    let font_md = crate::screen_ui::fonts::modern((12.0 * s).max(10.5));

    // 1. 通天塔 Hero Card with iOS Indigo App Icon badge
    let tower_rect = frame.rect(ox, oy, ow, 88.0);
    fx::paint_ios_card(ui.painter(), tower_rect, 12.0 * s, false);
    fx::paint_squircle_icon(
        ui.painter(),
        frame.rect(ox + 14.0, oy + 14.0, 32.0, 32.0),
        IOS_INDIGO,
        |p, c, r| theme::paint_shortcut_icon(p, ActivityShortcut::Dungeon, c, r * 0.95, theme::GOLD_TITLE),
    );
    ui.painter().text(
        frame.rect(ox + 56.0, oy + 12.0, 220.0, 16.0).left_center(),
        Align2::LEFT_CENTER,
        xlqy_core::tr!("通天塔 · 周常爬塔挑战"),
        font_md.clone(),
        theme::GOLD_TITLE,
    );
    // The floor count comes from the server's 通天塔 declaration.
    let floors = data.welfare.tower_top_floor;
    let tower_line = if floors > 0 {
        xlqy_core::tr!("共{}层，每周一00:00重置；支持按上周最高层一键扫荡", floors)
    } else {
        xlqy_core::tr!("每周一00:00重置；支持按上周最高层一键扫荡").to_owned()
    };
    ui.painter().text(
        frame.rect(ox + 56.0, oy + 32.0, ow - 180.0, 14.0).left_center(),
        Align2::LEFT_CENTER,
        tower_line,
        font_sm.clone(),
        LABEL_2,
    );
    ui.painter().text(
        frame.rect(ox + 14.0, oy + 60.0, ow - 148.0, 14.0).left_center(),
        Align2::LEFT_CENTER,
        xlqy_core::tr!("核心产出：钱 · 天兽令 · 强化宝石（周日24:00周榜结算）· 每日首层+10活跃"),
        font_sm.clone(),
        IOS_GREEN,
    );
    draw_ios_pill(
        ui,
        frame,
        "activity-hub.dungeon.tower-enter",
        (ox + ow - 118.0, oy + 16.0, 104.0, 24.0),
        xlqy_core::tr!("入塔 / 扫荡"),
        theme::CTA_BG,
        theme::CTA_TEXT,
        now,
        ActivityHubEvent::OpenAmbassadorPage("tower".into()),
    );
    if let Some(v3) = v3_hud {
        if crate::screen_ui::v3_panels::glass_pill_button(
            ui,
            frame,
            "activity-hub.daily",
            "activity-hub.dungeon.spirit",
            (ox + ow - 118.0, oy + 48.0, 104.0, 24.0),
            xlqy_core::tr!("工坊·宠骑养成"),
            false,
            true,
        ) {
            v3.open_workshop(4);
            frame
                .events
                .push(UiEvent::ActivityHub(ActivityHubEvent::Close));
        }
    } else {
        draw_ios_pill(
            ui,
            frame,
            "activity-hub.dungeon.spirit",
            (ox + ow - 118.0, oy + 48.0, 104.0, 24.0),
            xlqy_core::tr!("灵兽使者兑换"),
            PILL_NEUTRAL,
            LABEL,
            now,
            ActivityHubEvent::OpenAmbassadorPage("spirit".into()),
        );
    }

    // 2. 灵兽谷 & 御风台 Trial Cards with Mini iOS Segmented Controls
    let ty = oy + 98.0;
    let gap = 10.0;
    let tw = (ow - gap) / 2.0;
    let trials = [
        (
            0usize,
            IOS_ORANGE,
            xlqy_core::tr!("灵兽谷 · 宠物资质试炼"),
            xlqy_core::tr!("产出：兽魂石 · 灵泉露 · 宠物经验丹（每日2次）"),
        ),
        (
            1usize,
            IOS_TEAL,
            xlqy_core::tr!("御风台 · 坐骑升阶竞速"),
            xlqy_core::tr!("产出：坐骑灵羽 · 无瑕升级宝石（每日2次）"),
        ),
    ];
    let diffs = [
        xlqy_core::tr!("普通"),
        xlqy_core::tr!("困难"),
        xlqy_core::tr!("噩梦"),
    ];

    for (idx, accent, title, subtitle) in trials {
        // The S-grade reward of the server's trial declaration.
        let reward = data
            .welfare
            .trials
            .get(idx)
            .filter(|trial| !trial.top_grade_contents.is_empty())
            .map_or_else(String::new, |trial| {
                xlqy_core::tr!("S级：{}", truncate_chars(&trial.top_grade_contents, 24))
            });
        let tx = ox + idx as f32 * (tw + gap);
        let card_rect = frame.rect(tx, ty, tw, 158.0);
        fx::paint_ios_card(ui.painter(), card_rect, 12.0 * s, false);

        // Colored accent indicator dot + title
        let title_r = frame.rect(tx + 12.0, ty + 11.0, tw - 24.0, 16.0);
        ui.painter().circle_filled(Pos2::new(title_r.left() + 4.0 * s, title_r.center().y), 3.5 * s, accent);
        ui.painter().text(
            Pos2::new(title_r.left() + 13.0 * s, title_r.center().y),
            Align2::LEFT_CENTER,
            title,
            font_md.clone(),
            LABEL,
        );
        ui.painter().text(
            frame.rect(tx + 12.0, ty + 31.0, tw - 24.0, 14.0).left_center(),
            Align2::LEFT_CENTER,
            subtitle,
            font_sm.clone(),
            LABEL_2,
        );

        // Mini iOS Segmented Control well for 普通 / 困难 / 噩梦
        let selected = data.trial_difficulty[idx];
        let well_rect = frame.rect(tx + 12.0, ty + 52.0, tw - 24.0, 26.0);
        fx::paint_glass_surface(ui.painter(), well_rect, 8.0 * s, WELL_BG, CARD_EDGE, Color32::TRANSPARENT, 0.8);
        let dw = (tw - 28.0) / 3.0;
        for (di, dlabel) in diffs.into_iter().enumerate() {
            let d_src = (tx + 14.0 + di as f32 * dw, ty + 54.0, dw, 22.0);
            let d_rect = frame.rect(d_src.0, d_src.1, d_src.2, d_src.3);
            let id = format!("activity-hub.dungeon.trial.{idx}.diff.{di}");
            let resp = frame.interact(ui, &id, d_rect);
            let is_sel = selected == di as u8;
            if is_sel {
                fx::paint_glass_surface(ui.painter(), d_rect, 6.0 * s, THUMB_BG, GLASS_EDGE, GLASS_SPECULAR, 0.9);
            }
            ui.painter().text(
                d_rect.center(),
                Align2::CENTER_CENTER,
                dlabel,
                font_sm.clone(),
                if is_sel { theme::GOLD_BRIGHT } else { LABEL_2 },
            );
            if resp.clicked() {
                frame.events.push(UiEvent::ActivityHub(
                    ActivityHubEvent::SelectTrialDifficulty {
                        trial_index: idx,
                        difficulty: di as u8,
                    },
                ));
            }
            frame.record(
                &id,
                "activity-hub.daily",
                UiNodeKind::Button,
                d_src,
                vec![UiPaintTrace::Text {
                    value: dlabel.into(),
                    role: "activity-hub.action".into(),
                    font_size_centi: 980,
                    color: "text".into(),
                }],
                Some("typed_ui_event"),
            );
        }

        let rew_rect = frame.rect(tx + 12.0, ty + 87.0, tw - 24.0, 28.0);
        ui.painter().rect_filled(rew_rect, 8.0 * s, WELL_BG);
        ui.painter().text(rew_rect.center(), Align2::CENTER_CENTER, &reward, font_sm.clone(), LABEL_2);

        draw_ios_pill(
            ui,
            frame,
            &format!("activity-hub.dungeon.trial.{idx}.enter"),
            (tx + 12.0, ty + 124.0, tw - 24.0, 24.0),
            &xlqy_core::tr!("进入挑战（{}）", diffs[usize::from(selected.min(2))]),
            theme::CTA_BG,
            theme::CTA_TEXT,
            now,
            ActivityHubEvent::EnterTrial(idx),
        );
    }

    // 3. Clean iOS Info Callout Strip
    let tip_y = ty + 166.0;
    let tip_rect = frame.rect(ox, tip_y, ow, 58.0);
    fx::paint_ios_card(ui.painter(), tip_rect, 12.0 * s, false);
    let info_c = Pos2::new(tip_rect.left() + 20.0 * s, tip_rect.center().y);
    ui.painter().circle_filled(info_c, 8.0 * s, IOS_BLUE_SOFT);
    ui.painter().text(info_c, Align2::CENTER_CENTER, "i", font_md.clone(), IOS_BLUE);
    ui.painter().text(
        frame.rect(ox + 36.0, tip_y + 10.0, ow - 48.0, 15.0).left_center(),
        Align2::LEFT_CENTER,
        xlqy_core::tr!("组队试炼说明"),
        font_md,
        LABEL,
    );
    ui.painter().text(
        frame.rect(ox + 36.0, tip_y + 30.0, ow - 48.0, 18.0).left_center(),
        Align2::LEFT_CENTER,
        xlqy_core::tr!("灵兽谷与御风台支持 1-5 人组队，每日首次领奖通关自动计入活跃度 +10"),
        font_sm,
        LABEL_2,
    );
}

pub(super) fn draw_calendar(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    data: &ActivityHubView,
    origin: (f32, f32, f32, f32),
    now: f64,
) {
    let (ox, oy, ow, oh) = origin;
    let s = frame.plane.scale;
    let font_sm = crate::screen_ui::fonts::modern((9.8 * s).max(9.0));
    let font_md = crate::screen_ui::fonts::modern((11.5 * s).max(10.0));

    // Header bar
    ui.painter().text(
        frame.rect(ox + 4.0, oy + 4.0, 220.0, 18.0).left_center(),
        Align2::LEFT_CENTER,
        xlqy_core::tr!("今日定时活动时间轴"),
        font_md,
        theme::GOLD_TITLE,
    );
    let live_chip = frame.rect(ox + ow - 86.0, oy + 3.0, 86.0, 20.0);
    ui.painter().rect_filled(live_chip, 10.0 * s, IOS_GREEN_SOFT);
    fx::paint_live_dot(ui.painter(), Pos2::new(live_chip.left() + 11.0 * s, live_chip.center().y), 2.8 * s, now);
    ui.painter().text(
        Pos2::new(live_chip.left() + 20.0 * s, live_chip.center().y),
        Align2::LEFT_CENTER,
        xlqy_core::tr!("进行中 {} 场", data.badges.running_calendar_events),
        font_sm.clone(),
        IOS_GREEN,
    );

    // Apple Calendar event cards with left vertical color accent bars:
    // three columns, rows sized so every server row fits the canvas.
    if data.calendar.is_empty() {
        ui.painter().text(
            frame.rect(ox, oy + 120.0, ow, 18.0).center(),
            Align2::CENTER_CENTER,
            xlqy_core::tr!("正在获取活动日历…"),
            font_sm.clone(),
            LABEL_2,
        );
    }
    const COLUMNS: usize = 3;
    let gap = 6.0;
    let col_w = (ow - gap * (COLUMNS as f32 - 1.0)) / COLUMNS as f32;
    let rows = data.calendar.len().div_ceil(COLUMNS).max(1);
    let row_h = ((oh - 30.0) / rows as f32 - 4.0).clamp(30.0, 39.0);
    for (idx, entry) in data.calendar.iter().enumerate() {
        let col = idx % COLUMNS;
        let row = idx / COLUMNS;
        let ex = ox + col as f32 * (col_w + gap);
        let ey = oy + 30.0 + row as f32 * (row_h + 4.0);
        let rect = frame.rect(ex, ey, col_w, row_h);
        let running = entry.status == CalendarStatus::Running;
        let ended = entry.status == CalendarStatus::Ended;

        fx::paint_ios_card(ui.painter(), rect, 10.0 * s, false);

        // Apple Calendar vertical left color strip (3px pill bar)
        let bar_col = match entry.status {
            CalendarStatus::Running => IOS_GREEN,
            CalendarStatus::Upcoming => IOS_BLUE,
            CalendarStatus::SundayOnly => IOS_PURPLE,
            CalendarStatus::Ended => LABEL_3,
        };
        let bar = egui::Rect::from_min_size(
            Pos2::new(rect.left() + 5.0 * s, rect.top() + 6.0 * s),
            egui::vec2(3.0 * s, rect.height() - 12.0 * s),
        );
        ui.painter().rect_filled(bar, 1.5 * s, bar_col);

        let line_h = (row_h - 6.0) / 2.0;
        ui.painter().text(
            frame.rect(ex + 12.0, ey + 3.0, 74.0, line_h).left_center(),
            Align2::LEFT_CENTER,
            &entry.hours,
            font_sm.clone(),
            if running { IOS_GREEN } else if ended { LABEL_3 } else { IOS_BLUE },
        );
        ui.painter().text(
            frame.rect(ex + 12.0, ey + 3.0 + line_h, col_w - 16.0, line_h).left_center(),
            Align2::LEFT_CENTER,
            &truncate_chars(&format!("{} · {}", entry.name, entry.place), 14),
            font_sm.clone(),
            if ended { LABEL_3 } else { LABEL },
        );

        let badge_r = frame.rect(ex + col_w - 52.0, ey + 3.0, 46.0, line_h.min(16.0));
        let (bbg, bfg) = match entry.status {
            CalendarStatus::Running => (IOS_GREEN_SOFT, IOS_GREEN),
            CalendarStatus::Upcoming => (IOS_BLUE_SOFT, IOS_BLUE),
            CalendarStatus::SundayOnly => (IOS_PURPLE_SOFT, IOS_PURPLE),
            CalendarStatus::Ended => (WELL_BG, LABEL_3),
        };
        ui.painter().rect_filled(badge_r, 8.5 * s, bbg);
        ui.painter().text(badge_r.center(), Align2::CENTER_CENTER, entry.status.label(), font_sm.clone(), bfg);
    }
}
