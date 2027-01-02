use super::c2s_basic::finish_c2s;
use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::FlatBufferBuilder;
use xlqy_core::world::ShopItemService;
use xlqy_core::VendingCommand;

pub fn encode_vending_command(
    command: VendingCommand,
    target_id: &str,
    slot: u8,
    unit_price: u64,
    advertisement: &str,
) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let target_id = builder.create_string(target_id);
    let advertisement = builder.create_string(advertisement);
    let message = p::C2sVendingCommand::create(
        &mut builder,
        &p::C2sVendingCommandArgs {
            command: p::VendingCommand(command as u8),
            target_id: Some(target_id),
            slot,
            unit_price,
            advertisement: Some(advertisement),
        },
    );
    finish_c2s(
        builder,
        p::AnyC2s::C2sVendingCommand,
        message.as_union_value(),
    )
}

pub fn encode_buy_vending_item(
    seller_id: &str,
    slot: u8,
    quantity: u16,
    expected_unit_price: u64,
) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let seller_id = builder.create_string(seller_id);
    let message = p::C2sBuyVendingItem::create(
        &mut builder,
        &p::C2sBuyVendingItemArgs {
            seller_id: Some(seller_id),
            slot,
            quantity,
            expected_unit_price,
        },
    );
    finish_c2s(
        builder,
        p::AnyC2s::C2sBuyVendingItem,
        message.as_union_value(),
    )
}

pub fn encode_item_service(
    service: ShopItemService,
    container: u8,
    slot: u16,
    all_items: bool,
    shop_id: &str,
    npc_id: &str,
) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let shop_id = builder.create_string(shop_id);
    let npc_id = builder.create_string(npc_id);
    let service = match service {
        ShopItemService::Repair => p::ItemService::Repair,
    };
    let message = p::C2sItemService::create(
        &mut builder,
        &p::C2sItemServiceArgs {
            service,
            container: p::ItemContainer(container),
            slot,
            all_items,
            shop_id: Some(shop_id),
            npc_id: Some(npc_id),
        },
    );
    finish_c2s(builder, p::AnyC2s::C2sItemService, message.as_union_value())
}

pub fn encode_craft(action: u8, recipe: &str, quantity: u8, discard_guard: u64) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let recipe = b.create_string(recipe);
    let message = p::C2sCraft::create(
        &mut b,
        &p::C2sCraftArgs {
            discard_guard,
            action,
            recipe: Some(recipe),
            quantity,
            ..Default::default()
        },
    );
    finish_c2s(b, p::AnyC2s::C2sCraft, message.as_union_value())
}

/// The 炼化/升华 cost-confirm request (`C2sCraft.prompt`).
pub fn encode_craft_prompt(action: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let message = p::C2sCraft::create(
        &mut b,
        &p::C2sCraftArgs {
            action,
            quantity: 1,
            prompt: true,
            ..Default::default()
        },
    );
    finish_c2s(b, p::AnyC2s::C2sCraft, message.as_union_value())
}

pub fn encode_drop_item(bag_slot: u16, quantity: u16, discard_guard: u64) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sDropItem::create(
        &mut b,
        &p::C2sDropItemArgs {
            bag_slot,
            quantity,
            discard_guard,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sDropItem, m.as_union_value())
}

pub fn encode_sort_bag() -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sSortBag::create(&mut b, &p::C2sSortBagArgs {});
    finish_c2s(b, p::AnyC2s::C2sSortBag, m.as_union_value())
}

pub fn encode_split_item(from_slot: u16, quantity: u16, to_slot: u16) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let args = p::C2sSplitItemArgs {
        from_slot,
        quantity,
        to_slot,
    };
    let m = p::C2sSplitItem::create(&mut b, &args);
    finish_c2s(b, p::AnyC2s::C2sSplitItem, m.as_union_value())
}

pub fn encode_item_command(
    command: u8,
    container: u8,
    slot: u16,
    value: &str,
    discard_guard: u64,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let value = (!value.is_empty()).then(|| b.create_string(value));
    let cmd = match command {
        1 => p::ItemCommand::Bind,
        2 => p::ItemCommand::RenamePet,
        3 => p::ItemCommand::Lock,
        4 => p::ItemCommand::Unlock,
        5 => p::ItemCommand::ReleasePet,
        6 => p::ItemCommand::Destroy,
        _ => p::ItemCommand::ItemCommandUnspecified,
    };
    let cont = match container {
        1 => p::ItemContainer::Equip,
        2 => p::ItemContainer::Cursor,
        _ => p::ItemContainer::Bag,
    };
    let m = p::C2sItemCommand::create(
        &mut b,
        &p::C2sItemCommandArgs {
            discard_guard,
            command: cmd,
            container: cont,
            slot,
            value,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sItemCommand, m.as_union_value())
}

pub fn encode_use_bag_item(slot: u16) -> Vec<u8> {
    encode_use_bag_items(slot, 1)
}

/// 批量使用: use `quantity` of the stack in one command.
pub fn encode_use_bag_items(slot: u16, quantity: u16) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sUseItem::create(
        &mut b,
        &p::C2sUseItemArgs {
            slot,
            container: p::ItemContainer::Bag,
            quantity,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sUseItem, m.as_union_value())
}

pub fn encode_use_quick_item(slot: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sUseItem::create(
        &mut b,
        &p::C2sUseItemArgs {
            slot: u16::from(slot),
            container: p::ItemContainer::Quick,
            quantity: 1,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sUseItem, m.as_union_value())
}

/// Request one authoritative source portal by its catalogue identity.
///
/// Region traversal still requires the server-owned player position to be
/// inside the original trap quad; encoding the identity here does not bypass
/// any portal, task, currency, or destination validation.
pub fn encode_use_portal(portal_id: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let portal_id = b.create_string(portal_id);
    let message = p::C2sUsePortal::create(
        &mut b,
        &p::C2sUsePortalArgs {
            portal_id: Some(portal_id),
            ..Default::default()
        },
    );
    finish_c2s(b, p::AnyC2s::C2sUsePortal, message.as_union_value())
}

pub fn encode_set_portrait(portrait: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sSetPortrait::create(&mut b, &p::C2sSetPortraitArgs { portrait });
    finish_c2s(b, p::AnyC2s::C2sSetPortrait, m.as_union_value())
}

pub fn encode_upgrade_skill(skill_id: &str) -> Vec<u8> {
    encode_skill_command(p::SkillCommandKind::Upgrade, skill_id, 0)
}

pub fn encode_clear_quick_skill(skill_id: &str) -> Vec<u8> {
    encode_skill_command(p::SkillCommandKind::ClearQuick, skill_id, 0)
}

pub fn encode_assign_quick_skill(skill_id: &str, slot: u8) -> Vec<u8> {
    encode_skill_command(p::SkillCommandKind::AssignQuick, skill_id, slot)
}

pub(super) fn encode_skill_command(kind: p::SkillCommandKind, skill_id: &str, slot: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let skill_id = b.create_string(skill_id);
    let m = p::C2sSkillCommand::create(
        &mut b,
        &p::C2sSkillCommandArgs {
            kind,
            skill_id: Some(skill_id),
            slot,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sSkillCommand, m.as_union_value())
}

pub use crate::attack::{encode_attack, encode_forced_attack};

pub fn encode_pickup(drop_id: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let drop_id = b.create_string(drop_id);
    let message = p::C2sPickup::create(
        &mut b,
        &p::C2sPickupArgs {
            drop_id: Some(drop_id),
        },
    );
    finish_c2s(b, p::AnyC2s::C2sPickup, message.as_union_value())
}

pub fn encode_use_skill(skill_id: &str, target_id: &str, target_x: u16, target_y: u16) -> Vec<u8> {
    encode_use_skill_with_action_id(skill_id, target_id, target_x, target_y, 0)
}

pub fn encode_use_skill_with_action_id(
    skill_id: &str,
    target_id: &str,
    target_x: u16,
    target_y: u16,
    client_action_id: u64,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let skill_id = b.create_string(skill_id);
    let target_id = b.create_string(target_id);
    let empty = b.create_string("");
    let m = p::C2sUseSkill::create(
        &mut b,
        &p::C2sUseSkillArgs {
            skill_name: Some(empty),
            target_type: 0,
            target_id: Some(target_id),
            target_x,
            target_y,
            skill_id: Some(skill_id),
            client_action_id,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sUseSkill, m.as_union_value())
}

pub fn encode_debug_actor_bars(
    template_id: &str,
    pet_combat: bool,
    lethal_preview: bool,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let template_id = b.create_string(template_id);
    let message = p::C2sDebugActorBars::create(
        &mut b,
        &p::C2sDebugActorBarsArgs {
            template_id: Some(template_id),
            pet_combat,
            lethal_preview,
            engage_existing_actor: false,
            expected_actor_id: None,
            expected_actor_x: 0,
            expected_actor_y: 0,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sDebugActorBars, message.as_union_value())
}

/// Debug-only second phase: arm an existing standing showcase actor without
/// respawning it or changing the player, pet, or actor coordinates.
pub fn encode_debug_engage_existing_actor(actor_id: &str, x: u16, y: u16) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let actor_id = b.create_string(actor_id);
    let message = p::C2sDebugActorBars::create(
        &mut b,
        &p::C2sDebugActorBarsArgs {
            template_id: None,
            pet_combat: false,
            lethal_preview: false,
            engage_existing_actor: true,
            expected_actor_id: Some(actor_id),
            expected_actor_x: x,
            expected_actor_y: y,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sDebugActorBars, message.as_union_value())
}

pub fn encode_debug_skill_fixture(skill_id: &str, level: u8, player_dead: bool) -> Vec<u8> {
    encode_debug_skill_state_fixture(skill_id, level, player_dead, 90, true)
}

pub fn encode_debug_skill_state_fixture(
    skill_id: &str,
    level: u8,
    player_dead: bool,
    player_level: u8,
    learned: bool,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let skill_id = b.create_string(skill_id);
    let message = p::C2sDebugSkillFixture::create(
        &mut b,
        &p::C2sDebugSkillFixtureArgs {
            skill_id: Some(skill_id),
            level: level.max(1),
            player_dead,
            player_level: player_level.max(1),
            learned,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sDebugSkillFixture, message.as_union_value())
}
