//! Inventory, equipment, economy, shop, vending, trade, craft, and assistant S2C encoders.

use super::super::assistant_codec::*;
use super::super::enum_maps::*;
use super::super::payload_helpers::*;
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

pub(super) fn build_s2c<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    msg: &S2cMsg,
) -> (AnyS2c, WIPOffset<UnionWIPOffset>) {
    match msg {
        S2cMsg::Inventory {
            inv,
            gold,
            store_gold,
            item_gold,
            cloth_appearance,
            weapon_appearance,
            cloth_class_override,
            weapon_class_override,
            aura_tint,
        } => {
            let equip_offsets = build_item_slots(fbb, &inv.equip);
            let bag_end = inv.bag.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
            let bag_offsets = build_item_slots(fbb, inv.bag.iter().take(bag_end));
            let quick_offsets = build_item_slots(fbb, &inv.quick);
            let craft_offsets = build_item_slots(fbb, &inv.craft);
            let sale_offsets = build_item_slots(fbb, &inv.sale);
            let store_end = inv.store.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
            let store_offsets = build_item_slots(fbb, inv.store.iter().take(store_end));
            let trade_offsets = build_item_slots(fbb, &inv.trade);
            let equip = fbb.create_vector(&equip_offsets);
            let bag = fbb.create_vector(&bag_offsets);
            let quick = fbb.create_vector(&quick_offsets);
            let craft = fbb.create_vector(&craft_offsets);
            let sale = fbb.create_vector(&sale_offsets);
            let store = fbb.create_vector(&store_offsets);
            let trade = fbb.create_vector(&trade_offsets);
            let cursor_value = inv.cursor.clone().unwrap_or_default();
            let cursor = build_item_slot(fbb, &cursor_value);
            let inventory = GenInventory::create(
                fbb,
                &GenInventoryArgs {
                    equip: Some(equip),
                    bag: Some(bag),
                    quick: Some(quick),
                    craft: Some(craft),
                    cursor: Some(cursor),
                    sale: Some(sale),
                    store: Some(store),
                    trade: Some(trade),
                },
            );
            let inner = S2cInventory::create(
                fbb,
                &S2cInventoryArgs {
                    inventory: Some(inventory),
                    changes: None,
                    revision: 0,
                    gold: *gold,
                    store_gold: *store_gold,
                    item_gold: *item_gold,
                    cloth_appearance: *cloth_appearance,
                    weapon_appearance: *weapon_appearance,
                    cloth_class_override: *cloth_class_override,
                    weapon_class_override: *weapon_class_override,
                    aura_tint: *aura_tint,
                },
            );
            (AnyS2c::S2cInventory, inner.as_union_value())
        }
        S2cMsg::MountAppearance { sprite } => {
            let inner = crate::mount_appearance::encode(fbb, sprite.as_ref());
            (AnyS2c::S2cMountAppearance, inner.as_union_value())
        }
        S2cMsg::EquipmentUpgradePreview(_) | S2cMsg::EquipmentUpgradeResult(_) => {
            crate::equipment_upgrade::encode_s2c(fbb, msg)
        }
        S2cMsg::EquipmentRefineState(state) => crate::equipment_refine::encode_s2c(fbb, state),
        S2cMsg::EquipmentInlayState(state) => crate::equipment_inlay::encode_s2c(fbb, state),
        S2cMsg::EquipmentRecycleState(state) => crate::equipment_recycle::encode_s2c(fbb, state),
        S2cMsg::GoldUpdate { gold, store_gold } => {
            let inner = S2cGoldUpdate::create(
                fbb,
                &S2cGoldUpdateArgs {
                    gold: *gold,
                    store_gold: *store_gold,
                },
            );
            (AnyS2c::S2cGoldUpdate, inner.as_union_value())
        }
        S2cMsg::FloorItem { item, appeared } => {
            let id = fbb.create_string(&item.id);
            let name = fbb.create_string(&item.name);
            let owner = fbb.create_string(&item.owner);
            let instance = build_item_slot(fbb, &item.item);
            let item_off = FloorItemView::create(
                fbb,
                &FloorItemViewArgs {
                    id: Some(id),
                    name: Some(name),
                    x: item.x,
                    y: item.y,
                    owner: Some(owner),
                    item: Some(instance),
                },
            );
            let inner = S2cFloorItem::create(
                fbb,
                &S2cFloorItemArgs {
                    item: Some(item_off),
                    appeared: *appeared,
                },
            );
            (AnyS2c::S2cFloorItem, inner.as_union_value())
        }
        S2cMsg::ShopList {
            shop_id,
            kind,
            npc_id,
            npc_name,
            items,
        } => {
            let item_offsets = build_shop_items(fbb, items);
            let items = fbb.create_vector(&item_offsets);
            let shop_id = fbb.create_string(shop_id);
            let npc_id = fbb.create_string(npc_id);
            let npc_name = fbb.create_string(npc_name);
            let inner = S2cShopList::create(
                fbb,
                &S2cShopListArgs {
                    shop_id: Some(shop_id),
                    kind: GenShopKind(*kind as u8),
                    npc_id: Some(npc_id),
                    npc_name: Some(npc_name),
                    items: Some(items),
                },
            );
            (AnyS2c::S2cShopList, inner.as_union_value())
        }
        S2cMsg::ShopResult {
            ok,
            reason,
            shop_id,
            item_name,
            quantity,
            currency,
            unit_price,
            total_price,
            gold,
            store_gold,
            item_gold,
        } => {
            let reason = fbb.create_string(reason);
            let shop_id = fbb.create_string(shop_id);
            let item_name = fbb.create_string(item_name);
            let inner = S2cShopResult::create(
                fbb,
                &S2cShopResultArgs {
                    ok: *ok,
                    reason: Some(reason),
                    shop_id: Some(shop_id),
                    item_name: Some(item_name),
                    quantity: *quantity,
                    currency: GenShopCurrency(*currency as u8),
                    unit_price: *unit_price,
                    total_price: *total_price,
                    gold: *gold,
                    store_gold: *store_gold,
                    item_gold: *item_gold,
                },
            );
            (AnyS2c::S2cShopResult, inner.as_union_value())
        }
        S2cMsg::VendingView {
            seller_id,
            seller_name,
            advertisement,
            listings,
        } => {
            let listing_offsets = build_vending_listings(fbb, listings);
            let listings = fbb.create_vector(&listing_offsets);
            let seller_id = fbb.create_string(seller_id);
            let seller_name = fbb.create_string(seller_name);
            let advertisement = fbb.create_string(advertisement);
            let inner = S2cVendingView::create(
                fbb,
                &S2cVendingViewArgs {
                    seller_id: Some(seller_id),
                    seller_name: Some(seller_name),
                    advertisement: Some(advertisement),
                    listings: Some(listings),
                },
            );
            (AnyS2c::S2cVendingView, inner.as_union_value())
        }
        S2cMsg::VendingResult {
            command,
            ok,
            reason,
            seller_id,
            slot,
            item_name,
            quantity,
            unit_price,
            total_price,
            gold,
            on_sale,
            advertisement,
            buyer_name,
        } => {
            let reason = fbb.create_string(reason);
            let seller_id = fbb.create_string(seller_id);
            let item_name = fbb.create_string(item_name);
            let advertisement = fbb.create_string(advertisement);
            let buyer_name = fbb.create_string(buyer_name);
            let inner = S2cVendingResult::create(
                fbb,
                &S2cVendingResultArgs {
                    command: GenVendingCommand(*command as u8),
                    ok: *ok,
                    reason: Some(reason),
                    seller_id: Some(seller_id),
                    slot: *slot,
                    item_name: Some(item_name),
                    quantity: *quantity,
                    unit_price: *unit_price,
                    total_price: *total_price,
                    gold: *gold,
                    on_sale: *on_sale,
                    advertisement: Some(advertisement),
                    buyer_name: Some(buyer_name),
                },
            );
            (AnyS2c::S2cVendingResult, inner.as_union_value())
        }
        S2cMsg::VendingWords {
            seller_id,
            seller_name,
            words,
        } => {
            let mut word_offsets = Vec::with_capacity(words.len());
            for row in words {
                let author = fbb.create_string(&row.author);
                let word = fbb.create_string(&row.word);
                word_offsets.push(GenVendingWord::create(
                    fbb,
                    &GenVendingWordArgs {
                        author: Some(author),
                        word: Some(word),
                    },
                ));
            }
            let words = fbb.create_vector(&word_offsets);
            let seller_id = fbb.create_string(seller_id);
            let seller_name = fbb.create_string(seller_name);
            let inner = S2cVendingWords::create(
                fbb,
                &S2cVendingWordsArgs {
                    seller_id: Some(seller_id),
                    seller_name: Some(seller_name),
                    words: Some(words),
                },
            );
            (AnyS2c::S2cVendingWords, inner.as_union_value())
        }
        S2cMsg::TradeInvitation {
            requester_id,
            requester_name,
        } => {
            let requester_id = fbb.create_string(requester_id);
            let requester_name = fbb.create_string(requester_name);
            let inner = S2cTradeInvitation::create(
                fbb,
                &S2cTradeInvitationArgs {
                    requester_id: Some(requester_id),
                    requester_name: Some(requester_name),
                },
            );
            (AnyS2c::S2cTradeInvitation, inner.as_union_value())
        }
        S2cMsg::TradeState {
            active,
            completed,
            session_id,
            partner_name,
            self_items,
            partner_items,
            self_gold,
            partner_gold,
            self_locked,
            partner_locked,
            self_confirmed,
            partner_confirmed,
            reason,
        } => {
            let self_item_offsets = build_trade_offer_items(fbb, self_items);
            let self_items = fbb.create_vector(&self_item_offsets);
            let partner_item_offsets = build_trade_offer_items(fbb, partner_items);
            let partner_items = fbb.create_vector(&partner_item_offsets);
            let session_id = fbb.create_string(session_id);
            let partner_name = fbb.create_string(partner_name);
            let reason = fbb.create_string(reason);
            let inner = S2cTradeState::create(
                fbb,
                &S2cTradeStateArgs {
                    active: *active,
                    completed: *completed,
                    session_id: Some(session_id),
                    partner_name: Some(partner_name),
                    self_items: Some(self_items),
                    partner_items: Some(partner_items),
                    self_gold: *self_gold,
                    partner_gold: *partner_gold,
                    self_locked: *self_locked,
                    partner_locked: *partner_locked,
                    self_confirmed: *self_confirmed,
                    partner_confirmed: *partner_confirmed,
                    reason: Some(reason),
                },
            );
            (AnyS2c::S2cTradeState, inner.as_union_value())
        }
        S2cMsg::CraftResult {
            phase,
            ok,
            action,
            operation,
            recipe,
            output,
            quantity,
            consumed,
            reason,
            delay_seconds,
            gold,
            numen,
            skill_name,
            skill_level,
            skill_exp,
            remaining,
        } => {
            let operation = fbb.create_string(operation);
            let recipe = fbb.create_string(recipe);
            let output = fbb.create_string(output);
            let reason = fbb.create_string(reason);
            let skill_name = fbb.create_string(skill_name);
            let consumed_offsets: Vec<_> = consumed
                .iter()
                .map(|value| fbb.create_string(value))
                .collect();
            let consumed = fbb.create_vector(&consumed_offsets);
            let inner = S2cCraftResult::create(
                fbb,
                &S2cCraftResultArgs {
                    ok: *ok,
                    output_item: Some(output),
                    consumed: Some(consumed),
                    reason: Some(reason),
                    phase: GenCraftPhase(*phase as u8),
                    action: *action,
                    operation: Some(operation),
                    recipe: Some(recipe),
                    quantity: *quantity,
                    delay_seconds: *delay_seconds,
                    gold: *gold,
                    numen: *numen,
                    skill_name: Some(skill_name),
                    skill_level: *skill_level,
                    skill_exp: *skill_exp,
                    remaining: *remaining,
                },
            );
            (AnyS2c::S2cCraftResult, inner.as_union_value())
        }
        S2cMsg::AssistantSnapshot {
            run_id,
            runtime_revision,
            config_revision,
            phase,
            reason,
            target_entity_id,
            current_skill_id,
            started_at_server_ms,
            config_version,
            validated_config,
            statistics,
            run_checkbox_checked,
        } => {
            let target_entity_id = fbb.create_string(target_entity_id);
            let current_skill_id = fbb.create_string(current_skill_id);
            let validated_config = build_stored_assistant_config(fbb, validated_config);
            let statistics = build_assistant_statistics(fbb, statistics);
            let inner = assistant_gen::S2cAssistantSnapshot::create(
                fbb,
                &assistant_gen::S2cAssistantSnapshotArgs {
                    run_id: *run_id,
                    runtime_revision: *runtime_revision,
                    config_revision: *config_revision,
                    phase: assistant_phase_to_gen(*phase),
                    reason: assistant_stop_reason_to_gen(*reason),
                    target_entity_id: Some(target_entity_id),
                    current_skill_id: Some(current_skill_id),
                    started_at_server_ms: *started_at_server_ms,
                    config_version: *config_version,
                    validated_config: Some(validated_config),
                    statistics: Some(statistics),
                    active_motion: None,
                    active_skill: None,
                    run_checkbox_checked: *run_checkbox_checked,
                },
            );
            (AnyS2c::S2cAssistantSnapshot, inner.as_union_value())
        }
        S2cMsg::AssistantStateChanged {
            run_id,
            runtime_revision,
            config_revision,
            phase,
            reason,
            target_entity_id,
            current_skill_id,
            changed_at_server_ms,
            run_checkbox_checked,
        } => {
            let target_entity_id = fbb.create_string(target_entity_id);
            let current_skill_id = fbb.create_string(current_skill_id);
            let inner = assistant_gen::S2cAssistantStateChanged::create(
                fbb,
                &assistant_gen::S2cAssistantStateChangedArgs {
                    run_id: *run_id,
                    runtime_revision: *runtime_revision,
                    config_revision: *config_revision,
                    phase: assistant_phase_to_gen(*phase),
                    reason: assistant_stop_reason_to_gen(*reason),
                    target_entity_id: Some(target_entity_id),
                    current_skill_id: Some(current_skill_id),
                    changed_at_server_ms: *changed_at_server_ms,
                    run_checkbox_checked: *run_checkbox_checked,
                },
            );
            (AnyS2c::S2cAssistantStateChanged, inner.as_union_value())
        }
        S2cMsg::AssistantControlResult {
            client_request_id,
            run_id,
            runtime_revision,
            config_revision,
            kind,
            reason,
        } => {
            let reason = fbb.create_string(reason);
            let inner = assistant_gen::S2cAssistantControlResult::create(
                fbb,
                &assistant_gen::S2cAssistantControlResultArgs {
                    client_request_id: *client_request_id,
                    run_id: *run_id,
                    runtime_revision: *runtime_revision,
                    config_revision: *config_revision,
                    kind: assistant_control_result_to_gen(*kind),
                    reason: Some(reason),
                },
            );
            (AnyS2c::S2cAssistantControlResult, inner.as_union_value())
        }
        S2cMsg::AssistantConfigChanged {
            config_revision,
            config_version,
            validated_config,
            changed_at_server_ms,
        } => {
            let validated_config = build_stored_assistant_config(fbb, validated_config);
            let inner = assistant_gen::S2cAssistantConfigChanged::create(
                fbb,
                &assistant_gen::S2cAssistantConfigChangedArgs {
                    config_revision: *config_revision,
                    config_version: *config_version,
                    validated_config: Some(validated_config),
                    changed_at_server_ms: *changed_at_server_ms,
                },
            );
            (AnyS2c::S2cAssistantConfigChanged, inner.as_union_value())
        }
        _ => unreachable!("dispatched by s2c_encode::build_s2c_into"),
    }
}
