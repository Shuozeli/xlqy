//! Filterable, paginated 7-tier Map Strength & Reward Ladder inside `window.V3MapGuide`.

use bevy_egui::egui::{self, Align2, Color32};
use xlqy_core::v3_ui::{format_money_zh, MapRecUiView, V3ActionRequest};
use xlqy_core::UiEvent;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::v3_panels::{glass_pill_button, V3HudState};

use super::{paint_badge, PARENT, WINDOW};

const ROWS_PER_PAGE: usize = 6;

fn status_style(code: u8) -> (&'static str, Color32, Color32) {
    match code {
        0 => (xlqy_core::tr!("轻松割草"), theme::IOS_GREEN, theme::IOS_GREEN_SOFT),
        1 => (xlqy_core::tr!("黄金推荐"), theme::IOS_BLUE, theme::IOS_BLUE_SOFT),
        2 => (xlqy_core::tr!("越级高压"), theme::IOS_ORANGE, theme::IOS_ORANGE_SOFT),
        _ => (xlqy_core::tr!("极度危险"), theme::IOS_RED, theme::rgba(235, 78, 72, 46)),
    }
}

fn tier_accent(tier: u8) -> (Color32, Color32) {
    match tier {
        0 | 1 => (theme::IOS_GREEN, theme::IOS_GREEN_SOFT),
        2 => (theme::IOS_TEAL, theme::rgba(90, 200, 210, 38)),
        3 => (theme::IOS_BLUE, theme::IOS_BLUE_SOFT),
        4 => (theme::IOS_PURPLE, theme::IOS_PURPLE_SOFT),
        5 => (theme::IOS_ORANGE, theme::IOS_ORANGE_SOFT),
        6 => (theme::GOLD_BRIGHT, theme::rgba(226, 178, 76, 44)),
        _ => (theme::IOS_RED, theme::rgba(235, 78, 72, 46)),
    }
}

pub(super) fn draw_map_ladder(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    recs: &[MapRecUiView],
    state: &mut V3HudState,
) {
    let (wx, wy, ww, _) = WINDOW;
    let s = frame.plane.scale;

    // Filter pills row
    let filters: [(u8, &str, &str); 4] = [
        (0, "v3.map_guide.flt.0", xlqy_core::tr!("全部地图")),
        (1, "v3.map_guide.flt.1", xlqy_core::tr!("华中手打 (中1~中5)")),
        (2, "v3.map_guide.flt.2", xlqy_core::tr!("华东挂机 (东1~东2)")),
        (3, "v3.map_guide.flt.3", xlqy_core::tr!("秘境宝洞")),
    ];
    let mut fx_x = wx + 18.0;
    for (idx, id, lbl) in filters {
        let w = if idx == 0 || idx == 3 { 76.0 } else { 116.0 };
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            id,
            (fx_x, wy + 170.0, w, 22.0),
            lbl,
            state.map_guide_filter == idx,
            true,
        ) {
            state.map_guide_filter = idx;
            state.map_guide_page = 0;
        }
        fx_x += w + 6.0;
    }

    let filtered: Vec<&MapRecUiView> = recs
        .iter()
        .filter(|m| match state.map_guide_filter {
            1 => m.track_code == 2,
            2 => m.track_code == 1,
            3 => m.track_code == 3,
            _ => true,
        })
        .collect();

    let total_pages = filtered.len().div_ceil(ROWS_PER_PAGE).max(1);
    if state.map_guide_page >= total_pages {
        state.map_guide_page = total_pages.saturating_sub(1);
    }

    // Pagination controls on the right of filter bar
    let page_lbl = xlqy_core::tr!("第 {} / {} 页", state.map_guide_page + 1, total_pages);
    glass::text(
        ui,
        frame,
        (wx + ww - 208.0, wy + 170.0, 80.0, 22.0),
        (&page_lbl, 8.6, theme::LABEL_2),
        Align2::RIGHT_CENTER,
    );
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.map_guide.prev",
        (wx + ww - 122.0, wy + 170.0, 48.0, 22.0),
        xlqy_core::tr!("上页"),
        false,
        state.map_guide_page > 0,
    ) {
        state.map_guide_page = state.map_guide_page.saturating_sub(1);
    }
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.map_guide.next",
        (wx + ww - 68.0, wy + 170.0, 50.0, 22.0),
        xlqy_core::tr!("下页"),
        false,
        state.map_guide_page + 1 < total_pages,
    ) {
        state.map_guide_page += 1;
    }

    // Column Header Strip
    let hy = wy + 197.0;
    glass::label(ui, frame, (wx + 26.0, hy, 88.0, 14.0), xlqy_core::tr!("强度梯队"), 8.2, theme::LABEL_2);
    glass::label(ui, frame, (wx + 122.0, hy, 118.0, 14.0), xlqy_core::tr!("地图与产材"), 8.2, theme::LABEL_2);
    glass::label(ui, frame, (wx + 250.0, hy, 72.0, 14.0), xlqy_core::tr!("当前适配"), 8.2, theme::LABEL_2);
    glass::label(ui, frame, (wx + 328.0, hy, 102.0, 14.0), xlqy_core::tr!("推荐战力区间"), 8.2, theme::LABEL_2);
    glass::label(ui, frame, (wx + 436.0, hy, 130.0, 14.0), xlqy_core::tr!("掉率 / 金词条 / 稀有"), 8.2, theme::LABEL_2);
    glass::label(ui, frame, (wx + 576.0, hy, 64.0, 14.0), xlqy_core::tr!("操作"), 8.2, theme::LABEL_2);

    let start = state.map_guide_page * ROWS_PER_PAGE;
    for (slot, m) in filtered.iter().skip(start).take(ROWS_PER_PAGE).enumerate() {
        let ry = wy + 214.0 + (slot as f32) * 41.0;
        let row: SourceRect = (wx + 18.0, ry, ww - 36.0, 36.0);
        fx::paint_ios_card(
            ui.painter(),
            frame.rect(row.0, row.1, row.2, row.3),
            7.0 * s,
            m.status_code == 1,
        );

        let (t_fg, t_bg) = tier_accent(m.difficulty_tier);
        paint_badge(ui, frame, (row.0 + 8.0, row.1 + 9.0, 92.0, 18.0), &m.tier_label, t_fg, t_bg);

        glass::label(ui, frame, (row.0 + 106.0, row.1 + 4.0, 122.0, 15.0), &m.map_name, 10.0, theme::LABEL);
        glass::label(ui, frame, (row.0 + 106.0, row.1 + 20.0, 122.0, 13.0), &m.material_tier_label, 7.9, theme::LABEL_2);

        let (st_lbl, st_fg, st_bg) = status_style(m.status_code);
        paint_badge(ui, frame, (row.0 + 232.0, row.1 + 9.0, 64.0, 18.0), st_lbl, st_fg, st_bg);

        let cp_rng = format!(
            "{}~{}",
            format_money_zh(m.recommended_cp_min),
            format_money_zh(m.recommended_cp_optimal)
        );
        glass::label(ui, frame, (row.0 + 306.0, row.1 + 10.0, 104.0, 16.0), &cp_rng, 8.8, theme::GOLD_BRIGHT);

        let mult_txt = xlqy_core::tr!(
            "{:.2}x / {:.2}x / {:.2}x",
            f64::from(m.equip_drop_mult_x100) / 100.0,
            f64::from(m.gold_affix_mult_x100) / 100.0,
            f64::from(m.rare_drop_mult_x100) / 100.0,
        );
        glass::label(ui, frame, (row.0 + 414.0, row.1 + 10.0, 132.0, 16.0), &mult_txt, 8.6, theme::IOS_TEAL);

        if m.land_scroll_selectable {
            let btn_id = format!("v3.map_guide.go.{}", m.map_name);
            if glass_pill_button(
                ui,
                frame,
                PARENT,
                &btn_id,
                (row.0 + row.2 - 72.0, row.1 + 7.0, 64.0, 22.0),
                xlqy_core::tr!("传门口"),
                m.status_code == 1,
                true,
            ) {
                frame.events.push(UiEvent::V3Action(V3ActionRequest::LandScrollTravel(
                    m.map_name.clone(),
                )));
            }
        } else if m.track_code == 3 {
            glass::text(
                ui,
                frame,
                (row.0 + row.2 - 74.0, row.1 + 7.0, 66.0, 22.0),
                (xlqy_core::tr!("秘境卷轴"), 8.0, theme::IOS_PURPLE),
                Align2::CENTER_CENTER,
            );
        } else {
            glass::text(
                ui,
                frame,
                (row.0 + row.2 - 74.0, row.1 + 7.0, 66.0, 22.0),
                (xlqy_core::tr!("外层步行"), 8.0, theme::LABEL_3),
                Align2::CENTER_CENTER,
            );
        }
    }
}
