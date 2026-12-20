//! 藏珍阁 元宝 readout (`KmItemShop`, ItemShop.cpp:74-82).
//!
//! `m_Panel` (金钱框), `m_GoldImg` (金子) and `m_GoldNum` sit on the bottom row
//! of the 物品买卖 panel. `m_GoldNum.SetValue(m_Spc.m_ItemGold)` runs on login
//! and on every 元宝 update (GameMain.cpp:992, 3460-3461), so the label always
//! shows the character's remaining 元宝 as a plain integer in the default
//! white (`KmUiNode::m_Color = 0xffff`).
//!
//! The source `m_GetGold` 领取元宝 button moved account-recharge 元宝 onto the
//! character (`SendGetGold`). The remake has no recharge account, so the
//! button is not drawn rather than drawn without an effect.

use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, source_text};

use super::layout;

const TEXT: egui::Color32 = egui::Color32::from_rgb(255, 255, 255);

pub(super) fn draw(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    money_amount: u64,
) {
    let vis = xlqy_core::v3_ui::V3FeatureVisibility::default();
    if !vis.show_cash_shop {
        return;
    }
    super::view::image(
        ui,
        frame,
        assets.image("panel-gold"),
        "shop.cash.gold-panel",
        "panel-gold",
        layout::CASH_GOLD_PANEL,
    );
    super::view::image(
        ui,
        frame,
        assets.image("icon-gold"),
        "shop.cash.gold-icon",
        "icon-gold",
        layout::CASH_GOLD_ICON,
    );
    let value = if vis.show_yuanbao {
        money_amount.to_string()
    } else {
        xlqy_core::tr!("{} 钱", xlqy_core::v3_ui::format_money_zh(money_amount))
    };
    let rect = layout::CASH_GOLD_TEXT;
    let size = source_text::paint(
        ui,
        frame.plane,
        frame.rect(rect.0, rect.1, rect.2, rect.3).min,
        &[(&value, TEXT)],
    );
    frame.record(
        "shop.cash.item-gold",
        "window.Shop",
        UiNodeKind::Text,
        rect,
        vec![UiPaintTrace::Text {
            value: value.clone(),
            role: "shop.item-gold".into(),
            font_size_centi: 1200,
            color: "#ffffff".into(),
        }],
        None,
    );
    frame.observe_text("shop.cash.item-gold", &value, 12.0, size);
    frame.resolve_geometry("shop.cash.item-gold", Some(rect), None);
}
