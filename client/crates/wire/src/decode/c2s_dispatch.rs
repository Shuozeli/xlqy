use super::assistant_commands::encode_assistant_exchange;
use super::c2s_assistant_team::*;
use super::c2s_basic::*;
use super::c2s_guild::*;
use super::c2s_items_skills::*;
use crate::attack::encode_attack;
use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::FlatBufferBuilder;
use xlqy_app::ClientCommand;

/// Encode the application layer's typed command. Every accepted command has one
/// FlatBuffers representation; unsupported actions fail before this boundary.
pub fn encode_client_command(command: &ClientCommand) -> Vec<u8> {
    match command {
        ClientCommand::AssistantLearning(d) => crate::assistant_learning::encode(*d),
        ClientCommand::AssistantExchange(command) => encode_assistant_exchange(*command),
        ClientCommand::AssistantStatistics(command) => crate::assistant_statistics::encode(command),
        ClientCommand::SetMount { mounted } => encode_set_mount(*mounted),
        ClientCommand::Sit => encode_sit(),
        ClientCommand::SetPkMode { mode } => encode_set_pk_mode(*mode),
        ClientCommand::Revive { method } => encode_revive(*method),
        ClientCommand::Quit => encode_quit(),
        ClientCommand::Chat { channel, text, to, show } => encode_chat(*channel, text, to, show),
        ClientCommand::AllocateStat { stat, points } => {
            encode_alloc_stat(stat.field(), i32::from(*points))
        }
        ClientCommand::Equip { bag_slot } => encode_equip(*bag_slot),
        ClientCommand::Unequip { equip_slot } => encode_unequip(equip_slot.to_idx() as u8),
        ClientCommand::MoveBagItem { from, to } => encode_move_bag_item(*from, *to),
        ClientCommand::MoveItem {
            from_container,
            from,
            to_container,
            to,
        } => encode_move_item(*from_container, *from, *to_container, *to),
        ClientCommand::TransferStoreGold { amount } => encode_transfer_store_gold(*amount),
        ClientCommand::RequestRanking(category) => crate::ranking::encode(*category),
        ClientCommand::RequestPlayerLog(request) => crate::encode_player_log_request(*request),
        ClientCommand::Afk(request) => crate::encode_afk_request(*request),
        ClientCommand::SetLocale(locale) => crate::i18n_link::encode_set_locale(*locale),
        ClientCommand::Welfare(action) => crate::encode_welfare_request(action),
        ClientCommand::Mailbox(action) => crate::encode_mailbox_request(action),
        ClientCommand::Feedback(request) => crate::encode_feedback(request),
        ClientCommand::V3(action) => crate::encode_v3_action(action),
        ClientCommand::OpenShop { shop_id, npc_id } => encode_open_shop(shop_id, npc_id, false),
        ClientCommand::OpenCashShopMenu => encode_open_shop("", "", true),
        ClientCommand::BuyItem {
            shop_id,
            npc_id,
            item_name,
            quantity,
        } => encode_buy_item(shop_id, npc_id, item_name, *quantity),
        ClientCommand::SellItem {
            shop_id,
            npc_id,
            bag_slot,
            quantity,
        } => encode_sell_item(shop_id, npc_id, *bag_slot, *quantity),
        ClientCommand::ItemService {
            service,
            container,
            slot,
            all_items,
            shop_id,
            npc_id,
        } => encode_item_service(*service, *container, *slot, *all_items, shop_id, npc_id),
        ClientCommand::Vending {
            command,
            target_id,
            slot,
            unit_price,
            advertisement,
        } => encode_vending_command(*command, target_id, *slot, *unit_price, advertisement),
        ClientCommand::BuyVendingItem {
            seller_id,
            slot,
            quantity,
            expected_unit_price,
        } => encode_buy_vending_item(seller_id, *slot, *quantity, *expected_unit_price),
        ClientCommand::Craft {
            discard_guard,
            action,
            recipe,
            quantity,
        } => encode_craft(*action, recipe, *quantity, *discard_guard),
        ClientCommand::CraftPrompt { action } => encode_craft_prompt(*action),
        ClientCommand::SortBag => encode_sort_bag(),
        ClientCommand::StoreBatch { deposit, picks } => {
            let mut b = FlatBufferBuilder::new();
            let (slots, guards): (Vec<_>, Vec<_>) = picks.iter().copied().unzip();
            let slots = Some(b.create_vector(&slots));
            let guards = Some(b.create_vector(&guards));
            let m = p::C2sStoreBatch::create(
                &mut b,
                &p::C2sStoreBatchArgs {
                    deposit: *deposit,
                    slots,
                    guards,
                },
            );
            finish_c2s(b, p::AnyC2s::C2sStoreBatch, m.as_union_value())
        }
        ClientCommand::SplitItem {
            from_slot,
            quantity,
            to_slot,
        } => encode_split_item(*from_slot, *quantity, *to_slot),
        ClientCommand::ItemCommand {
            discard_guard,
            command,
            container,
            slot,
            value,
        } => encode_item_command(*command, *container, *slot, value, *discard_guard),
        ClientCommand::DropItem {
            bag_slot,
            quantity,
            discard_guard,
        } => encode_drop_item(*bag_slot, *quantity, *discard_guard),
        ClientCommand::UseBagItem { bag_slot } => encode_use_bag_item(*bag_slot),
        ClientCommand::UseBagItems { bag_slot, quantity } => {
            encode_use_bag_items(*bag_slot, *quantity)
        }
        ClientCommand::UseQuickItem { quick_slot } => encode_use_quick_item(*quick_slot),
        ClientCommand::SetPortrait { index } => encode_set_portrait(*index),
        ClientCommand::UpgradeSkill { skill_id } => encode_upgrade_skill(skill_id),
        ClientCommand::AssignQuickSkill { skill_id, slot } => {
            encode_assign_quick_skill(skill_id, *slot)
        }
        ClientCommand::ClearQuickSkill { skill_id } => encode_clear_quick_skill(skill_id),
        ClientCommand::Companion(command) => crate::companions::command(command),
        ClientCommand::EquipmentUpgrade(request) => crate::equipment_upgrade::command(request),
        ClientCommand::EquipmentRefine(request) => crate::equipment_refine::command(request),
        ClientCommand::EquipmentInlay(request) => crate::equipment_inlay::command(request),
        ClientCommand::EquipmentRecycle(request) => crate::equipment_recycle::command(request),
        ClientCommand::Attack { target_id } => encode_attack(target_id),
        ClientCommand::ForcedAttack { x, y } => encode_forced_attack(*x, *y),
        ClientCommand::Pickup { drop_id } => encode_pickup(drop_id),
        ClientCommand::ResourceAction {
            npc_id,
            interaction,
        } => encode_resource_action(npc_id, *interaction),
        ClientCommand::UseSkill {
            skill_id,
            target_id,
            target_x,
            target_y,
            client_action_id,
        } => encode_use_skill_with_action_id(
            skill_id,
            target_id,
            *target_x,
            *target_y,
            *client_action_id,
        ),
        ClientCommand::Trade { intent } => encode_trade_action(*intent),
        ClientCommand::TradeRequest { target_id } => encode_trade_request(target_id),
        ClientCommand::TradeInvitationDecision {
            partner_name,
            accept,
        } => encode_trade_invitation_decision(partner_name, *accept),
        ClientCommand::Team(command) => encode_team_command(command),
        ClientCommand::FriendAdd { name } => encode_friend_add(name),
        ClientCommand::FriendRemove { name } => encode_friend_remove(name),
        ClientCommand::FriendInspect { name } => encode_friend_inspect(name),
        ClientCommand::FriendInvitationDecision { requester, accept } => {
            encode_friend_decision(requester, *accept)
        }
        ClientCommand::FriendRelationSet {
            name,
            kind,
            present,
        } => encode_friend_relation_set(name, *kind, *present),
        ClientCommand::TaskCommand {
            task_id,
            kind,
            expected_revision,
        } => encode_task_command(task_id, *kind, *expected_revision),
        ClientCommand::TalkToNpc { npc_id } => encode_talk_to_npc(npc_id),
        ClientCommand::DialogueResponse {
            interaction_id,
            node_id,
            kind,
            choice_id,
            input_value,
        } => encode_dialogue_response(interaction_id, node_id, *kind, choice_id, input_value),
        ClientCommand::GuildInspect {
            client_request_id,
            target,
        } => encode_guild_inspect(*client_request_id, target),
        ClientCommand::GuildCreate {
            client_request_id,
            expected_revision,
            name,
        } => encode_guild_create(*client_request_id, *expected_revision, name),
        ClientCommand::GuildApply {
            client_request_id,
            expected_revision,
            officer,
        } => encode_guild_apply(*client_request_id, *expected_revision, officer),
        ClientCommand::GuildApplicationDecision {
            client_request_id,
            expected_revision,
            applicant,
            decision,
        } => encode_guild_application_decision(
            *client_request_id,
            *expected_revision,
            applicant,
            *decision,
        ),
        ClientCommand::GuildInvite {
            client_request_id,
            expected_revision,
            target,
        } => encode_guild_invite(*client_request_id, *expected_revision, target),
        ClientCommand::GuildInvitationDecision {
            client_request_id,
            expected_revision,
            guild_name,
            decision,
        } => encode_guild_invitation_decision(
            *client_request_id,
            *expected_revision,
            guild_name,
            *decision,
        ),
        ClientCommand::GuildPublishNotice {
            client_request_id,
            expected_revision,
            text,
        } => encode_guild_publish_notice(*client_request_id, *expected_revision, text),
        ClientCommand::GuildDeleteNotice {
            client_request_id,
            expected_revision,
            notice_id,
        } => encode_guild_delete_notice(*client_request_id, *expected_revision, *notice_id),
        ClientCommand::GuildAssignRank {
            client_request_id,
            expected_revision,
            target,
            rank,
        } => encode_guild_assign_rank(*client_request_id, *expected_revision, target, rank),
        ClientCommand::GuildAssignTitle {
            client_request_id,
            expected_revision,
            target,
            title,
        } => encode_guild_assign_title(*client_request_id, *expected_revision, target, title),
        ClientCommand::GuildKick {
            client_request_id,
            expected_revision,
            target,
            reason,
        } => encode_guild_kick(*client_request_id, *expected_revision, target, reason),
        ClientCommand::GuildLeave {
            client_request_id,
            expected_revision,
            reason,
        } => encode_guild_leave(*client_request_id, *expected_revision, reason),
        ClientCommand::GuildTransferMaster {
            client_request_id,
            expected_revision,
            target,
            reason,
        } => encode_guild_transfer_master(*client_request_id, *expected_revision, target, reason),
        ClientCommand::GuildDissolve {
            client_request_id,
            expected_revision,
            reason,
        } => encode_guild_dissolve(*client_request_id, *expected_revision, reason),
        ClientCommand::GuildDonate {
            client_request_id,
            expected_revision,
            gold,
        } => encode_guild_donate(*client_request_id, *expected_revision, *gold),
    }
}

/// Typed adapter for the declarative UI vocabulary. Unsupported and malformed
/// actions are explicit errors; there is no legacy JSON transport.
pub fn encode_ui_action(
    action: &str,
    argument: &str,
    index: u64,
) -> Result<Vec<u8>, UiActionEncodeError> {
    let command = ClientCommand::try_from(xlqy_core::ServerAction::Act {
        verb: action.into(),
        arg: argument.into(),
        idx: index,
    })?;
    Ok(encode_client_command(&command))
}
