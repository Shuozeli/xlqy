//! Scheme A 「天兽令 · 万兽仙坛」 16-slot Xianxia ring grid renderer, central
//! rotating Bagua altar, climax single-pull reveal overlay, 2×5 ten-pull spirit
//! talisman flip stage, rates/history modals, and 60fps particle FX layer.

use std::f32::consts::TAU;

use bevy_egui::egui::{
    self, Align2, Color32, CornerRadius, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2,
};
use xlqy_core::v3_ui::{GachaWheelUiView, V3ActionRequest};
use xlqy_core::world::WorldSnapshot;
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::root::SourcePlane;

use super::catalog::{
    mythic_passive_rows, passive_for_item, resolve_icon_sprite, wheel_slots, GachaTier, GRID_POS,
};
use super::state::{ease_back_out, GachaPhase, GachaWheelState};

/// Centered inside the 800×600 source plane, clear of the 18px top bar and
/// 535px bottom HUD action bar.
pub const WINDOW: SourceRect = (68.0, 26.0, 664.0, 502.0);
const PARENT: &str = "window.V3Gacha";

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ctx: &egui::Context,
    plane: SourcePlane,
    world: &WorldSnapshot,
    gacha_view: &GachaWheelUiView,
    server_feedback: Option<(bool, &str)>,
    state: &mut GachaWheelState,
    open: &mut bool,
    now: f64,
    interactive_rects: &mut Vec<Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let wp = plane.place_window(WINDOW);
    let base_rect = wp.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3);

    // Sync incoming server batch and advance 60fps animation state machine.
    let server_ok = server_feedback.map(|(ok, _)| ok).unwrap_or(true);
    let server_feedback = server_feedback.map(|(_, msg)| msg);
    state.sync_server_state(gacha_view, server_ok, now, base_rect.center());
    state.tick(now, base_rect.center());

    // Keep repainting smoothly at 60fps while the stage is open (Bagua rotation,
    // spinning wheel, card flips, particles, shockwaves).
    if state.is_animating(now) || !matches!(state.phase, GachaPhase::Idle) {
        ctx.request_repaint();
    } else {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }

    let shake = state.shake_offset(now) * wp.scale;
    let rect = base_rect.translate(shake);

    egui::Area::new(egui::Id::new("xlqy.v3.sheet.gacha"))
        .order(egui::Order::Foreground)
        .interactable(false)
        .fade_in(false)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            ui.set_min_size(rect.size());
            let mut frame = ScreenFrame::new(wp, interactive_rects, events, trace);
            draw_inside(
                ui,
                &mut frame,
                world,
                gacha_view,
                server_feedback,
                state,
                open,
                now,
            );
        });
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_inside(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    gacha_view: &GachaWheelUiView,
    server_feedback: Option<&str>,
    state: &mut GachaWheelState,
    open: &mut bool,
    now: f64,
) {
    let (wx, wy, ww, wh) = WINDOW;
    let stage_rect = frame.rect(wx, wy, ww, wh);
    let _ = frame.interact(ui, PARENT, stage_rect);
    frame.record(PARENT, "ui.screen-tree", UiNodeKind::Window, WINDOW, Vec::new(), None);

    // 1. Obsidian-Jade & Burnished-Gold Stage Backdrop
    glass::paint_sheet(ui, frame, WINDOW);

    // 2. Top Header Bar (Token medallion + Title + Trade pill + Token count + Rates/History/Close)
    draw_header(ui, frame, world, gacha_view, state, open);

    // 3. Dual Transparent Hard Pity Gauges (120 Mythic / 25 Rare)
    draw_pity_bars(ui, frame, gacha_view);

    // 4. 5×5 Perimeter 16-Slot Ring + Central 3×3 Rotating Bagua Altar
    let slots = wheel_slots();
    draw_wheel_stage(ui, frame, world, gacha_view, &slots, state, now);

    // 5. Bottom Recent Pull Ticker Strip
    draw_ticker_strip(ui, frame, gacha_view, server_feedback, state);

    // 6. Active Modal Overlays (Single Reveal / Ten-Pull Flip Cards / Rates / History)
    draw_overlays(ui, frame, world, gacha_view, state, now);

    // 7. 60fps Foreground Canvas FX Layer (Particles & Expanding Shockwaves)
    paint_fx_layer(ui.painter(), stage_rect, state);
}

fn draw_header(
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
        (xlqy_core::tr!("全服可自由交易天兽令"), 8.6, theme::IOS_GREEN),
        Align2::CENTER_CENTER,
    );
    glass::label(
        ui,
        frame,
        (wx + 48.0, wy + 25.0, 310.0, 13.0),
        xlqy_core::tr!("悬停任意宫格预览神兽被动 · 传世神兽 120 抽必出 · 珍稀灵兽 25 抽必出"),
        8.8,
        theme::LABEL_2,
    );

    // Switch pill into unified 「仙坛 · 称号殿」
    if crate::screen_ui::v3_panels::glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.altar.switch.titles",
        (wx + ww - 310.0, wy + 12.0, 62.0, 22.0),
        xlqy_core::tr!("称号殿 ▸"),
        false,
        true,
    ) {
        state.open_titles_requested = true;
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

fn draw_pity_bars(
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

#[allow(clippy::too_many_arguments)]
fn draw_wheel_stage(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    gacha_view: &GachaWheelUiView,
    slots: &[super::catalog::PrizeSlot; 16],
    state: &mut GachaWheelState,
    now: f64,
) {
    let (wx, wy, ww, _) = WINDOW;
    let s = frame.plane.scale;
    let gx = wx + 14.0;
    let gy = wy + 90.0;
    let gw = ww - 28.0; // 636.0
    let gap = 6.0;
    let cell_w = (gw - gap * 4.0) / 5.0; // 122.4
    let cell_h = 70.0;

    let overlay_blocking = !matches!(state.phase, GachaPhase::Idle | GachaPhase::Spinning { .. })
        || state.rates_modal_open
        || state.history_modal_open;
    let mut new_hover: Option<usize> = None;

    // Paint all 16 clockwise perimeter slots (honoring dynamic slot_override so
    // even off-ring Rare pets & 极品高乐 display verbatim on the exact stop slot!)
    for (idx, (row, col)) in GRID_POS.iter().copied().enumerate() {
        let prize = &slots[idx];
        let (slot_item, slot_label, slot_tier) = match &state.slot_override {
            Some((ov_idx, ov_name, ov_tier)) if *ov_idx == idx => {
                (ov_name.as_str(), ov_name.as_str(), *ov_tier)
            }
            _ => (prize.canonical_item, prize.short_label, prize.tier),
        };
        let sx = gx + col as f32 * (cell_w + gap);
        let sy = gy + row as f32 * (cell_h + gap);
        let c_src: SourceRect = (sx, sy, cell_w, cell_h);
        let base_rect = frame.rect(c_src.0, c_src.1, c_src.2, c_src.3);

        let is_head = state.cursor_slot == idx;
        let is_locked = is_head && state.lock_on_highlight;
        let is_trail_1 = state.trail_1 == Some(idx);
        let is_trail_2 = state.trail_2 == Some(idx);

        let id = format!("v3.gacha.slot.{idx}");
        let resp = frame.interact(ui, &id, base_rect);
        if !overlay_blocking && resp.hovered() {
            new_hover = Some(idx);
        }

        let expand = if is_locked {
            3.0 * s
        } else if is_head {
            2.2 * s
        } else if is_trail_1 {
            1.0 * s
        } else {
            0.0
        };
        let draw_rect = base_rect.expand(expand);

        let (fill, edge, stroke_w) = if is_locked {
            match slot_tier {
                GachaTier::Mythic => (
                    theme::rgba(134, 96, 22, 240),
                    Color32::from_rgb(255, 246, 186),
                    2.6,
                ),
                GachaTier::Rare => (
                    theme::rgba(104, 44, 158, 236),
                    Color32::from_rgb(238, 182, 255),
                    2.4,
                ),
                GachaTier::Growth => (
                    theme::rgba(24, 78, 86, 236),
                    Color32::from_rgb(166, 246, 238),
                    2.2,
                ),
            }
        } else if is_head && state.is_spinning() {
            (
                theme::rgba(118, 86, 26, 232),
                Color32::from_rgb(255, 243, 176),
                2.2,
            )
        } else if is_head {
            (
                theme::rgba(68, 52, 20, 226),
                theme::GOLD_BRIGHT,
                1.8,
            )
        } else if is_trail_1 {
            (
                theme::rgba(76, 58, 22, 212),
                theme::rgba(246, 196, 83, 210),
                1.5,
            )
        } else if is_trail_2 {
            (
                theme::rgba(46, 42, 24, 216),
                theme::rgba(246, 196, 83, 120),
                1.1,
            )
        } else {
            match slot_tier {
                GachaTier::Mythic => (
                    theme::rgba(48, 36, 15, 222),
                    theme::rgba(246, 196, 83, 128),
                    1.15,
                ),
                GachaTier::Rare => (
                    theme::rgba(36, 22, 56, 222),
                    theme::rgba(192, 132, 252, 118),
                    1.05,
                ),
                GachaTier::Growth => (
                    theme::rgba(14, 34, 38, 222),
                    theme::rgba(92, 184, 180, 74),
                    0.95,
                ),
            }
        };

        let cr = CornerRadius::same((9.0 * s) as u8);
        if is_head && (state.is_spinning() || is_locked) {
            let halo_col = if is_locked && slot_tier == GachaTier::Rare {
                theme::rgba(198, 144, 248, 116)
            } else if is_locked && slot_tier == GachaTier::Growth {
                theme::rgba(104, 206, 196, 104)
            } else {
                theme::rgba(255, 218, 96, 118)
            };
            ui.painter().rect_filled(draw_rect.expand(2.8 * s), cr, halo_col);
        }
        ui.painter().rect_filled(draw_rect, cr, fill);
        ui.painter().rect_stroke(draw_rect, cr, Stroke::new(stroke_w, edge), StrokeKind::Inside);

        // Top-left tier badge pill
        let pill_src: SourceRect = (sx + 5.0, sy + 4.0, 26.0, 12.0);
        let pill_rect = frame.rect(pill_src.0, pill_src.1, pill_src.2, pill_src.3);
        let (pbg, pfg) = tier_pill_colors(slot_tier);
        ui.painter().rect_filled(pill_rect, CornerRadius::same((3.5 * s) as u8), pbg);
        glass::text(
            ui,
            frame,
            pill_src,
            (slot_tier.short_badge(), 7.6, pfg),
            Align2::CENTER_CENTER,
        );

        // Center sprite (34×34)
        let icon_rect = Rect::from_center_size(
            Pos2::new(draw_rect.center().x, draw_rect.top() + 31.0 * s),
            Vec2::splat(34.0 * s),
        );
        paint_item_or_emblem(ui, icon_rect, world, slot_item, slot_tier, s);

        // Bottom prize name
        let name_col = match slot_tier {
            GachaTier::Mythic => theme::GOLD_BRIGHT,
            GachaTier::Rare => Color32::from_rgb(236, 206, 255),
            GachaTier::Growth => theme::LABEL,
        };
        glass::text(
            ui,
            frame,
            (sx + 4.0, sy + cell_h - 17.0, cell_w - 8.0, 14.0),
            (slot_label, 9.2, name_col),
            Align2::CENTER_CENTER,
        );

        frame.record(&id, PARENT, UiNodeKind::Panel, c_src, Vec::new(), None);
    }
    state.hovered_slot = new_hover;

    // Paint Central 3×3 Rotating Bagua Altar (cols 1..=3, rows 1..=3)
    let ax = gx + cell_w + gap;
    let ay = gy + cell_h + gap;
    let aw = cell_w * 3.0 + gap * 2.0; // 379.2
    let ah = cell_h * 3.0 + gap * 2.0; // 222.0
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
    paint_bagua_array(
        ui.painter(),
        bagua_center,
        66.0 * s,
        (now as f32) * speed,
        state.lock_on_highlight && preview_tier == GachaTier::Rare,
    );

    // Top-left altar status pill
    let status_text: String = if state.lock_on_highlight && state.is_spinning() {
        xlqy_core::tr!("★ 锁定奖励 · {} ★", preview_item)
    } else if state.is_spinning() {
        xlqy_core::tr!("★ 万兽奔腾 · 命运流转 ★").to_owned()
    } else if state.hovered_slot.is_some() {
        xlqy_core::tr!("预览 · {}", preview_item)
    } else {
        format!("{} · {}", preview_tier.full_label(), preview_item)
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
    let spot_name = format!("{} · {}", preview_tier.full_label(), preview_item);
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
            state.skip_active(now, altar_rect.center());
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

fn draw_ticker_strip(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    gacha_view: &GachaWheelUiView,
    server_feedback: Option<&str>,
    state: &GachaWheelState,
) {
    let (wx, wy, ww, wh) = WINDOW;
    let ty = wy + wh - 24.0;
    let sep = frame.rect(wx + 14.0, ty - 3.0, ww - 28.0, 1.0);
    ui.painter().line_segment(
        [Pos2::new(sep.left(), sep.top()), Pos2::new(sep.right(), sep.top())],
        Stroke::new(0.8, theme::SEPARATOR),
    );
    glass::label(
        ui,
        frame,
        (wx + 14.0, ty, 58.0, 18.0),
        xlqy_core::tr!("最新战报："),
        9.0,
        theme::LABEL_2,
    );

    if !state.history.is_empty() {
        let mut cx = wx + 72.0;
        let max_x = wx + ww - 14.0;
        for item in state.history.iter().take(6) {
            let tag = if item.count > 1 {
                format!("{}×{}", item.item_name, item.count)
            } else {
                item.item_name.clone()
            };
            let w = ((tag.chars().count() as f32) * 8.6 + 18.0).clamp(48.0, 118.0);
            if cx + w > max_x {
                break;
            }
            let chip_src: SourceRect = (cx, ty + 1.0, w, 16.0);
            let chip_rect = frame.rect(chip_src.0, chip_src.1, chip_src.2, chip_src.3);
            let (bg, fg) = tier_pill_colors(GachaTier::from_u8(item.tier));
            ui.painter().rect_filled(chip_rect, CornerRadius::same(4), bg);
            glass::text(ui, frame, chip_src, (&tag, 8.4, fg), Align2::CENTER_CENTER);
            cx += w + 5.0;
        }
    } else {
        let line = gacha_view
            .last_reward
            .as_deref()
            .map(|r| xlqy_core::tr!("上次获得：{}", r))
            .or_else(|| server_feedback.map(str::to_owned))
            .unwrap_or_else(|| {
                xlqy_core::tr!("点击「单抽 ×1」或「十连召灵 ×10」体验十六宫仙兽跑马灯与十连灵符启阵！").to_owned()
            });
        glass::label(
            ui,
            frame,
            (wx + 72.0, ty, ww - 86.0, 18.0),
            &line,
            9.0,
            theme::LABEL_2,
        );
    }
}

fn draw_overlays(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    gacha_view: &GachaWheelUiView,
    state: &mut GachaWheelState,
    now: f64,
) {
    let (wx, wy, ww, wh) = WINDOW;
    let s = frame.plane.scale;
    let stage_rect = frame.rect(wx, wy, ww, wh);

    // A. Single-Pull Climax Reveal Overlay
    if let GachaPhase::SingleReveal { started_at, outcome } = state.phase.clone() {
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

        let title_str = if outcome.count > 1 {
            format!("{} ×{}", outcome.item_name, outcome.count)
        } else {
            outcome.item_name.clone()
        };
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
        return;
    }

    // B. Ten-Pull 2×5 Spirit Talisman Flip Stage Overlay
    if let GachaPhase::TenPull {
        outcomes,
        flipped,
        ..
    } = state.phase.clone()
    {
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
            state.flip_all_ten(now, box_rect.center());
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
                    state.flip_ten_card(i, now, c_rect.center());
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
                let lbl = if item.count > 1 {
                    format!("{}×{}", item.item_name, item.count)
                } else {
                    item.item_name.clone()
                };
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
        return;
    }

    // C. Probability & Mythic Passives Modal
    if state.rates_modal_open {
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
        let cards = [
            ("0.6%", xlqy_core::tr!("14只传世神兽（120抽必出）"), theme::IOS_ORANGE, theme::IOS_ORANGE_SOFT),
            ("6.4%", xlqy_core::tr!("30只珍稀灵兽（25抽必出）"), theme::IOS_PURPLE, theme::IOS_PURPLE_SOFT),
            ("93.0%", xlqy_core::tr!("灵泉露 / 兽魂石 / 补给"), theme::IOS_BLUE, theme::IOS_BLUE_SOFT),
        ];
        for (i, (pct, desc, fg, bg)) in cards.into_iter().enumerate() {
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
        return;
    }

    // D. Pull History Modal
    if state.history_modal_open {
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
                let nm = if item.count > 1 {
                    format!("{} ×{}", item.item_name, item.count)
                } else {
                    item.item_name.clone()
                };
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
}

fn paint_fx_layer(painter: &egui::Painter, clip: Rect, state: &GachaWheelState) {
    let p = painter.with_clip_rect(clip);
    for sw in &state.shockwaves {
        let t = (sw.life / sw.max_life).clamp(0.0, 1.0);
        let alpha = ((1.0 - t) * 195.0) as u8;
        let col = theme::rgba(sw.color.r(), sw.color.g(), sw.color.b(), alpha);
        p.circle_stroke(Pos2::new(sw.x, sw.y), sw.r, Stroke::new((1.0 - t) * 3.5 + 0.8, col));
    }
    for pt in &state.particles {
        let t = (pt.life / pt.max_life).clamp(0.0, 1.0);
        let alpha = ((1.0 - t * t) * 240.0) as u8;
        let col = theme::rgba(pt.color.r(), pt.color.g(), pt.color.b(), alpha);
        let r = (pt.size * (1.0 - t * 0.45)).max(1.0);
        p.circle_filled(Pos2::new(pt.x, pt.y), r, col);
    }
}

fn paint_bagua_array(painter: &egui::Painter, center: Pos2, radius: f32, angle: f32, purple: bool) {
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

fn paint_sunbeams(painter: &egui::Painter, center: Pos2, radius: f32, angle: f32, color: Color32) {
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

fn paint_item_or_emblem(
    ui: &egui::Ui,
    rect: Rect,
    world: &WorldSnapshot,
    item_name: &str,
    tier: GachaTier,
    scale: f32,
) {
    if let Some(sp) = resolve_icon_sprite(world, item_name) {
        let ready = matches!(
            ui.ctx().try_load_texture(
                &sp.uri,
                crate::screen_ui::root::sampling::ui_texture_options(),
                egui::load::SizeHint::default(),
            ),
            Ok(egui::load::TexturePoll::Ready { .. })
        );
        let mut img = egui::Image::from_uri(sp.uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(rect.size());
        if let Some(([u0, v0], [u1, v1])) = sp.uv {
            img = img.uv(Rect::from_min_max(Pos2::new(u0, v0), Pos2::new(u1, v1)));
        }
        img.paint_at(ui, rect);
        if ready {
            return;
        }
    }
    // Crisp carved-jade & gold calligraphic fallback emblem when offline/loading
    let (bg, fg) = tier_pill_colors(tier);
    let r = (rect.width().min(rect.height()) * 0.44).max(6.0);
    ui.painter().circle_filled(rect.center(), r, bg);
    ui.painter().circle_stroke(rect.center(), r, Stroke::new(1.1, fg));
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        tier.emblem_char(),
        crate::screen_ui::fonts::modern((r * 1.1).clamp(9.0, 22.0 * scale)),
        fg,
    );
}

fn tier_pill_colors(tier: GachaTier) -> (Color32, Color32) {
    match tier {
        GachaTier::Mythic => (theme::IOS_ORANGE_SOFT, theme::GOLD_BRIGHT),
        GachaTier::Rare => (theme::IOS_PURPLE_SOFT, theme::IOS_PURPLE),
        GachaTier::Growth => (theme::IOS_TEAL_SOFT, theme::IOS_TEAL),
    }
}

fn small_jade_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    src: SourceRect,
    label: &str,
    highlight: bool,
) -> bool {
    let s = frame.plane.scale;
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    let resp = frame.interact(ui, id, rect);
    let fill = if highlight {
        theme::IOS_ORANGE_SOFT
    } else if resp.hovered() {
        theme::HUD_GLASS_ACTIVE
    } else {
        theme::PILL_NEUTRAL
    };
    let edge = if highlight { theme::GOLD_TITLE } else { theme::CARD_EDGE };
    fx::paint_glass_surface(ui.painter(), rect, 7.0 * s, fill, edge, Color32::TRANSPARENT, 0.9);
    glass::text(
        ui,
        frame,
        src,
        (label, 9.0, if highlight { theme::GOLD_BRIGHT } else { theme::LABEL }),
        Align2::CENTER_CENTER,
    );
    frame.record(id, PARENT, UiNodeKind::Button, src, Vec::new(), None);
    resp.clicked()
}
