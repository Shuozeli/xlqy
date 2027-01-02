use super::{hydrate_floor_item_visuals, hydrate_item_definition_ids, hydrate_player_overlay_metadata, upsert_entity};
use super::super::inventory;
use super::super::s2c_kind::S2cKind;
use crate::appearance_extra;
use xlqy_core::open_requests::update_open_requests;
use xlqy_core::world::*;

pub(super) fn try_apply(world: &mut WorldSnapshot, event: &S2cKind) -> Option<bool> {
    if !matches!(
        event,
        S2cKind::MountAppearance(..)
        | S2cKind::InventoryFault
        | S2cKind::Inventory { .. }
        | S2cKind::CraftResult(..)
        | S2cKind::GoldUpdate { .. }
        | S2cKind::ShopList(..)
        | S2cKind::ShopResult(..)
        | S2cKind::VendingView(..)
        | S2cKind::VendingResult(..)
        | S2cKind::VendingWords(..)
        | S2cKind::EquipmentUpgrade(..)
        | S2cKind::EquipmentRefine(..)
        | S2cKind::EquipmentInlay(..)
        | S2cKind::EquipmentRecycle(..)
        | S2cKind::TradeInvitation(..)
        | S2cKind::TradeState(..)
        | S2cKind::FloorItem { .. }
    ) {
        return None;
    }
    Some(apply(world, event))
}

fn apply(world: &mut WorldSnapshot, event: &S2cKind) -> bool {
    match event {
        S2cKind::MountAppearance(sprite) => {
            world.char.mount_sprite.clone_from(sprite);
            if let Some(mount) = world.char.mount_sprite.as_mut() {
                mount.extra = appearance_extra::refresh_own_with_overrides(
                    &mount.extra,
                    &world.equip,
                    world.char.cloth_class_override,
                    world.char.weapon_class_override,
                    world.char.aura_tint,
                );
            }
            true
        }
        S2cKind::InventoryFault => inventory::fault(world),
        S2cKind::Inventory {
            patch,
            bag,
            quick_items,
            equip,
            craft,
            store,
            sale,
            cursor,
            gold,
            store_gold,
            item_gold,
            cloth_appearance,
            weapon_appearance,
            cloth_class_override,
            weapon_class_override,
            aura_tint,
        } => {
            if let Some(delta) = patch {
                if !delta.apply(world) {
                    return inventory::fault(world);
                }
            } else {
                world.inventory_revision = Some(0);
                world.bag = bag.clone();
                world.quick_items = quick_items.clone();
                world.equip = equip.clone();
                world.craft = craft.clone();
                world.store = store.clone();
                world.sale = sale.clone();
                world.cursor = cursor.clone();
                // Live ItemSlot.name is the protocol's canonical template key.
                // Rejoin it with the login catalogue so incremental inventory
                // events retain the same stable definition identity as SnapItem.
                hydrate_item_definition_ids(&mut world.bag, &world.item_defs);
                hydrate_item_definition_ids(&mut world.quick_items, &world.item_defs);
                hydrate_item_definition_ids(&mut world.equip, &world.item_defs);
                hydrate_item_definition_ids(&mut world.craft, &world.item_defs);
                hydrate_item_definition_ids(&mut world.store, &world.item_defs);
                hydrate_item_definition_ids(&mut world.sale, &world.item_defs);
                if let Some(cursor) = world.cursor.as_mut() {
                    hydrate_item_definition_ids(std::slice::from_mut(cursor), &world.item_defs);
                }
            }
            world.equipment_upgrade.inventory_changed();
            world.equipment_refine.inventory_changed();
            world.equipment_inlay.inventory_changed();
            world.equipment_recycle.inventory_changed();
            world.char.gold = *gold as i64;
            world.store_gold_known = true;
            world.store_gold = *store_gold as i64;
            world.item_gold = *item_gold as i64;
            let (cloth, weapon) = (*cloth_appearance, *weapon_appearance);
            world.char.body_transformed = appearance_extra::is_body_transformed(cloth);
            world.char.cloth_class_override = *cloth_class_override;
            world.char.weapon_class_override = *weapon_class_override;
            world.char.aura_tint = *aura_tint;
            let (c, w) = appearance_extra::own_classes_with_overrides(
                &world.equip,
                cloth,
                weapon,
                *cloth_class_override,
                *weapon_class_override,
            );
            if let Some(sprite) = world.char.sprite.as_mut() {
                sprite.extra =
                    appearance_extra::sprite_extra_tinted(cloth, weapon, c, w, *aura_tint);
            }
            if let Some(mount) = world.char.mount_sprite.as_mut() {
                mount.extra = appearance_extra::refresh_own_with_overrides(
                    &mount.extra,
                    &world.equip,
                    *cloth_class_override,
                    *weapon_class_override,
                    *aura_tint,
                );
            }
            true
        }
        S2cKind::CraftResult(result)
            if result.phase == CraftPhase::Confirm && matches!(result.action, 14 | 15) =>
        {
            // The 炼化/升华 cost confirm (or its refusal), asked once.
            world.craft_prompt = Some((result.action, result.ok, result.reason.clone()));
            true
        }
        S2cKind::CraftResult(result) if result.phase == CraftPhase::Confirm => {
            // The confirm is a prompt, not a craft state: the life-skill
            // window keeps its last result and the frame loop asks it once.
            world.enhance_prompt = Some(result.reason.clone());
            // 欧冶子 opened the box for 强化: offer 自动强化 too.
            world.auto_enhance.offer(&world.craft);
            true
        }
        S2cKind::CraftResult(result) => {
            world.craft_result_serial = world.craft_result_serial.wrapping_add(1);
            if result.phase == CraftPhase::Pending && result.ok {
                let serial = world
                    .craft_effect_start
                    .as_ref()
                    .map_or(1, |(serial, _)| serial.wrapping_add(1));
                world.craft_effect_start = Some((serial, result.clone()));
            }
            world.equipment_workshop.observe_craft_result(result);
            world.craft_result = Some(result.clone());
            world.char.gold = result.gold as i64;
            world.char.numen = i64::from(result.numen);
            true
        }
        S2cKind::GoldUpdate { gold, store_gold } => {
            world.char.gold = *gold as i64;
            world.store_gold_known = true;
            world.store_gold = *store_gold as i64;
            true
        }
        S2cKind::ShopList(shop) => {
            world.shop = Some(shop.clone());
            true
        }
        S2cKind::ShopResult(result) => {
            world.last_shop_result = Some(result.clone());
            world.char.gold = result.gold as i64;
            world.store_gold_known = true;
            world.store_gold = result.store_gold as i64;
            world.item_gold = result.item_gold as i64;
            if let Some(shop) = world.shop.as_mut() {
                shop.last_result = Some(result.clone());
            }
            true
        }
        S2cKind::VendingView(vending) => {
            let mut hydrated = vending.clone();
            for listing in &mut hydrated.listings {
                hydrate_item_definition_ids(
                    std::slice::from_mut(&mut listing.item),
                    &world.item_defs,
                );
            }
            world.vending = Some(hydrated);
            true
        }
        S2cKind::VendingResult(result) => {
            world.char.gold = result.gold as i64;
            world.on_sale = result.on_sale;
            world.sale_ad.clone_from(&result.advertisement);
            if let Some(vending) = world.vending.as_mut() {
                if result.ok && result.command == VendingCommand::Buy {
                    if let Some(listing) = vending
                        .listings
                        .iter_mut()
                        .find(|listing| listing.slot == result.slot)
                    {
                        listing.item.qty -= i64::from(result.quantity);
                    }
                    vending.listings.retain(|listing| listing.item.qty > 0);
                }
                vending.last_result = Some(result.clone());
            }
            true
        }
        S2cKind::VendingWords(snapshot) => {
            world.vending_words = Some(snapshot.clone());
            true
        }
        S2cKind::EquipmentUpgrade(reply) => {
            xlqy_core::equipment_workshop::receive_upgrade_reply(world, reply.clone())
        }
        S2cKind::EquipmentRefine(snapshot) => world.equipment_refine.receive(snapshot.clone()),
        S2cKind::EquipmentInlay(snapshot) => world.equipment_inlay.receive(snapshot.clone()),
        S2cKind::EquipmentRecycle(snapshot) => world.equipment_recycle.receive(snapshot.clone()),
        S2cKind::TradeInvitation(invitation) => {
            let requests = &mut world.pending_trade_invitations;
            update_open_requests(requests, invitation.clone(), true);
            true
        }
        S2cKind::TradeState(trade) => {
            world.trade = trade.clone();
            hydrate_item_definition_ids(&mut world.trade.mine.items, &world.item_defs);
            hydrate_item_definition_ids(&mut world.trade.theirs.items, &world.item_defs);
            // Only one trade at a time: an open one ends every request, any
            // other message only the one it is about.
            let over = &trade.former_partner;
            world
                .pending_trade_invitations
                .retain(|request| trade.partner.is_empty() && request.requester_name != *over);
            true
        }
        S2cKind::FloorItem { entity, appeared } => {
            if *appeared {
                let mut entity = entity.clone();
                hydrate_floor_item_visuals(std::slice::from_mut(&mut entity), &world.item_defs);
                upsert_entity(world, entity);
                true
            } else {
                let old_len = world.entities.len();
                world.entities.retain(|candidate| candidate.id != entity.id);
                world.entities.len() != old_len
            }
        }
        _ => false,
    }
}
