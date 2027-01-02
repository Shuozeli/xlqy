//! The title bar and the two pity bars of the wheel.

use crate::screen_ui::guide_link;
use super::*;

pub(super) fn draw_header(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    gacha_view: &GachaWheelUiView,
    state: &mut GachaWheelState,
    open: &mut bool,
) {
    let (wx, wy, ww, _) = WINDOW;
    let s = frame.plane.scale;

    // Medallion circle with 天兽令 sprite
    let med_src: SourceRect = (wx + 14.0, wy + 10.0, 28.0, 28.0);
    let med_rect = frame.rect(med_src.0, med_src.1, med_src.2, med_src.3);
    ui.painter().circle_filled(med_rect.center(), 14.0 * s, theme::rgba(245, 196, 84, 34));
    ui.painter().circle_stroke(
        med_rect.center(),
        14.0 * s,
        Stroke::new(1.1, theme::rgba(246, 213, 138, 165)),
    );
    paint_item_or_emblem(
        ui,
        med_rect.shrink(3.5 * s),
        world,
        xlqy_core::tr!("天兽令"),
        GachaTier::Mythic,
        s,
    );

    // Title + emerald tradable badge + subtitle
    glass::label(
        ui,
        frame,
        (wx + 48.0, wy + 8.0, 148.0, 16.0),
        xlqy_core::tr!("天兽令 · 万兽仙坛"),
        13.5,
        theme::GOLD_TITLE,
    );
    let badge_src: SourceRect = (wx + 188.0, wy + 9.0, 118.0, 15.0);
    let badge_rect = frame.rect(badge_src.0, badge_src.1, badge_src.2, badge_src.3);
    ui.painter().rect_filled(badge_rect, CornerRadius::same((4.0 * s) as u8), theme::IOS_GREEN_SOFT);
    ui.painter().rect_stroke(
        badge_rect,
        CornerRadius::same((4.0 * s) as u8),
        Stroke::new(0.8, theme::IOS_GREEN_RING),
        StrokeKind::Inside,
    );
    glass::text(
        ui,
        frame,
        badge_src,
        (xlqy_core::tr!("天兽令可交易"), 8.6, theme::IOS_GREEN),
        Align2::CENTER_CENTER,
    );
    glass::label(
        ui,
        frame,
        (wx + 48.0, wy + 25.0, 310.0, 13.0),
        gacha_hint(),
        8.8,
        theme::LABEL_2,
    );

    let place = (wx + 311.0, wy + 9.5);
    guide_link::draw(ui, frame, PARENT, xlqy_core::guide_links::GuideTopic::BeastAltar, place);

    // Switch pills into unified 「仙坛 · 称号殿 · 外观衣橱」
    if crate::screen_ui::v3_panels::glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.altar.switch.titles",
        (wx + ww - 364.0, wy + 12.0, 56.0, 22.0),
        xlqy_core::tr!("称号殿"),
        false,
        true,
    ) {
        state.open_titles_requested = true;
    }
    if crate::screen_ui::v3_panels::glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.altar.switch.wardrobe",
        (wx + ww - 304.0, wy + 12.0, 58.0, 22.0),
        xlqy_core::tr!("衣橱 ▸"),
        false,
        true,
    ) {
        state.open_wardrobe_requested = true;
    }

    // Right cluster: Token pill + Rates button + History button + Close ×
    let token_src: SourceRect = (wx + ww - 242.0, wy + 12.0, 96.0, 22.0);
    let token_rect = frame.rect(token_src.0, token_src.1, token_src.2, token_src.3);
    fx::paint_glass_surface(
        ui.painter(),
        token_rect,
        7.0 * s,
        theme::WELL_BG,
        theme::GLASS_EDGE,
        Color32::TRANSPARENT,
        0.9,
    );
    glass::label(
        ui,
        frame,
        (token_src.0 + 8.0, token_src.1, 46.0, token_src.3),
        xlqy_core::tr!("天兽令"),
        9.4,
        theme::LABEL_2,
    );
    let tok_str = gacha_view.token_count.to_string();
    glass::text(
        ui,
        frame,
        (token_src.0 + 44.0, token_src.1, 44.0, token_src.3),
        (&tok_str, 11.2, theme::GOLD_BRIGHT),
        Align2::RIGHT_CENTER,
    );

    if small_jade_button(
        ui,
        frame,
        "v3.gacha.rates",
        (wx + ww - 140.0, wy + 12.0, 50.0, 22.0),
        xlqy_core::tr!("奖池概率"),
        state.rates_modal_open,
    ) {
        state.rates_modal_open = !state.rates_modal_open;
        state.history_modal_open = false;
    }

    let hist_lbl = xlqy_core::tr!("记录({})", state.history.len());
    if small_jade_button(
        ui,
        frame,
        "v3.gacha.history",
        (wx + ww - 84.0, wy + 12.0, 44.0, 22.0),
        &hist_lbl,
        state.history_modal_open,
    ) {
        state.history_modal_open = !state.history_modal_open;
        state.rates_modal_open = false;
    }

    // Close button (v3.gacha.close)
    let close_src: SourceRect = (wx + ww - 34.0, wy + 12.0, 22.0, 22.0);
    let close_rect = frame.rect(close_src.0, close_src.1, close_src.2, close_src.3);
    let resp = frame.interact(ui, "v3.gacha.close", close_rect);
    let fill = if resp.hovered() {
        theme::rgba(214, 176, 98, 66)
    } else {
        theme::PILL_NEUTRAL
    };
    ui.painter().circle_filled(close_rect.center(), 11.0 * s, fill);
    ui.painter().circle_stroke(
        close_rect.center(),
        11.0 * s,
        Stroke::new(0.85, theme::GLASS_EDGE),
    );
    theme::paint_close_x(ui.painter(), close_rect.center(), 3.6 * s, theme::GOLD_TITLE);
    if resp.clicked() {
        *open = false;
    }
    frame.record("v3.gacha.close", PARENT, UiNodeKind::Button, close_src, Vec::new(), None);

    // Header separator hairline
    let sep = frame.rect(wx + 14.0, wy + 43.0, ww - 28.0, 1.0);
    ui.painter().line_segment(
        [Pos2::new(sep.left(), sep.top()), Pos2::new(sep.right(), sep.top())],
        Stroke::new(0.85, theme::SEPARATOR),
    );
}

pub(super) fn draw_pity_bars(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    gacha_view: &GachaWheelUiView,
) {
    let (wx, wy, ww, _) = WINDOW;
    let s = frame.plane.scale;
    let gap = 8.0;
    let col_w = (ww - 28.0 - gap) * 0.5;
    let py = wy + 49.0;
    let ph = 34.0;

    // Left: Mythic 120 hard pity
    let left_src: SourceRect = (wx + 14.0, py, col_w, ph);
    let left_rect = frame.rect(left_src.0, left_src.1, left_src.2, left_src.3);
    fx::paint_glass_surface(
        ui.painter(),
        left_rect,
        9.0 * s,
        theme::WELL_BG,
        theme::rgba(246, 204, 102, 92),
        Color32::TRANSPARENT,
        0.9,
    );
    glass::label(
        ui,
        frame,
        (left_src.0 + 10.0, left_src.1 + 4.0, col_w - 86.0, 13.0),
        xlqy_core::tr!("★ 传世神兽大保底（红斗篷等14神兽）"),
        9.2,
        theme::GOLD_BRIGHT,
    );
    let m_cnt = format!("{} / {}", gacha_view.mythic_pity, gacha_view.mythic_hard_pity.max(1));
    glass::text(
        ui,
        frame,
        (left_src.0 + col_w - 72.0, left_src.1 + 4.0, 62.0, 13.0),
        (&m_cnt, 9.6, theme::GOLD_BRIGHT),
        Align2::RIGHT_CENTER,
    );
    let m_ratio =
        (gacha_view.mythic_pity as f32) / (gacha_view.mythic_hard_pity.max(1) as f32);
    fx::paint_ios_bar(
        ui.painter(),
        frame.rect(left_src.0 + 10.0, left_src.1 + 21.0, col_w - 20.0, 6.5),
        m_ratio,
        theme::IOS_ORANGE,
    );

    // Right: Rare 25 hard pity
    let right_src: SourceRect = (wx + 14.0 + col_w + gap, py, col_w, ph);
    let right_rect = frame.rect(right_src.0, right_src.1, right_src.2, right_src.3);
    fx::paint_glass_surface(
        ui.painter(),
        right_rect,
        9.0 * s,
        theme::WELL_BG,
        theme::rgba(198, 144, 248, 92),
        Color32::TRANSPARENT,
        0.9,
    );
    glass::label(
        ui,
        frame,
        (right_src.0 + 10.0, right_src.1 + 4.0, col_w - 86.0, 13.0),
        xlqy_core::tr!("◆ 珍稀灵兽小保底（30 只经典灵兽）"),
        9.2,
        theme::IOS_PURPLE,
    );
    let r_cnt = format!("{} / {}", gacha_view.rare_pity, gacha_view.rare_hard_pity.max(1));
    glass::text(
        ui,
        frame,
        (right_src.0 + col_w - 72.0, right_src.1 + 4.0, 62.0, 13.0),
        (&r_cnt, 9.6, theme::IOS_PURPLE),
        Align2::RIGHT_CENTER,
    );
    let r_ratio = (gacha_view.rare_pity as f32) / (gacha_view.rare_hard_pity.max(1) as f32);
    fx::paint_ios_bar(
        ui.painter(),
        frame.rect(right_src.0 + 10.0, right_src.1 + 21.0, col_w - 20.0, 6.5),
        r_ratio,
        theme::IOS_PURPLE,
    );
}
