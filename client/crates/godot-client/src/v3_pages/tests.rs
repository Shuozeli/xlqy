use super::*;
use serde_json::Value;
use crate::ui::{ItemInstance, ServerAction, UiModel};
use xlqy_core::v3_ui::{
    CombatPowerUiView, GachaOutcomeUiView, GachaWheelUiView, SkyBoardUiView, UiTitleEntry,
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
fn reverting_body_sends_revert_body_action() {
    let mut phone = Phone::new(FILTER, V3LiveState::default());
    let sent = phone.tap("revert_body", "", 0);
    assert_eq!(sent, [ServerAction::V3(V3ActionRequest::RevertBody)]);
}

#[test]
fn bag_recycle_actions_target_world_bag_directly() {
    let mut phone = Phone::new(FILTER, V3LiveState::default());
    let all = phone.tap("bag_recycle_all", "", 0);
    let single = phone.tap("bag_recycle_slot", "", 7);
    assert_eq!(all, [ServerAction::V3(V3ActionRequest::OneClickRecycle)]);
    assert_eq!(single, [ServerAction::V3(V3ActionRequest::RecycleBagSlot(7))]);
}

#[test]
fn the_filter_starts_from_the_servers_rule_and_is_saved_as_edited() {
    // Arrange
    let mut live = V3LiveState::default();
    live.filter_rule.min_level = 50;
    let mut phone = Phone::new(FILTER, live.clone());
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
fn filter_page_previews_world_bag_equipment_and_save_recycles() {
    let mut phone = Phone::new(FILTER, V3LiveState::default());
    phone.world.bag.push(ItemInstance {
        i: 0,
        name: "青铜铁剑".into(),
        equippable: true,
        equip_slot: 6,
        item_class: 0,
        ..Default::default()
    });
    phone.world.bag.push(ItemInstance {
        i: 1,
        name: "太古神剑".into(),
        equippable: true,
        equip_slot: 6,
        item_class: 4,
        ..Default::default()
    });
    let page = phone.page();
    assert!(page.to_string().contains("当前背包：保留 1 件 · 回收 1 件"), "{page}");
    let sent = phone.tap("filter_save_recycle", "", 0);
    assert_eq!(sent.len(), 2);
    assert!(matches!(sent[1], ServerAction::V3(V3ActionRequest::OneClickRecycle)));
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
        combat_power: Some(CombatPowerUiView::default()),
        sky_board: Some(sky()),
        ..Default::default()
    };
    let tabs = [
        (FILTER, &[""][..]),
        (WORKSHOP, &["enhance", "inlay", "enchant", "upgrade", "pet", "purify", "alchemy", "repair", "help"]),
        (FARM, &["maps", "sky", "tower", "realm"]),
        (ALTAR, &["gacha", "rates", "history", "titles", "wardrobe"]),
    ];
    let mut phone = Phone::new("none", live);
    let mut seen = 0;
    for (sheet, tabs) in tabs {
        for tab in tabs {
            phone.frame(sheet);
            if !tab.is_empty() {
                phone.tap("v3_tab", tab, 0);
            }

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
    assert!(seen > 90, "{seen}");
}

#[test]
fn wardrobe_tab_supports_categories_apply_and_exclusive_unlock() {
    use xlqy_core::v3_ui::{WardrobeExclusiveUiView, WardrobeUiState};

    let live = V3LiveState {
        wardrobe: Some(WardrobeUiState {
            exclusives: vec![WardrobeExclusiveUiView {
                id: "exclusive_hongmeng_gold".into(),
                name: "鸿蒙紫金".into(),
                description: "典藏限定".into(),
                price_money: 5_000_000,
                aura_tint_id: 11,
                cloth_aura_class: 4,
                owned: false,
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut phone = Phone::new(ALTAR, live);
    phone.world.char.gold = 10_000_000;
    phone.tap("v3_tab", "wardrobe", 0);

    // Gear apply emits ApplyCosmetic
    let sent = phone.tap("wardrobe_apply", "cloth:7", 0);
    assert_eq!(
        sent,
        vec![xlqy_core::ServerAction::V3(V3ActionRequest::ApplyCosmetic(
            "cloth:7".into()
        ))]
    );

    // Switch to Pets category (3) & filter Mythics (2)
    phone.tap("wardrobe_cat", "", 3);
    phone.tap("wardrobe_pet_filter", "", 2);
    let pets_page = phone.page();
    assert_eq!(pets_page["cards"].as_array().unwrap().len(), 14);

    // Switch to Exclusives category (4) & unlock
    phone.tap("wardrobe_cat", "", 4);
    let sent = phone.tap("wardrobe_unlock", "exclusive_hongmeng_gold", 0);
    assert_eq!(
        sent,
        vec![xlqy_core::ServerAction::V3(V3ActionRequest::UnlockCosmetic(
            "exclusive_hongmeng_gold".into()
        ))]
    );
}

#[test]
fn wardrobe_preview_updates_stage_without_spending_until_confirmed() {
    use xlqy_core::v3_ui::{WardrobeExclusiveUiView, WardrobeUiState};

    let live = V3LiveState {
        wardrobe: Some(WardrobeUiState {
            exclusives: vec![WardrobeExclusiveUiView {
                id: "exclusive_hongmeng_gold".into(),
                name: "鸿蒙紫金".into(),
                description: "典藏限定".into(),
                price_money: 5_000_000,
                aura_tint_id: 11,
                cloth_aura_class: 4,
                owned: false,
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut phone = Phone::new(ALTAR, live);
    phone.world.char.gold = 10_000_000;
    phone.tap("v3_tab", "wardrobe", 0);

    // Clicking a cloth option previews immediately and sends ZERO server actions!
    let preview_sent = phone.tap("wardrobe_preview", "cloth:7", 0);
    assert!(preview_sent.is_empty(), "try-on must not spend gold");
    let page = phone.page();
    assert_eq!(page["wardrobeStage"]["cloth"], 7);
    assert_eq!(page["wardrobeStage"]["previewing"], true);

    // Rotating updates direction in wardrobeStage with zero server actions
    assert!(phone.tap("wardrobe_dir", "right", 1).is_empty());
    assert_eq!(phone.page()["wardrobeStage"]["direction"], 5);

    // Reset preview discards draft
    assert!(phone.tap("wardrobe_reset_preview", "", 0).is_empty());
    assert_eq!(phone.page()["wardrobeStage"]["previewing"], false);

    // Preview an exclusive & confirm emits UnlockCosmetic
    assert!(phone
        .tap("wardrobe_preview", "exclusive:exclusive_hongmeng_gold", 0)
        .is_empty());
    let confirmed = phone.tap("wardrobe_confirm", "", 0);
    assert_eq!(
        confirmed,
        vec![xlqy_core::ServerAction::V3(V3ActionRequest::UnlockCosmetic(
            "exclusive_hongmeng_gold".into()
        ))]
    );
}

#[test]
fn every_v3_pages_verb_is_dispatched_in_v3_page_gd() {
    use std::collections::BTreeSet;
    use std::path::Path;

    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let v3_dir = manifest.join("src/v3_pages");
    let gd_path = manifest.join("../../../mobile/godot/scripts/V3Page.gd");
    let gd_src = std::fs::read_to_string(&gd_path).expect("read V3Page.gd");

    // 1. Collect all verbs dispatched in `V3Page.gd`'s `_act_v3`.
    let act_start = gd_src
        .find("static func _act_v3(")
        .expect("_act_v3 in V3Page.gd");
    let act_body = &gd_src[act_start..];
    let mut gd_verbs = BTreeSet::new();
    for line in act_body.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix('"') {
            if let Some((verb, rhs)) = rest.split_once("\":") {
                if rhs.contains("UIKit.act(") {
                    gd_verbs.insert(verb.to_owned());
                }
            }
        }
    }
    assert!(
        gd_verbs.len() >= 50,
        "expected >= 50 verbs in V3Page.gd _act_v3, got {}",
        gd_verbs.len()
    );

    // 2. Collect every verb handled in `v3_pages/mod.rs`'s `match cmd.verb.as_str()`.
    let mod_src = std::fs::read_to_string(v3_dir.join("mod.rs")).expect("read v3_pages/mod.rs");
    let match_start = mod_src
        .find("match cmd.verb.as_str() {")
        .expect("match cmd.verb.as_str() in mod.rs");
    let match_tail = &mod_src[match_start..];
    let match_end = match_tail
        .find("_ => return None,")
        .expect("_ => return None in mod.rs");
    let mut rust_verbs = BTreeSet::new();
    for line in match_tail[..match_end].lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix('"') {
            if let Some((verb, _)) = rest.split_once("\" =>") {
                rust_verbs.insert(verb.to_owned());
            }
        }
    }

    // 3. Also scan every `v3_pages/*.rs` non-test file for rendered `key(..., "verb", ...)` calls
    //    and collect their verbs by verifying all `V3Page` keys emitted in live projections match.
    for entry in std::fs::read_dir(&v3_dir).expect("read v3_pages dir") {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|s| s.to_str()) != Some("rs")
            || path.file_name().and_then(|s| s.to_str()) == Some("tests.rs")
        {
            continue;
        }
        let src = std::fs::read_to_string(&path).expect("read v3_pages rs");
        let bytes = src.as_bytes();
        let mut i = 0;
        while i + 4 < bytes.len() {
            let is_ident_before = i > 0
                && (bytes[i - 1].is_ascii_alphanumeric()
                    || bytes[i - 1] == b'_'
                    || bytes[i - 1] == b'.');
            if !is_ident_before && bytes[i..].starts_with(b"key(") {
                // Find the 2nd argument string literal inside `key(label, "verb", ...)`.
                let mut depth = 0i32;
                let mut commas = 0usize;
                let mut in_str = false;
                let mut j = i + 4;
                while j < bytes.len() {
                    let b = bytes[j];
                    if in_str {
                        if b == b'\\' {
                            j += 2;
                            continue;
                        }
                        if b == b'"' {
                            in_str = false;
                        }
                    } else {
                        match b {
                            b'"' => {
                                if depth == 0 && commas == 1 {
                                    if let Some(end) = bytes[j + 1..].iter().position(|&c| c == b'"') {
                                        let verb = &bytes[j + 1..j + 1 + end];
                                        if !verb.is_empty()
                                            && verb
                                                .iter()
                                                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
                                        {
                                            rust_verbs.insert(
                                                std::str::from_utf8(verb).unwrap().to_owned(),
                                            );
                                        }
                                    }
                                    break;
                                }
                                in_str = true;
                            }
                            b'(' | b'[' | b'{' => depth += 1,
                            b')' | b']' | b'}' => {
                                if depth == 0 {
                                    break;
                                }
                                depth -= 1;
                            }
                            b',' if depth == 0 => commas += 1,
                            _ => {}
                        }
                    }
                    j += 1;
                }
            }
            i += 1;
        }
    }

    let missing: Vec<&String> = rust_verbs.difference(&gd_verbs).collect();
    assert!(
        missing.is_empty(),
        "V3Page.gd `_act_v3` is missing Rust v3_pages verbs: {missing:?}"
    );
}
