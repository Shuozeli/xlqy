use super::super::assistant_state::*;
use super::super::enum_maps::*;
use super::super::inventory;
use super::super::item_instance::item_instance_from_slot;
use super::super::s2c_kind::S2cKind;
use super::super::shop_entry;
use super::super::item_definition::item_def;
use super::super::snapshot_entity::{entity_visual, floor_item_entity, sparse_items_from_slots};
use super::super::snapshot_items_skills::{query_row, quick_skill_ids, skill_def};
use super::super::snapshot_social::{conv_vec, skill_entry_from_live, trade_from_state};
use super::super::snapshot_world::craft_recipe;
use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::world::*;

pub(super) fn decode(w: p::S2cWrapper<'_>, message_kind: u8) -> S2cKind {
    match w.msg_type() {
        p::AnyS2c::S2cMountAppearance => match w.msg_as_s2c_mount_appearance() {
            Some(update) => match update
                .sprite()
                .map(crate::mount_appearance::sprite)
                .transpose()
            {
                Ok(sprite) => S2cKind::MountAppearance(sprite),
                Err(error) => S2cKind::Invalid(error),
            },
            None => S2cKind::Invalid("missing mount appearance update".into()),
        },
        p::AnyS2c::S2cInventory => match w.msg_as_s2c_inventory() {
            Some(inventory) => {
                let Ok(patch) = inventory::decode(inventory) else {
                    return S2cKind::InventoryFault;
                };
                let (bag, quick_items, equip, craft, store, sale, cursor) = inventory
                    .inventory()
                    .map(|inv| {
                        (
                            sparse_items_from_slots(inv.bag()),
                            sparse_items_from_slots(inv.quick()),
                            sparse_items_from_slots(inv.equip()),
                            sparse_items_from_slots(inv.craft()),
                            sparse_items_from_slots(inv.store()),
                            sparse_items_from_slots(inv.sale()),
                            inv.cursor()
                                .and_then(|item| item_instance_from_slot(0, item)),
                        )
                    })
                    .unwrap_or_default();
                S2cKind::Inventory {
                    patch,
                    bag,
                    quick_items,
                    equip,
                    craft,
                    store,
                    sale,
                    cursor,
                    gold: inventory.gold(),
                    store_gold: inventory.store_gold(),
                    item_gold: inventory.item_gold(),
                    cloth_appearance: inventory.cloth_appearance(),
                    weapon_appearance: inventory.weapon_appearance(),
                    cloth_class_override: inventory.cloth_class_override(),
                    weapon_class_override: inventory.weapon_class_override(),
                    aura_tint: inventory.aura_tint(),
                }
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cCraftResult => match w.msg_as_s2c_craft_result() {
            Some(result) => S2cKind::CraftResult(CraftResult {
                phase: match result.phase() {
                    p::CraftPhase::Pending => CraftPhase::Pending,
                    p::CraftPhase::Completed => CraftPhase::Completed,
                    p::CraftPhase::Confirm => CraftPhase::Confirm,
                    _ => CraftPhase::Unspecified,
                },
                ok: result.ok(),
                action: result.action(),
                operation: s(result.operation()),
                recipe: s(result.recipe()),
                output_item: s(result.output_item()),
                quantity: result.quantity(),
                consumed: result
                    .consumed()
                    .map(|values| values.iter().map(str::to_owned).collect())
                    .unwrap_or_default(),
                reason: s(result.reason()),
                delay_seconds: result.delay_seconds(),
                gold: result.gold(),
                numen: result.numen(),
                skill_name: s(result.skill_name()),
                skill_level: result.skill_level(),
                skill_exp: result.skill_exp(),
                remaining: result.remaining(),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cGoldUpdate => match w.msg_as_s2c_gold_update() {
            Some(gold) => S2cKind::GoldUpdate {
                gold: gold.gold(),
                store_gold: gold.store_gold(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cFloorItem => match w.msg_as_s2c_floor_item() {
            Some(event) => match event.item() {
                Some(item) => S2cKind::FloorItem {
                    entity: floor_item_entity(item),
                    appeared: event.appeared(),
                },
                None => S2cKind::Other(message_kind),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cShopList => match w.msg_as_s2c_shop_list() {
            Some(list) => {
                let Some(kind) = shop_kind(list.kind()) else {
                    return S2cKind::Invalid(format!("unknown shop kind {}", list.kind().0));
                };
                let items = list
                    .items()
                    .map(|items| {
                        items
                            .iter()
                            .map(shop_entry::shop_entry)
                            .collect::<Option<Vec<_>>>()
                    })
                    .unwrap_or(Some(Vec::new()));
                match items {
                    Some(items) => S2cKind::ShopList(ShopSnap {
                        shop_id: s(list.shop_id()),
                        kind,
                        npc_id: s(list.npc_id()),
                        npc_name: s(list.npc_name()),
                        items,
                        last_result: None,
                    }),
                    None => S2cKind::Invalid("malformed shop entry".into()),
                }
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cShopResult => match w.msg_as_s2c_shop_result() {
            Some(result) => match shop_entry::result_currency(&result) {
                Some(currency) => S2cKind::ShopResult(ShopResult {
                    ok: result.ok(),
                    reason: s(result.reason()),
                    shop_id: s(result.shop_id()),
                    item_name: s(result.item_name()),
                    quantity: result.quantity(),
                    currency,
                    unit_price: result.unit_price(),
                    total_price: result.total_price(),
                    gold: result.gold(),
                    store_gold: result.store_gold(),
                    item_gold: result.item_gold(),
                }),
                None => S2cKind::Invalid(format!(
                    "unknown shop result currency {}",
                    result.currency().0
                )),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cVendingView => match w.msg_as_s2c_vending_view() {
            Some(view) => {
                let listings = view
                    .listings()
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|listing| {
                                let slot = listing.slot();
                                let mut item =
                                    item_instance_from_slot(usize::from(slot), listing.item()?)?;
                                item.sale_price =
                                    i64::try_from(listing.unit_price()).unwrap_or(i64::MAX);
                                Some(VendingListing {
                                    slot,
                                    item,
                                    unit_price: listing.unit_price(),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                S2cKind::VendingView(VendingSnap {
                    seller_id: s(view.seller_id()),
                    seller_name: s(view.seller_name()),
                    advertisement: s(view.advertisement()),
                    listings,
                    last_result: None,
                })
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cVendingResult => match w.msg_as_s2c_vending_result() {
            Some(result) => S2cKind::VendingResult(VendingResult {
                command: vending_command(result.command()),
                ok: result.ok(),
                reason: s(result.reason()),
                seller_id: s(result.seller_id()),
                slot: result.slot(),
                item_name: s(result.item_name()),
                quantity: result.quantity(),
                unit_price: result.unit_price(),
                total_price: result.total_price(),
                gold: result.gold(),
                on_sale: result.on_sale(),
                advertisement: s(result.advertisement()),
                buyer_name: s(result.buyer_name()),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cEquipmentUpgradePreview | p::AnyS2c::S2cEquipmentUpgradeResult => {
            crate::equipment_upgrade::decode(&w)
        }
        p::AnyS2c::S2cEquipmentRefineState => crate::equipment_refine::decode(&w),
        p::AnyS2c::S2cEquipmentInlayState => crate::equipment_inlay::decode(&w),
        p::AnyS2c::S2cEquipmentRecycleState => crate::equipment_recycle::decode(&w),
        p::AnyS2c::S2cVendingWords => match w.msg_as_s2c_vending_words() {
            Some(snapshot) => S2cKind::VendingWords(VendingWordsSnap {
                seller_id: s(snapshot.seller_id()),
                seller_name: s(snapshot.seller_name()),
                words: snapshot
                    .words()
                    .map(|rows| {
                        rows.iter()
                            .map(|row| VendingWord {
                                author: s(row.author()),
                                word: s(row.word()),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cTradeInvitation => match w.msg_as_s2c_trade_invitation() {
            Some(invitation) => S2cKind::TradeInvitation(TradeInvitation {
                requester_id: s(invitation.requester_id()),
                requester_name: s(invitation.requester_name()),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cTradeState => match w.msg_as_s2c_trade_state() {
            Some(state) => S2cKind::TradeState(trade_from_state(state)),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cAssistantSnapshot => match w.msg_as_s2c_assistant_snapshot() {
            Some(message) => S2cKind::AssistantSnapshot(AssistantServerState {
                run_id: message.run_id(),
                runtime_revision: message.runtime_revision(),
                config_revision: message.config_revision(),
                started_at_server_ms: Some(message.started_at_server_ms()),
                phase: message.phase().0,
                run_checkbox_checked: message.run_checkbox_checked(),
                reason: message.reason().0,
                target_entity_id: s(message.target_entity_id()),
                current_skill_id: s(message.current_skill_id()),
                config_version: message.config_version(),
                validated_config: message.validated_config().map(assistant_config),
                statistics: message
                    .statistics()
                    .map(crate::assistant_statistics::decode),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cAssistantStateChanged => match w.msg_as_s2c_assistant_state_changed() {
            Some(message) => S2cKind::AssistantStateChanged(AssistantServerState {
                run_id: message.run_id(),
                runtime_revision: message.runtime_revision(),
                config_revision: message.config_revision(),
                started_at_server_ms: None,
                phase: message.phase().0,
                run_checkbox_checked: message.run_checkbox_checked(),
                reason: message.reason().0,
                target_entity_id: s(message.target_entity_id()),
                current_skill_id: s(message.current_skill_id()),
                config_version: 0,
                validated_config: None,
                statistics: None,
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cAssistantControlResult => match w.msg_as_s2c_assistant_control_result() {
            Some(message) => S2cKind::AssistantControlResult(AssistantControlResult {
                client_request_id: message.client_request_id(),
                run_id: message.run_id(),
                runtime_revision: message.runtime_revision(),
                config_revision: message.config_revision(),
                kind: message.kind().0,
                reason: s(message.reason()),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cAssistantConfigChanged => match w.msg_as_s2c_assistant_config_changed() {
            Some(message) => S2cKind::AssistantConfigChanged {
                config_revision: message.config_revision(),
                config_version: message.config_version(),
                validated_config: message
                    .validated_config()
                    .map(assistant_config)
                    .unwrap_or_default(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cCatalogue => match w.msg_as_s2c_catalogue() {
            Some(c) => crate::i18n_link::install_catalogue_names(&c, S2cKind::Catalogue(
                conv_vec(c.item_defs(), item_def),
                conv_vec(c.skill_defs(), skill_def),
                c.entity_visuals()
                    .map(|visuals| visuals.iter().filter_map(entity_visual).collect())
                    .unwrap_or_default(),
                conv_vec(c.task_query(), query_row),
                conv_vec(c.craft_recipes(), craft_recipe),
            )),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cAttrUpdate => match w.msg_as_s2c_attr_update() {
            Some(attr) => S2cKind::AttrUpdate {
                strength: attr.strength(),
                celerity: attr.celerity(),
                body: attr.body(),
                soul: attr.soul(),
                base_pts: attr.base_pts(),
                phys_atk: attr.phys_atk(),
                magic_atk: attr.magic_atk(),
                phys_def: attr.phys_def(),
                magic_def: attr.magic_def(),
                accuracy: attr.accuracy(),
                dodge: attr.dodge(),
                life_max: attr.life_max(),
                mana_max: attr.mana_max(),
                thew_max: attr.thew_max(),
                fight_pts: attr.fight_pts(),
                live_pts: attr.live_pts(),
                numen: attr.numen(),
                fame: attr.fame(),
                honor: attr.honor(),
                rank: attr.rank(),
                married: attr.married(),
                rota: s(attr.flower()),
                partner: s(attr.partner()),
                favor: attr.favor(),
                master: s(attr.master()),
                prentice: s(attr.prentice()),
                attack_wu_xing: attr.attack_wu_xing().0,
                defend_wu_xing: attr.defend_wu_xing().0,
                fire_atk: attr.fire_atk(),
                lightning_atk: attr.lightning_atk(),
                ice_atk: attr.ice_atk(),
                poison_atk: attr.poison_atk(),
                fire_def: attr.fire_def(),
                lightning_def: attr.lightning_def(),
                ice_def: attr.ice_def(),
                poison_def: attr.poison_def(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cSkillList => match w.msg_as_s2c_skill_list() {
            Some(skills) => S2cKind::SkillList {
                skills: skills
                    .skills()
                    .map(|v| v.iter().map(skill_entry_from_live).collect())
                    .unwrap_or_default(),
                quick_skill_ids: quick_skill_ids(skills.quick_skill_ids()),
            },
            None => S2cKind::Other(message_kind),
        },
        _ => S2cKind::Other(message_kind),
    }
}
