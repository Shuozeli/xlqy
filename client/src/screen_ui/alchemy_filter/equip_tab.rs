//! Unified Workshop Tab: 「装备强化与加成」
//!
//! Covers:
//! 1. Authentic star enhancement (`强化冲星`) with animated forge cast-bar (`读条`),
//!    sparks, 6-effect completion flash, 200-pt pity readout, auto-charm inventory
//!    counters, and embedded continuous auto-enhance (`自动冲星`).
//! 2. Uncapped single-attribute gem inlay (`宝石镶嵌`) on any equipped or bagged gear.
//! 3. XLQY 3.0 24-hour non-stackable temporary enchant (`24h附魔`) on V3 equips.
//! 4. Same-series +10lv equipment upgrade (`同系升级`) retaining stars & gems.
//!
//! XLQY 3.0 strictly omits retired `锻造神器` / `洗练` / `神器碎片`.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Stroke, StrokeKind};
use xlqy_core::activity_hub::ActivityHubEvent;
use xlqy_core::v3_ui::{format_money_zh, format_remaining_duration_zh, V3ActionRequest, V3LiveState};
use xlqy_core::world::{ItemInstance, WorldSnapshot};
use xlqy_core::UiEvent;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::v3_panels::{glass_pill_button, tier_style, V3HudState, WorkshopCastState, WorkshopTarget};

use super::{PARENT, WINDOW};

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

pub(super) fn count_bag_item(world: Option<&WorldSnapshot>, live: Option<&V3LiveState>, name: &str) -> u64 {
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

                // If auto-enhance is active, evaluate whether to launch the next cast cycle!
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
        // Glowing molten spark tip + orbiting embers (6-effect forge feedback)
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

struct EquipListItem {
    target: WorkshopTarget,
    badge: &'static str,
    name: String,
    tier: u8,
    star: u8,
}

fn inlay_gems() -> [(usize, &'static str, &'static str, u32); 12] {
    [
        (0, xlqy_core::tr!("生命宝石"), xlqy_core::tr!("生命+100"), 1),
        (1, xlqy_core::tr!("体力宝石"), xlqy_core::tr!("体力+50"), 1),
        (2, xlqy_core::tr!("法力宝石"), xlqy_core::tr!("法力+50"), 1),
        (3, xlqy_core::tr!("力量宝石"), xlqy_core::tr!("力量+3"), 2),
        (4, xlqy_core::tr!("敏捷宝石"), xlqy_core::tr!("敏捷+3"), 2),
        (5, xlqy_core::tr!("体质宝石"), xlqy_core::tr!("体质+3"), 2),
        (6, xlqy_core::tr!("精神宝石"), xlqy_core::tr!("精神+3"), 2),
        (7, xlqy_core::tr!("火防宝石"), xlqy_core::tr!("火防+8"), 3),
        (8, xlqy_core::tr!("电防宝石"), xlqy_core::tr!("电防+8"), 3),
        (9, xlqy_core::tr!("冰防宝石"), xlqy_core::tr!("冰防+8"), 3),
        (16, xlqy_core::tr!("火攻宝石"), xlqy_core::tr!("火攻+8"), 5),
        (17, xlqy_core::tr!("电攻宝石"), xlqy_core::tr!("电攻+8"), 5),
    ]
}

fn temp_enchants() -> [(&'static str, &'static str, &'static str, &'static str); 4] {
    [
        ("breaker", xlqy_core::tr!("破甲附魔(24h)"), xlqy_core::tr!("攻击+12% · 破防+8%"), xlqy_core::tr!("妖骨×30 · 一级矿藏×20")),
        ("fury", xlqy_core::tr!("狂暴附魔(24h)"), xlqy_core::tr!("暴击+8% · 爆伤+18%"), xlqy_core::tr!("妖骨×30 · 二级矿藏×15")),
        ("aegis", xlqy_core::tr!("坚韧附魔(24h)"), xlqy_core::tr!("防御+15% · 生命+12%"), xlqy_core::tr!("灵草×30 · 一级矿藏×20")),
        ("leech", xlqy_core::tr!("嗜血附魔(24h)"), xlqy_core::tr!("吸血+4% · 攻速+6%"), xlqy_core::tr!("妖骨×40 · 三级矿藏×10")),
    ]
}

pub(super) fn draw_equip_tab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: Option<&WorldSnapshot>,
    live: Option<&V3LiveState>,
    now: f64,
    state: &mut V3HudState,
) {
    let (wx, wy, ww, wh) = WINDOW;
    let s = frame.plane.scale;
    let body_y = wy + 82.0;
    let body_h = wh - 116.0;

    // Build unified list of ALL equipment: worn gear + bag gear + V3 equips.
    let mut rows: Vec<EquipListItem> = Vec::new();
    if let Some(w) = world {
        for it in &w.equip {
            // Skip pet (slot 9) and mount (slot 8) — those live in 「宠骑养成」!
            if it.i == 8 || it.i == 9 {
                continue;
            }
            rows.push(EquipListItem {
                target: WorkshopTarget::Equip(it.i as usize),
                badge: xlqy_core::tr!("已穿"),
                name: it.name.clone(),
                tier: it.item_class.clamp(0, 4) as u8,
                star: it.enchant.clamp(0, 16) as u8,
            });
        }
        for it in &w.bag {
            if !it.equippable || it.equip_slot == 8 || it.equip_slot == 9 {
                continue;
            }
            rows.push(EquipListItem {
                target: WorkshopTarget::Bag(it.i as usize),
                badge: xlqy_core::tr!("背包"),
                name: it.name.clone(),
                tier: it.item_class.clamp(0, 4) as u8,
                star: it.enchant.clamp(0, 16) as u8,
            });
        }
    }
    if let Some(l) = live {
        for eq in &l.equips {
            rows.push(EquipListItem {
                target: WorkshopTarget::V3Equip(eq.item_uid),
                badge: xlqy_core::tr!("词条"),
                name: eq.name.clone(),
                tier: eq.tier,
                star: eq.enhance_stars,
            });
        }
    }

    // Ensure valid selection
    let valid_sel = state
        .workshop_selected_equip
        .is_some_and(|sel| rows.iter().any(|r| r.target == sel));
    if !valid_sel {
        state.workshop_selected_equip = rows.first().map(|r| r.target);
    }

    // Left selector column
    let lx = wx + 16.0;
    let lw = 204.0;
    let l_rect = frame.rect(lx, body_y, lw, body_h);
    fx::paint_ios_card(ui.painter(), l_rect, 10.0 * s, false);
    glass::label(
        ui,
        frame,
        (lx + 10.0, body_y + 8.0, lw - 20.0, 15.0),
        xlqy_core::tr!("装备列表（身上 + 背包）"),
        10.0,
        theme::GOLD_TITLE,
    );

    if rows.is_empty() {
        glass::text(
            ui,
            frame,
            (lx + 10.0, body_y + 50.0, lw - 20.0, 60.0),
            (xlqy_core::tr!("身上与背包暂无装备"), 9.6, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
    } else {
        for (idx, row) in rows.iter().take(10).enumerate() {
            let ry = body_y + 28.0 + idx as f32 * 33.0;
            let r_src: SourceRect = (lx + 8.0, ry, lw - 16.0, 29.0);
            let r_rect = frame.rect(r_src.0, r_src.1, r_src.2, r_src.3);
            let selected = state.workshop_selected_equip == Some(row.target);
            let resp = frame.interact(ui, &format!("v3.workshop.equip.row.{idx}"), r_rect);
            let (fill, edge) = if selected {
                (theme::HUD_GLASS_ACTIVE, theme::GOLD_TITLE)
            } else if resp.hovered() {
                (theme::HUD_GLASS_HOVER, theme::GLASS_EDGE)
            } else {
                (theme::WELL_BG, theme::CARD_EDGE)
            };
            fx::paint_glass_surface(ui.painter(), r_rect, 7.0 * s, fill, edge, Color32::TRANSPARENT, 0.9);
            let (tlbl, tcol, _) = tier_style(row.tier);
            glass::label(
                ui,
                frame,
                (r_src.0 + 6.0, ry + 3.0, 30.0, 12.0),
                row.badge,
                8.2,
                if selected { theme::GOLD_BRIGHT } else { theme::IOS_TEAL },
            );
            glass::label(
                ui,
                frame,
                (r_src.0 + 36.0, ry + 2.0, r_src.2 - 74.0, 14.0),
                &row.name,
                9.4,
                tcol,
            );
            let star_txt = format!("[{tlbl}] +{}★", row.star);
            glass::text(
                ui,
                frame,
                (r_src.0 + 36.0, ry + 15.0, r_src.2 - 42.0, 12.0),
                (&star_txt, 8.2, theme::LABEL_2),
                Align2::LEFT_CENTER,
            );
            if resp.clicked() {
                state.workshop_selected_equip = Some(row.target);
                state.workshop_auto_enhance = false;
                if matches!(row.target, WorkshopTarget::V3Equip(_)) {
                    state.workshop_equip_subtab = 2;
                }
            }
        }
    }

    // Right operation pane
    let rx = lx + lw + 10.0;
    let rw = ww - 32.0 - lw - 10.0;
    let r_rect = frame.rect(rx, body_y, rw, body_h);
    fx::paint_ios_card(ui.painter(), r_rect, 10.0 * s, false);

    // Sub-tabs: 强化冲星 / 宝石镶嵌 / 24h附魔 / 同系升级
    let sub_tabs: [(u8, &str, &str); 4] = [
        (0, "v3.workshop.equip.sub.enhance", xlqy_core::tr!("强化冲星")),
        (1, "v3.workshop.equip.sub.inlay", xlqy_core::tr!("宝石镶嵌")),
        (2, "v3.workshop.equip.sub.enchant", xlqy_core::tr!("24h附魔")),
        (3, "v3.workshop.equip.sub.upgrade", xlqy_core::tr!("同系升级")),
    ];
    let stw = (rw - 24.0 - 15.0) / 4.0;
    for (sub_idx, id, lbl) in sub_tabs {
        let sx = rx + 12.0 + f32::from(sub_idx) * (stw + 5.0);
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            id,
            (sx, body_y + 10.0, stw, 22.0),
            lbl,
            state.workshop_equip_subtab == sub_idx,
            true,
        ) {
            state.workshop_equip_subtab = sub_idx;
        }
    }

    let Some(selected) = state.workshop_selected_equip else {
        glass::text(
            ui,
            frame,
            (rx + 12.0, body_y + 80.0, rw - 24.0, 40.0),
            (xlqy_core::tr!("请在左侧选择一件装备开始打造"), 10.0, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
        return;
    };

    let cy = body_y + 40.0;
    match state.workshop_equip_subtab {
        0 => draw_enhance_subtab(ui, frame, world, live, selected, now, state, (rx + 12.0, cy, rw - 24.0, body_h - 48.0)),
        1 => draw_inlay_subtab(ui, frame, world, live, selected, state, (rx + 12.0, cy, rw - 24.0, body_h - 48.0)),
        2 => draw_enchant_subtab(ui, frame, live, selected, (rx + 12.0, cy, rw - 24.0, body_h - 48.0)),
        _ => draw_upgrade_subtab(ui, frame, world, live, selected, (rx + 12.0, cy, rw - 24.0, body_h - 48.0)),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_enhance_subtab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: Option<&WorldSnapshot>,
    live: Option<&V3LiveState>,
    selected: WorkshopTarget,
    now: f64,
    state: &mut V3HudState,
    area: SourceRect,
) {
    let (x, y, w, _h) = area;
    let s = frame.plane.scale;
    let Some((kind, idx)) = selected.wire_slot() else {
        glass::text(
            ui,
            frame,
            (x, y + 36.0, w, 40.0),
            (xlqy_core::tr!("3.0词条装备请切至「24h附魔」页签；身上/背包原版装备可在此读条强化与自动冲星"), 9.5, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
        return;
    };
    let Some(item) = world.and_then(|w| resolve_native_item(w, selected)) else {
        return;
    };
    let cap = star_cap_for_class(item.item_class);
    let cur_star = item.enchant.clamp(0, 16) as u8;
    let (base_pct, gems_req, fail_drop) = star_rule(cur_star);
    let gems_have = count_bag_item(world, live, xlqy_core::tr!("强化宝石"));
    let luck_have = count_bag_item(world, live, xlqy_core::tr!("强化幸运符"));
    let prot_have = count_bag_item(world, live, xlqy_core::tr!("强化保护"));
    let spirit_have = count_bag_item(world, live, xlqy_core::tr!("强化灵符"));
    let eff_pct = (base_pct + if luck_have > 0 { 10 } else { 0 }).min(100);
    let (tlbl, tcol, _) = tier_style(item.item_class.clamp(0, 4) as u8);

    // Header summary card
    fx::paint_ios_card(ui.painter(), frame.rect(x, y, w, 66.0), 8.0 * s, false);
    glass::label(
        ui,
        frame,
        (x + 10.0, y + 7.0, w - 20.0, 16.0),
        &xlqy_core::tr!("[{}] {} · 当前 {}★ / 上限 {}★", tlbl, item.name, cur_star, cap),
        10.8,
        tcol,
    );
    let rate_line = if cap == 0 {
        xlqy_core::tr!("凡器不可强化（法3★ / 宝5★ / 仙7★ / 神16★）").to_string()
    } else if cur_star >= cap {
        xlqy_core::tr!("已达该品阶强化上限 {}★（仙器/神器仅靠打怪与首领掉落）", cap)
    } else {
        let drop_s = if prot_have > 0 || fail_drop == 0 {
            xlqy_core::tr!("不掉星").to_string()
        } else {
            xlqy_core::tr!("失败掉 {}★", fail_drop)
        };
        xlqy_core::tr!("成功率 {}%（基础{}%+幸运） · 风险：{} · 满200保底必成", eff_pct, base_pct, drop_s)
    };
    glass::label(ui, frame, (x + 10.0, y + 27.0, w - 20.0, 14.0), &rate_line, 9.2, theme::LABEL);
    let charm_line = xlqy_core::tr!(
        "背包自动生效：幸运符 {} · 强化保护 {} · 强化灵符 {}",
        luck_have,
        prot_have,
        spirit_have
    );
    glass::label(ui, frame, (x + 10.0, y + 45.0, w - 20.0, 14.0), &charm_line, 8.6, theme::LABEL_2);

    // Cost card
    let cy = y + 74.0;
    fx::paint_ios_card(ui.painter(), frame.rect(x, cy, w, 46.0), 8.0 * s, false);
    let gem_ok = gems_have >= u64::from(gems_req);
    glass::label(
        ui,
        frame,
        (x + 10.0, cy + 7.0, w - 20.0, 15.0),
        &xlqy_core::tr!("本次消耗：强化宝石 {} 颗（背包现有 {} 颗）", gems_req, gems_have),
        9.6,
        if gem_ok { theme::IOS_GREEN } else { theme::IOS_RED },
    );
    glass::label(
        ui,
        frame,
        (x + 10.0, cy + 25.0, w - 20.0, 14.0),
        xlqy_core::tr!("原版强化读条 + 6效锻造闪光；同系升级100%保留星级与宝石"),
        8.5,
        theme::LABEL_2,
    );

    // Live Forge Cast Bar (读条)
    let cast_y = cy + 54.0;
    paint_forge_cast_bar(ui, frame, state, now, (x, cast_y, w, 24.0));

    // Action Card: Single Enhance (0.75s cast bar) + Continuous Auto-Enhance (0.40s/step)
    let act_y = cast_y + 32.0;
    fx::paint_ios_card(ui.painter(), frame.rect(x, act_y, w, 92.0), 8.0 * s, false);
    let casting = state.workshop_cast.is_some();
    let can_enhance = cap > 0 && cur_star < cap && gem_ok && !casting && !state.workshop_auto_enhance;

    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.equip.enhance_once",
        (x + 10.0, act_y + 12.0, 128.0, 28.0),
        xlqy_core::tr!("读条强化一次"),
        can_enhance,
        can_enhance,
    ) {
        state.workshop_cast = Some(WorkshopCastState {
            target: selected,
            target_cmd: format!("workshop:enhance:{kind}:{idx}"),
            label: xlqy_core::tr!("淬炼 {} ({}★→{}★)", item.name, cur_star, cur_star + 1),
            started_at: now,
            duration: 0.75,
            auto_mode: false,
            pre_star: item.enchant,
            sent_at: None,
        });
    }

    // Target star stepper + Auto-Enhance toggle
    let max_t = cap.max(1);
    let target_star = state.workshop_target_star.clamp(1, max_t);
    state.workshop_target_star = target_star;
    glass::label(ui, frame, (x + 148.0, act_y + 18.0, 56.0, 16.0), xlqy_core::tr!("自动冲至"), 9.2, theme::LABEL_2);
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.equip.target_minus",
        (x + 206.0, act_y + 14.0, 24.0, 24.0),
        "-",
        false,
        !state.workshop_auto_enhance && target_star > 1,
    ) {
        state.workshop_target_star = target_star.saturating_sub(1).max(1);
    }
    glass::text(
        ui,
        frame,
        (x + 232.0, act_y + 14.0, 38.0, 24.0),
        (&format!("{target_star}★"), 10.8, theme::IOS_ORANGE),
        Align2::CENTER_CENTER,
    );
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.equip.target_plus",
        (x + 272.0, act_y + 14.0, 24.0, 24.0),
        "+",
        false,
        !state.workshop_auto_enhance && target_star < max_t,
    ) {
        state.workshop_target_star = (target_star + 1).min(max_t);
    }

    if state.workshop_auto_enhance {
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            "v3.workshop.equip.auto_stop",
            (x + w - 88.0, act_y + 12.0, 78.0, 28.0),
            xlqy_core::tr!("停止冲星"),
            true,
            true,
        ) {
            state.workshop_auto_enhance = false;
            state.workshop_cast = None;
        }
    } else {
        let can_auto = cap > 0 && cur_star < target_star && gem_ok && !casting;
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            "v3.workshop.equip.auto_start",
            (x + w - 88.0, act_y + 12.0, 78.0, 28.0),
            xlqy_core::tr!("自动冲星"),
            can_auto,
            can_auto,
        ) {
            state.workshop_auto_enhance = true;
            state.workshop_cast = Some(WorkshopCastState {
                target: selected,
                target_cmd: format!("workshop:enhance:{kind}:{idx}"),
                label: xlqy_core::tr!("自动淬炼 {} ({}★→{}★)", item.name, cur_star, cur_star + 1),
                started_at: now,
                duration: 0.40,
                auto_mode: true,
                pre_star: item.enchant,
                sent_at: None,
            });
        }
    }

    let hint = if let Some((_, ref msg)) = state.workshop_notice {
        msg.clone()
    } else if state.workshop_auto_enhance {
        xlqy_core::tr!("自动冲星运行中：达目标星级、缺宝石或点击停止将立即中止").to_string()
    } else {
        xlqy_core::tr!("提示：无需跑杭州欧冶子，身上与背包装备均可在工坊直接强化").to_string()
    };
    glass::label(ui, frame, (x + 10.0, act_y + 52.0, w - 20.0, 32.0), &hint, 8.8, theme::IOS_GREEN);
}

fn draw_inlay_subtab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: Option<&WorldSnapshot>,
    live: Option<&V3LiveState>,
    selected: WorkshopTarget,
    state: &mut V3HudState,
    area: SourceRect,
) {
    let (x, y, w, _h) = area;
    let s = frame.plane.scale;
    let Some((kind, idx)) = selected.wire_slot() else {
        glass::text(
            ui,
            frame,
            (x, y + 36.0, w, 40.0),
            (xlqy_core::tr!("请选择身上或背包的已鉴定装备进行单属性宝石无限叠加镶嵌"), 9.5, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
        return;
    };
    let Some(item) = world.and_then(|w| resolve_native_item(w, selected)) else {
        return;
    };

    glass::label(
        ui,
        frame,
        (x, y + 2.0, w - 110.0, 16.0),
        &xlqy_core::tr!("{} · 单属性宝石无限叠加（不限孔数）", item.name),
        9.8,
        theme::GOLD_TITLE,
    );
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.inlay.only_owned",
        (x + w - 102.0, y, 102.0, 20.0),
        if state.workshop_inlay_only_owned {
            xlqy_core::tr!("✓ 仅看已有宝石")
        } else {
            xlqy_core::tr!("仅看已有宝石")
        },
        state.workshop_inlay_only_owned,
        true,
    ) {
        state.workshop_inlay_only_owned = !state.workshop_inlay_only_owned;
    }

    let mut row_idx = 0usize;
    for (stat_code, gem_name, effect, base_cost) in inlay_gems() {
        let have = count_bag_item(world, live, gem_name);
        if state.workshop_inlay_only_owned && have == 0 {
            continue;
        }
        if row_idx >= 8 {
            break;
        }
        let stacks = item
            .inlay_stacks
            .iter()
            .find(|st| st.stat as usize == stat_code)
            .map(|st| u32::from(st.count))
            .unwrap_or(0);
        let cost = base_cost.saturating_mul(1u32 << stacks.min(16));
        let ok = have >= u64::from(cost);
        let ry = y + 26.0 + row_idx as f32 * 33.0;
        fx::paint_ios_card(ui.painter(), frame.rect(x, ry, w, 29.0), 6.0 * s, false);
        glass::label(
            ui,
            frame,
            (x + 8.0, ry + 7.0, 130.0, 15.0),
            &xlqy_core::tr!("{} ({}层)", gem_name, stacks),
            9.2,
            theme::LABEL,
        );
        glass::label(
            ui,
            frame,
            (x + 140.0, ry + 7.0, 96.0, 15.0),
            effect,
            8.8,
            theme::IOS_GREEN,
        );
        glass::label(
            ui,
            frame,
            (x + 238.0, ry + 7.0, 88.0, 15.0),
            &xlqy_core::tr!("需{}/有{}", cost, have),
            8.6,
            if ok { theme::IOS_TEAL } else { theme::LABEL_2 },
        );
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            &format!("v3.workshop.inlay.apply.{stat_code}"),
            (x + w - 58.0, ry + 4.0, 52.0, 21.0),
            xlqy_core::tr!("镶嵌"),
            ok,
            ok,
        ) {
            frame.events.push(UiEvent::ActivityHub(
                ActivityHubEvent::OpenAmbassadorPage(format!(
                    "workshop:inlay:{kind}:{idx}:{stat_code}"
                )),
            ));
        }
        row_idx += 1;
    }
    if row_idx == 0 {
        glass::text(
            ui,
            frame,
            (x, y + 60.0, w, 40.0),
            (xlqy_core::tr!("背包暂无对应属性宝石（日常委托、签到、通天塔与回收高阶装备产出）"), 9.2, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
    }
}

fn draw_enchant_subtab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    live: Option<&V3LiveState>,
    selected: WorkshopTarget,
    area: SourceRect,
) {
    let (x, y, w, _h) = area;
    let s = frame.plane.scale;
    let WorkshopTarget::V3Equip(uid) = selected else {
        glass::text(
            ui,
            frame,
            (x, y + 36.0, w, 50.0),
            (xlqy_core::tr!("请在左侧选择带 [词条] 标记的 3.0 掉落装备以施加 24 小时临时附魔（不可叠加，替换生效）"), 9.4, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
        return;
    };
    let Some(eq) = live.and_then(|l| l.equips.iter().find(|e| e.item_uid == uid)) else {
        return;
    };
    let active_txt = eq
        .enchant_label
        .as_deref()
        .map(|l| xlqy_core::tr!("当前附魔：{}（剩余 {}）", l, format_remaining_duration_zh(eq.enchant_remaining_secs)))
        .unwrap_or_else(|| xlqy_core::tr!("当前无临时附魔 · 选择下方配方立即生效 24 小时").to_string());
    glass::label(ui, frame, (x, y + 2.0, w, 16.0), &active_txt, 9.5, theme::IOS_TEAL);

    for (i, (id, title, effect, cost)) in temp_enchants().into_iter().enumerate() {
        let ry = y + 26.0 + i as f32 * 56.0;
        fx::paint_ios_card(ui.painter(), frame.rect(x, ry, w, 50.0), 8.0 * s, false);
        glass::label(ui, frame, (x + 10.0, ry + 7.0, w - 100.0, 15.0), title, 10.0, theme::GOLD_TITLE);
        glass::label(ui, frame, (x + 10.0, ry + 25.0, w - 100.0, 14.0), &xlqy_core::tr!("{}  ·  消耗：{}", effect, cost), 8.8, theme::LABEL_2);
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            &format!("v3.workshop.enchant.apply.{id}"),
            (x + w - 82.0, ry + 13.0, 72.0, 24.0),
            xlqy_core::tr!("施加附魔"),
            true,
            true,
        ) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::TempEnchant24h {
                item_uid: uid,
                enchant_id: (*id).into(),
            }));
        }
    }
}

fn draw_upgrade_subtab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: Option<&WorldSnapshot>,
    live: Option<&V3LiveState>,
    selected: WorkshopTarget,
    area: SourceRect,
) {
    let (x, y, w, _h) = area;
    let s = frame.plane.scale;
    let Some((kind, idx)) = selected.wire_slot() else {
        glass::text(
            ui,
            frame,
            (x, y + 36.0, w, 40.0),
            (xlqy_core::tr!("请在左侧选择原版身上/背包装备进行同系列 +10 级升级"), 9.4, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
        return;
    };
    let Some(item) = world.and_then(|w| resolve_native_item(w, selected)) else {
        return;
    };
    let flawless = count_bag_item(world, live, xlqy_core::tr!("无瑕升级宝石"));
    let perfect = count_bag_item(world, live, xlqy_core::tr!("完美升级宝石"));

    fx::paint_ios_card(ui.painter(), frame.rect(x, y, w, 128.0), 8.0 * s, false);
    glass::label(
        ui,
        frame,
        (x + 12.0, y + 10.0, w - 24.0, 16.0),
        &xlqy_core::tr!("同系列升级：{} (+{}★)", item.name, item.enchant),
        10.5,
        theme::GOLD_TITLE,
    );
    glass::label(
        ui,
        frame,
        (x + 12.0, y + 32.0, w - 24.0, 15.0),
        xlqy_core::tr!("• 仙器消耗无瑕升级宝石、神器消耗完美升级宝石，+10级至最高90级"),
        9.0,
        theme::LABEL,
    );
    glass::label(
        ui,
        frame,
        (x + 12.0, y + 50.0, w - 24.0, 15.0),
        xlqy_core::tr!("• 100% 保留当前强化星级与全部宝石镶嵌；已移除神器碎片锻造"),
        9.0,
        theme::IOS_GREEN,
    );
    glass::label(
        ui,
        frame,
        (x + 12.0, y + 70.0, w - 24.0, 15.0),
        &xlqy_core::tr!(
            "背包库存：无瑕升级宝石 {} · 完美升级宝石 {} · 钱 {}",
            flawless,
            perfect,
            format_money_zh(world.map(|w| w.char.gold.max(0) as u64).unwrap_or(0))
        ),
        8.8,
        theme::LABEL_2,
    );
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.equip.upgrade_confirm",
        (x + 12.0, y + 92.0, 136.0, 26.0),
        xlqy_core::tr!("执行同系列升级"),
        true,
        true,
    ) {
        frame.events.push(UiEvent::ActivityHub(
            ActivityHubEvent::OpenAmbassadorPage(format!("workshop:upgrade:{kind}:{idx}")),
        ));
    }
}
