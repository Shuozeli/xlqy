//! The state machine: the ONE place [`UiModel`] mutates. Plus the slot/move
//! helpers ([`slot_occupant`], `move_action`) that resolve items from the game
//! snapshot so pick-up/swap works with no UI.
use super::event::{GuildAct, ServerAction, Stat, TaskAct, TeamAct, TradeIntent, UiEvent};
use super::model::*;
use super::world::{ItemInstance, VendingCommand, WorldSnapshot};
use crate::pk_mode::LogoutKind::{OfflineTrust as Trust, Quit, ReturnToLogin};
use crate::source_bytes::source_atoi;

mod chat;
mod optimistic;
mod portrait;
mod slots;
pub use chat::{CHAT_REPEAT_WINDOW_MS, CHAT_SEND_INTERVAL_MS};
use chat::{open_chat_channel, recall_chat_history, SOURCE_CHANNEL_SHORT};
pub use optimistic::apply_optimistic_world_event;
pub use slots::slot_occupant;
use slots::move_action;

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
    if matches!(ev, UiEvent::FriendDelete) {
        // Friend.cpp OnButton4Click names the friend: "确定删除好友%s吗？".
        let out = reduce(model, ev);
        let selected = model.win(WindowId::Friend).map_or(0, |w| w.selected);
        if let (Some(Modal::Confirm { msg, .. }), Some(friend)) =
            (model.modal.as_mut(), world.friends.get(selected))
        {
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
    if let UiEvent::ChatSubmit(text) = ev {
        let mut out = Vec::new();
        chat::submit_chat(model, text, Some(chat::ChatSender::of(world)), &mut out);
        return out;
    }
    let item_menu_sale = matches!(ev, UiEvent::ActivateItemMenu(5));
    // If the player lifts an item from QuickItem and clicks a Bag cell occupied
    // by a non-quick item (e.g. equipment/material), redirect to the first free
    // bag slot so returning a QuickItem to the bag always succeeds smoothly.
    let ev = match ev {
        UiEvent::SlotClicked {
            slot: SlotRef::Bag(target_slot),
            occupant: Some(ref target_item),
        } if model
            .carried
            .as_ref()
            .is_some_and(|c| matches!(c.source, SlotRef::QuickItem(_))) =>
        {
            let target_quick_ok = world
                .bag
                .iter()
                .find(|it| it.i == i64::from(target_slot))
                .and_then(|it| crate::item_catalogue::definition_by_id(&world.item_defs, &it.definition_id))
                .is_some_and(|def| {
                    matches!(
                        def.kind,
                        crate::ItemKind::Food
                            | crate::ItemKind::PetFood
                            | crate::ItemKind::Charm
                            | crate::ItemKind::Task
                            | crate::ItemKind::Obj
                    )
                });
            if !target_quick_ok {
                if let Some(free) = (0u32..200)
                    .find(|i| !world.bag.iter().any(|it| it.i == i64::from(*i)))
                {
                    UiEvent::SlotClicked {
                        slot: SlotRef::Bag(free),
                        occupant: None,
                    }
                } else {
                    UiEvent::SlotClicked {
                        slot: SlotRef::Bag(target_slot),
                        occupant: Some(target_item.clone()),
                    }
                }
            } else {
                UiEvent::SlotClicked {
                    slot: SlotRef::Bag(target_slot),
                    occupant: Some(target_item.clone()),
                }
            }
        }
        other => other,
    };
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

/// One UI event against a mutable world: the optimistic prediction, the
/// world-aware reducer, then the reducer's notice into the system log.
pub fn dispatch_with_world(
    model: &mut UiModel,
    ev: UiEvent,
    world: &mut WorldSnapshot,
) -> Vec<ServerAction> {
    if !portrait::click_passed(model, world.char.portrait, &ev) {
        return Vec::new();
    }
    if let UiEvent::Pk(crate::pk_mode::PkUiEvent::ShowExit { .. }) = &ev {
        if let Some(out) = crate::show_exit::close_world_windows(model, world) {
            return out;
        }
    }
    if let UiEvent::EquipmentWorkshop(event) = ev {
        return crate::equipment_workshop::dispatch_workshop(model, event, world);
    }
    apply_optimistic_world_event(world, &ev);
    let out = reduce_with_world(model, ev, world);
    crate::action_feedback::log_chat_notice(model, world);
    let host_open = model.is_open(WindowId::LifeSkill) || world.equipment_upgrade.open;
    crate::auto_enhance::AutoEnhanceState::close_with_life_skill(host_open, world);
    crate::equipment_inlay::close_with_life_skill(host_open, world, out)
}

/// The ONE place `UiModel` mutates. Handles a single event, returns any server
/// actions to send. SKELETON — the item-move body is stubbed until we wire the
/// inventory/equip/lifeskill components (each fills its part).
pub fn reduce(model: &mut UiModel, ev: UiEvent) -> Vec<ServerAction> {
    let trade_was_open = model.is_open(WindowId::Trade);
    let mut out = reduce_event(model, ev);
    // Trade.cpp OnCloseClick and GameMain.cpp CloseAllWindow: hiding the
    // trade window by any path cancels the trade on the server.
    let cancel = ServerAction::Trade(TradeIntent::Cancel);
    if trade_was_open && !model.is_open(WindowId::Trade) && !out.contains(&cancel) {
        out.push(cancel);
    }
    out
}

pub(crate) fn reduce_event(model: &mut UiModel, ev: UiEvent) -> Vec<ServerAction> {
    model.presentation_revision = model.presentation_revision.wrapping_add(1);
    let mut out = Vec::new();
    crate::pk_mode::cancel_on(model, &ev);
    match ev {
        UiEvent::AssistantStatistics(action) => {
            return vec![ServerAction::AssistantStatistics(action)]
        }
        UiEvent::AssistantTasks(event) => {
            return crate::assistant::tasks::update_tasks(&mut model.assistant.tasks, event)
        }
        UiEvent::AssistantMedicine(edit) => return vec![ServerAction::AssistantMedicine(edit)],
        UiEvent::AssistantProtection(edit) => return vec![ServerAction::AssistantProtection(edit)],
        UiEvent::AssistantChat(edit) => return vec![ServerAction::AssistantChat(edit)],
        UiEvent::AssistantBasic(edit) => return vec![ServerAction::AssistantBasic(edit)],
        UiEvent::AssistantLearning(discipline) => {
            model.assistant.runtime.learning_discipline = discipline;
            return vec![ServerAction::AssistantLearning(discipline)];
        }
        UiEvent::AssistantExchangeSelection(kind) => {
            model.assistant.runtime.exchange_kind = kind;
            return Vec::new();
        }
        UiEvent::AssistantExchange(command) => {
            return vec![ServerAction::AssistantExchange(command)];
        }
        UiEvent::AssistantFilters(command) => return vec![ServerAction::AssistantFilters(command)],
        UiEvent::AssistantSkill(edit) => return vec![ServerAction::AssistantSkill(edit)],
        UiEvent::AssistantActivityEnabled { kind, enabled } => {
            if kind <= 4 {
                return vec![ServerAction::AssistantActivityEnabled { kind, enabled }];
            }
        }
        UiEvent::AssistantWindow(event) => return crate::assistant::window::reduce(model, event),
        UiEvent::Ranking(event) => return crate::ranking::reduce_event(model, event),
        UiEvent::PlayerLog(event) => return crate::player_log::reduce_event(model, event),
        UiEvent::ActivityShortcut(shortcut) => {
            return crate::activity_hub::open_shortcut(model, shortcut);
        }
        UiEvent::ActivityHub(event) => return crate::activity_hub::reduce_event(model, event),
        UiEvent::Mailbox(event) => return crate::mailbox_window::reduce_event(model, event),
        UiEvent::V3Action(action) => return vec![ServerAction::V3(action)],
        UiEvent::EquipmentUpgrade(event) => {
            return vec![ServerAction::EquipmentUpgrade(event.request())]
        }
        UiEvent::EquipmentRefine(event) => {
            return vec![ServerAction::EquipmentRefine(event.request())]
        }
        UiEvent::EquipmentInlay(event) => {
            return vec![ServerAction::EquipmentInlay(event.request())]
        }
        UiEvent::EquipmentRecycle(event) => {
            return vec![ServerAction::EquipmentRecycle(event.request())]
        }
        UiEvent::AutoEnhance(event) => return event.request(),
        UiEvent::EquipmentWorkshop(_) => return Vec::new(),
        UiEvent::ToggleWindow(id) => {
            let was_open = model.is_open(id);
            model.hud_popup = None;
            model.item_menu = None;
            replace_window_group(model, id);
            model.win_mut(id).toggle();
            if id == WindowId::Assistant {
                if !model.is_open(id) {
                    model.assistant.window.pending_apply = None;
                    model.assistant.window.show_life_draft = None;
                } else if !was_open {
                    out.push(ServerAction::AssistantWindow(
                        crate::assistant::window::WindowCommand::Sync,
                    ));
                }
            }
            relayer(model, id);
            if id == WindowId::TopTen {
                crate::ranking::opened(model, &mut out);
            }
            if id == WindowId::PlayerLog {
                crate::player_log::opened(model, &mut out);
            }
            crate::mailbox_window::opened(model, id, &mut out);
        }
        UiEvent::OpenWindow(id) => {
            let was_open = model.is_open(id);
            model.hud_popup = None;
            model.item_menu = None;
            if id == WindowId::Shop {
                model.shop_service = None;
            }
            replace_window_group(model, id);
            model.win_mut(id).set_open(true);
            if id == WindowId::Assistant && !was_open {
                out.push(ServerAction::AssistantWindow(
                    crate::assistant::window::WindowCommand::Sync,
                ));
            }
            relayer(model, id);
            if id == WindowId::TopTen {
                crate::ranking::opened(model, &mut out);
            }
            if id == WindowId::PlayerLog {
                crate::player_log::opened(model, &mut out);
            }
            crate::mailbox_window::opened(model, id, &mut out);
        }
        UiEvent::CloseWindow(id) => {
            model.item_menu = None;
            model.win_mut(id).set_open(false);
            if id == WindowId::Assistant {
                model.assistant.window.pending_apply = None;
                model.assistant.window.show_life_draft = None;
            }
            if id == WindowId::Shop {
                model.shop_service = None;
            }
            relayer(model, id);
        }

        // ── cursor-as-container item move: 源 → Cursor → 目标 ──
        UiEvent::SlotClicked { slot, occupant } => {
            model.item_menu = None;
            match model.carried.take() {
                // empty hand → pick the item at `slot` up onto the cursor
                None => {
                    if let Some(item) = occupant {
                        model.carried = Some(Carried { source: slot, item });
                    }
                }
                // full hand → drop onto target (empty = move, filled = swap)
                Some(held) => {
                    if slot == held.source {
                        // dropped back where it came from → just release
                        model.carried = None;
                    } else if matches!(
                        held.source,
                        SlotRef::Bag(_) | SlotRef::LifeSkill(_) | SlotRef::QuickItem(_)
                    ) && matches!(slot, SlotRef::Equip(target) if !held.item.equip_kind.is_some_and(|kind| target.accepts_kind(kind)))
                    {
                        // The source client rejects a carried item over the wrong
                        // paper-doll target and keeps it on the cursor.
                        model.carried = Some(held);
                    } else if let Some(a) = move_action(held.source, slot, &held.item) {
                        // SERVER-BACKED move (equip / unequip / movebag …): send the
                        // intent and CLEAR the cursor. The server performs the move —
                        // including any swap — and re-pushes the snapshot; we must NOT
                        // also locally pick up the displaced item (that double-counts).
                        out.push(a);
                        model.carried = None;
                    } else {
                        // no server verb for this transfer → purely LOCAL cursor swap:
                        // the hand takes whatever was in the target (empty → release).
                        model.carried = occupant.map(|item| Carried { source: slot, item });
                    }
                }
            }
        }
        UiEvent::OpenItemMenu {
            slot,
            occupant,
            anchor_x,
            anchor_y,
        } => {
            model.carried = None;
            model.item_menu = Some(ItemMenuState {
                slot,
                item: occupant,
                anchor_x,
                anchor_y,
            });
        }
        UiEvent::CloseItemMenu => model.item_menu = None,
        UiEvent::InventoryLockToggle { locked } => {
            model.item_menu = None;
            model.modal_draft.clear();
            model.modal = Some(Modal::Input {
                owner: ModalOwner::Shared,
                prompt: if locked {
                    crate::tr!("输入解锁密码：")
                } else {
                    crate::tr!("输入加锁密码：")
                }
                .into(),
                verb: if locked { "itemunlock" } else { LOCK_FIRST_VERB }.into(),
                idx: 0,
            });
        }
        UiEvent::ActivateItemMenu(action) => {
            if let Some(menu) = model.item_menu.take() {
                if let SlotRef::Equip(equip_slot) = menu.slot {
                    match action {
                        0 => out.push(ServerAction::act(
                            "unequip",
                            "",
                            equip_slot.to_idx() as u64,
                        )),
                        1 => out.push(ServerAction::V3(
                            crate::v3_ui::V3ActionRequest::MaterialRepair("all".into()),
                        )),
                        _ => {}
                    }
                    return out;
                }
                match action {
                    // The original seven rows remain clickable and the typed
                    // server owns applicability.  Do not suppress 使用 from a
                    // client-side equipment classification: older snapshots
                    // can carry an ambiguous zero kind for scripted items such
                    // as 新手大礼包.  Equipment sent through this path is still
                    // rejected authoritatively as `item-requires-equip-action`.
                    // ITEM-02: an item that is neither usable nor
                    // equippable (materials, 符纸-kind 13) falls through
                    // KmEquip::UseItem (Equip.cpp:626-678) and sends nothing.
                    0 if menu.item.not_usable => {}
                    0 if matches!(menu.slot, SlotRef::Bag(_)) => {
                        if let SlotRef::Bag(index) = menu.slot {
                            out.push(ServerAction::act("use", "", u64::from(index)));
                        }
                    }
                    1 if menu.item.equip_kind.is_some() => {
                        if let SlotRef::Bag(index) = menu.slot {
                            out.push(ServerAction::act("equip", "", u64::from(index)));
                        }
                    }
                    // ItemMenu.cpp row 2 命名: pet rename input prompt.
                    2 if matches!(menu.slot, SlotRef::Bag(_)) => {
                        if let SlotRef::Bag(index) = menu.slot {
                            model.modal_draft.clear();
                            model.modal = Some(Modal::Input {
                                owner: ModalOwner::Shared,
                                prompt: crate::tr!("输入宠物名称：").into(),
                                verb: "itemrenamepet".into(),
                                idx: u64::from(index),
                            });
                        }
                    }
                    // ItemMenu.cpp row 3 认主: bind equipment (consumes 认主符).
                    3 if matches!(menu.slot, SlotRef::Bag(_)) => {
                        if let SlotRef::Bag(index) = menu.slot {
                            model.modal_draft.clear();
                            model.modal = Some(Modal::Confirm {
                                owner: ModalOwner::Shared,
                                msg: crate::tr!("确定对这件物品进行滴血认主吗？").into(),
                                on_ok: ServerAction::act("itembind", "", u64::from(index)),
                            });
                        }
                    }
                    // ItemMenu.cpp row 4 拆分: split a stack with quantity > 1.
                    4 if matches!(menu.slot, SlotRef::Bag(_)) && menu.item.qty > 1 => {
                        if let SlotRef::Bag(index) = menu.slot {
                            model.modal_draft.clear();
                            model.modal = Some(Modal::Input {
                                owner: ModalOwner::Shared,
                                prompt: crate::tr!("输入拆分数量：").into(),
                                verb: "itemsplit".into(),
                                idx: u64::from(index),
                            });
                        }
                    }
                    // ItemMenu.cpp row 5 出售: sell bag stack (respects ConfirmItemSale).
                    5 if matches!(menu.slot, SlotRef::Bag(_)) => {
                        if let SlotRef::Bag(index) = menu.slot {
                            if let Ok(bag_slot) = u8::try_from(index) {
                                let quantity =
                                    menu.item.qty.clamp(1, u32::from(u16::MAX)) as u16;
                                let action = ServerAction::InventoryItem {
                                    operation: crate::assistant::items::ItemOperation::Sell,
                                    bag_slot,
                                    quantity,
                                };
                                if model.system_options[SystemOption::ConfirmItemSale.index()] {
                                    model.modal_draft.clear();
                                    model.modal = Some(Modal::Confirm {
                                        owner: ModalOwner::Shop,
                                        msg: crate::tr!("确定出售【{}】？", menu.item.name),
                                        on_ok: action,
                                    });
                                } else {
                                    out.push(action);
                                }
                            }
                        }
                    }
                    // ItemMenu.cpp row 6 销毁: the menu destroy command
                    // (ITEM-08), not the cursor drop.
                    6 => request_menu_destroy(model, menu.slot),
                    _ => {}
                }
            }
        }
        UiEvent::SyncServerCursor(item) => match (item, model.carried.as_ref()) {
            (
                Some(item),
                None
                | Some(Carried {
                    source: SlotRef::Cursor,
                    ..
                }),
            ) => {
                model.carried = Some(Carried {
                    source: SlotRef::Cursor,
                    item,
                });
            }
            (
                None,
                Some(Carried {
                    source: SlotRef::Cursor,
                    ..
                }),
            ) => model.carried = None,
            _ => {}
        },
        UiEvent::CancelCarry => {
            // the held item never actually left the server; just drop the cursor copy
            model.carried = None;
        }

        UiEvent::UseSlot(slot) => {
            if let SlotRef::Bag(i) = slot {
                out.push(ServerAction::act("use", "", i as u64));
            }
        }
        UiEvent::DropSlot(slot) => {
            if let SlotRef::Bag(i) = slot {
                out.push(ServerAction::act("drop", "", i as u64));
            }
        }

        // ── inventory ──
        UiEvent::SortBag => out.push(ServerAction::act("sortbag", "", 0)),
        UiEvent::BagPage(page) if page < BAG_PAGE_COUNT => {
            model.win_mut(WindowId::Inventory).tab = page as u8;
        }
        UiEvent::BagPage(_) => {}

        // ── character 加点暂存 (本地) ── 力/敏/体/魂 +1 暂存；确定 flush，取消 clear
        UiEvent::AllocStat(s) => model.pending_alloc[s.idx()] += 1,
        UiEvent::ConfirmAlloc => {
            for (i, n) in model.pending_alloc.iter().enumerate() {
                if *n > 0 {
                    let field = [Stat::Str, Stat::Cel, Stat::Body, Stat::Soul][i].field();
                    out.push(ServerAction::act("alloc", field, *n as u64));
                }
            }
            model.pending_alloc = [0; 4];
        }
        UiEvent::CancelAlloc => model.pending_alloc = [0; 4],
        UiEvent::SetPortrait(i) => out.push(ServerAction::act("portrait", "", i as u64)),

        // ── skill ──
        UiEvent::Cast(id) => out.push(ServerAction::act("cast", &id, 0)),
        UiEvent::UpgradeSkill(id) => out.push(ServerAction::act("upskill", &id, 0)),
        UiEvent::SkillPage(p) => model.win_mut(WindowId::Skill).tab = p, // local page
        UiEvent::SelectCraftOperation(action) if action < 21 => {
            model.craft_operation = action;
            model.craft_recipe = 0;
            model.craft_scroll[0] = usize::from(action).saturating_sub(10).min(10);
            model.craft_scroll[1] = 0;
            model.craft_scroll[2] = 0;
        }
        UiEvent::SelectCraftOperation(_) => {}
        UiEvent::SelectCraftRecipe(index) => {
            model.craft_recipe = index;
            model.craft_scroll[1] = index.saturating_sub(10);
            model.craft_scroll[2] = 0;
        }
        UiEvent::ScrollCraftList { list, line } => {
            let index = match list {
                super::event::CraftList::Operations => 0,
                super::event::CraftList::Recipes => 1,
                super::event::CraftList::Requirements => 2,
            };
            model.craft_scroll[index] = line;
        }
        UiEvent::StartCraft { action, recipe, items } => {
            if let Some(prompt) = crate::craft_start::server_prompt(action, usize::from(items)) {
                out.push(prompt);
            } else if let Some(popup) = crate::craft_start::popup(action, recipe, usize::from(items)) {
                model.modal_draft.clear();
                model.modal = Some(popup);
            }
        }

        // ── task ──
        UiEvent::SelectTask(i) => model.win_mut(WindowId::Task).selected = i, // local
        UiEvent::TaskAction(a) => match a {
            // 查询 = 本地打开「任务查询」独立弹窗 (原版 KmSearchTask)，不发服务器
            TaskAct::Query => {
                replace_window_group(model, WindowId::TaskQuery);
                model.win_mut(WindowId::TaskQuery).set_open(true);
                relayer(model, WindowId::TaskQuery);
            }
            TaskAct::Reset => {
                let selected = model
                    .win(WindowId::Task)
                    .map_or(0, |window| window.selected) as u64;
                model.modal_draft.clear();
                model.modal = Some(Modal::Confirm {
                    owner: ModalOwner::Shared,
                    msg: crate::tr!("确定重置该任务吗？").into(),
                    on_ok: ServerAction::act("taskreset", "", selected),
                });
            }
            TaskAct::Hint => out.push(ServerAction::act("taskhint", "", 0)),
        },
        // ── 周围玩家列表 (交互键) ──
        UiEvent::SelectNearby(i) => model.win_mut(WindowId::Nearby).selected = i, // local
        UiEvent::Social(a) => {
            // 对选中玩家发社交动作 (server 按选中行索引解析目标玩家)
            let idx = model.win(WindowId::Nearby).map_or(0, |w| w.selected) as u64;
            out.push(ServerAction::act(a.verb(), "", idx));
        }

        // ── 社交三窗 ──
        UiEvent::SelectTeamMember(i) => model.win_mut(WindowId::Team).selected = i,
        UiEvent::TeamAction(a) => {
            let idx = if a.targets_nearby() {
                model.win(WindowId::Nearby).map_or(0, |w| w.selected) as u64
            } else if a.needs_target() {
                model.win(WindowId::Team).map_or(0, |w| w.selected) as u64
            } else {
                0
            };
            out.push(ServerAction::act(a.verb(), "", idx));
            if matches!(
                a,
                TeamAct::InspectAttributes | TeamAct::Locate | TeamAct::InspectEquipment
            ) {
                model.win_mut(WindowId::UserData).set_open(true);
                relayer(model, WindowId::UserData);
            }
        }
        UiEvent::TeamExpMode(mode) => {
            out.push(ServerAction::act("teamexpmode", "", u64::from(mode.wire())))
        }
        UiEvent::TeamItemMode(mode) => out.push(ServerAction::act(
            "teamitemmode",
            "",
            u64::from(mode.wire()),
        )),
        // 点击好友行 = 本地选中 (离线态 → build_friend 显示 inline 好感, 不发服务器)
        UiEvent::SelectFriend(i) => model.win_mut(WindowId::Friend).selected = i,
        UiEvent::FriendInspect(i) => {
            let tab = super::event::FriendTab::from_idx(
                model.win(WindowId::Friend).map_or(0, |window| window.tab),
            );
            model.win_mut(WindowId::Friend).selected = i;
            if tab == super::event::FriendTab::Friends {
                out.push(ServerAction::act("seefriend", "", i as u64));
                model.win_mut(WindowId::UserData).set_open(true);
                relayer(model, WindowId::UserData);
            }
        }
        UiEvent::FriendScroll(line) => {
            model.win_mut(WindowId::Friend).scroll = line as f32;
        }
        // 在线好友「看好友」→ 弹用户资料窗 + 拉资料 (renderer 只在在线时发)
        UiEvent::OpenUserData => {
            let sel = model.win(WindowId::Friend).map_or(0, |w| w.selected) as u64;
            out.push(ServerAction::act("seefriend", "", sel));
            model.win_mut(WindowId::UserData).set_open(true);
            relayer(model, WindowId::UserData);
        }
        UiEvent::FriendTab(t) => {
            // Friend.cpp::Clear resets both the selected item and list origin.
            let window = model.win_mut(WindowId::Friend);
            window.tab = t.idx();
            window.selected = 0;
            window.scroll = 0.0;
        }
        UiEvent::FriendAdd => {
            let tab =
                super::event::FriendTab::from_idx(model.win(WindowId::Friend).map_or(0, |w| w.tab));
            model.modal_draft.clear();
            model.modal = Some(Modal::Input {
                owner: ModalOwner::Shared,
                prompt: crate::tr!("输入名称：").into(),
                verb: tab.add_verb().into(),
                idx: 0,
            });
        }
        UiEvent::FriendDelete => {
            let w = model.win(WindowId::Friend);
            let tab = super::event::FriendTab::from_idx(w.map_or(0, |w| w.tab));
            let sel = w.map_or(0, |w| w.selected);
            let del = ServerAction::act(tab.del_verb(), "", sel as u64);
            if tab.del_confirms() {
                model.modal_draft.clear();
                model.modal = Some(Modal::Confirm {
                    owner: ModalOwner::Shared,
                    msg: crate::tr!("确定删除该好友吗？").into(),
                    on_ok: del,
                });
            } else {
                out.push(del); // 仇人/屏蔽 直接删
            }
        }
        UiEvent::FriendInvitationDecision { requester, accept } => out.push(ServerAction::act(
            if accept {
                "friendaccept"
            } else {
                "friendreject"
            },
            &requester,
            0,
        )),
        UiEvent::TradeAction(action) => out.push(ServerAction::Trade(action.into())),
        UiEvent::TradeGoldInputRequested => {
            model.modal_draft.clear();
            model.modal = Some(Modal::TradeGoldInput {
                owner: ModalOwner::Trade,
                prompt: crate::tr!("输入金钱数量：").into(),
            });
        }
        UiEvent::StoreGoldInputRequested {
            direction,
            available,
        } => {
            model.modal_draft.clear();
            let prompt = match direction {
                StoreGoldDirection::Deposit => crate::tr!("输入存钱数量："),
                StoreGoldDirection::Withdraw => crate::tr!("输入取钱数量："),
            };
            model.modal = Some(Modal::StoreGoldInput {
                owner: ModalOwner::Storage,
                prompt: prompt.into(),
                direction,
                available,
            });
        }
        UiEvent::TeamInvitationDecision { leader, accept } => out.push(ServerAction::act(
            if accept { "teamaccept" } else { "teamreject" },
            &leader,
            0,
        )),
        UiEvent::TeamApplicationRequest { leader } => {
            out.push(ServerAction::act("teamapply", &leader, 0))
        }
        UiEvent::TeamApplicationDecision { applicant, accept } => out.push(ServerAction::act(
            if accept {
                "teamapplicationaccept"
            } else {
                "teamapplicationreject"
            },
            &applicant,
            0,
        )),
        UiEvent::TradeInvitationDecision {
            partner_name,
            accept,
        } => out.push(ServerAction::act(
            if accept {
                "tradeaccept"
            } else {
                "tradedecline"
            },
            &partner_name,
            0,
        )),
        UiEvent::SelectGuildMember(i) => model.win_mut(WindowId::Guild).selected = i,
        UiEvent::SelectGuildNotice(i) => model.guild_selected_notice = i,
        UiEvent::SeeGroupAction { invite } => {
            let name = model.see_group_player.trim().to_string();
            if !name.is_empty() {
                let verb = if invite { "guild-invite" } else { "guild-apply" };
                out.push(ServerAction::act(verb, &name, 0));
            }
        }
        UiEvent::GuildInvitationDecision { guild_name, accept } => out.push(ServerAction::act(
            if accept {
                "guild-invitation-accept"
            } else {
                "guild-invitation-reject"
            },
            &guild_name,
            0,
        )),
        UiEvent::GuildApplicationDecision { applicant, accept } => out.push(ServerAction::act(
            if accept {
                "guild-application-accept"
            } else {
                "guild-application-reject"
            },
            &applicant,
            0,
        )),
        // 删除公告 calls DeleteGroupMessage directly, no popup (Menpai.cpp:88-91).
        UiEvent::GuildAction(GuildAct::DeleteNotice) => out.push(ServerAction::act(
            "guild-notice-delete",
            "",
            model.guild_selected_notice as u64,
        )),
        UiEvent::GuildAction(action) => {
            let selected = model.win(WindowId::Guild).map_or(0, |w| w.selected) as u64;
            model.modal_draft.clear();
            model.modal = Some(match action {
                GuildAct::PublishNotice => Modal::Input {
                    owner: ModalOwner::Guild,
                    prompt: crate::tr!("帮派公告：").into(),
                    verb: "guild-notice-publish".into(),
                    idx: selected,
                },
                GuildAct::DeleteNotice => return out,
                GuildAct::AssignRank => Modal::Input {
                    owner: ModalOwner::Guild,
                    prompt: crate::tr!("输入帮派职位：").into(),
                    verb: "guild-rank-assign".into(),
                    idx: selected,
                },
                GuildAct::AssignTitle => Modal::Input {
                    owner: ModalOwner::Guild,
                    prompt: crate::tr!("输入帮派称号：").into(),
                    verb: "guild-title-assign".into(),
                    idx: selected,
                },
                GuildAct::KickMember => Modal::Input {
                    owner: ModalOwner::Guild,
                    prompt: crate::tr!("输入开除理由：").into(),
                    verb: "guild-member-kick".into(),
                    idx: selected,
                },
                GuildAct::Leave => Modal::Input {
                    owner: ModalOwner::Guild,
                    prompt: crate::tr!("输入退帮理由：").into(),
                    verb: "guild-leave".into(),
                    idx: selected,
                },
                GuildAct::TransferMaster => Modal::Input {
                    owner: ModalOwner::Guild,
                    prompt: crate::tr!("输入传位原因：").into(),
                    verb: "guild-master-transfer".into(),
                    idx: selected,
                },
                GuildAct::Donate => Modal::Input {
                    owner: ModalOwner::Guild,
                    prompt: crate::tr!("输入帮费数量：").into(),
                    verb: "guild-donate".into(),
                    idx: selected,
                },
            });
        }

        // ── modal 解算 ──
        UiEvent::ModalConfirm => {
            if let Some(Modal::Confirm { on_ok, .. }) = model.modal.take() {
                // OnDestroyItem / ConfirmItemSale consumes the item held on the cursor.
                match &on_ok {
                    ServerAction::Act { verb, idx, .. } => {
                        if let Some(held) = &model.carried {
                            if verb == "drop" && held.source == SlotRef::Bag(*idx as u32) {
                                model.carried = None;
                            }
                        }
                    }
                    ServerAction::SellItem { .. } => {
                        model.carried = None;
                    }
                    _ => {}
                }
                out.push(on_ok);
            }
            model.modal_draft.clear();
        }
        UiEvent::ModalDraftChanged(value) => {
            let friend_name_input = matches!(
                model.modal,
                Some(Modal::Input { ref verb, .. })
                    if matches!(verb.as_str(), "friendadd" | "enemyadd" | "blockadd")
            );
            let numeric_input = matches!(
                model.modal,
                Some(
                    Modal::CraftQuantityInput { .. }
                        | Modal::StoreGoldInput { .. }
                        | Modal::TradeGoldInput { .. }
                        | Modal::ShopQuantityInput { .. }
                        | Modal::VendingPriceInput { .. }
                        | Modal::VendingQuantityInput { .. }
                )
            );
            // XLQY 3.0 single currency 「钱」 uses u64 up to 10^18 (18 digits), so
            // StoreGoldInput / TradeGoldInput / VendingPriceInput allow full multi-亿 pricing.
            model.modal_draft = if friend_name_input {
                crate::source_bytes::truncate_source_bytes(&value, 14).to_owned()
            } else if matches!(model.modal, Some(Modal::ShopQuantityInput { .. })) {
                crate::shop::quantity_digits(&value)
            } else if numeric_input {
                value
                    .chars()
                    .filter(char::is_ascii_digit)
                    .take(18)
                    .collect()
            } else {
                crate::source_bytes::cap_guild_input(model.modal.as_ref(), value)
            };
        }
        UiEvent::ModalInput(text) => {
            match model.modal.take() {
                Some(Modal::Input {
                    owner,
                    prompt,
                    verb,
                    idx,
                }) => {
                    let value = text.trim();
                    if verb == NPC_LOCATE_VERB {
                        model.modal_draft.clear();
                        locate_npc(model, value, &mut out);
                        return out;
                    }
                    // Equip.cpp OnLockAgain / OnLockInputOk (58-88): 加锁
                    // asks twice and refuses a mismatch locally.
                    if verb == LOCK_FIRST_VERB {
                        model.lock_password_first = Some(value.to_string());
                        model.modal_draft.clear();
                        model.modal = Some(Modal::Input {
                            owner,
                            prompt: crate::tr!("重复输入密码：").into(),
                            verb: LOCK_REPEAT_VERB.into(),
                            idx,
                        });
                        return out;
                    }
                    if verb == LOCK_REPEAT_VERB {
                        let first = model.lock_password_first.take().unwrap_or_default();
                        model.modal_draft.clear();
                        if first == value {
                            out.push(ServerAction::act("itemlock", value, idx));
                        } else {
                            model.modal = Some(Modal::Notice {
                                owner: ModalOwner::Shared,
                                msg: crate::tr!("两次输入的密码不一致！").into(),
                            });
                        }
                        return out;
                    }
                    let friend_name_input =
                        matches!(verb.as_str(), "friendadd" | "enemyadd" | "blockadd");
                    let bytes = crate::source_bytes::source_byte_len(value);
                    if friend_name_input && !(2..=14).contains(&bytes) {
                        // OnInput0Ok keeps the box open below 2 / above 14 GBK bytes.
                        model.modal = Some(Modal::Input {
                            owner,
                            prompt,
                            verb,
                            idx,
                        });
                        model.modal_draft =
                            crate::source_bytes::truncate_source_bytes(value, 14).to_owned();
                    } else {
                        out.push(ServerAction::act(&verb, value, idx));
                        model.modal_draft.clear();
                    }
                }
                Some(Modal::TradeGoldInput { .. }) => {
                    if let Ok(gold) = text.trim().parse::<u64>() {
                        out.push(ServerAction::Trade(TradeIntent::SetGold { gold }));
                    }
                }
                Some(Modal::CraftQuantityInput {
                    owner,
                    prompt,
                    action,
                    recipe,
                }) => {
                    if let Ok(quantity) = text.trim().parse::<u8>() {
                        let quantity = quantity.clamp(1, 99);
                        out.push(ServerAction::Craft {
                            action,
                            recipe,
                            quantity,
                        });
                        model.modal_draft.clear();
                    } else {
                        model.modal = Some(Modal::CraftQuantityInput {
                            owner,
                            prompt,
                            action,
                            recipe,
                        });
                        model.modal_draft = text.chars().take(2).collect();
                    }
                }
                Some(Modal::StoreGoldInput {
                    owner,
                    prompt,
                    direction,
                    available,
                }) => {
                    if let Ok(requested) = text.trim().parse::<u64>() {
                        let amount = requested.min(available);
                        if amount > 0 {
                            let signed = match direction {
                                StoreGoldDirection::Deposit => {
                                    i64::try_from(amount).unwrap_or(i64::MAX)
                                }
                                StoreGoldDirection::Withdraw => {
                                    -i64::try_from(amount).unwrap_or(i64::MAX)
                                }
                            };
                            out.push(ServerAction::TransferStoreGold { amount: signed });
                            model.modal_draft.clear();
                        } else {
                            model.modal = Some(Modal::StoreGoldInput {
                                owner,
                                prompt,
                                direction,
                                available,
                            });
                        }
                    } else {
                        model.modal = Some(Modal::StoreGoldInput {
                            owner,
                            prompt,
                            direction,
                            available,
                        });
                        model.modal_draft =
                            text.chars().filter(char::is_ascii_digit).take(8).collect();
                    }
                }
                Some(modal @ Modal::ShopQuantityInput { .. }) => {
                    out.extend(super::shop::submit_quantity(model, modal, &text));
                }
                Some(Modal::VendingAdvertisementInput { owner, prompt }) => {
                    let advertisement: String = text.trim().chars().take(16).collect();
                    if advertisement.is_empty() {
                        model.modal = Some(Modal::VendingAdvertisementInput { owner, prompt });
                    } else {
                        out.push(ServerAction::Vending {
                            command: VendingCommand::SetAdvertisement,
                            target_id: String::new(),
                            slot: 0,
                            unit_price: 0,
                            advertisement,
                        });
                    }
                }
                Some(Modal::VendingPriceInput {
                    owner,
                    prompt,
                    slot,
                }) => {
                    if let Ok(unit_price) = text.trim().parse::<u64>() {
                        if unit_price > 0 {
                            out.push(ServerAction::Vending {
                                command: VendingCommand::SetPrice,
                                target_id: String::new(),
                                slot,
                                unit_price,
                                advertisement: String::new(),
                            });
                        }
                    } else {
                        model.modal = Some(Modal::VendingPriceInput {
                            owner,
                            prompt,
                            slot,
                        });
                    }
                }
                Some(Modal::VendingQuantityInput {
                    owner,
                    prompt,
                    seller_id,
                    slot,
                    available,
                    expected_unit_price,
                }) => {
                    if let Ok(quantity) = text.trim().parse::<u16>() {
                        out.push(ServerAction::BuyVendingItem {
                            seller_id,
                            slot,
                            quantity: quantity.clamp(1, available.max(1)),
                            expected_unit_price,
                        });
                    } else {
                        model.modal = Some(Modal::VendingQuantityInput {
                            owner,
                            prompt,
                            seller_id,
                            slot,
                            available,
                            expected_unit_price,
                        });
                    }
                }
                _ => {}
            }
            if model.modal.is_none() {
                model.modal_draft.clear();
            }
        }
        UiEvent::ModalCancel => {
            model.modal = None;
            model.lock_password_first = None;
            model.modal_draft.clear();
        }
        UiEvent::ShowNotice(msg) => {
            model.modal_draft.clear();
            model.modal = Some(Modal::Notice { owner: ModalOwner::Shared, msg });
        }
        UiEvent::CraftPrompt { action, ok, sentence } => {
            if let Some(modal) = crate::craft_start::craft_prompt(action, ok, sentence) {
                model.modal_draft.clear();
                model.modal = Some(modal);
            }
        }
        UiEvent::EnhancePrompt(sentence) => {
            // GmFuncEnhanceItem: `if (!GpCombined->m_Visible) GpCombined->Show();`
            if !model.is_open(WindowId::LifeSkill) {
                replace_window_group(model, WindowId::LifeSkill);
                model.win_mut(WindowId::LifeSkill).set_open(true);
                relayer(model, WindowId::LifeSkill);
            }
            if let Some(confirm) = crate::craft_start::enhance_confirm(sentence) {
                model.modal_draft.clear();
                model.modal = Some(confirm);
            }
        }
        UiEvent::DialogueContinue => out.push(ServerAction::act("say", "", 0)),
        UiEvent::DialogueChoose(index) => out.push(ServerAction::act("say", "", u64::from(index))),
        UiEvent::DialogueClose => out.push(ServerAction::act("endtalk", "", 0)),
        UiEvent::DialogueCancel => out.push(ServerAction::act("dialogue-cancel", "", 0)),
        UiEvent::DialogueSubmit(value) => out.push(ServerAction::act("dialogue-input", &value, 0)),

        // ── task query 弹窗 ──
        UiEvent::SelectQueryRow(i) => model.win_mut(WindowId::TaskQuery).selected = i, // local
        UiEvent::ScrollTaskQuery(line) => model.win_mut(WindowId::TaskQuery).scroll = line as f32,
        UiEvent::AutoFindTask => {
            // Original SearchTask resolves the selected NPC on the current map
            // and starts local AutoMove; no task command reaches the server.
            let query_index = model.win(WindowId::TaskQuery).map_or(0, |w| w.selected);
            out.push(ServerAction::NavigateTaskNpc { query_index });
            model.win_mut(WindowId::TaskQuery).set_open(false);
            relayer(model, WindowId::TaskQuery);
        }
        UiEvent::SelectNpcSearchRow(index) => {
            model.win_mut(WindowId::NpcSearch).selected = index;
        }
        UiEvent::ScrollNpcSearch(line) => {
            model.win_mut(WindowId::NpcSearch).scroll = line as f32;
        }
        UiEvent::AutoFindNpc { name, x, y } if !name.trim().is_empty() && x >= 0 && y >= 0 => {
            out.push(ServerAction::NavigateNpc { name, x, y });
            model.win_mut(WindowId::NpcSearch).set_open(false);
            relayer(model, WindowId::NpcSearch);
        }
        UiEvent::AutoFindNpc { .. } => {}
        UiEvent::MinimapWalk { x, y } if x >= 0 && y >= 0 => {
            // The existing local auto-move path; the name is only a label.
            out.push(ServerAction::NavigateNpc {
                name: String::new(),
                x,
                y,
            });
        }
        UiEvent::MinimapWalk { .. } => {}
        UiEvent::MinimapPan { x, y } => model.minimap_pan = Some((x, y)),
        UiEvent::OpenNpcLocatePrompt { npcs } => {
            model.npc_locate_targets = npcs;
            model.modal_draft.clear();
            model.modal = Some(Modal::Input {
                owner: ModalOwner::Shared,
                prompt: crate::tr!("请输入NPC名称或坐标：").into(),
                verb: NPC_LOCATE_VERB.into(),
                idx: 0,
            });
        }

        // ── original Shop.cpp ──
        UiEvent::OpenCashShopMenu => out.push(ServerAction::OpenCashShopMenu),
        UiEvent::ShopBuyRequested {
            shop_kind,
            shop_id,
            npc_id,
            item_name,
            item_kind,
        } => super::shop::request_buy(model, shop_kind, shop_id, npc_id, item_name, item_kind),
        UiEvent::ShopSellRequested {
            shop_id,
            npc_id,
            bag_slot,
            quantity,
        } => {
            if quantity > 0 {
                let action = ServerAction::SellItem {
                    shop_id,
                    npc_id,
                    bag_slot,
                    quantity,
                };
                if model.system_options[SystemOption::ConfirmItemSale.index()] {
                    model.modal = Some(Modal::Confirm {
                        owner: ModalOwner::Shop,
                        msg: crate::tr!("确定出售该物品？").into(),
                        on_ok: action,
                    });
                } else {
                    out.push(action);
                    // Shop.cpp deletes the local picked node immediately after
                    // NM_SELL_ITEM. A rejection exposes the unchanged server bag.
                    model.carried = None;
                }
            }
        }
        UiEvent::SetShopService(service) => model.shop_service = service,
        UiEvent::ApplyShopService { .. } => {} // Needs the item: sale_gate::shop_service.
        UiEvent::ApplyShopServiceAll {
            service,
            shop_id,
            npc_id,
        } => {
            out.push(ServerAction::ItemService {
                service,
                container: SlotRef::Bag(0),
                all_items: true,
                shop_id,
                npc_id,
            });
            model.shop_service = None;
        }

        // ── original SaleItem.cpp / BuyItem.cpp ──
        UiEvent::VendingAdvertisementInputRequested => {
            model.modal = Some(Modal::VendingAdvertisementInput {
                owner: ModalOwner::Vending,
                prompt: crate::tr!("输入摆摊广告：").into(),
            });
            model.modal_draft.clear();
        }
        UiEvent::VendingToggleRequested { on_sale } => {
            out.push(ServerAction::Vending {
                command: if on_sale {
                    VendingCommand::Stop
                } else {
                    VendingCommand::Start
                },
                target_id: String::new(),
                slot: 0,
                unit_price: 0,
                advertisement: String::new(),
            });
        }
        UiEvent::VendingPriceInputRequested { slot } => {
            model.modal = Some(Modal::VendingPriceInput {
                owner: ModalOwner::Vending,
                prompt: crate::tr!("摆摊标价（单价）：").into(),
                slot,
            });
            model.modal_draft.clear();
        }
        UiEvent::VendingBuyRequested {
            seller_id,
            slot,
            available,
            expected_unit_price,
        } => {
            if available > 1 {
                model.modal = Some(Modal::VendingQuantityInput {
                    owner: ModalOwner::Vending,
                    prompt: crate::tr!("输入购买数量：").into(),
                    seller_id,
                    slot,
                    available,
                    expected_unit_price,
                });
                model.modal_draft.clear();
            } else {
                model.modal = Some(Modal::Confirm {
                    owner: ModalOwner::Vending,
                    msg: crate::tr!("确定要购买这件物品吗？").into(), // BuyItem.cpp:115
                    on_ok: ServerAction::BuyVendingItem {
                        seller_id,
                        slot,
                        quantity: 1,
                        expected_unit_price,
                    },
                });
            }
        }
        UiEvent::VendingMessagesRequested { seller_id } => {
            if !seller_id.is_empty() {
                model.win_mut(WindowId::VendingMessages).set_open(true);
                relayer(model, WindowId::VendingMessages);
                out.push(ServerAction::Vending {
                    command: VendingCommand::ViewWords,
                    target_id: seller_id,
                    slot: 0,
                    unit_price: 0,
                    advertisement: String::new(),
                });
            }
        }
        UiEvent::VendingWordDraftChanged(value) => {
            let value: String = value.chars().filter(|value| !value.is_control()).collect();
            model.vending_word_draft = crate::truncate_source_bytes(&value, 28).to_owned();
        }
        UiEvent::VendingWordSelected { index, author } => {
            model.vending_word_selected = index;
            if !author.trim().is_empty() {
                model.chat_target = author;
                model.chat_channel = super::event::ChatChannel::Private;
            }
        }
        UiEvent::VendingWordPostRequested { seller_id } => {
            let word = model.vending_word_draft.trim().to_owned();
            if !seller_id.is_empty() && !word.is_empty() {
                out.push(ServerAction::Vending {
                    command: VendingCommand::PostWord,
                    target_id: seller_id,
                    slot: 0,
                    unit_price: 0,
                    advertisement: word,
                });
                model.vending_word_draft.clear();
            }
        }
        UiEvent::VendingWordDeleteRequested { seller_id, index } => {
            if !seller_id.is_empty() {
                out.push(ServerAction::Vending {
                    command: VendingCommand::DeleteWord,
                    target_id: seller_id,
                    slot: index,
                    unit_price: 0,
                    advertisement: String::new(),
                });
            }
        }

        // ── quick bars ──
        UiEvent::PickSkill(skill_id) => {
            if !skill_id.is_empty() {
                model.picked_skill = Some(skill_id);
                model.picked_skill_from_quick = false;
            }
        }
        UiEvent::AssignPickedSkill(slot) => {
            if slot < 10 {
                if let Some(skill_id) = model.picked_skill.take() {
                    out.push(ServerAction::act("assignskill", &skill_id, u64::from(slot)));
                }
            }
        }
        UiEvent::DropPickedSkill => drop_picked_skill(model, &mut out),
        UiEvent::GroundClickWhileCarrying => {
            if model.picked_skill.is_some() {
                drop_picked_skill(model, &mut out);
            } else {
                if let Some((source, qty)) = model
                    .carried
                    .as_ref()
                    .map(|held| (held.source, held.item.qty))
                {
                    request_item_destroy(model, source, qty);
                }
            }
        }
        UiEvent::QuickSkill(n) if n < 10 => {
            model.current_quick_skill = n as u8;
            model.right_click_rr_cursor = None;
            out.push(ServerAction::act("quickskill", "", n as u64));
        }
        UiEvent::QuickSkill(_) => {}
        UiEvent::QuickSkillSlotClicked { slot, occupant } if slot < 10 => {
            model.right_click_rr_cursor = None;
            match model.picked_skill.take() {
                Some(held) => {
                    // SwapSkill: the held skill takes the slot and the
                    // displaced one stays in the hand.
                    out.push(ServerAction::act("assignskill", &held, u64::from(slot)));
                    model.picked_skill =
                        occupant.filter(|skill| !skill.is_empty() && *skill != held);
                    model.picked_skill_from_quick = model.picked_skill.is_some();
                }
                None => {
                    model.picked_skill = occupant.filter(|skill| !skill.is_empty());
                    model.picked_skill_from_quick = model.picked_skill.is_some();
                }
            }
        }
        UiEvent::QuickSkillSlotClicked { .. } => {}
        UiEvent::SelectQuickSkill(n) if n < 10 => {
            model.current_quick_skill = n as u8;
            model.right_click_rr_cursor = None;
        }
        UiEvent::SelectQuickSkill(_) => {}
        UiEvent::QuickItem(n) => out.push(ServerAction::act("quickitem", "", n as u64)),

        // ── chat ──
        UiEvent::ChatChannel(c) => {
            // Status.cpp SetChannel (left button / Alt+N): selecting a muted
            // channel also re-opens it and logs the change.
            model.chat_channel = c;
            model.chat_channel_menu_open = false;
            open_chat_channel(model, c.source_id());
        }
        UiEvent::ChatSystemChannel => {
            // Alt+7 is SetChannel(6): it re-opens the system log. The typed
            // chat protocol has no system send channel, so the send channel
            // is left unchanged.
            model.chat_channel_menu_open = false;
            open_chat_channel(model, 6);
        }
        UiEvent::ChatChannelMenu => {
            model.chat_channel_menu_open = !model.chat_channel_menu_open;
            model.chat_color_menu_open = false;
        }
        UiEvent::ChatChannelFilter(channel @ 0..=6) => {
            // Status.cpp SetChannel right button toggles and logs either way.
            let enabled = &mut model.chat_channel_enabled[usize::from(channel)];
            *enabled = !*enabled;
            let verb = if *enabled { crate::tr!("打开") } else { crate::tr!("关闭") };
            model.chat_notice = Some(crate::tr!(
                "你{verb}了{}聊",
                SOURCE_CHANNEL_SHORT[usize::from(channel)]
            ));
        }
        UiEvent::ChatChannelFilter(_) => {}
        UiEvent::ChatChannelSwitch(channel) => chat::switch_channel(model, channel),
        UiEvent::ChatFocus(focus) => model.chat_focus = focus,
        UiEvent::ChatTargetChanged(target) => {
            model.chat_target = target;
            if !model.chat_target.trim().is_empty() {
                model.chat_notice = None;
            }
        }
        UiEvent::ChatPlayerMenuOpened { name, x, y } => {
            model.chat_player_menu = (!name.trim().is_empty()).then_some(name);
            model.chat_player_menu_anchor = [x, y];
            model.player_menu = None;
            model.chat_channel_menu_open = false;
            model.chat_color_menu_open = false;
            model.chat_history_menu = None;
        }
        UiEvent::ChatPlayerMenuClosed => model.chat_player_menu = None,
        UiEvent::ChatPlayerAction(action) => {
            crate::chat_player_menu::reduce(model, action, &mut out)
        }
        UiEvent::PlayerMenuOpened(menu) => crate::player_menu::open(model, menu),
        UiEvent::PlayerMenuClosed => model.player_menu = None,
        UiEvent::PlayerMenuAction(action) => crate::player_menu::reduce(model, action, &mut out),
        UiEvent::ChatScroll(line) => model.chat_scroll = line,
        UiEvent::SystemLogScroll(line) => model.system_log_scroll = line,
        UiEvent::ChatHistoryMenu(kind) => {
            model.chat_history_menu = (model.chat_history_menu != Some(kind)).then_some(kind);
            model.chat_player_menu = None;
            model.chat_channel_menu_open = false;
            model.chat_color_menu_open = false;
        }
        UiEvent::ChatHistorySelected { kind, index } => {
            let selected = match kind {
                super::event::ChatHistoryKind::Target => model.chat_target_history.get(index),
                super::event::ChatHistoryKind::Draft => model.chat_draft_history.get(index),
            }
            .cloned();
            if let Some(selected) = selected {
                match kind {
                    super::event::ChatHistoryKind::Target => {
                        model.chat_target = selected;
                        model.chat_focus = super::event::ChatFocus::Target;
                    }
                    super::event::ChatHistoryKind::Draft => {
                        model.chat_draft = selected;
                        model.chat_focus = super::event::ChatFocus::Draft;
                    }
                }
            }
            model.chat_history_menu = None;
        }
        UiEvent::ChatHistoryClosed => model.chat_history_menu = None,
        UiEvent::ChatHistoryRecall { kind, older } => recall_chat_history(model, kind, older),
        UiEvent::ChatDraftChanged(text) => model.chat_draft = text,
        UiEvent::ChatSubmit(text) => chat::submit_chat(model, text, None, &mut out),
        UiEvent::ChatClearRequested => model.chat_clear_confirmation = true,
        UiEvent::ChatClearConfirmed => {
            model.chat_clear_confirmation = false;
            model.chat_notice = None;
        }
        UiEvent::ChatClearCancelled => model.chat_clear_confirmation = false,
        UiEvent::ChatColorMenu => {
            model.chat_color_menu_open = !model.chat_color_menu_open;
            model.chat_channel_menu_open = false;
        }
        UiEvent::ChatColorSelected(index @ 0..=27) => {
            model.chat_colors[model.chat_channel.source_id() as usize] = index;
            model.chat_color_menu_open = false;
        }
        UiEvent::ChatColorSelected(_) => {}

        UiEvent::AssistantTab(tab) => {
            model.assistant.runtime.selected_tab = tab;
        }
        // No authoritative world was supplied: fail closed rather than acting
        // on a stale selected row. Production calls reduce_with_world.
        UiEvent::AssistantItems(_) => {}
        UiEvent::AssistantSetting(setting) => model.assistant.toggle_setting(setting),

        UiEvent::ToggleSystemOption(option) => {
            let value = &mut model.system_options[option.index()];
            *value = !*value;
        }
        UiEvent::SetScreenMode(mode) => model.screen_mode = mode,
        UiEvent::SystemSettings(event) => crate::system_settings::reduce(model, event),
        // The shell applies the UI language, remembers it and tells the server.
        UiEvent::SetLocale(locale) => out.push(ServerAction::SetLocale(locale)),

        UiEvent::ToggleHudPopup(popup) => {
            model.hud_popup = (model.hud_popup != Some(popup)).then_some(popup);
        }
        UiEvent::CloseHudPopup => model.hud_popup = None,
        UiEvent::SelectHudAction(index @ 0..=8) => {
            model.hud_popup = None;
            // Recovered source `[单人]` table: menu rows 0..8 map to 20..28.
            out.push(ServerAction::AppearanceAction(20 + index));
        }
        UiEvent::SelectHudAction(9) => {
            model.hud_popup = None;
            out.push(ServerAction::Sit);
        }
        UiEvent::SelectHudAction(_) => {}
        UiEvent::Pk(event) => crate::pk_mode::reduce(model, event, &mut out),
        UiEvent::SelectHelpPage(index @ 0..=3) => {
            model.help_index = index;
            model.hud_popup = Some(HudPopup::Help);
        }
        UiEvent::SelectHelpPage(_) => {}
        UiEvent::ExitChoice(choice) => {
            model.hud_popup = None;
            match choice {
                ExitChoice::SystemOptions => {
                    replace_window_group(model, WindowId::System);
                    model.win_mut(WindowId::System).set_open(true);
                    relayer(model, WindowId::System);
                }
                ExitChoice::OfflineTrust => crate::pk_mode::begin_logout(model, Trust, &mut out),
                ExitChoice::ReturnToLogin => crate::pk_mode::begin_logout(model, ReturnToLogin, &mut out),
                ExitChoice::Quit => crate::pk_mode::begin_logout(model, Quit, &mut out),
                ExitChoice::Return => {}
            }
        }
        UiEvent::CycleMinimapSize => model.minimap_state = (model.minimap_state + 1) % 3,
        // SmallMap.cpp ChangeSize: numpad -/+ (and `) step through the three
        // source sizes and wrap, exactly like the top-bar cycle button.
        UiEvent::ResizeMinimap(delta) => {
            model.minimap_state =
                (i16::from(model.minimap_state) + i16::from(delta)).rem_euclid(3) as u8;
        }

        // ── world actions ──
        UiEvent::Autoplay => out.push(ServerAction::AssistantWindow(
            crate::assistant::window::WindowCommand::ToggleRun,
        )),
        UiEvent::Mount => out.push(ServerAction::ToggleMount),
        UiEvent::Rest => out.push(ServerAction::Sit),
        UiEvent::Revive => out.push(ServerAction::act("revive", "", 0)),
        UiEvent::Interact => out.push(ServerAction::act("interact", "", 0)),
    }
    out
}

/// Keep the just-touched window on top for overlap layering (no dragging — this
/// is purely open-order z, not a movable position).
fn relayer(model: &mut UiModel, id: WindowId) {
    model.z_order.retain(|&w| w != id);
    if model.is_open(id) {
        model.z_order.push(id);
    }
    // Assistant.dfm is a separate fsStayOnTop tool window, not a game dock.
    if model.is_open(WindowId::Assistant) {
        model.z_order.retain(|id| *id != WindowId::Assistant);
        model.z_order.push(WindowId::Assistant);
    }
}

/// SmallMap.cpp OnInput0Ok: "x,y" auto-moves to that source cell; any
/// other text of at least two bytes is an exact current-map NPC name.
fn locate_npc(model: &mut UiModel, value: &str, out: &mut Vec<ServerAction>) {
    let value = crate::truncate_source_bytes(value, NPC_LOCATE_MAX_BYTES);
    if crate::source_byte_len(value) < 2 {
        return;
    }
    if let Some((x, y)) = value.split_once(',') {
        out.push(ServerAction::NavigateNpc {
            name: String::new(),
            x: source_atoi(x).saturating_mul(128),
            y: source_atoi(y).saturating_mul(64),
        });
        return;
    }
    match model
        .npc_locate_targets
        .iter()
        .find(|npc| npc.name == value)
    {
        Some(npc) => out.push(ServerAction::NavigateNpc {
            name: npc.name.clone(),
            x: npc.x,
            y: npc.y,
        }),
        None => {
            // SmallMap.cpp:620-623 opens a message box (GpGame->ShowMessage).
            model.modal = Some(Modal::Notice {
                owner: ModalOwner::Shared,
                msg: crate::tr!("当前地图没有您要找的NPC或者此NPC不能自动查找").into(),
            });
        }
    }
}

/// KmMySkill::DropPickSkill (Skill.cpp:199-216): a skill taken off the quick
/// bar (`m_FreePick`) is freed, i.e. its quick slot is cleared.
fn drop_picked_skill(model: &mut UiModel, out: &mut Vec<ServerAction>) {
    if let Some(skill_id) = model.picked_skill.take() {
        if model.picked_skill_from_quick {
            out.push(ServerAction::act("clearquickskill", &skill_id, 0));
        }
    }
    model.picked_skill_from_quick = false;
}

/// KmEquip::DropItem (Equip.cpp:371-389). The client snapshot carries no
/// item-lock, task, owner or class flag on `ItemRef`, so those refusals stay
/// authoritative on the server (`inventory::discard_item`); only bag items
/// have a typed destroy path.
/// `Modal::Input` verb of the first 输入加锁密码： prompt (local only).
pub const LOCK_FIRST_VERB: &str = "itemlockfirst";
/// `Modal::Input` verb of the 重复输入密码： prompt (local only).
pub const LOCK_REPEAT_VERB: &str = "itemlockrepeat";

/// ItemMenu.cpp row 6 销毁 (110-122): `确定要销毁这件物品吗？` then
/// `销毁物品`. The server applies the menu rules (lock, 认主, 藏珍阁), not
/// the cursor-drop rules.
fn request_menu_destroy(model: &mut UiModel, slot: SlotRef) {
    let SlotRef::Bag(index) = slot else {
        return;
    };
    model.modal_draft.clear();
    model.modal = Some(Modal::Confirm {
        owner: ModalOwner::Shared,
        msg: crate::tr!("确定要销毁这件物品吗？").into(),
        on_ok: ServerAction::act("itemdestroy", "", u64::from(index)),
    });
}

fn request_item_destroy(model: &mut UiModel, slot: SlotRef, qty: u32) {
    // Other cursor sources have no typed destroy command; keep the item held.
    let SlotRef::Bag(index) = slot else {
        return;
    };
    model.modal_draft.clear();
    model.modal = Some(Modal::Confirm {
        owner: ModalOwner::Shared,
        msg: crate::tr!("确定要销毁这件物品吗？").into(),
        // The server destroys a whole stack only (`inventory::discard_item`).
        on_ok: ServerAction::act("drop", &qty.to_string(), u64::from(index)),
    });
}

/// The source UI manager's `KmUiList::Hide(m_X, m_Y)` (blade2
/// KmUiList.cpp:72-80) hides every other window whose origin equals the
/// opening window's origin. Windows without a managed origin never replace.
fn replace_window_group(model: &mut UiModel, id: WindowId) {
    let Some(origin) = id.replacement_origin() else {
        return;
    };
    for replaced in WindowId::ALL {
        if replaced != id
            && replaced.replacement_origin() == Some(origin)
            && model.is_open(replaced)
        {
            model.win_mut(replaced).set_open(false);
            model.z_order.retain(|&window| window != replaced);
        }
    }
}
