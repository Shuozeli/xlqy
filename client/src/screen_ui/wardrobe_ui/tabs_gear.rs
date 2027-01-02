//! Sub-tabs 0 (`时装武器`) and 1 (`光环染色`) for 「外观衣橱」.

use bevy_egui::egui;
use xlqy_core::v3_ui::{
    aura_tint_label, aura_tint_rgb_u8, cloth_tier_label, effect_class_label, format_money_zh,
    weapon_tier_label, V3ActionRequest, WardrobeUiState, COSMETIC_HIDE, STANDARD_AURA_TINT_IDS,
};
use xlqy_core::UiEvent;

use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass;

use super::{draw_option_tile, WINDOW};

pub(super) fn draw_gear_tab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    wardrobe: &WardrobeUiState,
    gold: u64,
) {
    let rx = WINDOW.0 + 236.0;
    let mut y = WINDOW.1 + 84.0;
    let cloth_fee = format_money_zh(wardrobe.cloth_price);
    let weapon_fee = format_money_zh(wardrobe.weapon_price);

    let cloth_hdr = xlqy_core::tr!("衣服外观（每次幻化 {} 钱 · 恢复默认免费）", cloth_fee);
    glass::label(ui, frame, (rx, y, 400.0, 15.0), &cloth_hdr, 9.6, theme::GOLD_TITLE);
    y += 18.0;

    // 12 tiles in 4x3 grid: Default (0) + Cloth 1..=11
    for idx in 0u8..=11u8 {
        let col = (idx % 4) as f32;
        let row = (idx / 4) as f32;
        let src = (rx + col * 101.0, y + row * 34.0, 96.0, 30.0);
        let active = wardrobe.cloth_override == idx;
        let title = cloth_tier_label(idx);
        let sub = if active {
            xlqy_core::tr!("当前使用").to_owned()
        } else if idx == 0 {
            xlqy_core::tr!("免费恢复").to_owned()
        } else {
            xlqy_core::tr!("{}钱", cloth_fee)
        };
        let can_pay = idx == 0 || active || gold >= wardrobe.cloth_price;
        if draw_option_tile(
            ui,
            frame,
            &format!("v3.wardrobe.cloth.{idx}"),
            src,
            &title,
            &sub,
            active,
            None,
            can_pay,
        ) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::ApplyCosmetic(format!(
                "cloth:{idx}"
            ))));
        }
    }

    y += 3.0 * 34.0 + 12.0;
    let weapon_hdr = xlqy_core::tr!("武器外观（每次幻化 {} 钱 · 支持隐藏武器）", weapon_fee);
    glass::label(ui, frame, (rx, y, 400.0, 15.0), &weapon_hdr, 9.6, theme::GOLD_TITLE);
    y += 18.0;

    // 13 items: Default (0), Hide (255), Weapon 1..=11 (in 4 columns x 4 rows)
    let mut weapon_opts: Vec<(u8, String)> = vec![
        (0, "weapon:0".into()),
        (COSMETIC_HIDE, "weapon:hide".into()),
    ];
    for id in 1u8..=11u8 {
        weapon_opts.push((id, format!("weapon:{id}")));
    }
    for (idx, (val, key)) in weapon_opts.into_iter().enumerate() {
        let col = (idx % 4) as f32;
        let row = (idx / 4) as f32;
        let src = (rx + col * 101.0, y + row * 34.0, 96.0, 30.0);
        let active = wardrobe.weapon_override == val;
        let title = weapon_tier_label(val);
        let sub = if active {
            xlqy_core::tr!("当前使用").to_owned()
        } else if val == 0 {
            xlqy_core::tr!("免费恢复").to_owned()
        } else {
            xlqy_core::tr!("{}钱", weapon_fee)
        };
        let can_pay = val == 0 || active || gold >= wardrobe.weapon_price;
        if draw_option_tile(
            ui,
            frame,
            &format!("v3.wardrobe.weapon.{val}"),
            src,
            &title,
            &sub,
            active,
            None,
            can_pay,
        ) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::ApplyCosmetic(key)));
        }
    }
}

pub(super) fn draw_aura_tab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    wardrobe: &WardrobeUiState,
    gold: u64,
) {
    let rx = WINDOW.0 + 236.0;
    let mut y = WINDOW.1 + 84.0;
    let aura_fee = format_money_zh(wardrobe.cloth_aura_price);
    let glow_fee = format_money_zh(wardrobe.weapon_glow_price);
    let tint_fee = format_money_zh(wardrobe.aura_tint_price);

    let aura_hdr = xlqy_core::tr!("衣服光环特效（{} 钱/次 · 恢复默认免费）", aura_fee);
    glass::label(ui, frame, (rx, y, 400.0, 15.0), &aura_hdr, 9.6, theme::GOLD_TITLE);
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
        let active = wardrobe.cloth_class_override == val;
        let sub = if active {
            xlqy_core::tr!("当前使用").to_owned()
        } else if val == 0 {
            xlqy_core::tr!("免费恢复").to_owned()
        } else {
            xlqy_core::tr!("{}钱", aura_fee)
        };
        let can_pay = val == 0 || active || gold >= wardrobe.cloth_aura_price;
        if draw_option_tile(
            ui,
            frame,
            &format!("v3.wardrobe.cloth_aura.{key_suffix}"),
            src,
            effect_class_label(val),
            &sub,
            active,
            None,
            can_pay,
        ) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::ApplyCosmetic(format!(
                "cloth_aura:{key_suffix}"
            ))));
        }
    }

    y += 2.0 * 34.0 + 10.0;
    let glow_hdr = xlqy_core::tr!("武器流光特效（{} 钱/次 · 恢复默认免费）", glow_fee);
    glass::label(ui, frame, (rx, y, 400.0, 15.0), &glow_hdr, 9.6, theme::GOLD_TITLE);
    y += 18.0;

    for (idx, (val, key_suffix)) in class_opts.into_iter().enumerate() {
        let col = (idx % 3) as f32;
        let row = (idx / 3) as f32;
        let src = (rx + col * 134.0, y + row * 34.0, 128.0, 30.0);
        let active = wardrobe.weapon_class_override == val;
        let sub = if active {
            xlqy_core::tr!("当前使用").to_owned()
        } else if val == 0 {
            xlqy_core::tr!("免费恢复").to_owned()
        } else {
            xlqy_core::tr!("{}钱", glow_fee)
        };
        let can_pay = val == 0 || active || gold >= wardrobe.weapon_glow_price;
        if draw_option_tile(
            ui,
            frame,
            &format!("v3.wardrobe.weapon_glow.{key_suffix}"),
            src,
            effect_class_label(val),
            &sub,
            active,
            None,
            can_pay,
        ) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::ApplyCosmetic(format!(
                "weapon_glow:{key_suffix}"
            ))));
        }
    }

    y += 2.0 * 34.0 + 10.0;
    let tint_hdr = xlqy_core::tr!("光环染色色板（{} 钱/次 · 10款标准色板）", tint_fee);
    glass::label(ui, frame, (rx, y, 400.0, 15.0), &tint_hdr, 9.6, theme::GOLD_TITLE);
    y += 18.0;

    let mut tints = vec![0u8];
    tints.extend_from_slice(&STANDARD_AURA_TINT_IDS);
    for (idx, tint_id) in tints.into_iter().enumerate() {
        let col = (idx % 4) as f32;
        let row = (idx / 4) as f32;
        let src = (rx + col * 101.0, y + row * 34.0, 96.0, 30.0);
        let active = wardrobe.aura_tint == tint_id;
        let sub = if active {
            xlqy_core::tr!("当前使用").to_owned()
        } else if tint_id == 0 {
            xlqy_core::tr!("免费恢复").to_owned()
        } else {
            xlqy_core::tr!("{}钱", tint_fee)
        };
        let can_pay = tint_id == 0 || active || gold >= wardrobe.aura_tint_price;
        if draw_option_tile(
            ui,
            frame,
            &format!("v3.wardrobe.tint.{tint_id}"),
            src,
            aura_tint_label(tint_id),
            &sub,
            active,
            Some(aura_tint_rgb_u8(tint_id)),
            can_pay,
        ) {
            frame.events.push(UiEvent::V3Action(V3ActionRequest::ApplyCosmetic(format!(
                "aura_tint:{tint_id}"
            ))));
        }
    }
}
