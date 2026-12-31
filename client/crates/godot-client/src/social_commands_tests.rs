use std::sync::{Mutex, MutexGuard};

use serde_json::json;
use xlqy_app::{ClientCommand, TeamCommand};
use xlqy_core::{
    FriendRow, GuildMember, GuildSnap, ItemInstance, ServerAction, TradeIntent, VendingListing,
    VendingSnap,
};

use super::*;
use crate::mobile_commands_impl::{execute_commands, MobileCmd, MobileRuntimeState};
use crate::{MapGrid, QueuedAction, Walker};

/// A phone: its commands go through the real command table, and the pushed
/// events through the shared reducer, as `GameCore::tick` does.
struct Phone {
    world: WorldSnapshot,
    model: UiModel,
    state: MobileRuntimeState,
    sent: Vec<ServerAction>,
    queued: Vec<QueuedAction>,
    _serial: MutexGuard<'static, ()>,
}

static SERIAL: Mutex<()> = Mutex::new(());

impl Phone {
    fn new(world: WorldSnapshot) -> Self {
        Self {
            world,
            model: UiModel::default(),
            state: MobileRuntimeState::default(),
            sent: Vec::new(),
            queued: Vec::new(),
            _serial: SERIAL
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        }
    }

    fn act(&mut self, verb: &str, arg: &str, a: i32, b: i32) {
        let mut ui_events = Vec::new();
        let mut actions = Actions::default();
        execute_commands(
            vec![MobileCmd {
                verb: verb.into(),
                arg: arg.into(),
                a,
                b,
            }],
            &mut self.state,
            true,
            0.0,
            &mut Vec::new(),
            &self.world,
            &mut self.model,
            &mut Walker::default(),
            &MapGrid::default(),
            &mut actions,
            &mut ui_events,
            &mut Default::default(),
        );
        self.queued.extend(actions.0);
        for event in ui_events {
            self.sent.extend(ui::dispatch_with_world(
                &mut self.model,
                event,
                &mut self.world,
            ));
        }
    }

    /// What the phone's question shows beside its text.
    fn question(&self) -> Value {
        crate::prompt_projection::with_details(json!({}), &self.model, &self.world)
    }

    fn prompt_text(&self) -> String {
        match &self.model.modal {
            Some(Modal::Input { prompt, .. } | Modal::VendingQuantityInput { prompt, .. }) => {
                prompt.clone()
            }
            Some(Modal::Confirm { msg, .. } | Modal::Notice { msg, .. }) => msg.clone(),
            _ => String::new(),
        }
    }

    /// The one routed action sent, as verb, argument and list place.
    fn only_act(&self) -> (&str, &str, u64) {
        let [ServerAction::Act { verb, arg, idx }] = self.sent.as_slice() else {
            panic!("one routed action expected, got {:?}", self.sent)
        };
        (verb, arg, *idx)
    }
}

fn member(name: &str, rank: &str) -> GuildMember {
    GuildMember {
        name: name.into(),
        rank: rank.into(),
        ..Default::default()
    }
}

fn guild_world(own: &str) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = own.into();
    world.guild = GuildSnap {
        name: "测试帮".into(),
        master: "掌门".into(),
        members: vec![
            member("掌门", "帮主"),
            member("副手", "副帮主"),
            member("弟子", "帮众"),
        ],
        ..Default::default()
    };
    world
}

fn stall_world(qty: i64) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.level = 30;
    world.char.gold = 1_000;
    world.vending = Some(VendingSnap {
        seller_id: "entity/player/摊主".into(),
        seller_name: "摊主".into(),
        listings: vec![VendingListing {
            slot: 3,
            item: ItemInstance {
                name: "止血散".into(),
                qty,
                ..Default::default()
            },
            unit_price: 20,
        }],
        ..Default::default()
    });
    world
}

// ── Stalls ──

#[test]
fn a_refused_purchase_is_explained_in_words() {
    // Arrange
    let mut stall = stall_world(1).vending.expect("a stall");
    stall.last_result = Some(xlqy_core::VendingResult {
        reason: "price-changed".into(),
        ..Default::default()
    });
    // Act
    let notice = stall_notice(&stall);
    // Assert
    assert_eq!(notice.as_deref(), Some("物品价格已经改变"));
}

#[test]
fn buying_from_a_stack_asks_how_many_first() {
    // Arrange
    let mut phone = Phone::new(stall_world(50));
    // Act
    phone.act("vending_buy", "entity/player/摊主", 3, 1);
    // Assert: nothing is bought yet, and the box knows goods, price and gold.
    assert!(phone.sent.is_empty() && phone.queued.is_empty());
    let question = phone.question();
    assert_eq!(
        question["deal"],
        json!({
            "sale": false, "name": "止血散", "unit": 20, "currency": "钱", "money": 1000,
            "max": 50, "stock": true, "qty": null,
        })
    );
    assert_eq!(question["digits"], 5);
}

#[test]
fn the_typed_number_of_pieces_is_bought_in_one_purchase() {
    // Arrange
    let mut phone = Phone::new(stall_world(50));
    phone.act("vending_buy", "", 3, 1);
    // Act
    phone.act("modal_input", "12", 0, 0);
    // Assert
    assert!(matches!(
        phone.sent.as_slice(),
        [ServerAction::BuyVendingItem {
            slot: 3,
            quantity: 12,
            expected_unit_price: 20,
            ..
        }]
    ));
}

#[test]
fn a_single_piece_is_bought_only_after_a_yes() {
    // Arrange
    let mut phone = Phone::new(stall_world(1));
    phone.act("vending_buy", "", 3, 1);
    let asked = phone.sent.is_empty() && phone.queued.is_empty();
    // Act
    phone.act("modal_confirm", "", 0, 0);
    // Assert
    assert!(asked);
    assert!(matches!(
        phone.sent.as_slice(),
        [ServerAction::BuyVendingItem {
            slot: 3,
            quantity: 1,
            ..
        }]
    ));
}

#[test]
fn a_purchase_beyond_the_purse_is_refused_before_it_is_sent() {
    // Arrange
    let mut phone = Phone::new(stall_world(99));
    phone.act("vending_buy", "", 3, 1);
    // Act
    phone.act("modal_input", "51", 0, 0);
    // Assert
    assert!(phone.sent.is_empty());
    assert!(phone.prompt_text().contains("没有足够的钱"));
}

#[test]
fn each_item_on_sale_asks_for_its_own_price() {
    // Arrange
    let mut world = stall_world(1);
    world.sale = vec![ItemInstance {
        i: 4,
        name: "强化宝石".into(),
        qty: 2,
        ..Default::default()
    }];
    let mut phone = Phone::new(world);
    // Act
    phone.act("vending_set_price", "", 4, 100);
    let question = phone.question();
    let asked = phone.sent.is_empty() && phone.queued.is_empty();
    phone.act("modal_input", "2500", 0, 0);
    // Assert
    assert!(asked);
    assert_eq!(question["about"], json!("强化宝石 ×2"));
    assert!(matches!(
        phone.sent.as_slice(),
        [ServerAction::Vending {
            slot: 4,
            unit_price: 2500,
            ..
        }]
    ));
}

#[test]
fn a_stall_message_stops_at_the_desktops_28_bytes() {
    // Arrange
    let mut phone = Phone::new(stall_world(1));
    // Act
    phone.act(
        "vending_word_post",
        "entity/player/摊主:一二三四五六七八九十一二三四五六",
        0,
        0,
    );
    // Assert
    let [ServerAction::Vending {
        target_id,
        advertisement,
        ..
    }] = phone.sent.as_slice()
    else {
        panic!("one message expected, got {:?}", phone.sent)
    };
    assert_eq!(target_id, "entity/player/摊主");
    assert_eq!(advertisement, "一二三四五六七八九十一二三四");
}

// ── Trade ──

#[test]
fn leaving_the_trade_page_cancels_the_running_trade_once() {
    // Arrange
    let mut world = WorldSnapshot::default();
    world.trade.partner = "对方".into();
    let mut phone = Phone::new(world);
    ui::reduce(&mut phone.model, UiEvent::OpenWindow(WindowId::Trade));
    // Act
    phone.act("trade_leave", "", 0, 0);
    // Assert
    assert_eq!(phone.sent, [ServerAction::Trade(TradeIntent::Cancel)]);
}

#[test]
fn more_gold_than_the_purse_holds_offers_the_whole_purse() {
    // Arrange
    let mut world = WorldSnapshot::default();
    world.char.gold = 80;
    let mut phone = Phone::new(world);
    // Act
    phone.act("trade_gold", "", 500, 0);
    // Assert
    assert_eq!(
        phone.sent,
        [ServerAction::Trade(TradeIntent::SetGold { gold: 80 })]
    );
}

#[test]
fn taking_goods_back_into_a_full_bag_says_so() {
    // Arrange
    let mut world = stall_world(1);
    world.bag = (0..i64::from(ui::BAG_SLOT_COUNT))
        .map(|i| ItemInstance {
            i,
            name: "馒头".into(),
            qty: 1,
            ..Default::default()
        })
        .collect();
    let mut phone = Phone::new(world);
    // Act
    phone.act("vending_unstage", "", 0, 0);
    // Assert
    assert!(phone.queued.is_empty() && phone.sent.is_empty());
    assert_eq!(phone.prompt_text(), "背包已满");
}

#[test]
fn leaving_the_page_after_the_trade_cancels_nothing() {
    // Arrange
    let mut phone = Phone::new(WorldSnapshot::default());
    ui::reduce(&mut phone.model, UiEvent::OpenWindow(WindowId::Trade));
    // Act
    trade_ended(&mut phone.model);
    phone.act("trade_leave", "", 0, 0);
    // Assert
    assert!(phone.sent.is_empty());
    assert!(!phone.model.is_open(WindowId::Trade));
}

// ── Guild ──

#[test]
fn every_guild_action_asks_for_its_text_before_it_is_sent() {
    for (verb, arg, question) in [
        ("guild_notice", "", "帮派公告"),
        ("guild_rank", "弟子", "弟子 · 输入帮派职位"),
        ("guild_title", "弟子", "弟子 · 输入帮派称号"),
        ("guild_kick", "弟子", "弟子 · 输入开除理由"),
        ("guild_transfer", "弟子", "弟子 · 输入传位原因"),
        ("guild_leave", "", "输入退帮理由"),
        ("guild_donate", "", "输入帮费数量"),
        ("guild_dissolve", "", "输入解散原因"),
    ] {
        // Arrange
        let mut phone = Phone::new(guild_world("掌门"));
        // Act
        phone.act(verb, arg, 0, 0);
        // Assert
        assert!(phone.sent.is_empty() && phone.queued.is_empty(), "{verb}");
        assert!(
            phone.prompt_text().starts_with(question),
            "{verb}: {}",
            phone.prompt_text()
        );
    }
}

#[test]
fn the_typed_reason_goes_with_the_kick() {
    // Arrange
    let mut phone = Phone::new(guild_world("副手"));
    phone.act("guild_kick", "弟子", 0, 0);
    // Act
    phone.act("modal_input", "长期不在线上", 0, 0);
    // Assert
    assert_eq!(phone.only_act(), ("guild-member-kick", "长期不在线上", 2));
}

#[test]
fn a_kick_still_meets_the_member_it_named_after_the_list_moved() {
    // Arrange
    let mut phone = Phone::new(guild_world("掌门"));
    phone.act("guild_kick", "弟子", 0, 0);
    phone.world.guild.members.swap(1, 2);
    // Act
    phone.act("modal_input", "长期不在线上", 0, 0);
    // Assert
    assert_eq!(phone.only_act().2, 1);
}

#[test]
fn a_kick_of_a_member_who_left_meanwhile_is_dropped() {
    // Arrange
    let mut phone = Phone::new(guild_world("掌门"));
    phone.act("guild_kick", "弟子", 0, 0);
    phone.world.guild.members.pop();
    // Act
    phone.act("modal_input", "长期不在线上", 0, 0);
    // Assert
    assert!(phone.sent.is_empty());
    assert_eq!(phone.prompt_text(), "弟子已经不在帮派里了");
}

#[test]
fn a_deputy_recruits_and_a_plain_member_does_not() {
    for (own, powers) in [
        ("掌门", (true, true)),
        ("副手", (false, true)),
        ("弟子", (false, false)),
    ] {
        // Arrange
        let world = guild_world(own);
        // Act + Assert
        assert_eq!(guild_powers(&world), powers, "{own}");
    }
}

#[test]
fn an_application_goes_to_whoever_may_accept_it() {
    for (asked, recruiter) in [("副手", "副手"), ("弟子", "掌门")] {
        // Arrange
        let mut world = WorldSnapshot::default();
        world.inspected_guild = Some(guild_world("").guild);
        let mut phone = Phone::new(world);
        // Act
        phone.act("guild_inspect", asked, 0, 0);
        let shown = project_inspected_guild(&phone.world, &phone.model).unwrap();
        // Assert
        assert_eq!(shown["recruiter"], json!(recruiter));
        assert_eq!(shown["members"].as_array().unwrap().len(), 3);
    }
}

// ── Friends ──

#[test]
fn deleting_a_friend_asks_and_names_him() {
    // Arrange
    let friend = |name: &str| FriendRow {
        name: name.into(),
        ..Default::default()
    };
    let mut world = WorldSnapshot::default();
    world.friends = vec![friend("甲"), friend("乙")];
    let mut phone = Phone::new(world);
    // Act
    phone.act("friend_del", "乙", 0, 0);
    let asked = phone.sent.is_empty() && phone.queued.is_empty();
    let question = phone.prompt_text();
    phone.act("modal_confirm", "", 0, 0);
    // Assert
    assert!(asked);
    assert!(question.contains("乙"));
    assert_eq!(phone.only_act().1, "乙");
}

#[test]
fn asking_for_a_place_opens_the_card_the_answer_is_shown_in() {
    // Arrange
    let mut phone = Phone::new(WorldSnapshot::default());
    // Act
    phone.act("team_locate", "队友", 0, 0);
    // Assert
    assert!(phone.model.is_open(WindowId::UserData));
    let asked = matches!(&phone.sent[..], [ServerAction::Act { verb, arg, .. }]
        if verb == "teamlocate" && arg == "队友");
    assert!(asked, "{:?}", phone.sent);
    assert_eq!(phone.queued.len(), 0);
}

// ── Chat ──

#[test]
fn a_name_in_chat_offers_the_desktops_menu() {
    // Arrange
    let mut phone = Phone::new(guild_world("自己"));
    // Act
    phone.act("chat_menu", "路人", 0, 0);
    // Assert
    assert_eq!(
        chat_controls(&phone.model)["menu"],
        json!({ "name": "路人", "actions": ["私聊", "好友", "屏蔽", "组队", "申请", "入帮", "@TA"] })
    );
}

#[test]
fn ones_own_name_has_no_menu() {
    // Arrange
    let mut phone = Phone::new(guild_world("自己"));
    // Act
    phone.act("chat_menu", "自己", 0, 0);
    // Assert
    assert_eq!(chat_controls(&phone.model)["menu"], Value::Null);
}

#[test]
fn blocking_from_chat_names_the_speaker() {
    // Arrange
    let mut phone = Phone::new(guild_world("自己"));
    phone.act("chat_menu", "路人", 0, 0);
    // Act
    phone.act("chat_menu_act", "", 2, 0);
    // Assert
    assert_eq!(phone.only_act(), ("blockadd", "路人", 0));
}

#[test]
fn inviting_from_chat_founds_the_missing_team_first() {
    // Arrange
    let mut phone = Phone::new(guild_world("自己"));
    phone.act("chat_menu", "路人", 0, 0);
    // Act
    phone.act("chat_menu_act", "", 3, 0);
    // Assert
    assert!(matches!(
        phone.queued.as_slice(),
        [QueuedAction::Typed(ClientCommand::Team(
            TeamCommand::Create
        ))]
    ));
    assert_eq!(phone.only_act().0, "teaminvite");
}

#[test]
fn a_refused_line_comes_back_with_its_reason() {
    // Arrange: level 0 may not speak on 世界.
    let mut phone = Phone::new(WorldSnapshot::default());
    // Act
    phone.act("chat_send", "大家好", 0, 0);
    // Assert
    let controls = chat_controls(&phone.model);
    assert_eq!(controls["sendSerial"], json!(1));
    assert_eq!(
        controls["sendRefusal"],
        json!("20级以下不能使用世界频道发言")
    );
    assert!(phone.sent.is_empty());
}

#[test]
fn clearing_the_chat_asks_first() {
    // Arrange
    let mut world = WorldSnapshot::default();
    std::sync::Arc::make_mut(&mut world.chat_log).push(ui::ChatLine {
        text: "旧话".into(),
        ..Default::default()
    });
    let mut phone = Phone::new(world);
    // Act
    phone.act("chat_clear", "", 0, 0);
    let (asked, kept) = (
        phone.model.chat_clear_confirmation,
        phone.world.chat_log.len(),
    );
    phone.act("chat_clear_decide", "", 1, 0);
    // Assert
    assert!(asked);
    assert_eq!(kept, 1);
    assert!(phone.world.chat_log.is_empty());
}

#[test]
fn a_channel_takes_the_picked_colour() {
    // Arrange
    let mut phone = Phone::new(WorldSnapshot::default());
    // Act
    phone.act("chat_color", "", 3, 25);
    // Assert
    assert_eq!(phone.model.chat_colors[3], 25);
    assert_eq!(chat_palette().len(), 28);
}

#[test]
fn a_channel_switched_off_leaves_the_log() {
    // Arrange
    let mut phone = Phone::new(WorldSnapshot::default());
    let line = ui::ChatLine {
        channel: 0,
        from: "广告".into(),
        ..Default::default()
    };
    let before = crate::hud_projection::switched_on(&line, &phone.model);
    // Act
    phone.act("chat_filter", "", 0, 0);
    // Assert
    assert!(before);
    assert!(!crate::hud_projection::switched_on(&line, &phone.model));
}
