//! Scheme A 「天兽令 · 万兽仙坛」 16-slot Xianxia ring grid renderer, central
//! rotating Bagua altar, climax single-pull reveal overlay, 2×5 ten-pull spirit
//! talisman flip stage, rates/history modals, and 60fps particle FX layer.

use std::f32::consts::TAU;

use bevy_egui::egui::{
    self, Align2, Color32, CornerRadius, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2,
};
use xlqy_core::v3_ui::{GachaOutcomeUiView, GachaWheelUiView, V3ActionRequest};
use xlqy_core::world::WorldSnapshot;
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::root::SourcePlane;

use super::catalog::{
    gacha_hint, gacha_rates,
    mythic_passive_rows, passive_for_item, resolve_icon_sprite, wheel_slots, GachaTier, PrizeSlot,
};
use super::looks::{slot_colors, slot_halo, Rgba, SlotLook, GRID_POS};
use super::state::{ease_back_out, GachaPhase, GachaWheelState};

mod altar;
mod header;
mod modals;
mod reveal;
mod wheel;
use altar::{draw_altar, draw_pull_buttons};
use header::{draw_header, draw_pity_bars};
use modals::{draw_history_modal, draw_rates_modal};
use reveal::{draw_single_reveal, draw_ten_pull};
use wheel::draw_wheel_stage;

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
    let center = base_rect.center().into();
    state.sync_server_state(gacha_view, server_ok, now, center);
    state.tick(now, center);

    // Keep repainting smoothly at 60fps while the stage is open (Bagua rotation,
    // spinning wheel, card flips, particles, shockwaves).
    if state.is_animating(now) || !matches!(state.phase, GachaPhase::Idle) {
        ctx.request_repaint();
    } else {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }

    let shake = Vec2::from(state.shake_offset(now)) * wp.scale;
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
            let tag = xlqy_core::i18n::counted_name(&item.item_name, u64::from(item.count));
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
    match state.phase.clone() {
        GachaPhase::SingleReveal {
            started_at,
            outcome,
        } => draw_single_reveal(
            ui, frame, world, gacha_view, state, now, started_at, &outcome,
        ),
        GachaPhase::TenPull {
            outcomes, flipped, ..
        } => draw_ten_pull(
            ui, frame, world, gacha_view, state, now, &outcomes, &flipped,
        ),
        _ if state.rates_modal_open => draw_rates_modal(ui, frame, state),
        _ if state.history_modal_open => draw_history_modal(ui, frame, state),
        _ => {}
    }
}

fn paint_fx_layer(painter: &egui::Painter, clip: Rect, state: &GachaWheelState) {
    let p = painter.with_clip_rect(clip);
    for sw in &state.shockwaves {
        let t = (sw.life / sw.max_life).clamp(0.0, 1.0);
        let alpha = ((1.0 - t) * 195.0) as u8;
        let [r, g, b] = sw.color;
        let col = theme::rgba(r, g, b, alpha);
        p.circle_stroke(Pos2::new(sw.x, sw.y), sw.r, Stroke::new((1.0 - t) * 3.5 + 0.8, col));
    }
    for pt in &state.particles {
        let t = (pt.life / pt.max_life).clamp(0.0, 1.0);
        let alpha = ((1.0 - t * t) * 240.0) as u8;
        let [r, g, b] = pt.color;
        let col = theme::rgba(r, g, b, alpha);
        let r = (pt.size * (1.0 - t * 0.45)).max(1.0);
        p.circle_filled(Pos2::new(pt.x, pt.y), r, col);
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
        sp.paint(ui, rect);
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
