//! Unified Workshop Tab: 「装备强化与加成」
//!
//! Covers:
//! 1. Authentic star enhancement (`强化冲星`) with animated forge cast-bar (`读条`),
//!    sparks, 6-effect completion flash, 200-pt pity readout, auto-charm inventory
//!    counters, and embedded continuous auto-enhance (`自动冲星`).
//! 2. Uncapped single-attribute gem inlay (`宝石镶嵌`) on any equipped or bagged gear.
//! 3. XLQY 3.0 24-hour non-stackable temporary enchant (`24h附魔`), worn, bagged or in 3.0's own bag.
//! 4. Same-series +10lv equipment upgrade (`同系升级`) retaining stars & gems.
//!
//! XLQY 3.0 strictly omits retired `锻造神器` / `洗练` / `神器碎片`.

use bevy_egui::egui::{self, Align2, Color32};
use xlqy_core::activity_hub::ActivityHubEvent;
use xlqy_core::equipment_workshop::enhance_preview_of;
use xlqy_core::v3_ui::{count_item, workshop_rows, WorkshopKind, format_money_zh, format_remaining_duration_zh, V3LiveState};
use xlqy_core::world::WorldSnapshot;
use xlqy_core::UiEvent;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::v3_panels::{glass_pill_button, tier_style, V3HudState, WorkshopTarget};

use super::forge_cast::paint_forge_cast_bar;
use super::{PARENT, WINDOW};

mod enchant;
mod enhance;
mod inlay;
mod upgrade;
use enchant::draw_enchant_subtab;
use enhance::draw_enhance_subtab;
use inlay::draw_inlay_subtab;
use upgrade::draw_upgrade_subtab;

fn badge(target: WorkshopTarget) -> &'static str {
    match target {
        WorkshopTarget::Equip(_) => xlqy_core::tr!("已穿"),
        WorkshopTarget::Bag(_) => xlqy_core::tr!("背包"),
        WorkshopTarget::V3Equip(_) => xlqy_core::tr!("词条"),
    }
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
    let rows: Vec<_> = workshop_rows(world, live)
        .into_iter()
        .filter(|row| row.kind == WorkshopKind::Gear)
        .collect();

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
                badge(row.target),
                8.2,
                if selected { theme::GOLD_BRIGHT } else { theme::IOS_TEAL },
            );
            glass::label(
                ui,
                frame,
                (r_src.0 + 36.0, ry + 2.0, r_src.2 - 74.0, 14.0),
                &xlqy_core::i18n::display_name(&row.name),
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
                state.forge.stop();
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
        0 => draw_enhance_subtab(ui, frame, world, selected, now, state, (rx + 12.0, cy, rw - 24.0, body_h - 48.0)),
        1 => draw_inlay_subtab(ui, frame, world, live, selected, state, (rx + 12.0, cy, rw - 24.0, body_h - 48.0)),
        2 => draw_enchant_subtab(ui, frame, world, live, selected, (rx + 12.0, cy, rw - 24.0, body_h - 48.0)),
        _ => draw_upgrade_subtab(ui, frame, world, live, selected, (rx + 12.0, cy, rw - 24.0, body_h - 48.0)),
    }
}
