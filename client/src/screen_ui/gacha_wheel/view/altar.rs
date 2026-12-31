//! The altar in the middle and the pull buttons.

use super::*;

/// The turning altar in the middle, with the prize under the light.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_altar(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    slots: &[PrizeSlot; 16],
    state: &mut GachaWheelState,
    now: f64,
    altar: SourceRect,
    overlay_blocking: bool,
) {
    let s = frame.plane.scale;
    // Paint Central 3×3 Rotating Bagua Altar (cols 1..=3, rows 1..=3)
    let (ax, ay, aw, ah) = altar;
    let altar_rect = frame.rect(ax, ay, aw, ah);
    fx::paint_glass_surface(
        ui.painter(),
        altar_rect,
        12.0 * s,
        theme::rgba(9, 19, 23, 232),
        theme::rgba(212, 174, 96, 98),
        theme::rgba(246, 213, 138, 86),
        1.1,
    );

    // Dual counter-rotating vector octagonal Bagua array behind spotlight
    let bagua_center = Pos2::new(altar_rect.center().x, altar_rect.top() + 92.0 * s);
    let speed = if state.is_spinning() && !state.lock_on_highlight { 2.8 } else { 0.24 };

    // Determine spotlight prize (active spin cursor > hovered slot > current cursor)
    let preview_idx = if state.is_spinning() {
        state.cursor_slot % 16
    } else {
        state.hovered_slot.unwrap_or(state.cursor_slot % 16)
    };
    let base_preview = &slots[preview_idx];
    let (preview_item, preview_tier, preview_passive) = match &state.slot_override {
        Some((ov_idx, ov_name, ov_tier)) if *ov_idx == preview_idx => (
            ov_name.as_str(),
            *ov_tier,
            passive_for_item(ov_name, *ov_tier as u8),
        ),
        _ => (
            base_preview.canonical_item,
            base_preview.tier,
            base_preview.passive,
        ),
    };
    let preview_name = xlqy_core::i18n::display_name(preview_item);
    paint_bagua_array(
        ui.painter(),
        bagua_center,
        66.0 * s,
        (now as f32) * speed,
        state.lock_on_highlight && preview_tier == GachaTier::Rare,
    );

    // Top-left altar status pill
    let status_text: String = if state.lock_on_highlight && state.is_spinning() {
        xlqy_core::tr!("★ 锁定奖励 · {} ★", preview_name)
    } else if state.is_spinning() {
        xlqy_core::tr!("★ 万兽奔腾 · 命运流转 ★").to_owned()
    } else if state.hovered_slot.is_some() {
        xlqy_core::tr!("预览 · {}", preview_name)
    } else {
        format!("{} · {}", preview_tier.full_label(), preview_name)
    };
    let st_src: SourceRect = (ax + 10.0, ay + 9.0, 174.0, 17.0);
    let st_rect = frame.rect(st_src.0, st_src.1, st_src.2, st_src.3);
    ui.painter().rect_filled(
        st_rect,
        CornerRadius::same((8.5 * s) as u8),
        if state.lock_on_highlight && preview_tier == GachaTier::Rare {
            theme::IOS_PURPLE_SOFT
        } else {
            theme::IOS_ORANGE_SOFT
        },
    );
    ui.painter().rect_stroke(
        st_rect,
        CornerRadius::same((8.5 * s) as u8),
        Stroke::new(
            0.8,
            if state.lock_on_highlight && preview_tier == GachaTier::Rare {
                theme::IOS_PURPLE
            } else {
                theme::GLASS_EDGE
            },
        ),
        StrokeKind::Inside,
    );
    glass::text(
        ui,
        frame,
        st_src,
        (
            &status_text,
            8.6,
            if state.lock_on_highlight && preview_tier == GachaTier::Rare {
                Color32::from_rgb(236, 206, 255)
            } else {
                theme::GOLD_BRIGHT
            },
        ),
        Align2::CENTER_CENTER,
    );

    // Top-right 「跳过动画」 toggle chip
    let skip_src: SourceRect = (ax + aw - 78.0, ay + 9.0, 68.0, 17.0);
    let skip_rect = frame.rect(skip_src.0, skip_src.1, skip_src.2, skip_src.3);
    let skip_resp = frame.interact(ui, "v3.gacha.skip-toggle", skip_rect);
    let cb_rect = Rect::from_min_size(
        Pos2::new(skip_rect.left() + 3.0 * s, skip_rect.center().y - 5.5 * s),
        Vec2::splat(11.0 * s),
    );
    ui.painter().rect_filled(
        cb_rect,
        CornerRadius::same((2.5 * s) as u8),
        if state.skip_animation {
            theme::CTA_BG
        } else {
            theme::WELL_BG
        },
    );
    ui.painter().rect_stroke(
        cb_rect,
        CornerRadius::same((2.5 * s) as u8),
        Stroke::new(0.9, theme::GLASS_EDGE),
        StrokeKind::Inside,
    );
    if state.skip_animation {
        theme::paint_checkmark(ui.painter(), cb_rect.center(), 3.6 * s, theme::CTA_TEXT);
    }
    glass::label(
        ui,
        frame,
        (skip_src.0 + 18.0, skip_src.1, 50.0, skip_src.3),
        xlqy_core::tr!("跳过动画"),
        8.6,
        theme::LABEL_2,
    );
    if !overlay_blocking && skip_resp.clicked() {
        state.skip_animation = !state.skip_animation;
    }

    // Center floating bobbing spotlight sprite
    let bob_y = ((now as f32) * 2.4).sin() * 3.5 * s;
    let spot_center = Pos2::new(bagua_center.x, bagua_center.y - 6.0 * s + bob_y);
    let aura_col = match preview_tier {
        GachaTier::Mythic => theme::rgba(255, 214, 102, 46),
        GachaTier::Rare => theme::rgba(196, 144, 248, 46),
        GachaTier::Growth => theme::rgba(104, 206, 196, 36),
    };
    ui.painter().circle_filled(spot_center, 31.0 * s, aura_col);
    paint_item_or_emblem(
        ui,
        Rect::from_center_size(spot_center, Vec2::splat(50.0 * s)),
        world,
        preview_item,
        preview_tier,
        s,
    );

    // Center spotlight title + passive description
    let spot_name = format!("{} · {}", preview_tier.full_label(), preview_name);
    glass::text(
        ui,
        frame,
        (ax + 12.0, ay + 126.0, aw - 24.0, 17.0),
        (
            &spot_name,
            11.2,
            match preview_tier {
                GachaTier::Mythic => theme::GOLD_BRIGHT,
                GachaTier::Rare => theme::IOS_PURPLE,
                GachaTier::Growth => theme::IOS_TEAL,
            },
        ),
        Align2::CENTER_CENTER,
    );
    glass::text(
        ui,
        frame,
        (ax + 14.0, ay + 145.0, aw - 28.0, 14.0),
        (preview_passive, 8.8, theme::LABEL_2),
        Align2::CENTER_CENTER,
    );
}

/// The one-pull and ten-pull buttons, or the skip bar while the wheel turns.
pub(super) fn draw_pull_buttons(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    gacha_view: &GachaWheelUiView,
    state: &mut GachaWheelState,
    now: f64,
    altar: SourceRect,
    overlay_blocking: bool,
) {
    let s = frame.plane.scale;
    let (ax, ay, aw, ah) = altar;
    let altar_rect = frame.rect(ax, ay, aw, ah);
    // Bottom Dual CTA Buttons inside Altar: `单抽 ×1` + `十连召灵 ×10` (or Skip bar while spinning)
    let btn_y = ay + ah - 40.0;
    let btn_h = 30.0;
    let busy = state.is_spinning() || state.pending_pulls > 0;
    if state.is_spinning() {
        let skip_now_src: SourceRect = (ax + 14.0, btn_y, aw - 28.0, btn_h);
        let skip_now_rect = frame.rect(skip_now_src.0, skip_now_src.1, skip_now_src.2, skip_now_src.3);
        let resp = frame.interact(ui, "v3.gacha.skip-now", skip_now_rect);
        fx::paint_glass_surface(
            ui.painter(),
            skip_now_rect,
            10.0 * s,
            if resp.hovered() {
                theme::rgba(98, 74, 24, 236)
            } else {
                theme::rgba(68, 52, 18, 224)
            },
            theme::GOLD_TITLE,
            theme::GLASS_SPECULAR,
            1.1,
        );
        glass::text(
            ui,
            frame,
            skip_now_src,
            (xlqy_core::tr!("立即跳过动画并揭晓结果 >>"), 10.6, theme::GOLD_BRIGHT),
            Align2::CENTER_CENTER,
        );
        if resp.clicked() {
            state.skip_active(now, altar_rect.center().into());
        }
        frame.record("v3.gacha.skip-now", PARENT, UiNodeKind::Button, skip_now_src, Vec::new(), None);
    } else {
        let bw = (aw - 36.0) * 0.5;
        let can_1 = !busy && !overlay_blocking && gacha_view.token_count >= 1;
        let can_10 = !busy && !overlay_blocking && gacha_view.token_count >= 10;

        // Left: 单抽 ×1 (keeps canonical node ID `v3.gacha.pull`)
        let b1_src: SourceRect = (ax + 14.0, btn_y, bw, btn_h);
        let b1_rect = frame.rect(b1_src.0, b1_src.1, b1_src.2, b1_src.3);
        let b1_resp = frame.interact(ui, "v3.gacha.pull", b1_rect);
        let b1_fill = if !can_1 {
            theme::WELL_BG
        } else if b1_resp.hovered() {
            theme::HUD_GLASS_ACTIVE
        } else {
            theme::PILL_NEUTRAL
        };
        fx::paint_glass_surface(
            ui.painter(),
            b1_rect,
            10.0 * s,
            b1_fill,
            if can_1 { theme::GLASS_EDGE } else { theme::CARD_EDGE },
            if can_1 { theme::CARD_SPECULAR } else { Color32::TRANSPARENT },
            1.0,
        );
        glass::text(
            ui,
            frame,
            b1_src,
            (
                xlqy_core::tr!("单抽 ×1"),
                11.0,
                if can_1 { theme::GOLD_BRIGHT } else { theme::LABEL_3 },
            ),
            Align2::CENTER_CENTER,
        );
        if can_1 && b1_resp.clicked() {
            state.begin_pending(1, now);
            frame.events.push(UiEvent::V3Action(V3ActionRequest::GachaPull));
        }
        frame.record("v3.gacha.pull", PARENT, UiNodeKind::Button, b1_src, Vec::new(), None);

        // Right: 十连召灵 ×10 (burnished imperial-gold primary CTA!)
        let b10_src: SourceRect = (ax + 22.0 + bw, btn_y, bw, btn_h);
        let b10_rect = frame.rect(b10_src.0, b10_src.1, b10_src.2, b10_src.3);
        let b10_resp = frame.interact(ui, "v3.gacha.pull10", b10_rect);
        if can_10 {
            fx::paint_gold_cta(ui.painter(), b10_rect, 10.0 * s, b10_resp.hovered());
        } else {
            fx::paint_glass_surface(
                ui.painter(),
                b10_rect,
                10.0 * s,
                theme::WELL_BG,
                theme::CARD_EDGE,
                Color32::TRANSPARENT,
                0.9,
            );
        }
        glass::text(
            ui,
            frame,
            b10_src,
            (
                xlqy_core::tr!("十连召灵 ×10"),
                11.2,
                if can_10 { theme::CTA_TEXT } else { theme::LABEL_3 },
            ),
            Align2::CENTER_CENTER,
        );
        if can_10 && b10_resp.clicked() {
            state.begin_pending(10, now);
            frame.events.push(UiEvent::V3Action(V3ActionRequest::GachaPull10));
        }
        frame.record("v3.gacha.pull10", PARENT, UiNodeKind::Button, b10_src, Vec::new(), None);
    }
}

pub(super) fn paint_bagua_array(painter: &egui::Painter, center: Pos2, radius: f32, angle: f32, purple: bool) {
    let col_outer = if purple {
        theme::rgba(198, 144, 248, 86)
    } else {
        theme::rgba(246, 213, 138, 62)
    };
    let col_inner = if purple {
        theme::rgba(233, 168, 255, 64)
    } else {
        theme::rgba(104, 206, 196, 48)
    };
    painter.circle_stroke(center, radius, Stroke::new(1.0, col_outer));
    painter.circle_stroke(center, radius * 0.72, Stroke::new(0.85, col_inner));

    let oct_outer: Vec<Pos2> = (0..8)
        .map(|i| {
            let a = angle + (i as f32) * (TAU / 8.0);
            Pos2::new(center.x + radius * 0.92 * a.cos(), center.y + radius * 0.92 * a.sin())
        })
        .collect();
    painter.add(Shape::closed_line(oct_outer, Stroke::new(0.95, col_outer)));

    let oct_inner: Vec<Pos2> = (0..8)
        .map(|i| {
            let a = -angle * 1.4 + (i as f32) * (TAU / 8.0) + TAU / 16.0;
            Pos2::new(center.x + radius * 0.62 * a.cos(), center.y + radius * 0.62 * a.sin())
        })
        .collect();
    painter.add(Shape::closed_line(oct_inner, Stroke::new(0.85, col_inner)));
}
