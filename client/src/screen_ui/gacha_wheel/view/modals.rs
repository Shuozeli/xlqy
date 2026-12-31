//! The rates page and the pull history.

use super::*;

/// The rates and the passives of the 传世神兽.
pub(super) fn draw_rates_modal(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    state: &mut GachaWheelState,
) {
    let (wx, wy, ww, wh) = WINDOW;
    let s = frame.plane.scale;
    let stage_rect = frame.rect(wx, wy, ww, wh);
    ui.painter().rect_filled(stage_rect, CornerRadius::same((16.0 * s) as u8), theme::rgba(4, 10, 12, 196));
    let m_src: SourceRect = (wx + 42.0, wy + 52.0, ww - 84.0, 396.0);
    let m_rect = frame.rect(m_src.0, m_src.1, m_src.2, m_src.3);
    fx::paint_drop_shadow(ui.painter(), m_rect, 12.0 * s, 10.0 * s);
    fx::paint_glass_surface(ui.painter(), m_rect, 12.0 * s, Color32::from_rgb(10, 21, 25), theme::GLASS_EDGE, theme::GLASS_SPECULAR, 1.2);
    glass::label(
        ui,
        frame,
        (m_src.0 + 16.0, m_src.1 + 12.0, m_src.2 - 74.0, 18.0),
        xlqy_core::tr!("天兽令全图鉴奖池概率（14神兽 · 30珍稀 · 95野外可抓）"),
        11.4,
        theme::GOLD_BRIGHT,
    );
    if small_jade_button(ui, frame, "v3.gacha.rates.close", (m_src.0 + m_src.2 - 58.0, m_src.1 + 10.0, 44.0, 22.0), xlqy_core::tr!("关闭"), false) {
        state.rates_modal_open = false;
    }

    // 3 Rate Summary Cards
    let gap = 8.0;
    let rw = (m_src.2 - 32.0 - gap * 2.0) / 3.0;
    for (i, (tier, pct, desc)) in gacha_rates().into_iter().enumerate() {
        let (fg, bg) = match tier {
            GachaTier::Mythic => (theme::IOS_ORANGE, theme::IOS_ORANGE_SOFT),
            GachaTier::Rare => (theme::IOS_PURPLE, theme::IOS_PURPLE_SOFT),
            GachaTier::Growth => (theme::IOS_BLUE, theme::IOS_BLUE_SOFT),
        };
        let cs: SourceRect = (m_src.0 + 16.0 + i as f32 * (rw + gap), m_src.1 + 40.0, rw, 42.0);
        let cr = frame.rect(cs.0, cs.1, cs.2, cs.3);
        ui.painter().rect_filled(cr, CornerRadius::same((8.0 * s) as u8), bg);
        ui.painter().rect_stroke(cr, CornerRadius::same((8.0 * s) as u8), Stroke::new(0.85, fg), StrokeKind::Inside);
        glass::text(ui, frame, (cs.0, cs.1 + 4.0, cs.2, 16.0), (pct, 12.0, fg), Align2::CENTER_CENTER);
        glass::text(ui, frame, (cs.0, cs.1 + 21.0, cs.2, 14.0), (desc, 8.2, theme::LABEL), Align2::CENTER_CENTER);
    }

    // 2×5 grid showing all 14 Mythic pet passives cleanly without overlap
    let col_gap = 8.0;
    let cw = (m_src.2 - 32.0 - col_gap) * 0.5;
    for (i, (name, passive)) in mythic_passive_rows().into_iter().enumerate() {
        let col = i % 2;
        let row = i / 2;
        let rx = m_src.0 + 16.0 + col as f32 * (cw + col_gap);
        let ry = m_src.1 + 92.0 + row as f32 * 52.0;
        let rs: SourceRect = (rx, ry, cw, 46.0);
        fx::paint_ios_card(ui.painter(), frame.rect(rs.0, rs.1, rs.2, rs.3), 7.0 * s, false);
        glass::label(ui, frame, (rs.0 + 8.0, rs.1 + 4.0, cw - 16.0, 15.0), name, 9.6, theme::GOLD_BRIGHT);
        glass::label(ui, frame, (rs.0 + 8.0, rs.1 + 21.0, cw - 16.0, 21.0), passive, 7.9, theme::LABEL);
    }
    glass::label(
        ui,
        frame,
        (m_src.0 + 16.0, m_src.1 + m_src.3 - 24.0, m_src.2 - 32.0, 16.0),
        xlqy_core::tr!("注：全原版 138 只宠物已完整开放（95 只野外可捕 + 43 只天兽令专属），天兽令与灵泉宠物均可 0% 税交易。"),
        8.0,
        theme::LABEL_2,
    );
}

/// The pulls of this session.
pub(super) fn draw_history_modal(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    state: &mut GachaWheelState,
) {
    let (wx, wy, ww, wh) = WINDOW;
    let s = frame.plane.scale;
    let stage_rect = frame.rect(wx, wy, ww, wh);
    ui.painter().rect_filled(stage_rect, CornerRadius::same((16.0 * s) as u8), theme::rgba(4, 10, 12, 196));
    let m_src: SourceRect = (wx + 132.0, wy + 82.0, ww - 264.0, 330.0);
    let m_rect = frame.rect(m_src.0, m_src.1, m_src.2, m_src.3);
    fx::paint_drop_shadow(ui.painter(), m_rect, 12.0 * s, 10.0 * s);
    fx::paint_glass_surface(ui.painter(), m_rect, 12.0 * s, Color32::from_rgb(10, 21, 25), theme::GLASS_EDGE, theme::GLASS_SPECULAR, 1.2);
    let htitle = xlqy_core::tr!("本次会话抽卡记录（共 {} 抽）", state.history.len());
    glass::label(ui, frame, (m_src.0 + 16.0, m_src.1 + 12.0, m_src.2 - 74.0, 18.0), &htitle, 12.0, theme::GOLD_BRIGHT);
    if small_jade_button(ui, frame, "v3.gacha.history.close", (m_src.0 + m_src.2 - 58.0, m_src.1 + 10.0, 44.0, 22.0), xlqy_core::tr!("关闭"), false) {
        state.history_modal_open = false;
    }
    if state.history.is_empty() {
        glass::text(
            ui,
            frame,
            (m_src.0 + 16.0, m_src.1 + 120.0, m_src.2 - 32.0, 20.0),
            (xlqy_core::tr!("暂无抽卡记录，快去试手气吧！"), 10.0, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
    } else {
        for (i, item) in state.history.iter().take(10).enumerate() {
            let ry = m_src.1 + 44.0 + i as f32 * 27.0;
            let rs: SourceRect = (m_src.0 + 16.0, ry, m_src.2 - 32.0, 23.0);
            fx::paint_ios_card(ui.painter(), frame.rect(rs.0, rs.1, rs.2, rs.3), 6.0 * s, false);
            let tier = GachaTier::from_u8(item.tier);
            let (pbg, pfg) = tier_pill_colors(tier);
            let p_src: SourceRect = (rs.0 + 8.0, rs.1 + 4.5, 30.0, 14.0);
            ui.painter().rect_filled(frame.rect(p_src.0, p_src.1, p_src.2, p_src.3), CornerRadius::same(4), pbg);
            glass::text(ui, frame, p_src, (tier.short_badge(), 8.0, pfg), Align2::CENTER_CENTER);
            let nm = xlqy_core::i18n::counted_name(&item.item_name, u64::from(item.count));
            glass::label(ui, frame, (rs.0 + 44.0, rs.1, rs.2 - 110.0, rs.3), &nm, 9.6, pfg);
            if item.triggered_hard_pity {
                glass::text(
                    ui,
                    frame,
                    (rs.0 + rs.2 - 64.0, rs.1, 56.0, rs.3),
                    (xlqy_core::tr!("保底"), 8.6, theme::GOLD_TITLE),
                    Align2::RIGHT_CENTER,
                );
            }
        }
    }
}
