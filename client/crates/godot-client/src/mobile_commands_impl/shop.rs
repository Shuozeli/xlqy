//! Shops.

use std::sync::atomic::Ordering;

use super::{Context, MobileCmd};
use crate::{bag_shop_commands, ui};

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let world = context.world;
    let ui_events = &mut *context.ui_events;
    match cmd.verb.as_str() {
        "open_cash_shop" => ui_events.push(ui::UiEvent::OpenCashShopMenu),
        "shop_service_item" => {
            if let Some(shop) = world.shop.as_ref() {
                if let Some(slot) = bag_shop_commands::service_slot(cmd.a, cmd.b == 1) {
                    ui_events.push(ui::UiEvent::ApplyShopService {
                        service: ui::ShopItemService::Repair,
                        slot,
                        shop_id: shop.shop_id.clone(),
                        npc_id: shop.npc_id.clone(),
                    });
                }
            }
        }
        "shop_close" => {
            ui_events.push(ui::UiEvent::CloseWindow(ui::WindowId::Shop));
            if let Some(live) = crate::FBS_WORLD.lock().unwrap().as_mut() {
                live.shop = None;
                crate::FBS_WORLD_REVISION.fetch_add(1, Ordering::AcqRel);
            }
        }
        _ => return Some(cmd),
    }
    None
}
