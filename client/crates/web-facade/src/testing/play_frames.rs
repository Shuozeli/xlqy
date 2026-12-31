//! Test-only in-world frames: placement, NPCs, portals, path replies,
//! panels, shops, dialogue and 仙侣助手 state.

use flatbuffers::FlatBufferBuilder;
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::frames::finish;

pub(crate) const MAP: &str = "杭州城";

/// A talkable NPC or a portal in the test baseline.
pub(crate) struct Placed {
    pub id: &'static str,
    pub name: &'static str,
    pub x: i32,
    pub y: i32,
}

/// Baseline at `(x, y)` on `map` with talkable NPCs and portals.
pub(crate) fn placed_world(
    map: &str,
    at: (i32, i32),
    npcs: &[Placed],
    portals: &[Placed],
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let name = b.create_string(xlqy_core::tr!("网页角色"));
    let map = b.create_string(map);
    let character = p::SnapChar::create(
        &mut b,
        &p::SnapCharArgs {
            name: Some(name),
            map: Some(map),
            level: 30,
            x: at.0,
            y: at.1,
            speed: 4,
            base_pts: 5,
            online_client: p::ClientKind::Web,
            ..Default::default()
        },
    );
    let entities: Vec<_> = npcs
        .iter()
        .map(|npc| {
            let id = b.create_string(npc.id);
            let name = b.create_string(npc.name);
            let kind = b.create_string("npc");
            p::SnapEntity::create(
                &mut b,
                &p::SnapEntityArgs {
                    id: Some(id),
                    name: Some(name),
                    x: npc.x,
                    y: npc.y,
                    kind: Some(kind),
                    interaction: p::EntityInteraction::Talk,
                    ..Default::default()
                },
            )
        })
        .collect();
    let entities = b.create_vector(&entities);
    let portals: Vec<_> = portals
        .iter()
        .map(|portal| {
            let to = b.create_string(portal.name);
            p::SnapPortal::create(
                &mut b,
                &p::SnapPortalArgs {
                    x: portal.x,
                    y: portal.y,
                    to: Some(to),
                },
            )
        })
        .collect();
    let portals = b.create_vector(&portals);
    let msg = p::S2cWorldSnapshot::create(
        &mut b,
        &p::S2cWorldSnapshotArgs {
            char: Some(character),
            entities: Some(entities),
            portals: Some(portals),
            ..Default::default()
        },
    );
    finish(b, p::AnyS2c::S2cWorldSnapshot, msg.as_union_value())
}

pub(crate) fn path_reply(request_id: u64, end: (i32, i32), waypoints: &[(i32, i32)]) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let map = b.create_string(MAP);
    let points: Vec<_> = waypoints
        .iter()
        .map(|&(x, y)| p::MapCoord::new(x, y))
        .collect();
    let points = b.create_vector(&points);
    let end = p::MapCoord::new(end.0, end.1);
    let msg = p::S2cPathResponse::create(
        &mut b,
        &p::S2cPathResponseArgs {
            request_end: Some(&end),
            effective_end: Some(&end),
            waypoints: Some(points),
            request_id,
            map: Some(map),
            ..Default::default()
        },
    );
    finish(b, p::AnyS2c::S2cPathResponse, msg.as_union_value())
}

/// Source RecvSpcEnterMap on `map` at (`x`, `y`) with no NPCs or items.
pub(crate) fn enter_map(map: &str, x: u16, y: u16) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let map_id = b.create_string(map);
    let msg = p::S2cEnterMap::create(
        &mut b,
        &p::S2cEnterMapArgs {
            map_id: Some(map_id),
            x,
            y,
            pk_mode: 1,
            ..Default::default()
        },
    );
    finish(b, p::AnyS2c::S2cEnterMap, msg.as_union_value())
}

pub(crate) fn move_result(x: u16, y: u16, accepted: bool) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let msg = p::S2cMoveResult::create(
        &mut b,
        &p::S2cMoveResultArgs {
            x,
            y,
            accepted,
            ..Default::default()
        },
    );
    finish(b, p::AnyS2c::S2cMoveResult, msg.as_union_value())
}

pub(crate) fn task_panel(kind: p::TaskPanelKind, value: &str, npc_id: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let value = b.create_string(value);
    let npc_id = b.create_string(npc_id);
    let msg = p::S2cTaskPanel::create(
        &mut b,
        &p::S2cTaskPanelArgs {
            kind,
            value: Some(value),
            npc_id: Some(npc_id),
        },
    );
    finish(b, p::AnyS2c::S2cTaskPanel, msg.as_union_value())
}

pub(crate) fn shop_list(items: &[(&str, u64)]) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let entries: Vec<_> = items
        .iter()
        .map(|(name, price)| {
            let id = b.create_string(&format!("item-{name}"));
            let name = b.create_string(name);
            p::ShopEntry::create(
                &mut b,
                &p::ShopEntryArgs {
                    item_id: Some(id),
                    item_name: Some(name),
                    unit_price: *price,
                    currency: p::ShopCurrency::Gold,
                    stock: -1,
                    available: true,
                    ..Default::default()
                },
            )
        })
        .collect();
    let entries = b.create_vector(&entries);
    let shop_id = b.create_string(xlqy_core::tr!("药店"));
    let npc_id = b.create_string("npc-1");
    let npc_name = b.create_string(xlqy_core::tr!("药店老板"));
    let msg = p::S2cShopList::create(
        &mut b,
        &p::S2cShopListArgs {
            shop_id: Some(shop_id),
            kind: p::ShopKind::Normal,
            npc_id: Some(npc_id),
            npc_name: Some(npc_name),
            items: Some(entries),
        },
    );
    finish(b, p::AnyS2c::S2cShopList, msg.as_union_value())
}

pub(crate) fn dialogue_node(choices: &[(&str, &str)]) -> Vec<u8> {
    let kind = if choices.is_empty() {
        p::DialogueNodeKind::Line
    } else {
        p::DialogueNodeKind::Choice
    };
    dialogue_frame(kind, true, choices)
}

/// One `S2cDialogueNode` of `kind` from 药店老板 (`talk-1` / `node-1`).
pub(crate) fn dialogue_frame(
    kind: p::DialogueNodeKind,
    requires_response: bool,
    choices: &[(&str, &str)],
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let rows: Vec<_> = choices
        .iter()
        .map(|(id, label)| {
            let id = b.create_string(id);
            let label = b.create_string(label);
            p::DialogueChoice::create(
                &mut b,
                &p::DialogueChoiceArgs {
                    id: Some(id),
                    label: Some(label),
                    ..Default::default()
                },
            )
        })
        .collect();
    let rows = b.create_vector(&rows);
    let interaction = b.create_string("talk-1");
    let node = b.create_string("node-1");
    let speaker = b.create_string(xlqy_core::tr!("药店老板"));
    let text = b.create_string(xlqy_core::tr!("客官要买点什么？"));
    let msg = p::S2cDialogueNode::create(
        &mut b,
        &p::S2cDialogueNodeArgs {
            interaction_id: Some(interaction),
            node_id: Some(node),
            kind,
            speaker: Some(speaker),
            text: Some(text),
            choices: Some(rows),
            requires_response,
            ..Default::default()
        },
    );
    finish(b, p::AnyS2c::S2cDialogueNode, msg.as_union_value())
}

pub(crate) fn assistant_snapshot(running: bool) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let msg = p::S2cAssistantSnapshot::create(
        &mut b,
        &p::S2cAssistantSnapshotArgs {
            run_id: 7,
            runtime_revision: 3,
            config_revision: 2,
            phase: if running {
                p::AssistantPhase::Searching
            } else {
                p::AssistantPhase::Idle
            },
            run_checkbox_checked: running,
            ..Default::default()
        },
    );
    finish(b, p::AnyS2c::S2cAssistantSnapshot, msg.as_union_value())
}

/// A saved assistant configuration at `config_revision`.
pub(crate) fn assistant_config_changed(config_revision: u64) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let config = p::AssistantConfig::create(&mut b, &p::AssistantConfigArgs::default());
    let msg = p::S2cAssistantConfigChanged::create(
        &mut b,
        &p::S2cAssistantConfigChangedArgs {
            config_version: xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
            config_revision,
            validated_config: Some(config),
            ..Default::default()
        },
    );
    finish(
        b,
        p::AnyS2c::S2cAssistantConfigChanged,
        msg.as_union_value(),
    )
}

/// A successful currency operation (`store-gold`, `discard-gold`).
pub(crate) fn currency_result(operation: &str, total_price: u64, store_gold: u64) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let item_name = b.create_string(operation);
    let msg = p::S2cShopResult::create(
        &mut b,
        &p::S2cShopResultArgs {
            ok: true,
            item_name: Some(item_name),
            currency: p::ShopCurrency::Gold,
            total_price,
            store_gold,
            ..Default::default()
        },
    );
    finish(b, p::AnyS2c::S2cShopResult, msg.as_union_value())
}

pub(crate) fn chat(channel: p::Channel, from: &str, text: &str) -> Vec<u8> {
    tagged_chat(channel, from, text, false)
}

/// The server's RecvSpcGetItem line: a system chat with `item_receipt` set.
pub(crate) fn item_receipt_chat(text: &str) -> Vec<u8> {
    tagged_chat(p::Channel::System, "", text, true)
}

fn tagged_chat(channel: p::Channel, from: &str, text: &str, item_receipt: bool) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let from = b.create_string(from);
    let to = b.create_string("");
    let text = b.create_string(text);
    let msg = p::S2cChat::create(
        &mut b,
        &p::S2cChatArgs {
            channel,
            from: Some(from),
            to: Some(to),
            text: Some(text),
            item_receipt,
            ..Default::default()
        },
    );
    finish(b, p::AnyS2c::S2cChat, msg.as_union_value())
}

/// A static navigation file (`nav/<hash>.fbs`) for `map`.
pub(crate) fn map_digest(map: &str, npcs: &[Placed]) -> Vec<u8> {
    map_digest_blocking(map, npcs, &[])
}

/// A navigation file whose obstacle grid blocks `blocked` cells.
pub(crate) fn map_digest_blocking(map: &str, npcs: &[Placed], blocked: &[(i32, i32)]) -> Vec<u8> {
    let resource = xlqy_core::MapResource {
        map: map.into(),
        cell_width: 64.0,
        cell_height: 32.0,
        blocked: blocked
            .iter()
            .map(|&(x, y)| xlqy_core::MapCoord { x, y })
            .collect(),
        npc_placements: npcs
            .iter()
            .map(|npc| xlqy_core::MapNpcPlacement {
                name: npc.name.into(),
                x: npc.x,
                y: npc.y,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let digest = xlqy_core::MapNavDigest::from_resource(&resource).expect("test digest");
    xlqy_wire::encode_map_nav_digest(&digest)
}

/// A source `KmEffect` (`SkillPresentationKind::ActorEffect`) on `actor_id`.
pub(crate) fn actor_effect(cast_id: &str, actor_id: &str, skill_id: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let cast_id = b.create_string(cast_id);
    let actor_id = b.create_string(actor_id);
    let skill_id = b.create_string(skill_id);
    let map_id = b.create_string(MAP);
    let msg = p::S2cSkillPresentation::create(
        &mut b,
        &p::S2cSkillPresentationArgs {
            kind: p::SkillPresentationKind::ActorEffect,
            cast_id: Some(cast_id),
            geometry_seed: Some(cast_id),
            actor_id: Some(actor_id),
            skill_id: Some(skill_id),
            level: 1,
            map_id: Some(map_id),
            ..Default::default()
        },
    );
    finish(b, p::AnyS2c::S2cSkillPresentation, msg.as_union_value())
}
