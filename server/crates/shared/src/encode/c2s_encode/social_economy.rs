//! Inventory, economy, shop, vending, trade, team, friend, guild, and ranking C2S encoders.

use super::super::enum_maps::*;
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

pub(super) fn build_c2s<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    msg: &C2sMsg,
) -> (AnyC2s, WIPOffset<UnionWIPOffset>) {
    match msg {
        C2sMsg::Chat { channel, text, to, show } => {
            let t = fbb.create_string(text);
            let to = fbb.create_string(to);
            let show = (!show.is_empty()).then(|| fbb.create_string(show));
            let inner = C2sChat::create(
                fbb,
                &C2sChatArgs {
                    channel: Channel(*channel),
                    text: Some(t),
                    to: Some(to),
                    show,
                },
            );
            (AnyC2s::C2sChat, inner.as_union_value())
        }
        C2sMsg::Pickup { drop_id } => {
            let did = fbb.create_string(drop_id);
            let inner = C2sPickup::create(fbb, &C2sPickupArgs { drop_id: Some(did) });
            (AnyC2s::C2sPickup, inner.as_union_value())
        }
        C2sMsg::Equip { bag_slot } => {
            let inner = C2sEquip::create(
                fbb,
                &C2sEquipArgs {
                    bag_slot: *bag_slot,
                },
            );
            (AnyC2s::C2sEquip, inner.as_union_value())
        }
        C2sMsg::Unequip { equip_slot } => {
            let inner = C2sUnequip::create(
                fbb,
                &C2sUnequipArgs {
                    equip_slot: *equip_slot,
                },
            );
            (AnyC2s::C2sUnequip, inner.as_union_value())
        }
        C2sMsg::UseItem { container, slot } => {
            let inner = C2sUseItem::create(
                fbb,
                &C2sUseItemArgs {
                    slot: *slot,
                    container: GenItemContainer(*container as u8),
                    quantity: 1,
                },
            );
            (AnyC2s::C2sUseItem, inner.as_union_value())
        }
        C2sMsg::UseItemMany {
            container,
            slot,
            quantity,
        } => {
            let inner = C2sUseItem::create(
                fbb,
                &C2sUseItemArgs {
                    slot: *slot,
                    container: GenItemContainer(*container as u8),
                    quantity: *quantity,
                },
            );
            (AnyC2s::C2sUseItem, inner.as_union_value())
        }
        C2sMsg::DropItem {
            bag_slot,
            quantity,
            discard_guard,
        } => {
            let inner = C2sDropItem::create(
                fbb,
                &C2sDropItemArgs {
                    discard_guard: *discard_guard,
                    bag_slot: *bag_slot,
                    quantity: *quantity,
                },
            );
            (AnyC2s::C2sDropItem, inner.as_union_value())
        }
        C2sMsg::Craft {
            discard_guard,
            action,
            recipe,
            quantity,
        } => {
            let operation = crate::models::CraftOperation::from_u8(*action)
                .map(crate::models::CraftOperation::source_name)
                .unwrap_or_default();
            let operation = fbb.create_string(operation);
            let recipe_value = fbb.create_string(recipe);
            let legacy_recipe = fbb.create_string(recipe);
            let inner = C2sCraft::create(
                fbb,
                &C2sCraftArgs {
                    discard_guard: *discard_guard,
                    operation: Some(operation),
                    output_item: Some(legacy_recipe),
                    action: *action,
                    recipe: Some(recipe_value),
                    quantity: *quantity,
                    prompt: false,
                },
            );
            (AnyC2s::C2sCraft, inner.as_union_value())
        }
        C2sMsg::CraftPrompt { action } => {
            let inner = C2sCraft::create(
                fbb,
                &C2sCraftArgs {
                    action: *action,
                    quantity: 1,
                    prompt: true,
                    ..Default::default()
                },
            );
            (AnyC2s::C2sCraft, inner.as_union_value())
        }
        C2sMsg::OpenShop {
            shop_id,
            npc_id,
            cash_menu,
        } => {
            let shop_id = fbb.create_string(shop_id);
            let npc_id = fbb.create_string(npc_id);
            let inner = C2sOpenShop::create(
                fbb,
                &C2sOpenShopArgs {
                    shop_id: Some(shop_id),
                    npc_id: Some(npc_id),
                    cash_menu: *cash_menu,
                },
            );
            (AnyC2s::C2sOpenShop, inner.as_union_value())
        }
        C2sMsg::BuyItem {
            shop_id,
            npc_id,
            item_name,
            quantity,
        } => {
            let shop_id = fbb.create_string(shop_id);
            let npc_id = fbb.create_string(npc_id);
            let item_name = fbb.create_string(item_name);
            let inner = C2sBuyItem::create(
                fbb,
                &C2sBuyItemArgs {
                    shop_id: Some(shop_id),
                    npc_id: Some(npc_id),
                    item_name: Some(item_name),
                    quantity: *quantity,
                },
            );
            (AnyC2s::C2sBuyItem, inner.as_union_value())
        }
        C2sMsg::SellItem {
            shop_id,
            npc_id,
            bag_slot,
            quantity,
        } => {
            let shop_id = fbb.create_string(shop_id);
            let npc_id = fbb.create_string(npc_id);
            let inner = C2sSellItem::create(
                fbb,
                &C2sSellItemArgs {
                    shop_id: Some(shop_id),
                    npc_id: Some(npc_id),
                    bag_slot: *bag_slot,
                    quantity: *quantity,
                },
            );
            (AnyC2s::C2sSellItem, inner.as_union_value())
        }
        C2sMsg::TransferStoreGold { amount } => {
            let inner =
                C2sTransferStoreGold::create(fbb, &C2sTransferStoreGoldArgs { amount: *amount });
            (AnyC2s::C2sTransferStoreGold, inner.as_union_value())
        }
        C2sMsg::DiscardGold { amount } => {
            let inner = C2sDiscardGold::create(fbb, &C2sDiscardGoldArgs { amount: *amount });
            (AnyC2s::C2sDiscardGold, inner.as_union_value())
        }
        C2sMsg::ItemService {
            service,
            container,
            slot,
            all_items,
            shop_id,
            npc_id,
        } => {
            let shop_id = fbb.create_string(shop_id);
            let npc_id = fbb.create_string(npc_id);
            let inner = C2sItemService::create(
                fbb,
                &C2sItemServiceArgs {
                    service: GenItemService(*service as u8),
                    container: GenItemContainer(*container as u8),
                    slot: *slot,
                    all_items: *all_items,
                    shop_id: Some(shop_id),
                    npc_id: Some(npc_id),
                },
            );
            (AnyC2s::C2sItemService, inner.as_union_value())
        }
        C2sMsg::ItemCommand {
            discard_guard,
            command,
            container,
            slot,
            value,
        } => {
            let value = fbb.create_string(value);
            let inner = C2sItemCommand::create(
                fbb,
                &C2sItemCommandArgs {
                    discard_guard: *discard_guard,
                    command: GenItemCommand(*command as u8),
                    container: GenItemContainer(*container as u8),
                    slot: *slot,
                    value: Some(value),
                },
            );
            (AnyC2s::C2sItemCommand, inner.as_union_value())
        }
        C2sMsg::VendingCommand {
            command,
            target_id,
            slot,
            unit_price,
            advertisement,
        } => {
            let target_id = fbb.create_string(target_id);
            let advertisement = fbb.create_string(advertisement);
            let inner = C2sVendingCommand::create(
                fbb,
                &C2sVendingCommandArgs {
                    command: GenVendingCommand(*command as u8),
                    target_id: Some(target_id),
                    slot: *slot,
                    unit_price: *unit_price,
                    advertisement: Some(advertisement),
                },
            );
            (AnyC2s::C2sVendingCommand, inner.as_union_value())
        }
        C2sMsg::BuyVendingItem {
            seller_id,
            slot,
            quantity,
            expected_unit_price,
        } => {
            let seller_id = fbb.create_string(seller_id);
            let inner = C2sBuyVendingItem::create(
                fbb,
                &C2sBuyVendingItemArgs {
                    seller_id: Some(seller_id),
                    slot: *slot,
                    quantity: *quantity,
                    expected_unit_price: *expected_unit_price,
                },
            );
            (AnyC2s::C2sBuyVendingItem, inner.as_union_value())
        }
        C2sMsg::TradeCommand {
            command,
            target_id,
            partner_name,
            bag_slot,
            offer_slot,
            gold,
        } => {
            let target_id = fbb.create_string(target_id);
            let partner_name = fbb.create_string(partner_name);
            let inner = C2sTradeCommand::create(
                fbb,
                &C2sTradeCommandArgs {
                    command: GenTradeCommand(*command as u8),
                    target_id: Some(target_id),
                    partner_name: Some(partner_name),
                    bag_slot: *bag_slot,
                    offer_slot: *offer_slot,
                    gold: *gold,
                },
            );
            (AnyC2s::C2sTradeCommand, inner.as_union_value())
        }
        C2sMsg::MoveItem {
            from_container,
            from_slot,
            to_container,
            to_slot,
        } => {
            let inner = C2sMoveItem::create(
                fbb,
                &C2sMoveItemArgs {
                    from_container: GenItemContainer(*from_container as u8),
                    from_slot: *from_slot,
                    to_container: GenItemContainer(*to_container as u8),
                    to_slot: *to_slot,
                },
            );
            (AnyC2s::C2sMoveItem, inner.as_union_value())
        }
        C2sMsg::SortBag => {
            let inner = C2sSortBag::create(fbb, &C2sSortBagArgs {});
            (AnyC2s::C2sSortBag, inner.as_union_value())
        }
        C2sMsg::StoreBatch { deposit, picks } => {
            let (slots, guards): (Vec<_>, Vec<_>) = picks.iter().copied().unzip();
            let slots = Some(fbb.create_vector(&slots));
            let guards = Some(fbb.create_vector(&guards));
            let inner = C2sStoreBatch::create(fbb, &C2sStoreBatchArgs { deposit: *deposit, slots, guards });
            (AnyC2s::C2sStoreBatch, inner.as_union_value())
        }
        C2sMsg::SplitItem {
            from_slot,
            quantity,
            to_slot,
        } => {
            let inner = C2sSplitItem::create(
                fbb,
                &C2sSplitItemArgs {
                    from_slot: *from_slot,
                    quantity: *quantity,
                    to_slot: *to_slot,
                },
            );
            (AnyC2s::C2sSplitItem, inner.as_union_value())
        }
        C2sMsg::TeamInvite { target } => {
            let t = fbb.create_string(target);
            let inner = C2sTeamInvite::create(fbb, &C2sTeamInviteArgs { target: Some(t) });
            (AnyC2s::C2sTeamInvite, inner.as_union_value())
        }
        C2sMsg::TeamAccept { leader } => {
            let l = fbb.create_string(leader);
            let inner = C2sTeamAccept::create(fbb, &C2sTeamAcceptArgs { leader: Some(l) });
            (AnyC2s::C2sTeamAccept, inner.as_union_value())
        }
        C2sMsg::TeamLeave => {
            let inner = C2sTeamLeave::create(fbb, &C2sTeamLeaveArgs {});
            (AnyC2s::C2sTeamLeave, inner.as_union_value())
        }
        C2sMsg::TeamKick { target } => {
            let t = fbb.create_string(target);
            let inner = C2sTeamKick::create(fbb, &C2sTeamKickArgs { target: Some(t) });
            (AnyC2s::C2sTeamKick, inner.as_union_value())
        }
        C2sMsg::TeamControl { kind, target, mode } => {
            let target = fbb.create_string(target);
            let inner = C2sTeamControl::create(
                fbb,
                &C2sTeamControlArgs {
                    kind: GenTeamControlKind(*kind as u8),
                    target: Some(target),
                    mode: *mode,
                },
            );
            (AnyC2s::C2sTeamControl, inner.as_union_value())
        }
        C2sMsg::FriendAdd { name } => {
            let n = fbb.create_string(name);
            let inner = C2sFriendAdd::create(fbb, &C2sFriendAddArgs { name: Some(n) });
            (AnyC2s::C2sFriendAdd, inner.as_union_value())
        }
        C2sMsg::FriendRemove { name } => {
            let n = fbb.create_string(name);
            let inner = C2sFriendRemove::create(fbb, &C2sFriendRemoveArgs { name: Some(n) });
            (AnyC2s::C2sFriendRemove, inner.as_union_value())
        }
        C2sMsg::FriendInspect { name } => {
            let name = fbb.create_string(name);
            let inner = C2sFriendInspect::create(fbb, &C2sFriendInspectArgs { name: Some(name) });
            (AnyC2s::C2sFriendInspect, inner.as_union_value())
        }
        C2sMsg::FriendDecision { requester, accept } => {
            let requester = fbb.create_string(requester);
            let inner = C2sFriendDecision::create(
                fbb,
                &C2sFriendDecisionArgs {
                    requester: Some(requester),
                    accept: *accept,
                },
            );
            (AnyC2s::C2sFriendDecision, inner.as_union_value())
        }
        C2sMsg::FriendRelationSet {
            name,
            kind,
            present,
        } => {
            let name = fbb.create_string(name);
            let inner = C2sFriendRelationSet::create(
                fbb,
                &C2sFriendRelationSetArgs {
                    name: Some(name),
                    kind: match kind {
                        crate::models::FriendRelationKind::Enemy => GenFriendRelationKind::Enemy,
                        crate::models::FriendRelationKind::Blocked => {
                            GenFriendRelationKind::Blocked
                        }
                    },
                    present: *present,
                },
            );
            (AnyC2s::C2sFriendRelationSet, inner.as_union_value())
        }
        C2sMsg::Duel { target } => {
            let t = fbb.create_string(target);
            let inner = C2sDuel::create(fbb, &C2sDuelArgs { target: Some(t) });
            (AnyC2s::C2sDuel, inner.as_union_value())
        }
        C2sMsg::GuildInspect {
            client_request_id,
            target,
        } => {
            let target = fbb.create_string(target);
            let inner = assistant_gen::C2sGuildInspect::create(
                fbb,
                &assistant_gen::C2sGuildInspectArgs {
                    client_request_id: *client_request_id,
                    target: Some(target),
                },
            );
            (AnyC2s::C2sGuildInspect, inner.as_union_value())
        }
        C2sMsg::GuildCreate {
            client_request_id,
            expected_revision,
            name,
        } => {
            let name = fbb.create_string(name);
            let inner = C2sGuildCreate::create(
                fbb,
                &C2sGuildCreateArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    name: Some(name),
                },
            );
            (AnyC2s::C2sGuildCreate, inner.as_union_value())
        }
        C2sMsg::GuildApply {
            client_request_id,
            expected_revision,
            officer,
        } => {
            let officer = fbb.create_string(officer);
            let inner = assistant_gen::C2sGuildApply::create(
                fbb,
                &assistant_gen::C2sGuildApplyArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    officer: Some(officer),
                },
            );
            (AnyC2s::C2sGuildApply, inner.as_union_value())
        }
        C2sMsg::GuildApplicationDecision {
            client_request_id,
            expected_revision,
            applicant,
            decision,
        } => {
            let applicant = fbb.create_string(applicant);
            let inner = assistant_gen::C2sGuildApplicationDecision::create(
                fbb,
                &assistant_gen::C2sGuildApplicationDecisionArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    applicant: Some(applicant),
                    decision: gen_guild_decision(*decision),
                },
            );
            (AnyC2s::C2sGuildApplicationDecision, inner.as_union_value())
        }
        C2sMsg::GuildInvite {
            client_request_id,
            expected_revision,
            target,
        } => {
            let target = fbb.create_string(target);
            let inner = C2sGuildInvite::create(
                fbb,
                &C2sGuildInviteArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    target: Some(target),
                },
            );
            (AnyC2s::C2sGuildInvite, inner.as_union_value())
        }
        C2sMsg::GuildInvitationDecision {
            client_request_id,
            expected_revision,
            guild_name,
            decision,
        } => {
            let guild_name = fbb.create_string(guild_name);
            let inner = assistant_gen::C2sGuildInvitationDecision::create(
                fbb,
                &assistant_gen::C2sGuildInvitationDecisionArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    guild_name: Some(guild_name),
                    decision: gen_guild_decision(*decision),
                },
            );
            (AnyC2s::C2sGuildInvitationDecision, inner.as_union_value())
        }
        C2sMsg::GuildPublishNotice {
            client_request_id,
            expected_revision,
            text,
        } => {
            let text = fbb.create_string(text);
            let inner = assistant_gen::C2sGuildPublishNotice::create(
                fbb,
                &assistant_gen::C2sGuildPublishNoticeArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    text: Some(text),
                },
            );
            (AnyC2s::C2sGuildPublishNotice, inner.as_union_value())
        }
        C2sMsg::GuildDeleteNotice {
            client_request_id,
            expected_revision,
            notice_id,
        } => {
            let inner = assistant_gen::C2sGuildDeleteNotice::create(
                fbb,
                &assistant_gen::C2sGuildDeleteNoticeArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    notice_id: *notice_id,
                },
            );
            (AnyC2s::C2sGuildDeleteNotice, inner.as_union_value())
        }
        C2sMsg::GuildAssignRank {
            client_request_id,
            expected_revision,
            target,
            rank,
        } => {
            let target = fbb.create_string(target);
            let rank = fbb.create_string(rank);
            let inner = assistant_gen::C2sGuildAssignRank::create(
                fbb,
                &assistant_gen::C2sGuildAssignRankArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    target: Some(target),
                    rank: Some(rank),
                },
            );
            (AnyC2s::C2sGuildAssignRank, inner.as_union_value())
        }
        C2sMsg::GuildAssignTitle {
            client_request_id,
            expected_revision,
            target,
            title,
        } => {
            let target = fbb.create_string(target);
            let title = fbb.create_string(title);
            let inner = assistant_gen::C2sGuildAssignTitle::create(
                fbb,
                &assistant_gen::C2sGuildAssignTitleArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    target: Some(target),
                    title: Some(title),
                },
            );
            (AnyC2s::C2sGuildAssignTitle, inner.as_union_value())
        }
        C2sMsg::GuildLeave {
            client_request_id,
            expected_revision,
            reason,
        } => {
            let reason = fbb.create_string(reason);
            let inner = C2sGuildLeave::create(
                fbb,
                &C2sGuildLeaveArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    reason: Some(reason),
                },
            );
            (AnyC2s::C2sGuildLeave, inner.as_union_value())
        }
        C2sMsg::GuildKick {
            client_request_id,
            expected_revision,
            target,
            reason,
        } => {
            let target = fbb.create_string(target);
            let reason = fbb.create_string(reason);
            let inner = C2sGuildKick::create(
                fbb,
                &C2sGuildKickArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    target: Some(target),
                    reason: Some(reason),
                },
            );
            (AnyC2s::C2sGuildKick, inner.as_union_value())
        }
        C2sMsg::GuildTransferMaster {
            client_request_id,
            expected_revision,
            target,
            reason,
        } => {
            let target = fbb.create_string(target);
            let reason = fbb.create_string(reason);
            let inner = assistant_gen::C2sGuildTransferMaster::create(
                fbb,
                &assistant_gen::C2sGuildTransferMasterArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    target: Some(target),
                    reason: Some(reason),
                },
            );
            (AnyC2s::C2sGuildTransferMaster, inner.as_union_value())
        }
        C2sMsg::GuildDissolve {
            client_request_id,
            expected_revision,
            reason,
        } => {
            let reason = fbb.create_string(reason);
            let inner = assistant_gen::C2sGuildDissolve::create(
                fbb,
                &assistant_gen::C2sGuildDissolveArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    reason: Some(reason),
                },
            );
            (AnyC2s::C2sGuildDissolve, inner.as_union_value())
        }
        C2sMsg::GuildDonate {
            client_request_id,
            expected_revision,
            gold,
        } => {
            let inner = C2sGuildDonate::create(
                fbb,
                &C2sGuildDonateArgs {
                    client_request_id: *client_request_id,
                    expected_revision: *expected_revision,
                    gold: *gold,
                },
            );
            (AnyC2s::C2sGuildDonate, inner.as_union_value())
        }
        C2sMsg::Marry { partner } => {
            let partner = fbb.create_string(partner);
            let inner = C2sMarry::create(
                fbb,
                &C2sMarryArgs {
                    partner: Some(partner),
                },
            );
            (AnyC2s::C2sMarry, inner.as_union_value())
        }
        C2sMsg::MarryAccept { partner } => {
            let partner = fbb.create_string(partner);
            let inner = C2sMarryAccept::create(
                fbb,
                &C2sMarryAcceptArgs {
                    partner: Some(partner),
                },
            );
            (AnyC2s::C2sMarryAccept, inner.as_union_value())
        }
        C2sMsg::Divorce => {
            let inner = C2sDivorce::create(fbb, &C2sDivorceArgs {});
            (AnyC2s::C2sDivorce, inner.as_union_value())
        }
        C2sMsg::Ascend { path } => {
            let inner = C2sAscend::create(fbb, &C2sAscendArgs { path: *path });
            (AnyC2s::C2sAscend, inner.as_union_value())
        }
        C2sMsg::TopTenRequest { category } => {
            let inner = C2sTopTenRequest::create(
                fbb,
                &C2sTopTenRequestArgs {
                    category: *category,
                },
            );
            (AnyC2s::C2sTopTenRequest, inner.as_union_value())
        }
        _ => unreachable!("dispatched by c2s_encode::build_c2s_into"),
    }
}
