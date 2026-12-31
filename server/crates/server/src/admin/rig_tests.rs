//! A character that has an item everywhere, and a small server without a
//! network for the tests of the admin tool.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use xlqy3_shared::mailbox::{MailAttachment, NewMail};
use xlqy3_shared::models::{ClientKind, ItemSlot, PlayerState};
use xlqy3_shared::v3::bag::{ItemCategory, V3StackItem};
use xlqy3_shared::v3::config::EquipTier;
use xlqy3_shared::v3::equipment::{V3Affix, V3EquipmentItem};
use xlqy3_shared::wu_xing::WuXing;

use super::edit::{remove, Outcome};
use super::engine::{Engine, Work};
use super::places::Character;
use crate::db::admin_log::{self, NewChange, OpenPart};
use crate::db::stored;
use crate::game_thread::GameHandle;
use crate::items::ItemCatalogue;
use crate::session::ConnectedCharacterOwnership;
use crate::v3_service::V3RuntimeService;
use crate::world::{SharedWorld, World};

pub(super) const ITEM: &str = "馒头";
pub(super) const NOW_MS: i64 = 1_800_000_000_000;

pub(super) fn items() -> &'static Arc<ItemCatalogue> {
    static ITEMS: OnceLock<Arc<ItemCatalogue>> = OnceLock::new();
    ITEMS.get_or_init(|| {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        Arc::new(ItemCatalogue::load(&data).expect("source items"))
    })
}

fn affix() -> V3Affix {
    V3Affix {
        id: "attack_pct".into(),
        label: "攻击".into(),
        value: 12,
        unit: "%".into(),
        is_gold: true,
    }
}

/// Different in everything a stack can have, and with a number of its own.
fn special(number: u64, quantity: u16) -> ItemSlot {
    ItemSlot {
        source_instance_id: number,
        quantity,
        enchant: 7,
        bound: number % 2 == 0,
        wear: 40 + number as i32,
        wear_max: 100,
        expires_at_day: 30_000 + number as i32,
        quality: 3,
        cash_shop: true,
        wu_xing: WuXing::Fire,
        gem_count: 2,
        expires_at_ms: 2_000_000_000_000 + number,
        innate_affixes: vec![affix()],
        v3_enchant_id: "破军".into(),
        v3_enchant_value: 16,
        v3_enchant_expires_ms: 1_900_000_000_000,
        ..items().new_slot(ITEM, 1).unwrap()
    }
}

fn piece(item_uid: u64) -> V3EquipmentItem {
    V3EquipmentItem {
        item_uid,
        name: ITEM.into(),
        slot_kind: 6,
        tier: EquipTier::Immortal,
        level: 50,
        enhance_stars: 4,
        affixes: vec![affix()],
        temp_enchant: None,
    }
}

/// A character with [`ITEM`] at every place.
pub(super) fn full_character() -> Character {
    let mut player = PlayerState::default();
    let inventory = &mut player.inventory;
    inventory.equip[7] = Some(special(11, 1));
    inventory.bag[3] = Some(special(12, 9));
    inventory.bag[8] = Some(special(13, 2));
    inventory.quick[1] = Some(special(14, 3));
    inventory.craft[0] = Some(special(15, 4));
    inventory.sale[2] = Some(ItemSlot {
        sale_price: 777,
        ..special(16, 5)
    });
    inventory.sale[5] = Some(ItemSlot {
        sale_price: 888,
        item_uid: 501,
        ..special(17, 1)
    });
    inventory.store[6] = Some(special(18, 6));
    inventory.trade[0] = Some(special(19, 7));
    inventory.cursor = Some(special(20, 1));
    inventory.pending_pick_items.push(special(21, 2));
    inventory.next_source_instance_id = 22;
    inventory.normalize_source_item_order();
    player.mailbox.deliver(
        NewMail {
            title: "奖励".into(),
            body: "正文".into(),
            sender: "系统".into(),
            source: "test".into(),
            attachments: vec![MailAttachment::Item {
                name: ITEM.into(),
                count: 8,
            }],
        },
        NOW_MS,
    );
    let mut service = V3RuntimeService::without_storage();
    let mut record = service.ensure_player_record(&player).clone();
    record.bag.next_uid = 900;
    record.bag.stalled_equips.insert(501, piece(501));
    record.bag.equip_bag = vec![piece(502), piece(503)];
    record.bag.item_bag.push(V3StackItem {
        item_uid: 504,
        name: ITEM.into(),
        category: ItemCategory::Potions,
        quantity: 70_000,
        bound: true,
        mount_affixes: Vec::new(),
        mount_make: Default::default(),
    });
    Character {
        player,
        record: Some(record),
    }
}

/// The parts of `done` as the log gives them to an undo.
pub(super) fn open_parts(done: &Outcome) -> Vec<OpenPart> {
    (1..)
        .zip(&done.parts)
        .map(|(id, part)| OpenPart {
            id,
            account: String::new(),
            character: String::new(),
            left: part.quantity,
            part: part.clone(),
        })
        .collect()
}

pub(super) const ACCOUNT: &str = "13800000000";

/// A running server with a save, and the tool on it.
pub(super) struct Rig {
    folder: PathBuf,
    pub world: SharedWorld,
    pub engine: Engine,
    /// Keep the links of whoever has logged in.
    links: Vec<ConnectedCharacterOwnership>,
}

impl Rig {
    pub(super) async fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("xlqy-admin-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        let url = format!("sqlite:{}", folder.join("save.sqlite3").display());
        crate::db::init_schema(&url).unwrap();
        admin_log::prepare(&url).unwrap();
        let world = Self::start(&url);
        Self {
            engine: Self::tool(world.clone(), &url).await,
            world,
            folder,
            links: Vec::new(),
        }
    }

    /// The same save, after a restart.
    pub(super) async fn restart(&mut self) {
        self.engine.saves_written().await.unwrap();
        self.links.clear();
        self.world = Self::start(&self.url());
        self.engine = Self::tool(self.world.clone(), &self.url()).await;
    }

    fn start(url: &str) -> SharedWorld {
        let mut world = World::new(
            Default::default(),
            Default::default(),
            crate::passability::PassabilityMap::new(),
            Default::default(),
        );
        world.data_mut().items = ItemCatalogue::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"),
        )
        .unwrap();
        world.v3 = V3RuntimeService::with_storage(crate::db::load_tower_history(url).unwrap());
        let world = crate::world::share(world);
        world.save_to(url);
        world
    }

    async fn tool(world: SharedWorld, url: &str) -> Engine {
        Engine::new(world, GameHandle::current(), url.to_owned())
            .await
            .unwrap()
    }

    pub(super) fn url(&self) -> String {
        format!("sqlite:{}", self.folder.join("save.sqlite3").display())
    }

    pub(super) fn folder(&self) -> &std::path::Path {
        &self.folder
    }

    /// Store a character with `units` of [`ITEM`] in the bag.
    pub(super) fn store(&self, name: &str, units: u16) -> PlayerState {
        let mut player = hero(name);
        if units > 0 {
            player.inventory.bag[0] = Some(items().new_slot(ITEM, units).unwrap());
        }
        crate::db::save_player(&self.url(), &account(name), &player).unwrap();
        player
    }

    /// Log in as [`crate::ws`] does: read the save, then enter the world.
    pub(super) async fn login(&mut self, name: &str) {
        let read = self.read_for_login(name);
        self.enter(name, read).await;
    }

    pub(super) fn read_for_login(&self, name: &str) -> (PlayerState, i64) {
        let read = crate::db::load_player_record(&self.url(), &account(name), name);
        let read = read.unwrap().unwrap();
        (read.player, read.revision)
    }

    pub(super) async fn enter(&mut self, name: &str, (player, revision): (PlayerState, i64)) {
        let link = enter(self.world.clone(), self.url(), name, player, revision).await;
        self.links.push(link);
    }

    /// The character's units of [`ITEM`] in the world, if it is there.
    pub(super) fn online(&self, name: &str) -> Option<u64> {
        let world = self.world.open();
        let player = world.online.get(name)?.clone();
        let record = world.v3.players.get(name).cloned();
        Some(Character { player, record }.count(ITEM))
    }

    /// The character's units of [`ITEM`] in the save.
    pub(super) async fn stored(&self, name: &str) -> u64 {
        self.engine.saves_written().await.unwrap();
        self.stored_character(name).count(ITEM)
    }

    pub(super) fn stored_character(&self, name: &str) -> Character {
        let found = stored::load(&self.url(), &account(name), name);
        let stored = found.unwrap().unwrap();
        Character {
            player: stored.player,
            record: stored.record,
        }
    }

    pub(super) fn change(&self) -> i64 {
        let new = NewChange {
            operator: "tester".into(),
            command: "test".into(),
            reason: "test".into(),
            item: ITEM.into(),
            backup: String::new(),
            undoes: None,
        };
        admin_log::begin(&self.url(), NOW_MS, &new).unwrap()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

pub(super) async fn enter(
    world: SharedWorld,
    url: String,
    name: &str,
    player: PlayerState,
    revision: i64,
) -> ConnectedCharacterOwnership {
    let link = crate::session::admit_character_session(
        &world,
        &url,
        &account(name),
        player,
        revision,
        Instant::now(),
        ClientKind::Desktop,
    )
    .await
    .unwrap();
    // As the session does when it starts to play.
    let mut open = world.open();
    open.storage_revisions
        .insert(name.to_owned(), link.revision);
    drop(open);
    link
}

/// Every character has an account of its own, which nobody may see.
pub(super) fn account(name: &str) -> String {
    format!("{ACCOUNT}-{name}")
}

pub(super) fn hero(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        map: "测试地图".into(),
        gold: 100,
        level: 10,
        life: 100,
        ..Default::default()
    }
}

pub(super) const NAME: &str = "甲角色";

pub(super) fn who() -> (String, String) {
    (account(NAME), NAME.into())
}

pub(super) fn take(units: u64) -> Work {
    Arc::new(move |character, _| remove(character, ITEM, units))
}

/// `work`, and before its first turn `meanwhile`.
pub(super) fn after(
    meanwhile: impl Fn() + Send + Sync + 'static,
    work: Work,
) -> (Work, Arc<AtomicU32>) {
    let tries = Arc::new(AtomicU32::new(0));
    let counted = Arc::clone(&tries);
    let work: Work = Arc::new(move |character, rules| {
        if counted.fetch_add(1, Ordering::SeqCst) == 0 {
            meanwhile();
        }
        work(character, rules)
    });
    (work, tries)
}

/// The log has the change of the character once.
pub(super) fn assert_logged_once(rig: &Rig, change: i64, before: u64, after: u64, online: bool) {
    let rows = admin_log::changed_characters(&rig.url(), change).unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (rows[0].before, rows[0].after, rows[0].online),
        (before, after, online)
    );
    let parts = admin_log::open_parts(&rig.url(), change).unwrap();
    let moved: u64 = parts.iter().map(|part| part.left).sum();
    assert_eq!(moved, before - after);
}
