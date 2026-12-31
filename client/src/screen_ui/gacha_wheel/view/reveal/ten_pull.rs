//! The ten talisman cards of a ten-pull.

use super::*;

/// The ten talisman cards of a ten-pull.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_ten_pull(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    gacha_view: &GachaWheelUiView,
    state: &mut GachaWheelState,
    now: f64,
    outcomes: &[GachaOutcomeUiView],
    flipped: &[bool; 10],
) {
    let (wx, wy, ww, wh) = WINDOW;
    let s = frame.plane.scale;
    let stage_rect = frame.rect(wx, wy, ww, wh);
    ui.painter().rect_filled(
        stage_rect,
        CornerRadius::same((16.0 * s) as u8),
        theme::rgba(4, 10, 12, 228),
    );
    let box_src: SourceRect = (wx + 22.0, wy + 50.0, ww - 44.0, wh - 88.0);
    let box_rect = frame.rect(box_src.0, box_src.1, box_src.2, box_src.3);
    fx::paint_drop_shadow(ui.painter(), box_rect, 14.0 * s, 10.0 * s);
    fx::paint_glass_surface(
        ui.painter(),
        box_rect,
        14.0 * s,
        Color32::from_rgb(10, 21, 25),
        theme::GLASS_EDGE,
        theme::GLASS_SPECULAR,
        1.3,
    );

    let m_cnt = outcomes.iter().filter(|o| o.tier == 2).count();
    let r_cnt = outcomes.iter().filter(|o| o.tier == 1).count();
    let g_cnt = outcomes.len().saturating_sub(m_cnt + r_cnt);
    let all_flipped = flipped.iter().take(outcomes.len()).all(|f| *f);

    glass::label(
        ui,
        frame,
        (box_src.0 + 16.0, box_src.1 + 10.0, 220.0, 18.0),
        xlqy_core::tr!("十连召灵 · 灵符启阵"),
        13.2,
        theme::GOLD_BRIGHT,
    );
    let sum_txt = if all_flipped {
        xlqy_core::tr!("本次十连共获：传世神兽 ×{} · 珍稀灵兽 ×{} · 成长补给 ×{}", m_cnt, r_cnt, g_cnt)
    } else {
        xlqy_core::tr!("正在逐一翻开十道灵符（点击任意灵符可提前翻牌）...").to_owned()
    };
    glass::label(
        ui,
        frame,
        (box_src.0 + 16.0, box_src.1 + 29.0, box_src.2 - 190.0, 14.0),
        &sum_txt,
        9.0,
        theme::LABEL_2,
    );

    if small_jade_button(
        ui,
        frame,
        "v3.gacha.ten.flip-all",
        (box_src.0 + box_src.2 - 144.0, box_src.1 + 14.0, 62.0, 22.0),
        xlqy_core::tr!("一键全翻"),
        !all_flipped,
    ) {
        state.flip_all_ten(now, box_rect.center().into());
    }
    if small_jade_button(
        ui,
        frame,
        "v3.gacha.ten.close",
        (box_src.0 + box_src.2 - 76.0, box_src.1 + 14.0, 62.0, 22.0),
        xlqy_core::tr!("收下全部"),
        false,
    ) {
        state.phase = GachaPhase::Idle;
    }

    // 2×5 Spirit Talisman Card Grid
    let gx = box_src.0 + 16.0;
    let gy = box_src.1 + 52.0;
    let gap = 8.0;
    let cw = (box_src.2 - 32.0 - gap * 4.0) / 5.0;
    let ch = 148.0;
    for (i, item) in outcomes.iter().take(10).enumerate() {
        let col = i % 5;
        let row = i / 5;
        let cx = gx + col as f32 * (cw + gap);
        let cy = gy + row as f32 * (ch + gap);
        let c_src: SourceRect = (cx, cy, cw, ch);
        let c_rect = frame.rect(cx, cy, cw, ch);
        let card_id = format!("v3.gacha.ten.card.{i}");
        let resp = frame.interact(ui, &card_id, c_rect);
        let is_open = flipped[i];
        let tier = GachaTier::from_u8(item.tier);

        if !is_open {
            // Unflipped Xianxia Spirit Talisman back
            fx::paint_glass_surface(
                ui.painter(),
                c_rect,
                9.0 * s,
                if resp.hovered() { theme::CARD_HOVER } else { theme::CARD_BG },
                theme::GLASS_EDGE,
                theme::CARD_SPECULAR,
                1.0,
            );
            let inner = c_rect.shrink(6.0 * s);
            ui.painter().rect_stroke(
                inner,
                CornerRadius::same((6.0 * s) as u8),
                Stroke::new(0.8, theme::rgba(246, 213, 138, 72)),
                StrokeKind::Inside,
            );
            ui.painter().circle_stroke(
                c_rect.center(),
                18.0 * s,
                Stroke::new(1.1, theme::rgba(246, 213, 138, 128)),
            );
            glass::text(
                ui,
                frame,
                (cx, cy + ch * 0.5 - 12.0, cw, 24.0),
                (xlqy_core::tr!("灵符"), 12.0, theme::GOLD_TITLE),
                Align2::CENTER_CENTER,
            );
            if resp.clicked() {
                state.flip_ten_card(i, now, c_rect.center().into());
            }
        } else {
            let (bg, edge, sw) = match tier {
                GachaTier::Mythic => (
                    Color32::from_rgb(52, 38, 14),
                    theme::GOLD_BRIGHT,
                    2.0,
                ),
                GachaTier::Rare => (
                    Color32::from_rgb(36, 20, 58),
                    theme::IOS_PURPLE,
                    1.5,
                ),
                GachaTier::Growth => (
                    Color32::from_rgb(14, 33, 38),
                    theme::rgba(92, 184, 180, 108),
                    1.0,
                ),
            };
            if tier == GachaTier::Mythic {
                ui.painter().rect_filled(
                    c_rect.expand(2.2 * s),
                    CornerRadius::same((10.0 * s) as u8),
                    theme::rgba(255, 215, 96, 76),
                );
            }
            ui.painter().rect_filled(c_rect, CornerRadius::same((9.0 * s) as u8), bg);
            ui.painter().rect_stroke(
                c_rect,
                CornerRadius::same((9.0 * s) as u8),
                Stroke::new(sw, edge),
                StrokeKind::Inside,
            );

            // Tier pill
            let p_src: SourceRect = (cx + (cw - 34.0) * 0.5, cy + 10.0, 34.0, 14.0);
            let p_rect = frame.rect(p_src.0, p_src.1, p_src.2, p_src.3);
            let (pbg, pfg) = tier_pill_colors(tier);
            ui.painter().rect_filled(p_rect, CornerRadius::same((4.0 * s) as u8), pbg);
            glass::text(ui, frame, p_src, (tier.short_badge(), 8.0, pfg), Align2::CENTER_CENTER);

            // Sprite
            let icon_rect = Rect::from_center_size(
                Pos2::new(c_rect.center().x, c_rect.top() + 66.0 * s),
                Vec2::splat(44.0 * s),
            );
            paint_item_or_emblem(ui, icon_rect, world, &item.item_name, tier, s);

            // Name + count
            let lbl = xlqy_core::i18n::counted_name(&item.item_name, u64::from(item.count));
            glass::text(
                ui,
                frame,
                (cx + 4.0, cy + 108.0, cw - 8.0, 16.0),
                (
                    &lbl,
                    9.6,
                    match tier {
                        GachaTier::Mythic => theme::GOLD_BRIGHT,
                        GachaTier::Rare => Color32::from_rgb(236, 206, 255),
                        GachaTier::Growth => theme::LABEL,
                    },
                ),
                Align2::CENTER_CENTER,
            );
            if item.triggered_hard_pity {
                glass::text(
                    ui,
                    frame,
                    (cx + 4.0, cy + 126.0, cw - 8.0, 13.0),
                    (xlqy_core::tr!("保底触发"), 8.0, theme::GOLD_TITLE),
                    Align2::CENTER_CENTER,
                );
            }
        }
        frame.record(&card_id, PARENT, UiNodeKind::Button, c_src, Vec::new(), None);
    }

    // Bottom 「再来十连 ×10」 CTA
    let again10_src: SourceRect = (box_src.0 + box_src.2 - 126.0, box_src.1 + box_src.3 - 34.0, 110.0, 24.0);
    let again10_rect = frame.rect(again10_src.0, again10_src.1, again10_src.2, again10_src.3);
    let can_10 = gacha_view.token_count >= 10;
    let resp10 = frame.interact(ui, "v3.gacha.ten.again", again10_rect);
    if can_10 {
        fx::paint_gold_cta(ui.painter(), again10_rect, 8.0 * s, resp10.hovered());
    } else {
        fx::paint_glass_surface(ui.painter(), again10_rect, 8.0 * s, theme::WELL_BG, theme::CARD_EDGE, Color32::TRANSPARENT, 0.8);
    }
    glass::text(
        ui,
        frame,
        again10_src,
        (xlqy_core::tr!("再来十连 ×10"), 10.0, if can_10 { theme::CTA_TEXT } else { theme::LABEL_3 }),
        Align2::CENTER_CENTER,
    );
    if can_10 && resp10.clicked() {
        state.phase = GachaPhase::Idle;
        state.begin_pending(10, now);
        frame.events.push(UiEvent::V3Action(V3ActionRequest::GachaPull10));
    }
}
