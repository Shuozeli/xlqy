//! Whoever is told that something worked keeps it, also when the server
//! stops right after the answer.

use std::path::Path;
use std::time::Duration;

use xlqy3_shared::mailbox::MailboxAction;
use xlqy3_shared::models::{C2sMsg, ItemContainer, ItemSlot, PlayerState};
use xlqy3_shared::v3::codec::V3ActionKind;
use xlqy3_shared::welfare::WelfareAction;

use super::world_job::turn;
use super::*;
use crate::world::World;

const NAME: &str = "甲";
const ACCOUNT: &str = "甲";

fn world() -> World {
    let mut world = World::new(
        Default::default(),
        Default::default(),
        crate::passability::PassabilityMap::new(),
        Default::default(),
    );
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let shops = crate::shop::ShopCatalogue::load(&data, &items).expect("shops");
    world.data_mut().items = items;
    world.data_mut().shops = shops;
    world
}

/// Someone who can do everything below.
fn hero() -> PlayerState {
    let mut player = PlayerState {
        name: NAME.into(),
        level: 60,
        gold: 1_000_000,
        base_pts: 5,
        life: 100,
        life_max: 100,
        ..PlayerState::default()
    };
    player.inventory.equip[7] = Some(ItemSlot {
        name: "幽冥剑".into(),
        kind: 6,
        item_class: 1,
        wear: 60,
        wear_max: 100,
        quantity: 1,
        ..ItemSlot::default()
    });
    let token = crate::v3_config::current()
        .pets_gacha
        .gacha
        .token_item_name
        .clone();
    player.inventory.bag[0] = Some(ItemSlot {
        name: token,
        quantity: 1,
        ..ItemSlot::default()
    });
    crate::mailbox::send_rewards(
        &mut player,
        "奖励".into(),
        String::new(),
        "test".into(),
        &[crate::reward_grant::RewardEntry::Gold { amount: 50_000 }],
        1_800_000_000_000,
    );
    player
}

/// A server whose storage another program can hold.
struct Server {
    directory: std::path::PathBuf,
    storage_url: String,
    world: SharedWorld,
    player: PlayerState,
    seen: turn::Seen,
    revision: i64,
    visibility: SessionVisibility,
}

impl Server {
    async fn new() -> Self {
        let directory = std::env::temp_dir().join(format!("xlqy3-told-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap();
        let storage_url = format!("sqlite://{}", directory.join("save.sqlite3").display());
        crate::db::init_schema(&storage_url).unwrap();
        let player = hero();
        crate::db::save_player(&storage_url, ACCOUNT, &player).unwrap();
        let world = crate::world::share(world());
        world.save_to(&storage_url);
        register_online_player(&world, ACCOUNT, &player)
            .await
            .unwrap();
        let visibility = SessionVisibility::new(NAME, "", 0, 0, &[]);
        Self {
            directory,
            storage_url,
            world,
            player,
            seen: Default::default(),
            revision: 1,
            visibility,
        }
    }

    /// A client's message, as `ws::session_handler` runs it.
    async fn send(&mut self, message: C2sMsg) {
        let mut subscription = None;
        turn::begin(
            &self.world,
            &mut self.player,
            &mut self.seen,
            &mut self.revision,
            &mut self.visibility,
            &mut subscription,
        );
        let waits = saves_gate::answer_waits(&self.world.open(), &self.player, &message);
        handle_authenticated_msg(
            message,
            ACCOUNT,
            &mut self.revision,
            &mut self.player,
            &self.world,
            &self.storage_url,
            &mut Out::new(),
            &mut subscription,
            &mut self.visibility,
        )
        .await
        .unwrap();
        if waits {
            self.world.open().answer_once_saved(NAME);
        }
        turn::end(
            &self.world,
            &self.player,
            &mut self.revision,
            &mut self.visibility,
            &mut subscription,
        );
    }

    /// Something from elsewhere, as `ws::session_handler` runs it.
    async fn receive(&mut self, event: SessionChannelEvent) {
        let mut subscription = None;
        turn::begin(
            &self.world,
            &mut self.player,
            &mut self.seen,
            &mut self.revision,
            &mut self.visibility,
            &mut subscription,
        );
        let waits = saves_gate::event_waits(&event);
        deliver_session_channel_event(
            event,
            ACCOUNT,
            &mut self.revision,
            &mut self.player,
            &self.world,
            &self.storage_url,
            &mut Out::new(),
            &mut subscription,
            &mut self.visibility,
        )
        .await
        .unwrap();
        if waits {
            self.world.open().answer_once_saved(NAME);
        }
        turn::end(
            &self.world,
            &self.player,
            &mut self.revision,
            &mut self.visibility,
            &mut subscription,
        );
    }

    /// Whether the client hears of its last message within 100 ms.
    async fn answers(&self) -> bool {
        let answer = self.world.answer_may_go(NAME);
        matches!(
            tokio::time::timeout(Duration::from_millis(100), answer).await,
            Ok(true)
        )
    }

    /// What a server that starts now would know of the character.
    fn stored(&self) -> (serde_json::Value, String) {
        let player = crate::db::load_player(&self.storage_url, ACCOUNT, NAME);
        let record = crate::db::load_v3_record(&self.storage_url, ACCOUNT, NAME);
        (
            serde_json::to_value(player.unwrap().unwrap()).unwrap(),
            format!("{:?}", record.unwrap()),
        )
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

fn v3(action: V3ActionKind, param: &str) -> C2sMsg {
    C2sMsg::V3Action {
        action,
        param_str: param.into(),
        param_u64: 0,
        min_tier: 0,
        min_affixes: 0,
        min_gold_affixes: 0,
        filter: Default::default(),
    }
}

fn buy(quantity: u16) -> C2sMsg {
    C2sMsg::BuyItem {
        shop_id: "cash/藏珍阁/其他".into(),
        npc_id: String::new(),
        item_name: "滤鼎催化液".into(),
        quantity,
    }
}

#[tokio::test]
async fn nobody_hears_of_a_result_before_it_is_in_storage() {
    let actions = [
        ("the shop", buy(1)),
        ("a pet draw", v3(V3ActionKind::GachaPull, "")),
        ("a repair", v3(V3ActionKind::MaterialRepair, "all")),
        (
            "an enchantment",
            v3(V3ActionKind::TempEnchant24h, "breaker@equip:7"),
        ),
        (
            "a spent point",
            C2sMsg::AllocStat {
                stat: "body".into(),
                points: 1,
            },
        ),
        ("money thrown away", C2sMsg::DiscardGold { amount: 10 }),
        ("money put away", C2sMsg::TransferStoreGold { amount: 10 }),
        (
            "a mail",
            C2sMsg::MailboxRequest {
                action: MailboxAction::ClaimAll,
                mail_id: 0,
            },
        ),
        (
            "the daily reward",
            C2sMsg::WelfareRequest {
                action: WelfareAction::SignIn,
                tier: 0,
                key: String::new(),
            },
        ),
    ];
    for (what, message) in actions {
        // Arrange: another program holds the storage.
        let mut server = Server::new().await;
        let before = server.stored();
        let other = rusqlite::Connection::open(server.directory.join("save.sqlite3")).unwrap();
        other.execute_batch("BEGIN IMMEDIATE;").unwrap();

        // Act
        server.send(message).await;
        let answer = server.world.answer_may_go(NAME);
        let mut answer = std::pin::pin!(answer);
        let too_early = tokio::time::timeout(Duration::from_millis(100), answer.as_mut())
            .await
            .is_ok();
        let while_busy = server.stored();
        other.execute_batch("ROLLBACK;").unwrap();
        let told = answer.await;

        // Assert: a server that stops here has what the player was told.
        assert!(!too_early, "{what} is told before it is saved");
        assert_eq!(while_busy, before, "{what}");
        assert!(told, "{what}");
        assert_ne!(server.stored(), before, "{what} is in storage");
    }
}

#[tokio::test]
async fn what_saves_nothing_is_answered_at_once() {
    // Arrange: the first command after a login may save what the login set up.
    let mut server = Server::new().await;
    server.player.gold = 0;
    world_job::publish(&server.world, &server.player).await;
    let status = C2sMsg::MailboxRequest {
        action: MailboxAction::Status,
        mail_id: 0,
    };
    server.send(status.clone()).await;
    assert!(server.world.answer_may_go(NAME).await);
    let other = rusqlite::Connection::open(server.directory.join("save.sqlite3")).unwrap();
    other.execute_batch("BEGIN IMMEDIATE;").unwrap();

    for (what, message) in [
        ("a refused purchase", buy(1)),
        ("a look at the mail", status),
    ] {
        // Act
        server.send(message).await;

        // Assert
        assert!(server.answers().await, "{what}");
    }
    other.execute_batch("ROLLBACK;").unwrap();
}

#[tokio::test]
async fn a_box_waits_and_a_potion_does_not() {
    // Arrange
    let world = world();
    let named = |scripted: bool| {
        let definitions = world.data.items.definitions();
        let item = definitions
            .filter(|item| item.behavior.script_file.is_some() == scripted)
            .find(|item| scripted || item.name.contains("药"));
        item.expect("such an item").name.clone()
    };
    let mut player = hero();
    for (slot, scripted) in [(1, true), (2, false)] {
        player.inventory.bag[slot] = Some(ItemSlot {
            name: named(scripted),
            quantity: 1,
            ..ItemSlot::default()
        });
    }

    // Act
    let waits = [1, 2].map(|slot| {
        let container = ItemContainer::Bag;
        saves_gate::answer_waits(&world, &player, &C2sMsg::UseItem { container, slot })
    });

    // Assert
    assert_eq!(waits, [true, false]);
}

/// Reward mail, as a cleared floor sends it.
#[tokio::test]
async fn a_reward_from_elsewhere_is_told_once_it_is_in_storage() {
    // Arrange: another program holds the storage.
    let mut server = Server::new().await;
    let other = rusqlite::Connection::open(server.directory.join("save.sqlite3")).unwrap();
    other.execute_batch("BEGIN IMMEDIATE;").unwrap();
    let mails = server.player.mailbox.next_id;
    let mail = crate::dungeon::MailOrder {
        title: "奖励".into(),
        body: String::new(),
        source: "floor".into(),
        rewards: vec![crate::reward_grant::RewardEntry::Gold { amount: 7 }],
    };
    let event = SessionChannelEvent::RemoteRecall(crate::world::RemoteRecallSessionEvent::Dungeon(
        crate::dungeon::DungeonSessionEvent::Mail(mail),
    ));

    // Act
    server.receive(event).await;
    let told_before = server.answers().await;
    other.execute_batch("ROLLBACK;").unwrap();
    server.world.saves_written().await.unwrap();

    // Assert
    assert!(!told_before);
    assert!(server.answers().await);
    assert_eq!(server.player.mailbox.next_id, mails + 1);
}

#[test]
fn what_a_timer_ends_waits_too() {
    // Arrange
    let idle = PlayerState::default();
    let crafting = PlayerState {
        pending_craft: Some(xlqy3_shared::models::PendingCraft {
            discard_guard: 0,
            action: 1,
            recipe: String::new(),
            ticks_remaining: 1,
            quantity_remaining: 0,
        }),
        ..PlayerState::default()
    };
    let gathering = PlayerState {
        pending_resource_action: Some(Default::default()),
        ..PlayerState::default()
    };

    // Act
    let waits = [&idle, &crafting, &gathering].map(saves_gate::timer_waits);

    // Assert
    assert_eq!(waits, [false, true, true]);
}

/// Answers of the 活动大使's open conversation, from the shortcut to `input`.
async fn type_gift_code(server: &mut Server, input: &str) {
    server
        .send(C2sMsg::WelfareRequest {
            action: WelfareAction::OpenAmbassador,
            tier: 0,
            key: "gift_code".into(),
        })
        .await;
    let interaction_id = {
        let world = server.world.open();
        let dialogue = world.ambassador_dialogues.get(NAME).expect("the input");
        dialogue.interaction_id.clone()
    };
    server
        .send(C2sMsg::DialogueResponse {
            interaction_id,
            node_id: crate::rewards::ambassador::NODE_GIFT_CODE.into(),
            kind: xlqy3_shared::models::DialogueResponseKind::SubmitInput,
            choice_id: String::new(),
            input_value: input.into(),
        })
        .await;
}

#[tokio::test]
async fn a_gift_code_and_its_gift_are_saved_together() {
    // Arrange: a server that knows one code.
    const CODE: &str = "0123-4567-89AB-CDEF";
    let mut server = Server::new().await;
    let hash = crate::gift_codes::CodeHash::of(CODE).unwrap();
    let past = crate::gift_codes::Past {
        online_hours: 47,
        enhance_stars: 21,
        ..Default::default()
    };
    crate::db::gift_codes::add_batch(&server.storage_url, "2.0", &[(hash, past)], || Ok(()))
        .unwrap();
    let codes = |storage_url: &str| crate::db::gift_codes::load(storage_url).unwrap();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    {
        let mut world = server.world.open();
        let rules = crate::gift_codes::GiftRules::load(&data, &world.data.items).unwrap();
        world.gift_codes = crate::gift_codes::GiftCodes::new(rules, codes(&server.storage_url));
    }
    let mails = server.player.mailbox.mails.len();

    // Act: a wrong one, the right one, and the right one again. While the
    // right one is typed, another program holds the storage.
    type_gift_code(&mut server, "0123-4567-89AB-CDE0").await;
    assert!(server.world.answer_may_go(NAME).await);
    let after_wrong = server.player.mailbox.mails.len();
    let other = rusqlite::Connection::open(server.directory.join("save.sqlite3")).unwrap();
    other.execute_batch("BEGIN IMMEDIATE;").unwrap();
    type_gift_code(&mut server, "0123 4567 89ab cdef").await;
    let (too_early, while_busy) = {
        let mut answer = std::pin::pin!(server.world.answer_may_go(NAME));
        let too_early = tokio::time::timeout(Duration::from_millis(100), answer.as_mut())
            .await
            .is_ok();
        let while_busy = codes(&server.storage_url);
        other.execute_batch("ROLLBACK;").unwrap();
        assert!(answer.await);
        (too_early, while_busy)
    };
    type_gift_code(&mut server, CODE).await;
    assert!(server.world.answer_may_go(NAME).await);

    // Assert: one gift, and the save has it and the used code.
    assert!(!too_early);
    assert_eq!(after_wrong, mails);
    assert_eq!(while_busy[0].redeemed_by, None);
    assert_eq!(
        codes(&server.storage_url)[0].redeemed_by.as_deref(),
        Some(ACCOUNT)
    );
    let saved = crate::db::load_player(&server.storage_url, ACCOUNT, NAME);
    let saved = saved.unwrap().unwrap();
    assert_eq!(saved.mailbox.mails.len(), mails + 1);
    let mail = saved.mailbox.mails.last().unwrap();
    assert_eq!(mail.title, "老玩家回归礼");
    assert!(mail.body.contains("在线47小时"), "{}", mail.body);
    assert_eq!(mail.attachments.len(), 3);
    let record = crate::db::load_v3_record(&server.storage_url, ACCOUNT, NAME);
    assert!(format!("{:?}", record.unwrap()).contains("old_friend"));
}
