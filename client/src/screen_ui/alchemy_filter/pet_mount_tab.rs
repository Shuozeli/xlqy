//! Unified Workshop Tab: 「宠骑养成」
//!
//! Explicitly lets players choose ANY pet or mount — whether EQUIPPED (`[出战]`/`[骑乘]`)
//! OR IN THE BAG (`[背包]`) — and perform all authentic progressions directly:
//! - Pets: Star Enhance (读条 + 自动冲星),
//!   Revive (复活), Aptitude (兽魂石 0→10, +35% all stats), Spring (灵泉回血).
//! - Mounts: Mount Tier (坐骑灵羽 0→10, 满阶光效), Mount Evolution (60→90级进阶).

use bevy_egui::egui::{self, Align2, Color32};
use xlqy_core::activity_hub::ActivityHubEvent;
use xlqy_core::equipment_workshop::enhance_preview_of;
use xlqy_core::v3_ui::{
    count_item, workshop_rows, V3LiveState, WorkshopKind, WorkshopRow, APTITUDE_COSTS, APTITUDE_PCTS,
    MOUNT_TIER_COSTS,
};
use xlqy_core::world::{ItemInstance, WorldSnapshot};
use xlqy_core::UiEvent;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::v3_panels::{
    glass_pill_button, tier_style, V3HudState, WorkshopTarget,
};

use super::forge_cast::paint_forge_cast_bar;
use super::{PARENT, WINDOW};

mod mount_stage;
mod pet_stage;
use mount_stage::draw_mount_stage;
use pet_stage::draw_pet_stage;

fn location_tag(row: &WorkshopRow) -> &'static str {
    match (row.target, row.kind) {
        (WorkshopTarget::Equip(_), WorkshopKind::Pet) => xlqy_core::tr!("出战"),
        (WorkshopTarget::Equip(_), _) => xlqy_core::tr!("骑乘"),
        _ => xlqy_core::tr!("背包"),
    }
}

fn sub_label(row: &WorkshopRow) -> String {
    if row.kind == WorkshopKind::Pet {
        xlqy_core::tr!("+{}★ · 资{}级", row.star, row.aptitude)
    } else {
        xlqy_core::tr!("{}阶坐骑", row.mount_tier)
    }
}

pub(super) fn draw_pet_mount_tab(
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

    let filtered: Vec<_> = workshop_rows(world, live)
        .into_iter()
        .filter(|row| match state.workshop_pet_filter {
            1 => row.kind == WorkshopKind::Pet,
            2 => row.kind == WorkshopKind::Mount,
            _ => row.kind != WorkshopKind::Gear,
        })
        .collect();

    let valid_sel = state
        .workshop_selected_pet_mount
        .is_some_and(|sel| filtered.iter().any(|e| e.target == sel));
    if !valid_sel {
        state.workshop_selected_pet_mount = filtered.first().map(|e| e.target);
    }

    // Left selector column (Equipped + Bag Pets & Mounts)
    let lx = wx + 16.0;
    let lw = 204.0;
    let l_rect = frame.rect(lx, body_y, lw, body_h);
    fx::paint_ios_card(ui.painter(), l_rect, 10.0 * s, false);
    glass::label(
        ui,
        frame,
        (lx + 10.0, body_y + 7.0, lw - 20.0, 14.0),
        xlqy_core::tr!("宠骑列表（支持任选背包）"),
        9.8,
        theme::GOLD_TITLE,
    );

    // Filter pills: 全部 / 宠物 / 坐骑
    let f_tabs: [(u8, &str, &str); 3] = [
        (0, "v3.workshop.pet.filter.all", xlqy_core::tr!("全部")),
        (1, "v3.workshop.pet.filter.pet", xlqy_core::tr!("宠物")),
        (2, "v3.workshop.pet.filter.mount", xlqy_core::tr!("坐骑")),
    ];
    let fw = (lw - 16.0 - 8.0) / 3.0;
    for (fi, fid, flbl) in f_tabs {
        let fx_x = lx + 8.0 + f32::from(fi) * (fw + 4.0);
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            fid,
            (fx_x, body_y + 25.0, fw, 19.0),
            flbl,
            state.workshop_pet_filter == fi,
            true,
        ) {
            state.workshop_pet_filter = fi;
        }
    }

    if filtered.is_empty() {
        glass::text(
            ui,
            frame,
            (lx + 10.0, body_y + 72.0, lw - 20.0, 60.0),
            (xlqy_core::tr!("身上与背包暂无宠物或坐骑"), 9.4, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
    } else {
        for (idx, entry) in filtered.iter().take(9).enumerate() {
            let ry = body_y + 50.0 + idx as f32 * 34.0;
            let r_src: SourceRect = (lx + 8.0, ry, lw - 16.0, 30.0);
            let r_rect = frame.rect(r_src.0, r_src.1, r_src.2, r_src.3);
            let selected = state.workshop_selected_pet_mount == Some(entry.target);
            let resp = frame.interact(ui, &format!("v3.workshop.pet.row.{idx}"), r_rect);
            let (fill, edge) = if selected {
                (theme::HUD_GLASS_ACTIVE, theme::GOLD_TITLE)
            } else if resp.hovered() {
                (theme::HUD_GLASS_HOVER, theme::GLASS_EDGE)
            } else {
                (theme::WELL_BG, theme::CARD_EDGE)
            };
            fx::paint_glass_surface(ui.painter(), r_rect, 7.0 * s, fill, edge, Color32::TRANSPARENT, 0.9);
            let (_, tcol, _) = tier_style(entry.tier);
            let badge_col = if matches!(entry.target, WorkshopTarget::Bag(_)) {
                theme::IOS_BLUE
            } else {
                theme::IOS_GREEN
            };
            glass::label(ui, frame, (r_src.0 + 6.0, ry + 3.0, 30.0, 12.0), location_tag(entry), 8.2, badge_col);
            glass::label(ui, frame, (r_src.0 + 36.0, ry + 2.0, r_src.2 - 42.0, 14.0), &xlqy_core::i18n::display_name(&entry.name), 9.4, tcol);
            glass::label(ui, frame, (r_src.0 + 36.0, ry + 16.0, r_src.2 - 42.0, 12.0), &sub_label(entry), 8.2, theme::LABEL_2);
            if resp.clicked() {
                state.workshop_selected_pet_mount = Some(entry.target);
                state.forge.stop();
            }
        }
    }

    // Right progression stage
    let rx = lx + lw + 10.0;
    let rw = ww - 32.0 - lw - 10.0;
    let r_rect = frame.rect(rx, body_y, rw, body_h);
    fx::paint_ios_card(ui.painter(), r_rect, 10.0 * s, false);

    let Some(sel_target) = state.workshop_selected_pet_mount else {
        glass::text(
            ui,
            frame,
            (rx + 12.0, body_y + 80.0, rw - 24.0, 44.0),
            (xlqy_core::tr!("请在左侧选择任意宠物或坐骑（出战、骑乘或背包中的均可直接培养）"), 9.6, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
        return;
    };
    let Some(w) = world else {
        return;
    };
    let Some(item) = sel_target.item(w) else {
        return;
    };
    let Some((slot_kind, slot_idx)) = sel_target.wire_slot() else {
        return;
    };

    let area: SourceRect = (rx + 12.0, body_y + 10.0, rw - 24.0, body_h - 20.0);
    if filtered.iter().any(|row| row.target == sel_target && row.kind == WorkshopKind::Pet) {
        draw_pet_stage(ui, frame, w, live, item, sel_target, slot_kind, slot_idx, now, state, area);
    } else {
        draw_mount_stage(ui, frame, w, live, item, slot_kind, slot_idx, area);
    }
}
