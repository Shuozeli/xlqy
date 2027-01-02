//! Exhaustive contracts for the declarative UI vocabulary.
//!
//! These tests intentionally exercise every table-like identity mapping and
//! parser route. Adding a new UI command or fixed window without extending
//! this file should lower the coverage gate immediately.

mod common;

use common::world;
use xlqy_core::*;

fn verb(action: &ServerAction) -> &str {
    match action {
        ServerAction::Act { verb, .. } => verb,
        ServerAction::Trade(intent) => intent.verb(),
        ServerAction::Chat { .. } => "chat",
        ServerAction::Discard { .. } => "discard",
        ServerAction::Craft { .. } => "craft",
        ServerAction::CraftPrompt { .. } => "craft-prompt",
        ServerAction::MoveItem { .. } => "move-item",
        ServerAction::StoreBatch { .. } => "store-batch",
        ServerAction::TransferStoreGold { .. } => "transfer-store-gold",
        ServerAction::OpenCashShopMenu => "open-cash-shop-menu",
        ServerAction::OpenAssistantShop(_) => "open-assistant-shop",
        ServerAction::RequestRanking(_) => "request-ranking",
        ServerAction::RequestPlayerLog(_) => "request-player-log",
        ServerAction::Afk(_) => "afk",
        ServerAction::SetLocale(_) => "set-locale",
        ServerAction::OpenGuide(_) => "open-guide",
        ServerAction::Welfare(_) => "welfare",
        ServerAction::Mailbox(_) => "mailbox",
        ServerAction::Feedback(_) => "feedback",
        ServerAction::EquipmentUpgrade(_) => "equipment-upgrade",
        ServerAction::EquipmentRefine(_) => "equipment-refine",
        ServerAction::AssistantWindow(_) => "assistant-window",
        ServerAction::AssistantMedicine(_) => "assistant-medicine-edit",
        ServerAction::AssistantProtection(_) => "assistant-protection-edit",
        ServerAction::AssistantChat(_) => "assistant-chat-edit",
        ServerAction::AssistantBasic(_) => "assistant-basic-edit",
        ServerAction::AssistantLearning(_) => "assistant-learning",
        ServerAction::AssistantExchange(_) => "assistant-exchange",
        ServerAction::AssistantFilters(_) => "assistant-filters-edit",
        ServerAction::AssistantSkill(_) => "assistant-skill-edit",
        ServerAction::AssistantStatistics(_) => "assistant-statistics",
        ServerAction::AssistantActivityEnabled { .. } => "assistant-activity-edit",
        ServerAction::BuyItem { .. } => "buy-item",
        ServerAction::SellItem { .. } => "sell-item",
        ServerAction::InventoryItem { .. } => "inventory-item",
        ServerAction::ItemService { .. } => "item-service",
        ServerAction::Vending { .. } => "vending",
        ServerAction::BuyVendingItem { .. } => "buy-vending-item",
        ServerAction::NavigateTaskNpc { .. } => "navigate-task-npc",
        ServerAction::NavigateNpc { .. } => "navigate-npc",
        ServerAction::GoTo(_) => "go-to",
        ServerAction::ToggleMount => "toggle-mount",
        ServerAction::Sit => "sit",
        ServerAction::AppearanceAction(_) => "appearance-action",
        ServerAction::SetPkMode(_) => "set-pk-mode",
        ServerAction::Quit => "quit",
        ServerAction::ReturnToLogin => "return-to-login",
        ServerAction::EquipmentInlay(_) => "equipment-inlay",
        ServerAction::EquipmentRecycle(_) => "equipment-recycle",
        ServerAction::V3(_) => "v3",
    }
}

#[test]
fn every_window_identity_round_trips_and_has_copy() {
    let windows = [
        (WindowId::Character, "Character", "角色"),
        (WindowId::Inventory, "Inventory", "背包"),
        (WindowId::Skill, "Skill", "法术技能"),
        (WindowId::Task, "Task", "任务"),
        (WindowId::TaskQuery, "TaskQuery", "任务查询"),
        (WindowId::Nearby, "Nearby", "周围玩家"),
        (WindowId::UserData, "UserData", "用户资料"),
        (WindowId::LifeSkill, "LifeSkill", "生活技能"),
        (WindowId::Storage, "Storage", "珍藏阁"),
        (WindowId::NpcSearch, "NpcSearch", "NPC查询"),
        (WindowId::Shop, "Shop", "商城"),
        (WindowId::VendingSeller, "VendingSeller", "我的商店"),
        (WindowId::VendingBuyer, "VendingBuyer", "玩家商店"),
        (WindowId::VendingMessages, "VendingMessages", "摆摊留言"),
        (WindowId::Trade, "Trade", "交易"),
        (WindowId::Team, "Team", "组队"),
        (WindowId::Friend, "Friend", "好友"),
        (WindowId::Guild, "Guild", "帮派"),
        (WindowId::Assistant, "Assistant", "仙侣助手"),
        (WindowId::TopTen, "TopTen", "仙侣风云榜"),
        (WindowId::System, "System", "系统"),
        (WindowId::PlayerLog, "PlayerLog", "日志"),
        (WindowId::ActivityHub, "ActivityHub", "日常活动"),
        (WindowId::Mailbox, "Mailbox", "邮箱"),
        (WindowId::DailyPanel, "DailyPanel", "每日日常"),
        (WindowId::Feedback, "Feedback", "问题反馈"),
        (WindowId::Chat, "Chat", "聊天"),
    ];
    assert_eq!(windows.len(), WindowId::ALL.len());
    for (window, name, title) in windows {
        assert_eq!(window.name(), name);
        assert_eq!(window.title(), title);
        assert_eq!(WindowId::parse(name), Some(window));
    }
    assert_eq!(WindowId::parse("仓库"), Some(WindowId::Storage));
    assert_eq!(WindowId::parse("技能"), Some(WindowId::Skill));
    assert_eq!(WindowId::parse("unknown"), None);
}

#[test]
fn every_slot_identity_round_trips_and_rejects_invalid_values() {
    let equips = [
        EquipSlot::Head,
        EquipSlot::Body,
        EquipSlot::Ring1,
        EquipSlot::Ring2,
        EquipSlot::Wrist,
        EquipSlot::Robe,
        EquipSlot::Foot,
        EquipSlot::Weapon,
        EquipSlot::Mount,
        EquipSlot::Pet,
    ];
    for (index, slot) in equips.into_iter().enumerate() {
        assert_eq!(slot.to_idx(), index as u32);
        assert_eq!(EquipSlot::from_idx(index as u32), Some(slot));
        let reference = SlotRef::Equip(slot);
        assert_eq!(SlotRef::parse("Equip", index as u32), Some(reference));
        assert_eq!(reference.name(), format!("Equip:{index}"));
    }
    let slots = [
        (SlotRef::Cursor, "Cursor", "Cursor"),
        (SlotRef::Bag(3), "Bag", "Bag:3"),
        (SlotRef::QuickItem(3), "QuickItem", "QuickItem:3"),
        (SlotRef::LifeSkill(3), "LifeSkill", "LifeSkill:3"),
        (SlotRef::Trade(3), "Trade", "Trade:3"),
        (SlotRef::Storage(3), "Storage", "Storage:3"),
    ];
    for (slot, container, name) in slots {
        assert_eq!(slot.name(), name);
        assert_eq!(SlotRef::parse(container, 3), Some(slot));
    }
    assert_eq!(EquipSlot::from_idx(10), None);
    assert_eq!(SlotRef::parse("Equip", 10), None);
    assert_eq!(SlotRef::parse("unknown", 0), None);
}

#[test]
fn every_small_ui_enum_has_stable_server_and_display_mappings() {
    for (stat, index, field, label) in [
        (Stat::Str, 0, "strength", "力"),
        (Stat::Cel, 1, "celerity", "敏"),
        (Stat::Body, 2, "body", "体"),
        (Stat::Soul, 3, "soul", "魂"),
    ] {
        assert_eq!(
            (stat.idx(), stat.field(), stat.label()),
            (index, field, label)
        );
    }
    for (action, expected, targeted, label) in [
        (TeamAct::New, Some("newteam"), false, "新建队伍"),
        (TeamAct::Kick, Some("kick"), true, "踢出队伍"),
        (TeamAct::Transfer, Some("transferleader"), true, "移交队长"),
        (TeamAct::Leave, Some("leaveteam"), false, "离开队伍"),
        (TeamAct::Invite, Some("teaminvite"), false, "邀请加入"),
        (
            TeamAct::InspectAttributes,
            None,
            true,
            "查看属性",
        ),
        (TeamAct::Locate, None, true, "查看座标"),
        (
            TeamAct::InspectEquipment,
            None,
            true,
            "查看装备",
        ),
    ] {
        assert_eq!(action.verb(), expected);
        assert_eq!(action.needs_target(), targeted);
        assert_eq!(action.label(), label);
    }
    assert!(TeamAct::Invite.targets_nearby());
    assert!(!TeamAct::Kick.targets_nearby());
    for (mode, wire, label) in [
        (TeamExpMode::Exclusive, 0, "独享模式"),
        (TeamExpMode::Shared, 1, "共享模式"),
    ] {
        assert_eq!((mode.wire(), mode.label()), (wire, label));
    }
    for (mode, wire, label) in [
        (TeamItemMode::Personal, 0, "个人拾取"),
        (TeamItemMode::Free, 1, "自由拾取"),
        (TeamItemMode::RoundRobin, 2, "轮流拾取"),
    ] {
        assert_eq!((mode.wire(), mode.label()), (wire, label));
    }
    for (action, expected, label) in [
        (SocialAct::Team, Some("teaminvite"), "组队"),
        (SocialAct::Trade, Some("tradereq"), "交易"),
        (SocialAct::Friend, Some("friendadd"), "好友"),
        (SocialAct::Whisper, None, "私聊"),
        // The questions about a player go out by name (`player_sheet`).
        (SocialAct::Profile, None, "资料"),
        (SocialAct::Attributes, None, "属性"),
        (SocialAct::Equipment, None, "装备"),
        (SocialAct::Guild, None, "帮派"),
    ] {
        assert_eq!((action.verb(), action.label()), (expected, label));
    }
    for (action, expected, label) in [
        (TradeAct::Lock, "tradelock", "锁定"),
        (TradeAct::Unlock, "tradeunlock", "解锁"),
        (TradeAct::Confirm, "tradeok", "交易"),
        (TradeAct::Cancel, "tradecancel", "取消"),
    ] {
        assert_eq!((action.verb(), action.label()), (expected, label));
    }
    for (index, tab, label, add, delete, confirms) in [
        (
            0,
            FriendTab::Friends,
            "好友",
            "friendadd",
            "frienddel",
            true,
        ),
        (1, FriendTab::Enemies, "仇人", "enemyadd", "enemydel", false),
        (2, FriendTab::Blocked, "屏蔽", "blockadd", "blockdel", false),
    ] {
        assert_eq!(FriendTab::from_idx(index), tab);
        assert_eq!(tab.idx(), index);
        assert_eq!(
            (tab.label(), tab.add_verb(), tab.del_verb()),
            (label, add, delete)
        );
        assert_eq!(tab.del_confirms(), confirms);
    }
    assert_eq!(FriendTab::from_idx(99), FriendTab::Friends);
    for (channel, name) in [
        (ChatChannel::World, "世界"),
        (ChatChannel::Map, "本图"),
        (ChatChannel::Near, "附近"),
        (ChatChannel::Team, "组队"),
        (ChatChannel::Guild, "帮派"),
        (ChatChannel::Private, "私聊"),
    ] {
        assert_eq!(channel.name(), name);
    }
}

#[test]
fn parser_accepts_the_complete_declared_command_vocabulary() {
    let world = world();
    let commands = [
        "toggle:Character",
        "open:背包",
        "close:Skill",
        "cast:skill/id",
        "cancel",
        "slotclick:Bag:1",
        "slotclick:Equip:7",
        "slotclick:Cursor:0",
        "use:Bag:5",
        "drop:Bag:1",
        "sortbag",
        "bagpage:4",
        "alloc:Str",
        "alloc:敏",
        "alloc:Body",
        "alloc:魂",
        "confirmalloc",
        "cancelalloc",
        "portrait:next",
        "portrait:prev",
        "portrait:23",
        "upskill:skill/id",
        "skillpage:3",
        "selecttask:2",
        "task:Reset",
        "task:query",
        "task:Hint",
        "queryrow:2",
        "autofind",
        "nearrow:3",
        "social:Team",
        "social:交易",
        "social:Friend",
        "social:私聊",
        "teamrow:2",
        "team:New",
        "team:踢出",
        "team:Transfer",
        "team:离队",
        "team:邀请",
        "team:Attributes",
        "team:坐标",
        "team:Equipment",
        "teamexp:0",
        "teamexp:1",
        "teamitem:0",
        "teamitem:1",
        "teamitem:2",
        "friendrow:2",
        "friendinspect:2",
        "friendtab:2",
        "friendadd",
        "frienddel",
        "modalok",
        "modalcancel",
        "modalinput:张三",
        "tradegoldinput",
        "trade:Lock",
        "trade:交易",
        "trade:Cancel",
        "quickskill:4",
        "quickitem:3",
        "channel:World",
        "channel:本图",
        "channel:Near",
        "channel:组队",
        "channel:Guild",
        "channel:私聊",
        "chat:hello:world",
        "autoplay",
        "mount",
        "rest",
        "revive",
        "interact",
    ];
    for command in commands {
        assert!(
            parse_event(command, &world).is_some(),
            "failed to parse {command}"
        );
    }
    for invalid in [
        "",
        "wat",
        "toggle:wat",
        "slotclick:wat:0",
        "slotclick:Equip:99",
        "bagpage:x",
        "alloc:wat",
        "portrait:wat",
        "task:wat",
        "social:wat",
        "team:wat",
        "trade:wat",
        "channel:wat",
    ] {
        assert!(
            parse_event(invalid, &world).is_none(),
            "accepted invalid {invalid}"
        );
    }
}

#[test]
fn text_projection_renders_every_window_modal_and_conditional_branch() {
    let mut world = world();
    world.char.title = "大侠".into();
    world.char.rota = "花名".into();
    world.char.partner = "伴侣".into();
    world.char.master = "师父".into();
    world.quests.push(Quest {
        title: "测试任务".into(),
        status: "进行中".into(),
        text: "任务正文".into(),
        objectives: vec![QuestObj {
            kind: "击杀".into(),
            target: "山贼".into(),
            progress: 1,
            required: 2,
            ..Default::default()
        }],
        ..Default::default()
    });
    world.task_query.push(QueryRow {
        npc: "掌门".into(),
        task: "入门".into(),
        level: 1,
        taken: true,
        ..Default::default()
    });

    let mut model = UiModel::default();
    let mut rendered = String::new();
    for window in [
        WindowId::Character,
        WindowId::Inventory,
        WindowId::Skill,
        WindowId::Task,
        WindowId::TaskQuery,
        WindowId::Nearby,
        WindowId::UserData,
        WindowId::LifeSkill,
        WindowId::Storage,
        WindowId::NpcSearch,
        WindowId::Shop,
        WindowId::Trade,
        WindowId::Team,
        WindowId::Friend,
        WindowId::Guild,
        WindowId::System,
    ] {
        reduce(&mut model, UiEvent::OpenWindow(window));
        rendered.push_str(&render_text(&model, &world));
    }
    model.pending_alloc = [1, 0, 1, 0];
    model.carried = Some(Carried {
        source: SlotRef::Bag(1),
        item: ItemRef {
            name: "暗龙冠".into(),
            qty: 1,
            ..Default::default()
        },
    });
    model.modal = Some(Modal::Dialogue);
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Character));
    rendered.push_str(&render_text(&model, &world));
    for expected in [
        "光标: 暗龙冠",
        "模态: 对话",
        "大侠",
        "加点未提交",
        "测试任务",
        "掌门",
        "该窗口尚未实现",
        "聊天频道",
    ] {
        assert!(rendered.contains(expected), "missing {expected}");
    }

    model.modal = Some(Modal::Confirm {
        owner: ModalOwner::Shared,
        msg: "确认内容".into(),
        on_ok: ServerAction::Act {
            verb: "ok".into(),
            arg: String::new(),
            idx: 0,
        },
    });
    assert!(render_text(&model, &world).contains("确认「确认内容」"));
    model.modal = Some(Modal::Input {
        owner: ModalOwner::Shared,
        prompt: "输入内容".into(),
        verb: "input".into(),
        idx: 0,
    });
    assert!(render_text(&model, &world).contains("输入「输入内容」"));
    model.modal = None;
    model.carried = None;
    model.z_order.clear();
    assert!(render_text(&model, &world).contains("窗口(z序): 无"));
}

#[test]
fn reducer_covers_world_quick_modal_and_unsupported_slot_paths() {
    let world = world();
    let mut model = UiModel::default();
    let mut observed = Vec::new();
    for event in [
        UiEvent::QuickSkill(2),
        UiEvent::QuickItem(3),
        UiEvent::ChatSubmit("hello".into()),
        UiEvent::Autoplay,
        UiEvent::Mount,
        UiEvent::Rest,
        UiEvent::Revive,
        UiEvent::Interact,
        UiEvent::TradeAction(TradeAct::Lock),
        UiEvent::TradeAction(TradeAct::Confirm),
        UiEvent::TradeAction(TradeAct::Cancel),
    ] {
        observed.extend(reduce(&mut model, event));
    }
    assert_eq!(
        observed.iter().map(verb).collect::<Vec<_>>(),
        [
            "quickskill",
            "quickitem",
            "chat",
            "assistant-window",
            "toggle-mount",
            "sit",
            "revive",
            "interact",
            "tradelock",
            "tradeok",
            "tradecancel"
        ]
    );
    assert!(!model.assistant.runtime.running);

    reduce(
        &mut model,
        UiEvent::SlotClicked {
            slot: SlotRef::QuickItem(0),
            occupant: Some(ItemRef {
                name: "药".into(),
                ..Default::default()
            }),
        },
    );
    assert!(reduce(
        &mut model,
        UiEvent::SlotClicked {
            slot: SlotRef::Storage(0),
            occupant: None,
        }
    )
    .is_empty());
    assert!(model.carried.is_none());

    assert!(slot_occupant(&world, SlotRef::Cursor).is_none());
    assert!(slot_occupant(&world, SlotRef::QuickItem(0)).is_none());
    assert!(slot_occupant(&world, SlotRef::LifeSkill(0)).is_none());
    assert_eq!(
        slot_occupant(&world, SlotRef::Trade(0))
            .as_ref()
            .map(|item| item.name.as_str()),
        Some("玄铁剑")
    );
    assert!(slot_occupant(&world, SlotRef::Storage(0)).is_none());

    model.modal = Some(Modal::Dialogue);
    assert!(reduce(&mut model, UiEvent::ModalConfirm).is_empty());
    model.modal = Some(Modal::Dialogue);
    assert!(reduce(&mut model, UiEvent::ModalInput("ignored".into())).is_empty());
}

#[test]
fn source_hud_popups_are_typed_and_mutually_exclusive() {
    let mut model = UiModel::default();
    assert_eq!(model.help_index, 3);

    assert!(reduce(&mut model, UiEvent::ToggleHudPopup(HudPopup::Battle)).is_empty());
    assert_eq!(model.hud_popup, Some(HudPopup::Battle));
    assert!(reduce(&mut model, UiEvent::ToggleHudPopup(HudPopup::Action)).is_empty());
    assert_eq!(model.hud_popup, Some(HudPopup::Action));
    assert!(reduce(&mut model, UiEvent::ToggleHudPopup(HudPopup::WorldMap)).is_empty());
    assert_eq!(model.hud_popup, Some(HudPopup::WorldMap));

    assert_eq!(
        reduce(&mut model, UiEvent::SelectHudAction(0)),
        vec![ServerAction::AppearanceAction(20)]
    );
    assert_eq!(model.hud_popup, None);

    model.hud_popup = Some(HudPopup::WorldMap);
    assert_eq!(
        reduce(
            &mut model,
            UiEvent::ActivityShortcut(activity_shortcuts::ActivityShortcut::Welfare)
        ),
        vec![
            ServerAction::Welfare(welfare::WelfareAction::Status),
            ServerAction::Afk(afk::AfkRequest::new(afk::AfkAction::Status)),
        ]
    );
    assert_eq!(model.hud_popup, None);
    assert!(model.is_open(WindowId::ActivityHub));
    assert_eq!(
        model.activity_hub.active_tab,
        activity_hub::ActivityTab::Welfare
    );

    assert_eq!(model.minimap_state, 0);
    reduce(&mut model, UiEvent::CycleMinimapSize);
    assert_eq!(model.minimap_state, 1);
    reduce(&mut model, UiEvent::CycleMinimapSize);
    reduce(&mut model, UiEvent::CycleMinimapSize);
    assert_eq!(model.minimap_state, 0);
    assert_eq!(
        reduce(&mut model, UiEvent::SelectHudAction(9)),
        vec![ServerAction::Sit]
    );
    model.pk.char_level = 80;
    model.pk.asc_class = xlqy_core::AscensionClass::Third;
    assert!(reduce(&mut model, UiEvent::Pk(pk_mode::PkUiEvent::Select(2))).is_empty());
    assert_eq!(
        reduce(&mut model, UiEvent::ModalConfirm),
        vec![ServerAction::SetPkMode(2)]
    );

    reduce(&mut model, UiEvent::ToggleHudPopup(HudPopup::Help));
    reduce(&mut model, UiEvent::SelectHelpPage(0));
    assert_eq!(
        (model.hud_popup, model.help_index),
        (Some(HudPopup::Help), 0)
    );
    reduce(&mut model, UiEvent::CloseHudPopup);
    assert_eq!(model.hud_popup, None);

    reduce(&mut model, UiEvent::ToggleHudPopup(HudPopup::Exit));
    assert_eq!(
        reduce(&mut model, UiEvent::ExitChoice(ExitChoice::ReturnToLogin)),
        vec![ServerAction::ReturnToLogin]
    );
    assert_eq!(
        reduce(&mut model, UiEvent::ExitChoice(ExitChoice::Quit)),
        vec![ServerAction::Quit]
    );
}

#[test]
fn minimap_keyboard_resize_wraps_through_the_three_source_states() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    reduce(&mut model, UiEvent::ResizeMinimap(-1));

    // Assert: SmallMap.cpp ChangeSize(FALSE) wraps 0 -> 2.
    assert_eq!(model.minimap_state, 2);
    reduce(&mut model, UiEvent::ResizeMinimap(1));
    assert_eq!(model.minimap_state, 0);
    reduce(&mut model, UiEvent::ResizeMinimap(1));
    reduce(&mut model, UiEvent::ResizeMinimap(1));
    reduce(&mut model, UiEvent::ResizeMinimap(1));
    assert_eq!(model.minimap_state, 0);
}
