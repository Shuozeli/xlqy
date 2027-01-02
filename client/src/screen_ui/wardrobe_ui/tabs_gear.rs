//! Sub-tabs 0 (`时装武器`) and 1 (`光环染色`) for 「外观衣橱」 — try-on preview mode.

use bevy_egui::egui;
use xlqy_core::v3_ui::{
    aura_tint_label, aura_tint_rgb_u8, cloth_tier_label, effect_class_label, format_money_zh,
    weapon_tier_label, WardrobePreviewDraft, WardrobeUiState, COSMETIC_HIDE,
    STANDARD_AURA_TINT_IDS,
};

use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass;

use super::{draw_option_tile, WINDOW};

fn tile_sub(equipped: bool, previewed: bool, is_free: bool, fee: &str) -> String {
    if previewed && !equipped {
        xlqy_core::tr!("预览中").to_owned()
    } else if equipped {
        xlqy_core::tr!("当前穿戴").to_owned()
    } else if is_free {
        xlqy_core::tr!("免费恢复").to_owned()
    } else {
        xlqy_core::tr!("{}钱", fee)
    }
}

pub(super) fn draw_gear_tab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    draft: &mut WardrobePreviewDraft,
    wardrobe: &WardrobeUiState,
) {
    let rx = WINDOW.0 + 236.0;
    let mut y = WINDOW.1 + 84.0;
    let cloth_fee = format_money_zh(wardrobe.cloth_price);
    let weapon_fee = format_money_zh(wardrobe.weapon_price);

    let cloth_hdr = xlqy_core::tr!("衣服外观（点击试穿 · 确认应用 {} 钱 · 恢复免费）", cloth_fee);
    glass::label(ui, frame, (rx, y, 400.0, 15.0), &cloth_hdr, 9.4, theme::GOLD_TITLE);
    y += 18.0;

    for idx in 0u8..=11u8 {
        let col = (idx % 4) as f32;
        let row = (idx / 4) as f32;
        let src = (rx + col * 101.0, y + row * 34.0, 96.0, 30.0);
        let equipped = wardrobe.cloth_override == idx;
        let previewed = draft.cloth_override == idx;
        let title = cloth_tier_label(idx);
        let sub = tile_sub(equipped, previewed, idx == 0, &cloth_fee);
        let (clicked, _) = draw_option_tile(
            ui,
            frame,
            &format!("v3.wardrobe.cloth.{idx}"),
            src,
            &title,
            &sub,
            equipped,
            previewed,
            None,
        );
        if clicked {
            draft.cloth_override = idx;
        }
    }

    y += 3.0 * 34.0 + 12.0;
    let weapon_hdr = xlqy_core::tr!("武器外观（点击试穿 · 确认应用 {} 钱 · 支持隐藏）", weapon_fee);
    glass::label(ui, frame, (rx, y, 400.0, 15.0), &weapon_hdr, 9.4, theme::GOLD_TITLE);
    y += 18.0;

    let mut weapon_opts: Vec<u8> = vec![0, COSMETIC_HIDE];
    weapon_opts.extend(1u8..=11u8);
    for (idx, val) in weapon_opts.into_iter().enumerate() {
        let col = (idx % 4) as f32;
        let row = (idx / 4) as f32;
        let src = (rx + col * 101.0, y + row * 34.0, 96.0, 30.0);
        let equipped = wardrobe.weapon_override == val;
        let previewed = draft.weapon_override == val;
        let title = weapon_tier_label(val);
        let sub = tile_sub(equipped, previewed, val == 0, &weapon_fee);
        let (clicked, _) = draw_option_tile(
            ui,
            frame,
            &format!("v3.wardrobe.weapon.{val}"),
            src,
            &title,
            &sub,
            equipped,
            previewed,
            None,
        );
        if clicked {
            draft.weapon_override = val;
        }
    }
}

pub(super) fn draw_aura_tab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    draft: &mut WardrobePreviewDraft,
    wardrobe: &WardrobeUiState,
) {
    let rx = WINDOW.0 + 236.0;
    let mut y = WINDOW.1 + 84.0;
    let aura_fee = format_money_zh(wardrobe.cloth_aura_price);
    let glow_fee = format_money_zh(wardrobe.weapon_glow_price);
    let tint_fee = format_money_zh(wardrobe.aura_tint_price);

    let aura_hdr = xlqy_core::tr!("衣服光环特效（点击预览 · 确认应用 {} 钱）", aura_fee);
    glass::label(ui, frame, (rx, y, 400.0, 15.0), &aura_hdr, 9.4, theme::GOLD_TITLE);
    y += 18.0;

    let class_opts: [(u8, &str); 6] = [
        (0, "0"),
        (1, "1"),
        (2, "2"),
        (3, "3"),
        (4, "4"),
        (COSMETIC_HIDE, "hide"),
    ];
    for (idx, (val, key_suffix)) in class_opts.into_iter().enumerate() {
        let col = (idx % 3) as f32;
        let row = (idx / 3) as f32;
        let src = (rx + col * 134.0, y + row * 34.0, 128.0, 30.0);
        let equipped = wardrobe.cloth_class_override == val;
        let previewed = draft.cloth_class_override == val;
        let sub = tile_sub(equipped, previewed, val == 0, &aura_fee);
        let (clicked, _) = draw_option_tile(
            ui,
            frame,
            &format!("v3.wardrobe.cloth_aura.{key_suffix}"),
            src,
            effect_class_label(val),
            &sub,
            equipped,
            previewed,
            None,
        );
        if clicked {
            draft.selected_exclusive_id = None;
            draft.cloth_class_override = val;
        }
    }

    y += 2.0 * 34.0 + 10.0;
    let glow_hdr = xlqy_core::tr!("武器流光特效（点击预览 · 确认应用 {} 钱）", glow_fee);
    glass::label(ui, frame, (rx, y, 400.0, 15.0), &glow_hdr, 9.4, theme::GOLD_TITLE);
    y += 18.0;

    for (idx, (val, key_suffix)) in class_opts.into_iter().enumerate() {
        let col = (idx % 3) as f32;
        let row = (idx / 3) as f32;
        let src = (rx + col * 134.0, y + row * 34.0, 128.0, 30.0);
        let equipped = wardrobe.weapon_class_override == val;
        let previewed = draft.weapon_class_override == val;
        let sub = tile_sub(equipped, previewed, val == 0, &glow_fee);
        let (clicked, _) = draw_option_tile(
            ui,
            frame,
            &format!("v3.wardrobe.weapon_glow.{key_suffix}"),
            src,
            effect_class_label(val),
            &sub,
            equipped,
            previewed,
            None,
        );
        if clicked {
            draft.weapon_class_override = val;
        }
    }

    y += 2.0 * 34.0 + 10.0;
    let tint_hdr = xlqy_core::tr!("光环染色色板（点击预览 · {} 钱/次 · 10款标准色板）", tint_fee);
    glass::label(ui, frame, (rx, y, 400.0, 15.0), &tint_hdr, 9.4, theme::GOLD_TITLE);
    y += 18.0;

    let mut tints = vec![0u8];
    tints.extend_from_slice(&STANDARD_AURA_TINT_IDS);
    for (idx, tint_id) in tints.into_iter().enumerate() {
        let col = (idx % 4) as f32;
        let row = (idx / 4) as f32;
        let src = (rx + col * 101.0, y + row * 34.0, 96.0, 30.0);
        let equipped = wardrobe.aura_tint == tint_id;
        let previewed = draft.aura_tint == tint_id;
        let sub = tile_sub(equipped, previewed, tint_id == 0, &tint_fee);
        let (clicked, _) = draw_option_tile(
            ui,
            frame,
            &format!("v3.wardrobe.tint.{tint_id}"),
            src,
            aura_tint_label(tint_id),
            &sub,
            equipped,
            previewed,
            Some(aura_tint_rgb_u8(tint_id)),
        );
        if clicked {
            draft.selected_exclusive_id = None;
            draft.aura_tint = tint_id;
        }
    }
}
