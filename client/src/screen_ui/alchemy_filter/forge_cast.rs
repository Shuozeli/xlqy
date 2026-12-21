//! Shared Workshop Forge Cast-Bar (`读条`) State Machine & Molten-Sparks Painter.
//!
//! Used by both `equip_tab` (equipment star enhancement) and `pet_mount_tab`
//! (equipped & bagged pet star enhancement) so the authentic 0.75s cast-bar,
//! 6-effect sparks/flash, and continuous auto-enhance (`自动冲星`) stay in sync.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Stroke, StrokeKind};
use xlqy_core::activity_hub::ActivityHubEvent;
use xlqy_core::v3_ui::{V3ActionRequest, V3LiveState};
use xlqy_core::world::{ItemInstance, WorldSnapshot};
use xlqy_core::UiEvent;

use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::v3_panels::{V3HudState, WorkshopCastState, WorkshopTarget};

/// Star cap by source item class (0=凡器, 1=法器, 2=宝器, 3=仙器, 4=神器).
pub(super) fn star_cap_for_class(item_class: i64) -> u8 {
    match item_class {
        1 => 3,
        2 => 5,
        3 => 7,
        4 => 16,
        _ => 0,
    }
}

/// Base success rate & gem cost matching `data/items/crafting.json`.
pub(super) fn star_rule(star: u8) -> (u8, u16, u8) {
    // (base_success_pct, gems_required, fail_drop)
    match star {
        0 => (90, 1, 0),
        1 => (85, 2, 0),
        2 => (80, 3, 0),
        3 => (75, 4, 1),
        4 => (70, 5, 1),
        5 => (65, 6, 1),
        6 => (60, 7, 2),
        7 => (50, 8, 2),
        8 => (40, 9, 2),
        9 => (30, 10, 3),
        10 => (20, 15, 3),
        11 => (15, 20, 3),
        12 => (10, 25, 4),
        13 => (10, 30, 4),
        14 => (10, 35, 4),
        _ => (5, 40, 4),
    }
}

pub(super) fn count_bag_item(
    world: Option<&WorldSnapshot>,
    live: Option<&V3LiveState>,
    name: &str,
) -> u64 {
    let native: u64 = world
        .map(|w| {
            w.bag
                .iter()
                .filter(|it| it.name == name)
                .map(|it| it.qty.max(0) as u64)
                .sum()
        })
        .unwrap_or(0);
    let v3: u64 = live
        .map(|l| {
            l.items
                .iter()
                .filter(|it| it.name == name)
                .map(|it| it.quantity)
                .sum()
        })
        .unwrap_or(0);
    native + v3
}

pub(super) fn resolve_native_item<'a>(
    world: &'a WorldSnapshot,
    target: WorkshopTarget,
) -> Option<&'a ItemInstance> {
    match target {
        WorkshopTarget::Equip(idx) => world.equip.iter().find(|it| it.i == idx as i64),
        WorkshopTarget::Bag(idx) => world.bag.iter().find(|it| it.i == idx as i64),
        WorkshopTarget::V3Equip(_) => None,
    }
}

/// Tick the active forge cast-bar (`读条`) & continuous auto-enhance state machine.
pub(super) fn tick_forge_cast(
    ctx: &egui::Context,
    world: Option<&WorldSnapshot>,
    live: Option<&V3LiveState>,
    state: &mut V3HudState,
    now: f64,
    events: &mut Vec<UiEvent>,
) {
    if let Some(cast) = state.workshop_cast.as_mut() {
        ctx.request_repaint();
        let elapsed = (now - cast.started_at).max(0.0);
        if cast.sent_at.is_none() {
            if elapsed >= cast.duration {
                cast.sent_at = Some(now);
                let cmd = cast.target_cmd.clone();
                events.push(UiEvent::ActivityHub(ActivityHubEvent::OpenAmbassadorPage(cmd)));
                events.push(UiEvent::V3Action(V3ActionRequest::Status));
            }
        } else {
            let sent_age = now - cast.sent_at.unwrap_or(now);
            let cur_star = world
                .and_then(|w| resolve_native_item(w, cast.target))
                .map(|it| it.enchant)
                .unwrap_or(cast.pre_star);
            let reply_arrived = cur_star != cast.pre_star || sent_age >= 0.45;
            if reply_arrived {
                let target = cast.target;
                let auto_mode = cast.auto_mode;
                let succeeded = cur_star > cast.pre_star;
                state.workshop_flash = Some((now, succeeded));
                state.workshop_cast = None;

                if auto_mode && state.workshop_auto_enhance {
                    if let Some(w) = world {
                        if let Some(it) = resolve_native_item(w, target) {
                            let cap = star_cap_for_class(it.item_class);
                            let target_star = state.workshop_target_star.clamp(1, cap.max(1));
                            let cur = it.enchant.clamp(0, 16) as u8;
                            let (_, gems_req, _) = star_rule(cur);
                            let gems_have = count_bag_item(Some(w), live, xlqy_core::tr!("强化宝石"));
                            if cur >= target_star || cur >= cap {
                                state.workshop_auto_enhance = false;
                                state.workshop_notice = Some((
                                    true,
                                    xlqy_core::tr!("自动冲星完成！「{}」已达到 {}★", it.name, cur),
                                ));
                            } else if gems_have < u64::from(gems_req) {
                                state.workshop_auto_enhance = false;
                                state.workshop_notice = Some((
                                    false,
                                    xlqy_core::tr!("自动冲星已停止：强化宝石不足（需 {} 颗）", gems_req),
                                ));
                            } else if let Some((kind, idx)) = target.wire_slot() {
                                state.workshop_cast = Some(WorkshopCastState {
                                    target,
                                    target_cmd: format!("workshop:enhance:{kind}:{idx}"),
                                    label: xlqy_core::tr!("自动淬炼 {} ({}★→{}★)", it.name, cur, cur + 1),
                                    started_at: now,
                                    duration: 0.40,
                                    auto_mode: true,
                                    pre_star: it.enchant,
                                    sent_at: None,
                                });
                            }
                        } else {
                            state.workshop_auto_enhance = false;
                        }
                    } else {
                        state.workshop_auto_enhance = false;
                    }
                }
            }
        }
    }
}

/// Paint the live animated Forge Cast Bar (`读条`) + molten sparks + completion flash.
pub(super) fn paint_forge_cast_bar(
    ui: &mut egui::Ui,
    frame: &ScreenFrame<'_>,
    state: &V3HudState,
    now: f64,
    src: SourceRect,
) {
    let s = frame.plane.scale;
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    if let Some(cast) = state.workshop_cast.as_ref() {
        let ratio = ((now - cast.started_at) / cast.duration.max(0.05)).clamp(0.0, 1.0) as f32;
        ui.painter().rect_filled(rect, CornerRadius::same((6.0 * s) as u8), theme::WELL_BG);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same((6.0 * s) as u8),
            Stroke::new(1.0, theme::IOS_ORANGE),
            StrokeKind::Inside,
        );
        let fill_w = (rect.width() * ratio).max(4.0 * s);
        let fill_rect = egui::Rect::from_min_size(rect.min, egui::vec2(fill_w, rect.height()));
        ui.painter().rect_filled(
            fill_rect,
            CornerRadius::same((6.0 * s) as u8),
            Color32::from_rgba_premultiplied(238, 168, 44, 210),
        );
        let tip = Pos2::new(fill_rect.right(), rect.center().y);
        for i in 0..6 {
            let phase = now as f32 * 9.0 + i as f32 * 1.05;
            let dx = phase.cos() * (3.0 + (i % 3) as f32 * 2.5) * s;
            let dy = phase.sin() * 4.5 * s;
            let col = if i % 2 == 0 { theme::GOLD_BRIGHT } else { theme::IOS_ORANGE };
            ui.painter().circle_filled(Pos2::new(tip.x + dx, tip.y + dy), 1.8 * s, col);
        }
        ui.painter().circle_filled(tip, 3.6 * s, Color32::from_rgb(255, 246, 198));
        let pct = (ratio * 100.0).round() as u32;
        let lbl = if cast.sent_at.is_some() {
            xlqy_core::tr!("{} · 校验星级...", cast.label)
        } else {
            xlqy_core::tr!("{} · {}%", cast.label, pct)
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            &lbl,
            glass::font(frame, 9.0),
            Color32::WHITE,
        );
    } else if let Some((flash_at, ok)) = state.workshop_flash {
        let age = (now - flash_at) as f32;
        if age < 0.75 {
            ui.ctx().request_repaint();
            let alpha = ((1.0 - age / 0.75) * 180.0) as u8;
            let col = if ok {
                Color32::from_rgba_unmultiplied(84, 224, 134, alpha)
            } else {
                Color32::from_rgba_unmultiplied(245, 136, 72, alpha)
            };
            ui.painter().rect_filled(rect, CornerRadius::same((6.0 * s) as u8), col);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                if ok {
                    xlqy_core::tr!("★ 淬炼成功！星级已提升 ★")
                } else {
                    xlqy_core::tr!("淬炼结束 · 已更新保底与状态")
                },
                glass::font(frame, 9.2),
                Color32::WHITE,
            );
        }
    }
}
