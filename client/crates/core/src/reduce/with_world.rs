//! Intents that need the latest world.

use super::*;

// ──────────────────────── reduce (the state machine) ────────────────────────

/// Item-list intents revalidate their captured instance against the latest
/// authoritative container before emitting ordinary inventory operations.
pub fn reduce_with_world(
    model: &mut UiModel,
    ev: UiEvent,
    world: &WorldSnapshot,
) -> Vec<ServerAction> {
    if matches!(
        &ev,
        UiEvent::OpenWindow(WindowId::Assistant) | UiEvent::ToggleWindow(WindowId::Assistant)
    ) && !model.is_open(WindowId::Assistant)
    {
        crate::assistant::medicine::append_item_choices(
            &mut model.assistant.medicine_choices,
            &world.quick_items,
            &world.bag,
            &world.item_defs,
        );
    }
    let discard_slot = match &ev {
        UiEvent::DropSlot(SlotRef::Bag(index)) => Some(SlotRef::Bag(*index)),
        UiEvent::StartCraft {
            action: 20,
            items: 1,
            ..
        } => {
            let [item] = world.craft.as_slice() else {
                model.modal = Some(Modal::Notice {
                    owner: ModalOwner::Craft,
                    msg: crate::tr!("物品已变化，请重新确认").into(),
                });
                return Vec::new();
            };
            Some(SlotRef::LifeSkill(item.i as u32))
        }
        _ => None,
    };
    if let Some(slot) = discard_slot {
        model.presentation_revision = model.presentation_revision.wrapping_add(1);
        if let Some(item) = slot_occupant(world, slot) {
            request_discard(model, slot, &item, false);
        }
        return Vec::new();
    }
    if matches!(ev, UiEvent::FriendDelete) {
        // Friend.cpp OnButton4Click names the friend: "确定删除好友%s吗？".
        let out = reduce(model, ev);
        let selected = model.win(WindowId::Friend).map_or(0, |w| w.selected);
        if let (Some(Modal::Confirm { msg, on_ok, .. }), Some(friend)) =
            (model.modal.as_mut(), world.friends.get(selected))
        {
            // The name too: the list can change its order while the box is open.
            *on_ok = ServerAction::act("frienddel", &friend.name, selected as u64);
            *msg = crate::tr!("确定删除好友<color=0,255,0>{}</color>吗？", friend.name);
        }
        return out;
    }
    if let Some(msg) = crate::sale_gate::refusal(model, &ev, world)
        .or_else(|| crate::item_menu_gate::refusal(model, &ev, world))
    {
        model.item_menu = None;
        model.modal_draft.clear();
        model.modal = Some(Modal::Notice {
            owner: ModalOwner::Shared,
            msg,
        });
        return Vec::new();
    }
    if let Some(out) = crate::sale_gate::shop_service(&ev, world) {
        return out;
    }
    // Source KmGame::UseQuickSkill (GameMain.cpp:2287-2291): vending blocks
    // quick-skill casts and logs "摆摊时不能使用技能".
    if matches!(ev, UiEvent::QuickSkill(_)) && world.on_sale {
        model.chat_notice = Some(crate::tr!("摆摊时不能使用技能").into());
        return Vec::new();
    }
    // Dragging worn equipment directly onto a stall slot has no server transfer;
    // tell the player clearly instead of silently dropping the cursor.
    if matches!(ev, UiEvent::SlotClicked { slot: SlotRef::Sale(_), .. })
        && matches!(
            model.carried.as_ref().map(|carried| carried.source),
            Some(SlotRef::Equip(_))
        )
    {
        model.carried = None;
        model.chat_notice = Some(crate::tr!("请先将装备卸下至背包再摆摊").into());
        return Vec::new();
    }
    if matches!(ev, UiEvent::Social(crate::event::SocialAct::Whisper)) {
        let selected = model.win(WindowId::Nearby).map_or(0, |w| w.selected);
        if let Some(player) = crate::nearby_players(world).into_iter().nth(selected) {
            crate::chat_player_menu::select_private_target(model, player.name);
        }
        return Vec::new();
    }
    if let UiEvent::ChatSubmit(text) = ev {
        let mut out = Vec::new();
        chat::submit_chat(model, text, Some(chat::ChatSender::of(world)), &mut out);
        return out;
    }
    if let UiEvent::ChatPlace(place) = &ev {
        return match crate::v3_ui::click_chat_coord(&world.char.map, place) {
            crate::v3_ui::UiChatCoordClickResult::WalkTo { x, y } => {
                reduce(model, UiEvent::MinimapWalk { x, y })
            }
            crate::v3_ui::UiChatCoordClickResult::UseLandScrollHint(hint) => {
                model.chat_notice = Some(hint);
                Vec::new()
            }
        };
    }
    if matches!(ev, UiEvent::ChatInsertMyPlace) {
        let place = crate::v3_ui::UiChatCoord {
            map_name: world.char.map.clone(),
            x: world.char.x as i32,
            y: world.char.y as i32,
        };
        chat::insert_text(model, &crate::chat_window::place_text(&place));
        return Vec::new();
    }
    let item_menu_sale = matches!(ev, UiEvent::ActivateItemMenu(5));
    let ev = quick_item_to_free_slot(model, ev, world);
    let mut out = if let UiEvent::AssistantItems(event) = ev {
        model.presentation_revision = model.presentation_revision.wrapping_add(1);
        portrait::update_items(model, world, event)
    } else {
        reduce(model, ev)
    };
    crate::sale_gate::after(model, world, item_menu_sale, &mut out);
    crate::item_menu_gate::after(model, world, &mut out);
    out
}
