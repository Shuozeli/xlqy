//! XLQY 3.0 「战力评分 · 华中地图强度推荐」 Glass Sheet (`window.V3MapGuide`).
//!
//! Displays the player's authoritative physics-linear Combat Power breakdown,
//! realm badge, weakest-link upgrade advice, highlighted best-fit map CTA, and
//! the full 7-tier map ladder (东1~东2 + 中1~中5 + 秘境) with 4-color suitability
//! badges and 1-click entrance-only `土地卷轴` travel.

mod list;
#[cfg(test)]
mod tests;

use crate::screen_ui::guide_link;
use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Stroke};
use xlqy_core::v3_ui::{format_money_zh, CombatPowerUiView, MapRecUiView, V3ActionRequest, V3LiveState};
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::root::SourcePlane;
use crate::screen_ui::v3_panels::{glass_pill_button, V3HudState};

pub const WINDOW: SourceRect = (68.0, 26.0, 664.0, 498.0);
pub(super) const PARENT: &str = "window.V3MapGuide";

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ctx: &egui::Context,
    plane: SourcePlane,
    live: Option<&V3LiveState>,
    server_feedback: Option<(bool, &str)>,
    state: &mut V3HudState,
    interactive_rects: &mut Vec<Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let wp = plane.place_window(WINDOW);
    let rect = wp.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3);

    egui::Area::new(egui::Id::new("xlqy.v3.sheet.map_guide"))
        .order(egui::Order::Foreground)
        .fade_in(false)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            ui.set_min_size(rect.size());
            let mut frame = ScreenFrame::new(wp, interactive_rects, events, trace);
            draw_inside(ui, &mut frame, live, server_feedback, state);
        });
}

pub(crate) fn draw_inside(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    live: Option<&V3LiveState>,
    server_feedback: Option<(bool, &str)>,
    state: &mut V3HudState,
) {
    let (wx, wy, ww, wh) = WINDOW;
    let s = frame.plane.scale;
    let stage_rect = frame.rect(wx, wy, ww, wh);
    let _ = frame.interact(ui, PARENT, stage_rect);
    frame.record(PARENT, "ui.screen-tree", UiNodeKind::Window, WINDOW, Vec::new(), None);
    glass::paint_sheet(ui, frame, WINDOW);

    // Header
    glass::label(
        ui,
        frame,
        (wx + 18.0, wy + 10.0, 180.0, 17.0),
        xlqy_core::tr!("打宝指南 · 战力找图"),
        13.5,
        theme::GOLD_TITLE,
    );
    glass::label(
        ui,
        frame,
        (wx + 18.0, wy + 28.0, 320.0, 13.0),
        xlqy_core::tr!("按推荐战力选择地图，一键传送"),
        8.5,
        theme::LABEL_2,
    );

    let title_src = (wx + 18.0, wy + 10.0, 180.0, 17.0);
    let topic = xlqy_core::guide_links::GuideTopic::Treasure;
    guide_link::after_title(ui, frame, PARENT, topic, title_src, (xlqy_core::tr!("打宝指南 · 战力找图"), 13.5));

    // Unified 「打宝」 3-tab switcher in header: 战力找图 / 天时灵气 / 通天榜
    let farm_tabs: [(&str, &str, u8, f32); 3] = [
        ("v3.farm.tab.guide", xlqy_core::tr!("战力找图"), 0, 62.0),
        ("v3.farm.tab.sky", xlqy_core::tr!("天时灵气"), 1, 62.0),
        ("v3.farm.tab.tower", xlqy_core::tr!("通天榜"), 2, 54.0),
    ];
    let mut ftx = wx + ww - 234.0;
    for (tid, tlbl, tab_idx, tw) in farm_tabs {
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            tid,
            (ftx, wy + 13.0, tw, 21.0),
            tlbl,
            tab_idx == 0,
            true,
        ) && tab_idx != 0
        {
            state.open_farm_tab(tab_idx);
        }
        ftx += tw + 5.0;
    }

    let close_src: SourceRect = (wx + ww - 34.0, wy + 12.0, 22.0, 22.0);
    let close_rect = frame.rect(close_src.0, close_src.1, close_src.2, close_src.3);
    let cresp = frame.interact(ui, "v3.map_guide.close", close_rect);
    ui.painter().circle_filled(
        close_rect.center(),
        11.0 * s,
        if cresp.hovered() {
            theme::rgba(214, 176, 98, 66)
        } else {
            theme::PILL_NEUTRAL
        },
    );
    ui.painter().circle_stroke(
        close_rect.center(),
        11.0 * s,
        Stroke::new(0.85, theme::GLASS_EDGE),
    );
    theme::paint_close_x(ui.painter(), close_rect.center(), 3.6 * s, theme::GOLD_TITLE);
    if cresp.clicked() {
        state.map_guide_open = false;
    }
    frame.record("v3.map_guide.close", PARENT, UiNodeKind::Button, close_src, Vec::new(), None);

    // Hero Card: Combat Power + Realm + 5 Sub-scores + Weakest-Link Advice
    let cp = live
        .and_then(|st| st.combat_power.clone())
        .unwrap_or_else(|| CombatPowerUiView {
            total_cp: 0,
            realm_label: xlqy_core::tr!("同步中").to_string(),
            advice: xlqy_core::tr!("正在从服务端同步权威战力评分...").to_string(),
            ..Default::default()
        });
    let hero: SourceRect = (wx + 18.0, wy + 46.0, ww - 36.0, 74.0);
    fx::paint_ios_card(ui.painter(), frame.rect(hero.0, hero.1, hero.2, hero.3), 9.0 * s, false);

    let cp_val_txt = format_money_zh(cp.total_cp);
    glass::label(
        ui,
        frame,
        (hero.0 + 12.0, hero.1 + 7.0, 62.0, 14.0),
        xlqy_core::tr!("综合战力"),
        9.0,
        theme::LABEL_2,
    );
    glass::label(
        ui,
        frame,
        (hero.0 + 12.0, hero.1 + 22.0, 145.0, 22.0),
        &cp_val_txt,
        17.5,
        theme::GOLD_BRIGHT,
    );
    paint_badge(
        ui,
        frame,
        (hero.0 + 132.0, hero.1 + 25.0, 76.0, 18.0),
        &cp.realm_label,
        theme::IOS_ORANGE,
        theme::IOS_ORANGE_SOFT,
    );

    // 5 Transparent Sub-Score Chips on the right side of Hero Card
    let subs: [(&str, u64, Color32); 5] = [
        (xlqy_core::tr!("输出"), cp.offense_score, theme::IOS_ORANGE),
        (xlqy_core::tr!("生存"), cp.survival_score, theme::IOS_GREEN),
        (xlqy_core::tr!("词条附魔"), cp.gear_score, theme::IOS_PURPLE),
        (xlqy_core::tr!("灵宠"), cp.pet_score, theme::IOS_TEAL),
        (xlqy_core::tr!("坐骑称号"), cp.mount_title_score, theme::IOS_BLUE),
    ];
    let sub_start_x = hero.0 + 222.0;
    let sub_w = (hero.2 - 234.0 - 20.0) / 5.0;
    for (idx, (lbl, val, col)) in subs.into_iter().enumerate() {
        let sx = sub_start_x + (idx as f32) * (sub_w + 5.0);
        let box_s: SourceRect = (sx, hero.1 + 8.0, sub_w, 38.0);
        let r = frame.rect(box_s.0, box_s.1, box_s.2, box_s.3);
        ui.painter().rect_filled(r, CornerRadius::same((6.0 * s) as u8), theme::WELL_BG);
        glass::text(ui, frame, (box_s.0, box_s.1 + 3.0, sub_w, 13.0), (lbl, 8.2, theme::LABEL_2), Align2::CENTER_CENTER);
        let v_txt = format_money_zh(val);
        glass::text(ui, frame, (box_s.0, box_s.1 + 18.0, sub_w, 16.0), (&v_txt, 9.6, col), Align2::CENTER_CENTER);
    }

    // Weakest-link advice strip inside Hero Card
    let adv_txt = xlqy_core::tr!("提分建议：{}", cp.advice);
    glass::label(
        ui,
        frame,
        (hero.0 + 12.0, hero.1 + 52.0, hero.2 - 24.0, 15.0),
        &adv_txt,
        8.6,
        theme::IOS_TEAL,
    );

    // Highlighted Best-Fit Map Banner
    let recs: &[MapRecUiView] = live.map(|st| st.map_recommendations.as_slice()).unwrap_or(&[]);
    let best = xlqy_core::v3_ui::best_map(recs);
    let rec_bar: SourceRect = (wx + 18.0, wy + 126.0, ww - 36.0, 38.0);
    fx::paint_ios_card(ui.painter(), frame.rect(rec_bar.0, rec_bar.1, rec_bar.2, rec_bar.3), 8.0 * s, false);
    if let Some(bm) = best {
        paint_badge(
            ui,
            frame,
            (rec_bar.0 + 10.0, rec_bar.1 + 10.0, 68.0, 18.0),
            xlqy_core::tr!("黄金推荐"),
            theme::IOS_BLUE,
            theme::IOS_BLUE_SOFT,
        );
        let title_txt = xlqy_core::tr!(
            "「{}」({})  ·  推荐 {}~{}  ·  掉率 {:.2}x / 金词条 {:.2}x / 稀有 {:.2}x",
            xlqy_core::i18n::display_name(&bm.map_name),
            bm.tier_label,
            format_money_zh(bm.recommended_cp_min),
            format_money_zh(bm.recommended_cp_optimal),
            f64::from(bm.equip_drop_mult_x100) / 100.0,
            f64::from(bm.gold_affix_mult_x100) / 100.0,
            f64::from(bm.rare_drop_mult_x100) / 100.0,
        );
        glass::label(
            ui,
            frame,
            (rec_bar.0 + 84.0, rec_bar.1 + 11.0, rec_bar.2 - 196.0, 16.0),
            &title_txt,
            8.9,
            theme::LABEL,
        );
        if bm.land_scroll_selectable
            && glass_pill_button(
                ui,
                frame,
                PARENT,
                "v3.map_guide.go_best",
                (rec_bar.0 + rec_bar.2 - 74.0, rec_bar.1 + 7.0, 64.0, 24.0),
                xlqy_core::tr!("传送"),
                true,
                true,
            )
        {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::LandScrollTravel(
                bm.map_name.clone(),
            )));
        }
    }

    // Filter tabs + paginated 7-tier map ladder table
    list::draw_map_ladder(ui, frame, recs, state);

    // Bottom live server feedback strip
    let fb_src: SourceRect = (wx + 16.0, wy + wh - 28.0, ww - 32.0, 20.0);
    let fb_rect = frame.rect(fb_src.0, fb_src.1, fb_src.2, fb_src.3);
    fx::paint_glass_surface(
        ui.painter(),
        fb_rect,
        6.0 * s,
        theme::WELL_BG,
        theme::CARD_EDGE,
        Color32::TRANSPARENT,
        0.8,
    );
    let (fb_txt, fb_col) = match server_feedback {
        Some((ok, msg)) => (msg, if ok { theme::IOS_GREEN } else { theme::IOS_ORANGE }),
        None => (
            xlqy_core::tr!("华中地图禁用挂机与免死丹"),
            theme::LABEL_2,
        ),
    };
    glass::label(
        ui,
        frame,
        (fb_src.0 + 10.0, fb_src.1 + 3.0, fb_src.2 - 20.0, 14.0),
        fb_txt,
        8.3,
        fb_col,
    );

    // Subtle divider below header
    let sep = frame.rect(wx + 16.0, wy + 42.0, ww - 32.0, 1.0);
    ui.painter().line_segment(
        [Pos2::new(sep.left(), sep.top()), Pos2::new(sep.right(), sep.top())],
        Stroke::new(0.75, theme::SEPARATOR),
    );
}

pub(super) fn paint_badge(
    ui: &egui::Ui,
    frame: &ScreenFrame<'_>,
    src: SourceRect,
    label: &str,
    fg: Color32,
    bg: Color32,
) {
    let s = frame.plane.scale;
    let r = frame.rect(src.0, src.1, src.2, src.3);
    ui.painter()
        .rect_filled(r, CornerRadius::same((4.0 * s) as u8), bg);
    glass::text(ui, frame, src, (label, 8.2, fg), Align2::CENTER_CENTER);
}
