use super::*;
use serde_json::Value;
use crate::ui::{ItemInstance, ServerAction, UiModel, WindowId};
use xlqy_core::v3_ui::{
    CombatPowerUiView, GachaOutcomeUiView, GachaWheelUiView, SkyBoardUiView, UiEquipEntry, UiStackEntry,
    UiTitleEntry, V3ItemCategory,
};

/// The pages with one state of the server, as one player sees them.
struct Phone {
    pages: V3Pages,
    world: WorldSnapshot,
    model: UiModel,
    now: f64,
    _alone: std::sync::MutexGuard<'static, ()>,
}

impl Phone {
    fn new(sheet: &str, live: V3LiveState) -> Self {
        let alone = crate::runtime::inbox::v3::test_lock();
        crate::runtime::inbox::v3::set_for_test(live);
        let mut phone = Self {
            pages: V3Pages::default(),
            world: world(),
            model: UiModel::default(),
            now: 10.0,
            _alone: alone,
        };
        phone.frame(sheet);
        phone
    }

    fn receive(&mut self, live: V3LiveState) {
        crate::runtime::inbox::v3::set_for_test(live);
        let sheet = self.pages.sheet.clone();
        self.frame(&sheet);
    }

    /// What the events send to the server.
    fn send(&mut self, events: Vec<UiEvent>) -> Vec<ServerAction> {
        let send = |event| {
            xlqy_core::dispatch_with_world(&mut self.model, event, &mut self.world)
        };
        events.into_iter().flat_map(send).collect()
    }

    fn frame(&mut self, sheet: &str) -> Vec<ServerAction> {
        let mut events = Vec::new();
        self.pages.tick(sheet, &self.world, self.now, &mut events);
        self.send(events)
    }

    fn tap(&mut self, verb: &str, arg: &str, a: i32) -> Vec<ServerAction> {
        let cmd = MobileCmd { verb: verb.into(), arg: arg.into(), a, b: 0 };
        let events = self.pages.command(&cmd, &self.world, self.now).expect(verb);
        self.send(events)
    }

    fn page(&self) -> Value {
        self.pages.project(&self.pages.sheet, &self.world)
    }
}

fn world() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.gold = 10_000_000;
    world.char.numen = 1_000_000;
    let mut sword = xlqy_core::item_catalogue::ItemDef {
        name: "玄铁剑".into(),
        ..Default::default()
    };
    sword.req.level = 60;
    world.item_defs = vec![sword].into();
    let item = |i, name: &str, kind, class| ItemInstance {
        i,
        name: name.into(),
        qty: 1,
        item_class: class,
        equip_slot: kind,
        equippable: true,
        ..Default::default()
    };
    world.equip = vec![item(6, "玄铁剑", 6, 4)];
    let mut pet = item(3, "雪刃虎", 8, 3);
    pet.pet_life = 100;
    let gems = ItemInstance { i: 9, name: "强化宝石".into(), qty: 99, ..Default::default() };
    world.bag = vec![pet, gems];
    world
}

fn piece(uid: u64, name: &str) -> UiEquipEntry {
    UiEquipEntry { item_uid: uid, name: name.into(), tier: 1, level: 60, ..Default::default() }
}

fn stack(uid: u64, name: &str, category: V3ItemCategory) -> UiStackEntry {
    UiStackEntry { item_uid: uid, name: name.into(), category, quantity: 5, mount_affixes: vec![] }
}

/// Every key of a page, wherever it stands.
fn keys(page: &Value) -> Vec<Value> {
    let mut found = Vec::new();
    let mut open = vec![page];
    while let Some(value) = open.pop() {
        match value {
            Value::Object(map) if map.contains_key("verb") => found.push(value.clone()),
            Value::Object(map) => open.extend(map.values()),
            Value::Array(list) => open.extend(list),
            _ => {}
        }
    }
    found
}

fn key_of(page: &Value, id: &str) -> Value {
    let found = keys(page).into_iter().find(|key| key["id"] == id);
    found.unwrap_or_else(|| panic!("no {id} on the page"))
}

#[test]
fn opening_a_page_asks_the_server_for_its_state_once() {
    // Arrange
    let mut phone = Phone::new("none", V3LiveState::default());

    // Act
    let opened = phone.frame(FARM);
    let later = phone.frame(FARM);

    // Assert
    assert_eq!(opened, [ServerAction::V3(V3ActionRequest::Status)]);
    assert!(later.is_empty());
}

#[test]
fn a_big_number_of_an_item_reaches_the_server_unchanged() {
    // Arrange: more than a number of the script holds exactly.
    let uid = 9_007_199_254_740_993;
    let live = V3LiveState { equips: vec![piece(uid, "虎影刀")], ..Default::default() };
    let mut phone = Phone::new(VAULT, live);
    let wear = key_of(&phone.page(), &format!("v3.vault_wear.{uid}"));

    // Act
    let sent = phone.tap("vault_wear", wear["arg"].as_str().unwrap(), 0);

    // Assert
    assert_eq!(sent, [ServerAction::V3(V3ActionRequest::WearEquipment(uid))]);
}

#[test]
fn reverting_body_sends_revert_body_action() {
    let mut phone = Phone::new(VAULT, V3LiveState::default());
    let sent = phone.tap("revert_body", "", 0);
    assert_eq!(sent, [ServerAction::V3(V3ActionRequest::RevertBody)]);
}

#[test]
fn recycling_needs_a_second_tap_on_the_same_key() {
    // Arrange
    let live = V3LiveState { equips: vec![piece(1, "虎影刀"), piece(2, "虎影刀")], ..Default::default() };
    let mut phone = Phone::new(VAULT, live);

    // Act
    let first = phone.tap("vault_recycle", "1", 0);
    let other = phone.tap("vault_recycle", "2", 0);
    let back = phone.tap("vault_recycle", "1", 0);
    let sure = phone.tap("vault_recycle", "1", 0);

    // Assert
    assert!(first.is_empty() && other.is_empty() && back.is_empty());
    assert_eq!(sure, [ServerAction::V3(V3ActionRequest::RecycleSingleEquip(1))]);
}

#[test]
fn selling_opens_the_stall_where_the_price_is_set() {
    // Arrange
    let live = V3LiveState {
        items: vec![stack(4, "寒铁矿", V3ItemCategory::Materials)],
        ..Default::default()
    };
    let mut phone = Phone::new(VAULT, live);

    // Act
    let sent = phone.tap("vault_sell_stack", "寒铁矿", 0);

    // Assert
    let list = V3ActionRequest::ListStackToStall { item_name: "寒铁矿".into(), quantity: 0 };
    assert_eq!(sent, [ServerAction::V3(list)]);
    assert!(phone.model.is_open(WindowId::VendingSeller));
}

#[test]
fn the_filter_starts_from_the_servers_rule_and_is_saved_as_edited() {
    // Arrange
    let mut live = V3LiveState::default();
    live.filter_rule.min_level = 50;
    let mut phone = Phone::new(VAULT, live.clone());
    phone.tap("filter_open", "", 0);
    phone.tap("filter_edit", "level", 1);
    // A later state must not undo what is being edited.
    phone.receive(live.clone());

    // Act
    let saved = phone.tap("filter_save", "", 0);

    // Assert
    live.filter_rule.min_level = 60;
    assert_eq!(saved, [ServerAction::V3(V3ActionRequest::UpdateEquipFilterRule(live.filter_rule))]);
}

#[test]
fn a_long_bag_comes_in_pages() {
    // Arrange
    let equips = (1..=130).map(|uid| piece(uid, "虎影刀")).collect();
    let mut phone = Phone::new(VAULT, V3LiveState { equips, ..Default::default() });
    let rows = |page: &Value| page["picks"].as_array().unwrap().len();

    // Act
    let first = phone.page();
    phone.tap("vault_page", "", 2);
    let last = phone.page();

    // Assert
    assert_eq!((rows(&first), rows(&last)), (60, 10));
}

#[test]
fn enhancing_sends_one_order_when_the_bar_is_full() {
    // Arrange
    let mut phone = Phone::new(WORKSHOP, V3LiveState::default());
    phone.tap("forge_pick", "equip:6", 0);
    phone.tap("forge_once", "", 0);
    let waiting = phone.frame(WORKSHOP);
    let bar = phone.page()["castSecs"].clone();
    phone.now += 1.0;

    // Act
    let sent = phone.frame(WORKSHOP);

    // Assert
    assert!(waiting.is_empty());
    assert_eq!(bar, 0.75);
    let order = phone.send(workshop_order("workshop:enhance:equip:6:0:玄铁剑".into()));
    assert_eq!(sent.len(), 2);
    assert_eq!(sent, order);
}

#[test]
fn leaving_the_workshop_stops_the_run() {
    // Arrange
    let mut phone = Phone::new(WORKSHOP, V3LiveState::default());
    phone.tap("forge_run", "", 0);

    // Act
    phone.frame("none");
    phone.now += 1.0;
    let sent = phone.frame("none");

    // Assert
    assert!(sent.is_empty());
}

#[test]
fn a_pet_in_the_bag_is_raised_where_it_lies() {
    // Arrange
    let mut phone = Phone::new(WORKSHOP, V3LiveState::default());
    phone.tap("v3_tab", "pet", 0);

    // Act
    let sent = phone.tap("pet_spring", "numen", 0);

    // Assert
    let order = phone.send(workshop_order("workshop:pet_spring:numen:bag:3".into()));
    assert_eq!(sent.len(), 2);
    assert_eq!(sent, order);
    assert!(phone.page()["picks"][0]["key"]["label"] == "雪刃虎");
}

#[test]
fn a_piece_from_the_bag_of_3_0_is_only_offered_for_enchanting() {
    // Arrange
    let live = V3LiveState { equips: vec![piece(77, "虎影刀")], ..Default::default() };
    let mut phone = Phone::new(VAULT, live);
    phone.tap("vault_workshop", "v3:77", 0);
    phone.frame(WORKSHOP);

    // Act
    let enchanting = phone.page();
    phone.tap("v3_tab", "enhance", 0);
    let enhancing = phone.page();

    // Assert
    let offered = |page: &Value| keys(page).iter().any(|key| key["id"] == "v3.forge_pick.v3:77");
    assert_eq!(enchanting["tab"], "enchant");
    assert!(offered(&enchanting));
    assert!(!offered(&enhancing));
}

#[test]
fn an_item_used_from_the_bag_opens_its_window_once() {
    // Arrange
    let mut phone = Phone::new("none", V3LiveState::default());

    // Act
    phone.receive(V3LiveState { open_sheet: 2, ..Default::default() });
    let opened = phone.pages.project_hud();
    phone.receive(V3LiveState::default());
    let later = phone.pages.project_hud();

    // Assert
    assert_eq!(opened["openSheet"], ALTAR);
    assert_eq!(opened["openCount"], later["openCount"]);
}

fn pulled(pull_seq: u64, prizes: &[(&str, u8)]) -> V3LiveState {
    let prize = |(name, tier): &(&str, u8)| GachaOutcomeUiView {
        item_name: (*name).into(),
        count: 1,
        tier: *tier,
        triggered_hard_pity: false,
        mythic_pity_after: 0,
        rare_pity_after: 0,
    };
    V3LiveState {
        ok: true,
        gacha: Some(GachaWheelUiView {
            pull_seq,
            token_count: 30,
            last_batch: prizes.iter().map(prize).collect(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

impl Phone {
    fn wait(&mut self, secs: f64) {
        let sheet = self.pages.sheet.clone();
        for _ in 0..(secs * 60.0) as u32 {
            self.now += 1.0 / 60.0;
            self.frame(&sheet);
        }
    }
}

#[test]
fn the_light_runs_and_stops_on_the_prize_before_it_is_shown() {
    // Arrange
    let mut phone = Phone::new(ALTAR, pulled(5, &[("从从", 2)]));

    // Act
    phone.tap("gacha_pull", "", 0);
    let asked = phone.page();
    phone.receive(pulled(6, &[("熊猫", 1)]));
    phone.wait(1.0);
    let running = phone.page();
    phone.wait(3.0);
    let shown = phone.page();

    // Assert
    assert_eq!(key_of(&asked, "v3.gacha_pull")["off"], true);
    assert_eq!(running["wheel"]["phase"], "spin");
    assert_eq!(running["wheel"]["won"], serde_json::json!([]));
    assert_eq!(key_of(&running, "v3.gacha_pull")["off"], true);
    assert_eq!(shown["wheel"]["phase"], "one");
    assert_eq!(shown["wheel"]["won"][0]["label"], "熊猫");
    assert_eq!(key_of(&shown, "v3.gacha_pull")["off"], false);
    let cursor = phone.pages.wheel_frame(phone.now).cursor;
    assert_eq!(shown["wheel"]["slots"][cursor]["label"], "熊猫");
}

#[test]
fn ten_cards_turn_over_one_by_one_or_all_at_once() {
    // Arrange
    let mut phone = Phone::new(ALTAR, pulled(5, &[]));
    phone.receive(pulled(6, &[("单宠灵泉露", 0); 10]));

    // Act
    phone.wait(0.5);
    let some = phone.pages.wheel_frame(phone.now).open.count_ones();
    phone.tap("gacha_card", "", 9);
    let last = phone.pages.wheel_frame(phone.now).open >> 9;
    phone.tap("gacha_next", "", 0);
    let all = phone.page();
    phone.tap("gacha_next", "", 0);
    let away = phone.page();

    // Assert
    assert!((1..9).contains(&some), "{some}");
    assert_eq!(last, 1);
    assert_eq!(all["wheel"]["allOpen"], true);
    assert_eq!(away["wheel"]["phase"], "idle");
}

#[test]
fn pulls_of_this_session_are_remembered_and_older_ones_are_not() {
    // Arrange
    let mut phone = Phone::new(ALTAR, pulled(5, &[("从从", 2)]));
    phone.tap("gacha_quick", "", 0);

    // Act
    phone.receive(pulled(6, &[("雪刃虎", 2)]));

    // Assert
    assert_eq!(phone.page()["wheel"]["phase"], "one");
    phone.tap("v3_tab", "history", 0);
    let history = phone.page();
    assert_eq!(history["cards"].as_array().unwrap().len(), 1);
    assert_eq!(history["cards"][0]["title"], "雪刃虎");
}

#[test]
fn a_refused_pull_frees_the_keys() {
    // Arrange
    let mut phone = Phone::new(ALTAR, pulled(5, &[]));
    phone.tap("gacha_pull", "", 0);

    // Act
    phone.receive(V3LiveState { ok: false, ..pulled(5, &[]) });

    // Assert
    assert_eq!(key_of(&phone.page(), "v3.gacha_pull")["off"], false);
}

fn titles() -> V3LiveState {
    let title = |id: &str, name: &str, tier, owned| UiTitleEntry {
        id: id.into(),
        name: name.into(),
        category: 1,
        tier,
        owned,
        equipped: false,
        timed: false,
        expires_remaining_secs: 0,
        bonus_summary: String::new(),
        condition_text: String::new(),
        description: String::new(),
    };
    V3LiveState {
        titles: vec![
            title("old_friend", "仙侣故人", 2, true),
            title("boss_slayer_rare", "五神镇压者", 4, false),
        ],
        ..Default::default()
    }
}

#[test]
fn a_title_i_do_not_have_can_be_previewed() {
    // Arrange
    let mut phone = Phone::new(ALTAR, titles());
    phone.tap("v3_tab", "titles", 0);

    // Act
    let sent = phone.tap("title_show", "boss_slayer_rare", 0);

    // Assert
    assert!(sent.is_empty(), "looking is not wearing");
    let page = phone.page();
    assert_eq!(page["stage"]["title"], "五神镇压者");
    assert_eq!(page["stage"]["tier"], 4);
    assert_eq!(page["stage"]["lines"][1]["text"], "未解锁 · 特效试穿预览");
}

#[test]
fn walking_to_the_tide_works_only_on_its_map() {
    // Arrange
    let live = V3LiveState {
        sky_board: Some(SkyBoardUiView {
            tide_maps: vec![("杭州城".into(), [120, 340]), ("华山".into(), [5, 6])],
            ..sky()
        }),
        ..Default::default()
    };
    let mut phone = Phone::new(FARM, live);
    phone.world.char.map = "杭州城".into();

    // Act
    let here = phone.tap("farm_tide_walk", "", 0);
    let far = phone.tap("farm_tide_walk", "", 1);

    // Assert
    assert_eq!(here.len(), 1, "{here:?}");
    assert!(far.is_empty());
    assert!(phone.page()["lines"].to_string().contains("华山"));
}

fn sky() -> SkyBoardUiView {
    SkyBoardUiView {
        period_label: "子时".into(),
        equip_drop_mult: 1.0,
        gold_affix_mult: 1.0,
        rare_drop_mult: 1.0,
        tide_maps: vec![],
        next_rotation_secs: 60,
    }
}

#[test]
fn every_key_of_every_page_is_a_command_the_pages_know() {
    // Arrange
    let live = V3LiveState {
        equips: vec![piece(1, "虎影刀")],
        items: vec![
            stack(2, "秘境卷轴", V3ItemCategory::Misc),
            stack(3, "寒铁矿", V3ItemCategory::Materials),
        ],
        combat_power: Some(CombatPowerUiView::default()),
        sky_board: Some(sky()),
        ..Default::default()
    };
    let tabs = [
        (VAULT, &["", "rule"][..]),
        (WORKSHOP, &["enhance", "inlay", "enchant", "upgrade", "pet", "purify", "alchemy", "repair", "help"]),
        (FARM, &["maps", "sky", "tower", "realm"]),
        (ALTAR, &["gacha", "rates", "history", "titles"]),
    ];
    let mut phone = Phone::new("none", live);
    let mut seen = 0;
    for (sheet, tabs) in tabs {
        for tab in tabs {
            phone.frame(sheet);
            phone.tap(if *tab == "rule" { "filter_open" } else { "v3_tab" }, tab, 0);

            // Act
            let page = phone.page();

            // Assert
            assert_eq!(page["sheet"], sheet);
            for key in keys(&page) {
                let verb = key["verb"].as_str().unwrap();
                if ["workshop_source", "chat_show"].contains(&verb) {
                    continue; // 活动 and 聊天 own these
                }
                let mut other = V3Pages::default();
                let arg = key["arg"].as_str().unwrap().to_owned();
                let cmd = MobileCmd { verb: verb.into(), arg, a: 0, b: 0 };
                assert!(other.command(&cmd, &phone.world, 0.0).is_some(), "{verb}");
                seen += 1;
            }
        }
    }
    assert!(seen > 100, "{seen}");
}

#[test]
fn a_piece_of_the_vault_shows_its_base_attributes() {
    // Arrange
    let affix = xlqy_core::v3_ui::UiAffixLine {
        id: "lifesteal".into(),
        label: "攻击吸血 +6%".into(),
        value: 6,
        unit: String::new(),
        is_gold: true,
    };
    let sword = UiEquipEntry { affixes: vec![affix], ..piece(1, "虎影刀") };
    let mut phone = Phone::new(VAULT, V3LiveState { equips: vec![sword], ..Default::default() });
    phone.world.item_defs = vec![xlqy_core::ItemDef {
        definition_id: "item/blade".into(),
        name: "虎影刀".into(),
        kind: xlqy_core::ItemKind::Weapon,
        equip_slot: 6,
        stats: xlqy_core::ItemStats { attack: [100, 0, 0, 0, 0, 0], ..Default::default() },
        ..Default::default()
    }]
    .into();

    // Act
    let page = phone.page();

    // Assert: 法器 of the best quality is worth 90 %.
    let lines: Vec<&str> = page["cards"][0]["lines"]
        .as_array()
        .expect("the lines of the card")
        .iter()
        .filter_map(|line| line["text"].as_str())
        .collect();
    assert!(lines.contains(&"增加物攻 190"), "{lines:?}");
    assert!(lines.contains(&"★ 天生：攻击吸血 +6%"), "{lines:?}");
}

#[test]
fn what_can_be_put_on_shows_how_full_the_ordinary_bag_is() {
    // Arrange: the world's bag holds two things.
    let pet = stack(2, "冬之仙子", V3ItemCategory::PetsMounts);
    let ore = stack(3, "铁矿石", V3ItemCategory::Materials);
    let live = V3LiveState { equips: vec![piece(1, "虎影刀")], items: vec![pet, ore], ..Default::default() };
    let mut phone = Phone::new(VAULT, live);

    // Act
    let shown = ["piece:1", "stack:2", "stack:3"].map(|entry| {
        phone.tap("vault_pick", entry, 0);
        phone.page().to_string().contains("普通背包 2/1000")
    });

    // Assert
    assert_eq!(shown, [true, true, false]);
    assert!(phone.page().to_string().contains("百宝囊物品不占普通背包格"));
}
