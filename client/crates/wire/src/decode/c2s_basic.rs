use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::FlatBufferBuilder;
use xlqy_app::CommandError;

pub(crate) fn finish_c2s(
    mut b: FlatBufferBuilder,
    msg_type: p::AnyC2s,
    msg: flatbuffers::WIPOffset<flatbuffers::UnionWIPOffset>,
) -> Vec<u8> {
    let w = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type,
            msg: Some(msg),
        },
    );
    // decode_c2s uses size_prefixed_root → the payload itself must be size-prefixed
    // (the transport then wraps this in its own [u32 LE len] frame).
    b.finish_size_prefixed(w, None);
    b.finished_data().to_vec()
}

pub fn encode_chat(channel: u8, text: &str, to: &str, show: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let text = b.create_string(text);
    let to = b.create_string(to);
    let show = (!show.is_empty()).then(|| b.create_string(show));
    let message = p::C2sChat::create(
        &mut b,
        &p::C2sChatArgs {
            channel: p::Channel(channel),
            text: Some(text),
            to: Some(to),
            show,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sChat, message.as_union_value())
}

/// C2s `Login` (dev server auto-registers on first login). Plain payload.
/// `client` names the client kind (graphical or web); a login from a known
/// client kind takes over a live session of the same account.
pub fn encode_login(
    account: &str,
    password: &str,
    version: u32,
    client: xlqy_core::OnlineClient,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let acc = b.create_string(account);
    let pw = b.create_string(password);
    let m = p::C2sLogin::create(
        &mut b,
        &p::C2sLoginArgs {
            inventory_deltas: true,
            account: Some(acc),
            password: Some(pw),
            version,
            client_kind: p::ClientKind(client.wire_value()), ..Default::default() // no locale = zh
        },
    );
    finish_c2s(b, p::AnyC2s::C2sLogin, m.as_union_value())
}

/// Fetch one authoritative map over the game transport. IDs are connection-
/// global and nonzero; the server validates the map against its catalogue.
pub fn encode_map_request(request_id: u64, map: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let map = b.create_string(map);
    let m = p::C2sMapRequest::create(
        &mut b,
        &p::C2sMapRequestArgs {
            request_id,
            map: Some(map),
        },
    );
    finish_c2s(b, p::AnyC2s::C2sMapRequest, m.as_union_value())
}

/// Query the authoritative source path on the same ordered game transport.
/// `strict_source` is required for remote actor manual paths, which must not
/// silently use the local click-to-walk straight-line fallback.
pub fn encode_path_request(
    request_id: u64,
    map: &str,
    start: (u16, u16),
    end: (u16, u16),
    mounted: bool,
    strict_source: bool,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let map = b.create_string(map);
    let start = p::MapCoord::new(i32::from(start.0), i32::from(start.1));
    let end = p::MapCoord::new(i32::from(end.0), i32::from(end.1));
    let m = p::C2sPathRequest::create(
        &mut b,
        &p::C2sPathRequestArgs {
            request_id,
            map: Some(map),
            start: Some(&start),
            end: Some(&end),
            mounted,
            strict_source,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sPathRequest, m.as_union_value())
}

/// C2s `Move` (walk to tile).
pub fn encode_move(dest_x: u16, dest_y: u16) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sMove::create(&mut b, &p::C2sMoveArgs { dest_x, dest_y });
    finish_c2s(b, p::AnyC2s::C2sMove, m.as_union_value())
}

/// C2s `Run`: starts the source-compatible movement lifecycle.
pub fn encode_run(x: u16, y: u16, dest_x: u16, dest_y: u16, speed: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sRun::create(
        &mut b,
        &p::C2sRunArgs {
            x,
            y,
            dest_x,
            dest_y,
            speed,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sRun, m.as_union_value())
}

/// C2s `Stand`: ends the source-compatible movement lifecycle.
pub fn encode_stand(
    x: u16,
    y: u16,
    direction: u8,
    appearance_action: u8,
    contact_name: &str,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let contact_name = b.create_string(contact_name);
    let m = p::C2sStand::create(
        &mut b,
        &p::C2sStandArgs {
            x,
            y,
            direction: direction % 8,
            appearance_action,
            contact_name: Some(contact_name),
        },
    );
    finish_c2s(b, p::AnyC2s::C2sStand, m.as_union_value())
}

pub fn encode_set_mount(mounted: bool) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sSetMount::create(&mut b, &p::C2sSetMountArgs { mounted });
    finish_c2s(b, p::AnyC2s::C2sSetMount, m.as_union_value())
}

pub fn encode_sit() -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sSit::create(&mut b, &p::C2sSitArgs {});
    finish_c2s(b, p::AnyC2s::C2sSit, m.as_union_value())
}

pub fn encode_revive(method: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sRevive::create(&mut b, &p::C2sReviveArgs { method });
    finish_c2s(b, p::AnyC2s::C2sRevive, m.as_union_value())
}

pub fn encode_set_pk_mode(mode: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sSetPkMode::create(
        &mut b,
        &p::C2sSetPkModeArgs {
            mode: i32::from(mode),
        },
    );
    finish_c2s(b, p::AnyC2s::C2sSetPkMode, m.as_union_value())
}

pub fn encode_quit() -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sQuit::create(&mut b, &p::C2sQuitArgs {});
    finish_c2s(b, p::AnyC2s::C2sQuit, m.as_union_value())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiActionEncodeError {
    InvalidIndex { action: String, value: u64 },
    InvalidArgument { action: String, value: String },
    UnsupportedAction { action: String },
}

impl From<CommandError> for UiActionEncodeError {
    fn from(error: CommandError) -> Self {
        match error {
            CommandError::InvalidIndex { verb, value } => Self::InvalidIndex {
                action: verb,
                value,
            },
            CommandError::InvalidArgument { verb, value } => Self::InvalidArgument {
                action: verb,
                value,
            },
            CommandError::UnsupportedAction { verb } => Self::UnsupportedAction { action: verb },
        }
    }
}

pub fn encode_alloc_stat(stat: &str, points: i32) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let stat = b.create_string(stat);
    let m = p::C2sAllocStat::create(
        &mut b,
        &p::C2sAllocStatArgs {
            stat: Some(stat),
            points,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sAllocStat, m.as_union_value())
}

pub fn encode_equip(bag_slot: u16) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sEquip::create(&mut b, &p::C2sEquipArgs { bag_slot });
    finish_c2s(b, p::AnyC2s::C2sEquip, m.as_union_value())
}

pub fn encode_unequip(equip_slot: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sUnequip::create(&mut b, &p::C2sUnequipArgs { equip_slot });
    finish_c2s(b, p::AnyC2s::C2sUnequip, m.as_union_value())
}

pub fn encode_move_bag_item(from_slot: u16, to_slot: u16) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sMoveItem::create(
        &mut b,
        &p::C2sMoveItemArgs {
            from_container: p::ItemContainer::Bag,
            from_slot,
            to_container: p::ItemContainer::Bag,
            to_slot,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sMoveItem, m.as_union_value())
}

pub fn encode_move_item(
    from_container: u8,
    from_slot: u16,
    to_container: u8,
    to_slot: u16,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let message = p::C2sMoveItem::create(
        &mut b,
        &p::C2sMoveItemArgs {
            from_container: p::ItemContainer(from_container),
            from_slot,
            to_container: p::ItemContainer(to_container),
            to_slot,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sMoveItem, message.as_union_value())
}

pub fn encode_transfer_store_gold(amount: i64) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let message =
        p::C2sTransferStoreGold::create(&mut builder, &p::C2sTransferStoreGoldArgs { amount });
    finish_c2s(
        builder,
        p::AnyC2s::C2sTransferStoreGold,
        message.as_union_value(),
    )
}

pub fn encode_open_shop(shop_id: &str, npc_id: &str, cash_menu: bool) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let shop_id = builder.create_string(shop_id);
    let npc_id = builder.create_string(npc_id);
    let message = p::C2sOpenShop::create(
        &mut builder,
        &p::C2sOpenShopArgs {
            shop_id: Some(shop_id),
            npc_id: Some(npc_id),
            cash_menu,
        },
    );
    finish_c2s(builder, p::AnyC2s::C2sOpenShop, message.as_union_value())
}

pub fn encode_buy_item(shop_id: &str, npc_id: &str, item_name: &str, quantity: u16) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let shop_id = builder.create_string(shop_id);
    let npc_id = builder.create_string(npc_id);
    let item_name = builder.create_string(item_name);
    let message = p::C2sBuyItem::create(
        &mut builder,
        &p::C2sBuyItemArgs {
            item_name: Some(item_name),
            quantity,
            shop_id: Some(shop_id),
            npc_id: Some(npc_id),
        },
    );
    finish_c2s(builder, p::AnyC2s::C2sBuyItem, message.as_union_value())
}

pub fn encode_sell_item(shop_id: &str, npc_id: &str, bag_slot: u16, quantity: u16) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let shop_id = builder.create_string(shop_id);
    let npc_id = builder.create_string(npc_id);
    let message = p::C2sSellItem::create(
        &mut builder,
        &p::C2sSellItemArgs {
            bag_slot,
            quantity,
            shop_id: Some(shop_id),
            npc_id: Some(npc_id),
        },
    );
    finish_c2s(builder, p::AnyC2s::C2sSellItem, message.as_union_value())
}
