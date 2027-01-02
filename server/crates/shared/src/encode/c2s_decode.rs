//! Client → Server FlatBuffers decoding.

use super::assistant_codec::{assistant_statistics_from_gen, stored_assistant_config_from_gen};
use super::enum_maps::*;
use anyhow::{anyhow, bail, Result};

fn resource_request_map(request_id: u64, map: Option<&str>) -> Result<String> {
    if request_id == 0 {
        bail!("resource request ID must be nonzero");
    }
    let map = map.ok_or_else(|| anyhow!("resource request map is missing"))?;
    if map.is_empty() || map.len() > 128 {
        bail!("resource request map must contain 1-128 UTF-8 bytes");
    }
    Ok(map.to_owned())
}

pub fn decode_c2s(buf: &[u8]) -> Result<C2sMsg> {
    let wrapper = flatbuffers::size_prefixed_root::<C2sWrapper>(buf)
        .map_err(|e| anyhow!("C2sWrapper decode: {e:?}"))?;

    match wrapper.msg_type() {
        AnyC2s::C2sCompanionAttack | AnyC2s::C2sCompanionMove | AnyC2s::C2sCombatObject => {
            crate::companion_commands::decode(wrapper)
        }
        AnyC2s::C2sEquipmentUpgrade => crate::equipment_upgrade::decode_c2s(wrapper),
        AnyC2s::C2sEquipmentRefine => crate::equipment_refine::decode_c2s(wrapper),
        AnyC2s::C2sEquipmentInlay => crate::equipment_inlay::decode_c2s(wrapper),
        AnyC2s::C2sEquipmentRecycle => crate::equipment_recycle::decode_c2s(wrapper),
        AnyC2s::C2sPing => crate::latency::decode_c2s(wrapper),
        AnyC2s::C2sResume => crate::resume::decode_c2s(wrapper),
        AnyC2s::C2sRevokeResume => crate::resume::decode_revoke(wrapper),
        AnyC2s::C2sPlayerLogRequest => crate::player_log::codec::decode_c2s(wrapper),
        AnyC2s::C2sWelfareRequest => crate::welfare::codec::decode_c2s(wrapper),
        AnyC2s::C2sMailboxRequest => crate::mailbox::codec::decode_c2s(wrapper),
        AnyC2s::C2sFeedback => crate::feedback::decode_c2s(wrapper),
        AnyC2s::C2sV3Action => crate::v3::codec::decode_c2s(wrapper),
        AnyC2s::C2sAfkRequest => crate::afk::codec::decode_c2s(wrapper),
        AnyC2s::C2sJump => crate::jump::decode_c2s(wrapper),
        AnyC2s::C2sLogin => {
            let m = wrapper
                .msg_as_c2s_login()
                .ok_or_else(|| anyhow!("missing C2sLogin"))?;
            Ok(C2sMsg::Login {
                account: m.account().unwrap_or("").to_string(),
                password: m.password().unwrap_or("").to_string(),
                version: m.version(),
                client_kind: crate::models::ClientKind::from_u8(m.client_kind().0),
                locale: crate::i18n::RequestedLocale(m.locale().0),
            })
        }
        AnyC2s::C2sRegister => {
            let m = wrapper
                .msg_as_c2s_register()
                .ok_or_else(|| anyhow!("missing C2sRegister"))?;
            Ok(C2sMsg::Register {
                account: m.account().unwrap_or("").to_string(),
                password: m.password().unwrap_or("").to_string(),
                version: m.version(),
                client_kind: crate::models::ClientKind::from_u8(m.client_kind().0),
                locale: crate::i18n::RequestedLocale(m.locale().0),
            })
        }
        AnyC2s::C2sSetLocale => {
            let m = wrapper
                .msg_as_c2s_set_locale()
                .ok_or_else(|| anyhow!("missing C2sSetLocale"))?;
            Ok(C2sMsg::SetLocale {
                locale: crate::i18n::RequestedLocale(m.locale().0),
            })
        }
        AnyC2s::C2sSelectChar => {
            let m = wrapper
                .msg_as_c2s_select_char()
                .ok_or_else(|| anyhow!("missing C2sSelectChar"))?;
            Ok(C2sMsg::SelectChar {
                name: m.name().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sMapRequest => {
            let m = wrapper
                .msg_as_c2s_map_request()
                .ok_or_else(|| anyhow!("missing C2sMapRequest"))?;
            Ok(C2sMsg::MapRequest {
                request_id: m.request_id(),
                map: resource_request_map(m.request_id(), m.map())?,
            })
        }
        AnyC2s::C2sPathRequest => {
            let m = wrapper
                .msg_as_c2s_path_request()
                .ok_or_else(|| anyhow!("missing C2sPathRequest"))?;
            let start = m.start().ok_or_else(|| anyhow!("path start is missing"))?;
            let end = m.end().ok_or_else(|| anyhow!("path end is missing"))?;
            Ok(C2sMsg::PathRequest {
                request_id: m.request_id(),
                map: resource_request_map(m.request_id(), m.map())?,
                start_x: u16::try_from(start.x())
                    .map_err(|_| anyhow!("path start x out of range"))?,
                start_y: u16::try_from(start.y())
                    .map_err(|_| anyhow!("path start y out of range"))?,
                end_x: u16::try_from(end.x()).map_err(|_| anyhow!("path end x out of range"))?,
                end_y: u16::try_from(end.y()).map_err(|_| anyhow!("path end y out of range"))?,
                mounted: m.mounted(),
                strict_source: m.strict_source(),
            })
        }
        AnyC2s::C2sMove => {
            let m = wrapper
                .msg_as_c2s_move()
                .ok_or_else(|| anyhow!("missing C2sMove"))?;
            Ok(C2sMsg::Move {
                dest_x: m.dest_x(),
                dest_y: m.dest_y(),
            })
        }
        AnyC2s::C2sMoveCommand => {
            let m = wrapper
                .msg_as_c2s_move_command()
                .ok_or_else(|| anyhow!("missing C2sMoveCommand"))?;
            Ok(C2sMsg::MoveCommand {
                command: ModelMoveCommand {
                    client_move_seq: m.client_move_seq(),
                    client_time_ms: m.client_time_ms(),
                    map_id: m.map_id().unwrap_or("").to_string(),
                    kind: move_command_kind_from_gen(m.kind()),
                    input: move_input_kind_from_gen(m.input()),
                    from: model_move_point(m.from()),
                    to: model_move_point(m.to()),
                    speed: m.speed(),
                    direction: m.direction(),
                    mounted: m.mounted(),
                },
            })
        }
        AnyC2s::C2sRun => {
            let m = wrapper
                .msg_as_c2s_run()
                .ok_or_else(|| anyhow!("missing C2sRun"))?;
            Ok(C2sMsg::Run {
                x: m.x(),
                y: m.y(),
                dest_x: m.dest_x(),
                dest_y: m.dest_y(),
                speed: m.speed(),
            })
        }
        AnyC2s::C2sStand => {
            let m = wrapper
                .msg_as_c2s_stand()
                .ok_or_else(|| anyhow!("missing C2sStand"))?;
            Ok(C2sMsg::Stand {
                x: m.x(),
                y: m.y(),
                direction: m.direction(),
                appearance_action: m.appearance_action(),
                contact_name: m.contact_name().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sSit => {
            wrapper
                .msg_as_c2s_sit()
                .ok_or_else(|| anyhow!("missing C2sSit"))?;
            Ok(C2sMsg::Sit)
        }
        AnyC2s::C2sSetMount => {
            let m = wrapper
                .msg_as_c2s_set_mount()
                .ok_or_else(|| anyhow!("missing C2sSetMount"))?;
            Ok(C2sMsg::SetMount {
                mounted: m.mounted(),
            })
        }
        AnyC2s::C2sAttack => {
            let m = wrapper
                .msg_as_c2s_attack()
                .ok_or_else(|| anyhow!("missing C2sAttack"))?;
            if m.forced() {
                return Ok(C2sMsg::ForcedAttack {
                    x: m.dest_x(),
                    y: m.dest_y(),
                });
            }
            Ok(C2sMsg::Attack {
                target_id: m.target_id().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sDebugActorBars => {
            let m = wrapper
                .msg_as_c2s_debug_actor_bars()
                .ok_or_else(|| anyhow!("missing C2sDebugActorBars"))?;
            Ok(C2sMsg::DebugActorBars {
                template_id: m.template_id().unwrap_or("").to_string(),
                pet_combat: m.pet_combat(),
                lethal_preview: m.lethal_preview(),
                engage_existing_actor: m.engage_existing_actor(),
                expected_actor_id: m.expected_actor_id().unwrap_or("").to_string(),
                expected_actor_x: m.expected_actor_x(),
                expected_actor_y: m.expected_actor_y(),
            })
        }
        AnyC2s::C2sDebugSkillFixture => {
            let m = wrapper
                .msg_as_c2s_debug_skill_fixture()
                .ok_or_else(|| anyhow!("missing C2sDebugSkillFixture"))?;
            Ok(C2sMsg::DebugSkillFixture {
                skill_id: m.skill_id().unwrap_or("").to_string(),
                level: m.level().max(1),
                player_dead: m.player_dead(),
                player_level: m.player_level().max(1),
                learned: m.learned(),
            })
        }
        AnyC2s::C2sAssistantSnapshotRequest => {
            let message = wrapper
                .msg_as_c2s_assistant_snapshot_request()
                .ok_or_else(|| anyhow!("missing C2sAssistantSnapshotRequest"))?;
            Ok(C2sMsg::AssistantSnapshotRequest {
                client_request_id: message.client_request_id(),
            })
        }
        AnyC2s::C2sAssistantStatisticsRefresh => {
            let message = wrapper
                .msg_as_c2s_assistant_statistics_refresh()
                .ok_or_else(|| anyhow!("missing C2sAssistantStatisticsRefresh"))?;
            Ok(C2sMsg::AssistantStatisticsRefresh {
                client_request_id: message.client_request_id(),
                run_id: message.run_id(),
                expected_runtime_revision: message.expected_runtime_revision(),
            })
        }
        AnyC2s::C2sAssistantStatisticsClear => {
            let message = wrapper
                .msg_as_c2s_assistant_statistics_clear()
                .ok_or_else(|| anyhow!("missing C2sAssistantStatisticsClear"))?;
            Ok(C2sMsg::AssistantStatisticsClear {
                client_request_id: message.client_request_id(),
                run_id: message.run_id(),
                expected_runtime_revision: message.expected_runtime_revision(),
                expected_statistics_sequence: message.expected_statistics_sequence(),
            })
        }
        AnyC2s::C2sAssistantStatisticsImport => {
            let message = wrapper
                .msg_as_c2s_assistant_statistics_import()
                .ok_or_else(|| anyhow!("missing C2sAssistantStatisticsImport"))?;
            let statistics = message
                .statistics()
                .ok_or_else(|| anyhow!("missing imported assistant statistics"))?;
            Ok(C2sMsg::AssistantStatisticsImport {
                client_request_id: message.client_request_id(),
                run_id: message.run_id(),
                expected_runtime_revision: message.expected_runtime_revision(),
                expected_statistics_sequence: message.expected_statistics_sequence(),
                statistics: assistant_statistics_from_gen(statistics),
            })
        }
        AnyC2s::C2sAssistantStart => {
            let message = wrapper
                .msg_as_c2s_assistant_start()
                .ok_or_else(|| anyhow!("missing C2sAssistantStart"))?;
            Ok(C2sMsg::AssistantStart {
                client_request_id: message.client_request_id(),
                expected_runtime_revision: message.expected_runtime_revision(),
                expected_config_revision: message.expected_config_revision(),
            })
        }
        AnyC2s::C2sAssistantStop => {
            let message = wrapper
                .msg_as_c2s_assistant_stop()
                .ok_or_else(|| anyhow!("missing C2sAssistantStop"))?;
            Ok(C2sMsg::AssistantStop {
                client_request_id: message.client_request_id(),
                run_id: message.run_id(),
                expected_runtime_revision: message.expected_runtime_revision(),
            })
        }
        AnyC2s::C2sAssistantUpdateConfig => {
            let message = wrapper
                .msg_as_c2s_assistant_update_config()
                .ok_or_else(|| anyhow!("missing C2sAssistantUpdateConfig"))?;
            let config = message
                .config()
                .ok_or_else(|| anyhow!("missing assistant config"))?;
            Ok(C2sMsg::AssistantUpdateConfig {
                client_request_id: message.client_request_id(),
                run_id: message.run_id(),
                expected_runtime_revision: message.expected_runtime_revision(),
                expected_config_revision: message.expected_config_revision(),
                config_version: message.config_version(),
                config: stored_assistant_config_from_gen(config),
            })
        }
        AnyC2s::C2sAssistantExchange => {
            let message = wrapper
                .msg_as_c2s_assistant_exchange()
                .ok_or_else(|| anyhow!("missing C2sAssistantExchange"))?;
            let kind = match message.kind() {
                assistant_gen::AssistantExchangeKind::ImmortalDew => {
                    AssistantExchangeKind::ImmortalDew
                }
                assistant_gen::AssistantExchangeKind::DemonSoul => AssistantExchangeKind::DemonSoul,
                assistant_gen::AssistantExchangeKind::TrialStone => {
                    AssistantExchangeKind::TrialStone
                }
                _ => return Err(anyhow!("invalid AssistantExchangeKind")),
            };
            Ok(C2sMsg::AssistantExchange {
                kind,
                running: message.running(),
            })
        }
        AnyC2s::C2sUseSkill => {
            let m = wrapper
                .msg_as_c2s_use_skill()
                .ok_or_else(|| anyhow!("missing C2sUseSkill"))?;
            Ok(C2sMsg::UseSkill {
                skill_id: m.skill_id().unwrap_or("").to_string(),
                skill_name: m.skill_name().unwrap_or("").to_string(),
                target_type: m.target_type(),
                target_id: m.target_id().unwrap_or("").to_string(),
                target_x: m.target_x(),
                target_y: m.target_y(),
                client_action_id: m.client_action_id(),
            })
        }
        AnyC2s::C2sSkillCommand => {
            let m = wrapper
                .msg_as_c2s_skill_command()
                .ok_or_else(|| anyhow!("missing C2sSkillCommand"))?;
            Ok(C2sMsg::SkillCommand {
                kind: ModelSkillCommandKind::from_u8(m.kind().0),
                skill_id: m.skill_id().unwrap_or("").to_string(),
                slot: m.slot(),
            })
        }
        AnyC2s::C2sChat => {
            let m = wrapper
                .msg_as_c2s_chat()
                .ok_or_else(|| anyhow!("missing C2sChat"))?;
            Ok(C2sMsg::Chat {
                channel: m.channel().0,
                text: m.text().unwrap_or("").to_string(),
                to: m.to().unwrap_or("").to_string(),
                show: m.show().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sPickup => {
            let m = wrapper
                .msg_as_c2s_pickup()
                .ok_or_else(|| anyhow!("missing C2sPickup"))?;
            Ok(C2sMsg::Pickup {
                drop_id: m.drop_id().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sResourceAction => {
            let m = wrapper
                .msg_as_c2s_resource_action()
                .ok_or_else(|| anyhow!("missing C2sResourceAction"))?;
            Ok(C2sMsg::ResourceAction {
                npc_id: m.npc_id().unwrap_or("").to_string(),
                interaction: ModelEntityInteraction::from_u8(m.interaction().0),
            })
        }
        AnyC2s::C2sEquip => {
            let m = wrapper
                .msg_as_c2s_equip()
                .ok_or_else(|| anyhow!("missing C2sEquip"))?;
            Ok(C2sMsg::Equip {
                bag_slot: m.bag_slot(),
            })
        }
        AnyC2s::C2sUnequip => {
            let m = wrapper
                .msg_as_c2s_unequip()
                .ok_or_else(|| anyhow!("missing C2sUnequip"))?;
            Ok(C2sMsg::Unequip {
                equip_slot: m.equip_slot(),
            })
        }
        AnyC2s::C2sUseItem => {
            let m = wrapper
                .msg_as_c2s_use_item()
                .ok_or_else(|| anyhow!("missing C2sUseItem"))?;
            let container = ModelItemContainer::from_u8(m.container().0);
            let slot = m.slot();
            Ok(match m.quantity() {
                0 | 1 => C2sMsg::UseItem { container, slot },
                quantity => C2sMsg::UseItemMany {
                    container,
                    slot,
                    quantity,
                },
            })
        }
        AnyC2s::C2sDropItem => {
            let m = wrapper
                .msg_as_c2s_drop_item()
                .ok_or_else(|| anyhow!("missing C2sDropItem"))?;
            Ok(C2sMsg::DropItem {
                discard_guard: m.discard_guard(),
                bag_slot: m.bag_slot(),
                quantity: m.quantity(),
            })
        }
        AnyC2s::C2sCraft => {
            let m = wrapper
                .msg_as_c2s_craft()
                .ok_or_else(|| anyhow!("missing C2sCraft"))?;
            let recipe = m
                .recipe()
                .filter(|value| !value.is_empty())
                .or_else(|| m.output_item())
                .unwrap_or("")
                .to_string();
            if m.prompt() {
                return Ok(C2sMsg::CraftPrompt { action: m.action() });
            }
            // 0..=20 are the Combined operations; 21 is the 强化 confirm OK.
            let action = if m.action() <= 21 {
                m.action()
            } else {
                crate::models::CraftOperation::from_source_name(m.operation().unwrap_or(""))
                    .map(|operation| operation as u8)
                    .unwrap_or(u8::MAX)
            };
            Ok(C2sMsg::Craft {
                discard_guard: m.discard_guard(),
                action,
                recipe,
                quantity: m.quantity(),
            })
        }
        AnyC2s::C2sOpenShop => {
            let m = wrapper
                .msg_as_c2s_open_shop()
                .ok_or_else(|| anyhow!("missing C2sOpenShop"))?;
            Ok(C2sMsg::OpenShop {
                shop_id: m.shop_id().unwrap_or("").to_string(),
                npc_id: m.npc_id().unwrap_or("").to_string(),
                cash_menu: m.cash_menu(),
            })
        }
        AnyC2s::C2sBuyItem => {
            let m = wrapper
                .msg_as_c2s_buy_item()
                .ok_or_else(|| anyhow!("missing C2sBuyItem"))?;
            Ok(C2sMsg::BuyItem {
                shop_id: m.shop_id().unwrap_or("").to_string(),
                npc_id: m.npc_id().unwrap_or("").to_string(),
                item_name: m.item_name().unwrap_or("").to_string(),
                quantity: m.quantity(),
            })
        }
        AnyC2s::C2sSellItem => {
            let m = wrapper
                .msg_as_c2s_sell_item()
                .ok_or_else(|| anyhow!("missing C2sSellItem"))?;
            Ok(C2sMsg::SellItem {
                shop_id: m.shop_id().unwrap_or("").to_string(),
                npc_id: m.npc_id().unwrap_or("").to_string(),
                bag_slot: m.bag_slot(),
                quantity: m.quantity(),
            })
        }
        AnyC2s::C2sTransferStoreGold => {
            let m = wrapper
                .msg_as_c2s_transfer_store_gold()
                .ok_or_else(|| anyhow!("missing C2sTransferStoreGold"))?;
            Ok(C2sMsg::TransferStoreGold { amount: m.amount() })
        }
        AnyC2s::C2sDiscardGold => {
            let m = wrapper
                .msg_as_c2s_discard_gold()
                .ok_or_else(|| anyhow!("missing C2sDiscardGold"))?;
            Ok(C2sMsg::DiscardGold { amount: m.amount() })
        }
        AnyC2s::C2sItemService => {
            let m = wrapper
                .msg_as_c2s_item_service()
                .ok_or_else(|| anyhow!("missing C2sItemService"))?;
            Ok(C2sMsg::ItemService {
                service: ModelItemService::from_u8(m.service().0),
                container: ModelItemContainer::from_u8(m.container().0),
                slot: m.slot(),
                all_items: m.all_items(),
                shop_id: m.shop_id().unwrap_or("").to_string(),
                npc_id: m.npc_id().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sItemCommand => {
            let m = wrapper
                .msg_as_c2s_item_command()
                .ok_or_else(|| anyhow!("missing C2sItemCommand"))?;
            Ok(C2sMsg::ItemCommand {
                discard_guard: m.discard_guard(),
                command: ModelItemCommand::from_u8(m.command().0),
                container: ModelItemContainer::from_u8(m.container().0),
                slot: m.slot(),
                value: m.value().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sVendingCommand => {
            let m = wrapper
                .msg_as_c2s_vending_command()
                .ok_or_else(|| anyhow!("missing C2sVendingCommand"))?;
            Ok(C2sMsg::VendingCommand {
                command: ModelVendingCommand::from_u8(m.command().0),
                target_id: m.target_id().unwrap_or("").to_string(),
                slot: m.slot(),
                unit_price: m.unit_price(),
                advertisement: m.advertisement().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sBuyVendingItem => {
            let m = wrapper
                .msg_as_c2s_buy_vending_item()
                .ok_or_else(|| anyhow!("missing C2sBuyVendingItem"))?;
            Ok(C2sMsg::BuyVendingItem {
                seller_id: m.seller_id().unwrap_or("").to_string(),
                slot: m.slot(),
                quantity: m.quantity(),
                expected_unit_price: m.expected_unit_price(),
            })
        }
        AnyC2s::C2sTradeCommand => {
            let m = wrapper
                .msg_as_c2s_trade_command()
                .ok_or_else(|| anyhow!("missing C2sTradeCommand"))?;
            Ok(C2sMsg::TradeCommand {
                command: ModelTradeCommand::from_u8(m.command().0),
                target_id: m.target_id().unwrap_or("").to_string(),
                partner_name: m.partner_name().unwrap_or("").to_string(),
                bag_slot: m.bag_slot(),
                offer_slot: m.offer_slot(),
                gold: m.gold(),
            })
        }
        AnyC2s::C2sMoveItem => {
            let m = wrapper
                .msg_as_c2s_move_item()
                .ok_or_else(|| anyhow!("missing C2sMoveItem"))?;
            Ok(C2sMsg::MoveItem {
                from_container: ModelItemContainer::from_u8(m.from_container().0),
                from_slot: m.from_slot(),
                to_container: ModelItemContainer::from_u8(m.to_container().0),
                to_slot: m.to_slot(),
            })
        }
        AnyC2s::C2sSortBag => {
            wrapper
                .msg_as_c2s_sort_bag()
                .ok_or_else(|| anyhow!("missing C2sSortBag"))?;
            Ok(C2sMsg::SortBag)
        }
        AnyC2s::C2sStoreBatch => {
            let m = wrapper.msg_as_c2s_store_batch().ok_or_else(|| anyhow!("missing C2sStoreBatch"))?;
            let (slots, guards) = (m.slots(), m.guards());
            if slots.is_empty() || slots.len() > ModelInventory::STORE_BATCH_LIMIT || slots.len() != guards.len() {
                return Err(anyhow!("invalid storage selection"));
            }
            Ok(C2sMsg::StoreBatch {
                deposit: m.deposit(),
                picks: slots.iter().zip(guards.iter()).collect(),
            })
        }
        AnyC2s::C2sSplitItem => {
            let m = wrapper
                .msg_as_c2s_split_item()
                .ok_or_else(|| anyhow!("missing C2sSplitItem"))?;
            Ok(C2sMsg::SplitItem {
                from_slot: m.from_slot(),
                quantity: m.quantity(),
                to_slot: m.to_slot(),
            })
        }
        AnyC2s::C2sTalkToNpc => {
            let m = wrapper
                .msg_as_c2s_talk_to_npc()
                .ok_or_else(|| anyhow!("missing C2sTalkToNpc"))?;
            Ok(C2sMsg::TalkToNpc {
                npc_id: m.npc_id().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sQuestAction => {
            let m = wrapper
                .msg_as_c2s_quest_action()
                .ok_or_else(|| anyhow!("missing C2sQuestAction"))?;
            Ok(C2sMsg::QuestAction {
                npc_id: m.npc_id().unwrap_or("").to_string(),
                quest_name: m.quest_name().unwrap_or("").to_string(),
                action: m.action().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sDialogueResponse => {
            let m = wrapper
                .msg_as_c2s_dialogue_response()
                .ok_or_else(|| anyhow!("missing C2sDialogueResponse"))?;
            Ok(C2sMsg::DialogueResponse {
                interaction_id: m.interaction_id().unwrap_or("").to_string(),
                node_id: m.node_id().unwrap_or("").to_string(),
                kind: ModelDialogueResponseKind::from_u8(m.kind().0),
                choice_id: m.choice_id().unwrap_or("").to_string(),
                input_value: m.input_value().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sScreenFadeComplete => {
            let m = wrapper
                .msg_as_c2s_screen_fade_complete()
                .ok_or_else(|| anyhow!("missing C2sScreenFadeComplete"))?;
            Ok(C2sMsg::ScreenFadeComplete {
                interaction_id: m.interaction_id().unwrap_or("").to_string(),
                fade_id: m.fade_id().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sTaskCommand => {
            let m = wrapper
                .msg_as_c2s_task_command()
                .ok_or_else(|| anyhow!("missing C2sTaskCommand"))?;
            Ok(C2sMsg::TaskCommand {
                task_id: m.task_id().unwrap_or("").to_string(),
                kind: ModelTaskCommandKind::from_u8(m.kind().0),
                expected_revision: m.expected_revision(),
            })
        }
        AnyC2s::C2sQuestionCommand => {
            let m = wrapper
                .msg_as_c2s_question_command()
                .ok_or_else(|| anyhow!("missing C2sQuestionCommand"))?;
            Ok(C2sMsg::QuestionCommand {
                kind: ModelQuestionCommandKind::from_u8(m.kind().0),
                source_index: m.source_index(),
                answer: m.answer(),
                invitation_id: m.invitation_id().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sAllocStat => {
            let m = wrapper
                .msg_as_c2s_alloc_stat()
                .ok_or_else(|| anyhow!("missing C2sAllocStat"))?;
            Ok(C2sMsg::AllocStat {
                stat: m.stat().unwrap_or("").to_string(),
                points: m.points(),
            })
        }
        AnyC2s::C2sUsePortal => {
            let m = wrapper
                .msg_as_c2s_use_portal()
                .ok_or_else(|| anyhow!("missing C2sUsePortal"))?;
            Ok(C2sMsg::UsePortal {
                portal_id: m.portal_id().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sTeamInvite => {
            let m = wrapper
                .msg_as_c2s_team_invite()
                .ok_or_else(|| anyhow!("missing C2sTeamInvite"))?;
            Ok(C2sMsg::TeamInvite {
                target: m.target().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sTeamAccept => {
            let m = wrapper
                .msg_as_c2s_team_accept()
                .ok_or_else(|| anyhow!("missing C2sTeamAccept"))?;
            Ok(C2sMsg::TeamAccept {
                leader: m.leader().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sTeamLeave => Ok(C2sMsg::TeamLeave),
        AnyC2s::C2sTeamKick => {
            let m = wrapper
                .msg_as_c2s_team_kick()
                .ok_or_else(|| anyhow!("missing C2sTeamKick"))?;
            Ok(C2sMsg::TeamKick {
                target: m.target().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sSetPortrait => {
            let m = wrapper
                .msg_as_c2s_set_portrait()
                .ok_or_else(|| anyhow!("missing C2sSetPortrait"))?;
            Ok(C2sMsg::SetPortrait {
                portrait: m.portrait(),
            })
        }
        AnyC2s::C2sTeamControl => {
            let m = wrapper
                .msg_as_c2s_team_control()
                .ok_or_else(|| anyhow!("missing C2sTeamControl"))?;
            Ok(C2sMsg::TeamControl {
                kind: ModelTeamControlKind::from_u8(m.kind().0),
                target: m.target().unwrap_or("").to_string(),
                mode: m.mode(),
            })
        }
        AnyC2s::C2sFriendAdd => {
            let m = wrapper
                .msg_as_c2s_friend_add()
                .ok_or_else(|| anyhow!("missing C2sFriendAdd"))?;
            Ok(C2sMsg::FriendAdd {
                name: m.name().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sFriendRemove => {
            let m = wrapper
                .msg_as_c2s_friend_remove()
                .ok_or_else(|| anyhow!("missing C2sFriendRemove"))?;
            Ok(C2sMsg::FriendRemove {
                name: m.name().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sFriendInspect => {
            let m = wrapper
                .msg_as_c2s_friend_inspect()
                .ok_or_else(|| anyhow!("missing C2sFriendInspect"))?;
            Ok(C2sMsg::FriendInspect {
                name: m.name().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sFriendDecision => {
            let m = wrapper
                .msg_as_c2s_friend_decision()
                .ok_or_else(|| anyhow!("missing C2sFriendDecision"))?;
            Ok(C2sMsg::FriendDecision {
                requester: m.requester().unwrap_or("").to_string(),
                accept: m.accept(),
            })
        }
        AnyC2s::C2sFriendRelationSet => {
            let m = wrapper
                .msg_as_c2s_friend_relation_set()
                .ok_or_else(|| anyhow!("missing C2sFriendRelationSet"))?;
            Ok(C2sMsg::FriendRelationSet {
                name: m.name().unwrap_or("").to_string(),
                kind: match m.kind() {
                    GenFriendRelationKind::Blocked => crate::models::FriendRelationKind::Blocked,
                    _ => crate::models::FriendRelationKind::Enemy,
                },
                present: m.present(),
            })
        }
        AnyC2s::C2sDuel => {
            let m = wrapper
                .msg_as_c2s_duel()
                .ok_or_else(|| anyhow!("missing C2sDuel"))?;
            Ok(C2sMsg::Duel {
                target: m.target().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sSetPkMode => {
            let m = wrapper
                .msg_as_c2s_set_pk_mode()
                .ok_or_else(|| anyhow!("missing C2sSetPkMode"))?;
            Ok(C2sMsg::SetPkMode { mode: m.mode() })
        }
        AnyC2s::C2sRevive => {
            let m = wrapper
                .msg_as_c2s_revive()
                .ok_or_else(|| anyhow!("missing C2sRevive"))?;
            Ok(C2sMsg::Revive { method: m.method() })
        }
        AnyC2s::C2sGuildInspect => {
            let m = wrapper
                .msg_as_c2s_guild_inspect()
                .ok_or_else(|| anyhow!("missing C2sGuildInspect"))?;
            Ok(C2sMsg::GuildInspect {
                client_request_id: m.client_request_id(),
                target: m.target().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildCreate => {
            let m = wrapper
                .msg_as_c2s_guild_create()
                .ok_or_else(|| anyhow!("missing C2sGuildCreate"))?;
            Ok(C2sMsg::GuildCreate {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                name: m.name().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildApply => {
            let m = wrapper
                .msg_as_c2s_guild_apply()
                .ok_or_else(|| anyhow!("missing C2sGuildApply"))?;
            Ok(C2sMsg::GuildApply {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                officer: m.officer().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildApplicationDecision => {
            let m = wrapper
                .msg_as_c2s_guild_application_decision()
                .ok_or_else(|| anyhow!("missing C2sGuildApplicationDecision"))?;
            Ok(C2sMsg::GuildApplicationDecision {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                applicant: m.applicant().unwrap_or("").to_string(),
                decision: model_guild_decision(m.decision())?,
            })
        }
        AnyC2s::C2sGuildInvite => {
            let m = wrapper
                .msg_as_c2s_guild_invite()
                .ok_or_else(|| anyhow!("missing C2sGuildInvite"))?;
            Ok(C2sMsg::GuildInvite {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                target: m.target().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildInvitationDecision => {
            let m = wrapper
                .msg_as_c2s_guild_invitation_decision()
                .ok_or_else(|| anyhow!("missing C2sGuildInvitationDecision"))?;
            Ok(C2sMsg::GuildInvitationDecision {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                guild_name: m.guild_name().unwrap_or("").to_string(),
                decision: model_guild_decision(m.decision())?,
            })
        }
        AnyC2s::C2sGuildPublishNotice => {
            let m = wrapper
                .msg_as_c2s_guild_publish_notice()
                .ok_or_else(|| anyhow!("missing C2sGuildPublishNotice"))?;
            Ok(C2sMsg::GuildPublishNotice {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                text: m.text().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildDeleteNotice => {
            let m = wrapper
                .msg_as_c2s_guild_delete_notice()
                .ok_or_else(|| anyhow!("missing C2sGuildDeleteNotice"))?;
            Ok(C2sMsg::GuildDeleteNotice {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                notice_id: m.notice_id(),
            })
        }
        AnyC2s::C2sGuildAssignRank => {
            let m = wrapper
                .msg_as_c2s_guild_assign_rank()
                .ok_or_else(|| anyhow!("missing C2sGuildAssignRank"))?;
            Ok(C2sMsg::GuildAssignRank {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                target: m.target().unwrap_or("").to_string(),
                rank: m.rank().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildAssignTitle => {
            let m = wrapper
                .msg_as_c2s_guild_assign_title()
                .ok_or_else(|| anyhow!("missing C2sGuildAssignTitle"))?;
            Ok(C2sMsg::GuildAssignTitle {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                target: m.target().unwrap_or("").to_string(),
                title: m.title().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildLeave => {
            let m = wrapper
                .msg_as_c2s_guild_leave()
                .ok_or_else(|| anyhow!("missing C2sGuildLeave"))?;
            Ok(C2sMsg::GuildLeave {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildKick => {
            let m = wrapper
                .msg_as_c2s_guild_kick()
                .ok_or_else(|| anyhow!("missing C2sGuildKick"))?;
            Ok(C2sMsg::GuildKick {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                target: m.target().unwrap_or("").to_string(),
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildTransferMaster => {
            let m = wrapper
                .msg_as_c2s_guild_transfer_master()
                .ok_or_else(|| anyhow!("missing C2sGuildTransferMaster"))?;
            Ok(C2sMsg::GuildTransferMaster {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                target: m.target().unwrap_or("").to_string(),
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildDissolve => {
            let m = wrapper
                .msg_as_c2s_guild_dissolve()
                .ok_or_else(|| anyhow!("missing C2sGuildDissolve"))?;
            Ok(C2sMsg::GuildDissolve {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sGuildDonate => {
            let m = wrapper
                .msg_as_c2s_guild_donate()
                .ok_or_else(|| anyhow!("missing C2sGuildDonate"))?;
            Ok(C2sMsg::GuildDonate {
                client_request_id: m.client_request_id(),
                expected_revision: m.expected_revision(),
                gold: m.gold(),
            })
        }
        AnyC2s::C2sMarry => {
            let m = wrapper
                .msg_as_c2s_marry()
                .ok_or_else(|| anyhow!("missing C2sMarry"))?;
            Ok(C2sMsg::Marry {
                partner: m.partner().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sMarryAccept => {
            let m = wrapper
                .msg_as_c2s_marry_accept()
                .ok_or_else(|| anyhow!("missing C2sMarryAccept"))?;
            Ok(C2sMsg::MarryAccept {
                partner: m.partner().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sDivorce => Ok(C2sMsg::Divorce),
        AnyC2s::C2sAscend => {
            let m = wrapper
                .msg_as_c2s_ascend()
                .ok_or_else(|| anyhow!("missing C2sAscend"))?;
            Ok(C2sMsg::Ascend { path: m.path() })
        }
        AnyC2s::C2sTopTenRequest => {
            let m = wrapper
                .msg_as_c2s_top_ten_request()
                .ok_or_else(|| anyhow!("missing C2sTopTenRequest"))?;
            Ok(C2sMsg::TopTenRequest {
                category: m.category(),
            })
        }
        AnyC2s::C2sCreateChar => {
            let m = wrapper
                .msg_as_c2s_create_char()
                .ok_or_else(|| anyhow!("missing C2sCreateChar"))?;
            Ok(C2sMsg::CreateChar {
                name: m.name().unwrap_or("").to_string(),
                gender: m.gender(),
                portrait: m.portrait(),
                profession: m.profession(),
            })
        }
        AnyC2s::C2sDeleteChar => {
            let m = wrapper
                .msg_as_c2s_delete_char()
                .ok_or_else(|| anyhow!("missing C2sDeleteChar"))?;
            Ok(C2sMsg::DeleteChar {
                name: m.name().unwrap_or("").to_string(),
            })
        }
        AnyC2s::C2sQuit => Ok(C2sMsg::Quit),
        other => bail!("unsupported C2S union variant: {other:?}"),
    }
}
