//! What a pull brought: the single card and the ten cards.

use super::*;

mod ten_pull;
pub(crate) use ten_pull::draw_ten_pull;

/// The reveal card of a single pull.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_single_reveal(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    gacha_view: &GachaWheelUiView,
    state: &mut GachaWheelState,
    now: f64,
    started_at: f64,
    outcome: &GachaOutcomeUiView,
) {
    let (wx, wy, ww, wh) = WINDOW;
    let s = frame.plane.scale;
    let stage_rect = frame.rect(wx, wy, ww, wh);
    ui.painter().rect_filled(
        stage_rect,
        CornerRadius::same((16.0 * s) as u8),
        theme::rgba(4, 10, 12, 226),
    );
    let tier = GachaTier::from_u8(outcome.tier);
    let age = ((now - started_at) as f32).max(0.0);
    let pop = ease_back_out((age / 0.36).clamp(0.0, 1.0));
    // Keep vertical text/button zones comfortably spaced even at frame 0 while
    // animating a crisp elastic pop-in!
    let card_w = 324.0 * (0.90 + 0.10 * pop);
    let card_h = 252.0 * (0.92 + 0.08 * pop);
    let card_src: SourceRect = (
        wx + (ww - card_w) * 0.5,
        wy + (wh - card_h) * 0.5,
        card_w,
        card_h,
    );
    let card_rect = frame.rect(card_src.0, card_src.1, card_src.2, card_src.3);

    let (card_bg, border_col, banner_txt, title_col) = match tier {
        GachaTier::Mythic => (
            Color32::from_rgb(38, 28, 12),
            theme::GOLD_BRIGHT,
            xlqy_core::tr!("★ 传世神兽 · 降临世间 ★"),
            theme::GOLD_BRIGHT,
        ),
        GachaTier::Rare => (
            Color32::from_rgb(28, 16, 46),
            theme::IOS_PURPLE,
            xlqy_core::tr!("◆ 珍稀灵兽 · 灵契达成 ◆"),
            Color32::from_rgb(236, 206, 255),
        ),
        GachaTier::Growth => (
            Color32::from_rgb(12, 28, 33),
            theme::IOS_TEAL,
            xlqy_core::tr!("★ 成长补给 · 收入行囊 ★"),
            theme::LABEL,
        ),
    };
    fx::paint_drop_shadow(ui.painter(), card_rect, 14.0 * s, 12.0 * s);
    ui.painter().rect_filled(card_rect, CornerRadius::same((14.0 * s) as u8), card_bg);

    // Rotating radial sunbeams inside card for Mythic / Rare
    if tier != GachaTier::Growth {
        let ray_col = if tier == GachaTier::Mythic {
            theme::rgba(255, 218, 110, 34)
        } else {
            theme::rgba(206, 152, 255, 30)
        };
        paint_sunbeams(
            &ui.painter().with_clip_rect(card_rect),
            Pos2::new(card_rect.center().x, card_rect.top() + 88.0 * s),
            card_rect.width() * 0.72,
            -(now as f32) * 0.35,
            ray_col,
        );
    }
    ui.painter().rect_stroke(
        card_rect,
        CornerRadius::same((14.0 * s) as u8),
        Stroke::new(2.0, border_col),
        StrokeKind::Inside,
    );

    let cx = card_src.0;
    let cy = card_src.1;
    let cw = card_src.2;
    let banner_src: SourceRect = (cx + 28.0, cy + 16.0, cw - 56.0, 22.0);
    let banner_rect = frame.rect(banner_src.0, banner_src.1, banner_src.2, banner_src.3);
    let (bbg, bfg) = tier_pill_colors(tier);
    ui.painter().rect_filled(banner_rect, CornerRadius::same((11.0 * s) as u8), bbg);
    ui.painter().rect_stroke(
        banner_rect,
        CornerRadius::same((11.0 * s) as u8),
        Stroke::new(0.9, border_col),
        StrokeKind::Inside,
    );
    glass::text(ui, frame, banner_src, (banner_txt, 10.0, bfg), Align2::CENTER_CENTER);

    // Floating reward sprite
    let bob = ((now as f32) * 3.0).sin() * 3.0 * s;
    let icon_center = Pos2::new(card_rect.center().x, card_rect.top() + 84.0 * s + bob);
    ui.painter().circle_filled(icon_center, 34.0 * s, theme::rgba(border_col.r(), border_col.g(), border_col.b(), 44));
    paint_item_or_emblem(
        ui,
        Rect::from_center_size(icon_center, Vec2::splat(52.0 * s)),
        world,
        &outcome.item_name,
        tier,
        s,
    );

    let title_str = xlqy_core::i18n::counted_name(&outcome.item_name, u64::from(outcome.count));
    glass::text(
        ui,
        frame,
        (cx + 16.0, cy + 128.0, cw - 32.0, 24.0),
        (&title_str, 16.0, title_col),
        Align2::CENTER_CENTER,
    );
    let sub = if outcome.triggered_hard_pity {
        xlqy_core::tr!("★ 保底触发！{}", passive_for_item(&outcome.item_name, outcome.tier))
    } else {
        passive_for_item(&outcome.item_name, outcome.tier).to_owned()
    };
    glass::paragraph(
        ui,
        frame,
        (cx + 22.0, cy + 156.0, cw - 44.0, 36.0),
        (&sub, 9.2, theme::LABEL),
    );

    let close_btn: SourceRect = (cx + 22.0, cy + card_h - 42.0, (cw - 54.0) * 0.5, 28.0);
    if small_jade_button(ui, frame, "v3.gacha.reveal.close", close_btn, xlqy_core::tr!("收入背包"), false) {
        state.phase = GachaPhase::Idle;
    }
    let again_btn: SourceRect = (cx + 32.0 + (cw - 54.0) * 0.5, cy + card_h - 42.0, (cw - 54.0) * 0.5, 28.0);
    let again_rect = frame.rect(again_btn.0, again_btn.1, again_btn.2, again_btn.3);
    let can_again = gacha_view.token_count >= 1;
    let again_resp = frame.interact(ui, "v3.gacha.reveal.again", again_rect);
    if can_again {
        fx::paint_gold_cta(ui.painter(), again_rect, 8.0 * s, again_resp.hovered());
    } else {
        fx::paint_glass_surface(ui.painter(), again_rect, 8.0 * s, theme::WELL_BG, theme::CARD_EDGE, Color32::TRANSPARENT, 0.8);
    }
    glass::text(
        ui,
        frame,
        again_btn,
        (xlqy_core::tr!("再抽 1 次"), 10.2, if can_again { theme::CTA_TEXT } else { theme::LABEL_3 }),
        Align2::CENTER_CENTER,
    );
    if can_again && again_resp.clicked() {
        state.phase = GachaPhase::Idle;
        state.begin_pending(1, now);
        frame.events.push(UiEvent::V3Action(V3ActionRequest::GachaPull));
    }
}

pub(super) fn paint_sunbeams(painter: &egui::Painter, center: Pos2, radius: f32, angle: f32, color: Color32) {
    let rays = 10usize;
    let half_wedge = TAU / (rays as f32 * 4.2);
    for i in 0..rays {
        let a0 = angle + (i as f32) * (TAU / rays as f32) - half_wedge;
        let a1 = angle + (i as f32) * (TAU / rays as f32) + half_wedge;
        let pts = vec![
            center,
            Pos2::new(center.x + radius * a0.cos(), center.y + radius * a0.sin()),
            Pos2::new(center.x + radius * a1.cos(), center.y + radius * a1.sin()),
        ];
        painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
    }
}
