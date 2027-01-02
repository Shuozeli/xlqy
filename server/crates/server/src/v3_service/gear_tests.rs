//! 3.0 equipment drops as real pieces, is worn, and does what it says.

use super::gear::{ordinary_equipment, GearTable, Piece};
use super::*;
use crate::equipment_lines::EquipmentLineCatalogue;
use crate::pet_mount::test_items;
use rand::rngs::SmallRng;
use rand::SeedableRng;
use xlqy3_shared::equipment_progression::{
    InlayStack, InlayStat, RefineLine, RefineStat, RefineTier,
};
use xlqy3_shared::models::{Gender, ItemSlot, Profession};
use xlqy3_shared::v3::equipment::V3Affix;
use xlqy3_shared::wu_xing::WuXing;

const NOW: u64 = 1_800_000_000_000;
const DAY_MS: u64 = 86_400_000;
const WEAPON: usize = 7;

fn table() -> GearTable {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let lines = EquipmentLineCatalogue::load(&data, test_items()).expect("the lines");
    GearTable::new(test_items(), &lines)
}

fn swordsman(level: u8) -> PlayerState {
    PlayerState {
        name: "试剑人".into(),
        level,
        profession: Profession::Taoist,
        gender: Gender::Male,
        // Enough of every attribute that a piece can ask for.
        strength: 900,
        celerity: 900,
        body: 900,
        soul: 900,
        life: 100,
        ..PlayerState::default()
    }
}

fn affix(id: &str, value: i32) -> V3Affix {
    V3Affix {
        id: id.into(),
        label: id.into(),
        value,
        unit: "%".into(),
        is_gold: true,
    }
}

/// The first piece for `place` that the table gives `player`.
fn piece(player: &PlayerState, place: u8) -> Piece {
    let (table, mut rng) = (table(), SmallRng::seed_from_u64(3));
    std::iter::repeat_with(|| table.roll(Wearer::from(player), &mut rng))
        .find(|piece| piece.place == place)
        .expect("every place drops")
}

/// `player` with this 神器 in 3.0's own bag, and its number there.
fn owner(player: &PlayerState, piece: &Piece, affixes: Vec<V3Affix>) -> (V3RuntimeService, u64) {
    let mut service = V3RuntimeService::without_storage();
    let bag = &mut service.ensure_player_record(player).bag;
    bag.add_equipment(V3EquipmentItem {
        item_uid: 0,
        name: piece.name.clone(),
        slot_kind: piece.place,
        tier: EquipTier::Divine,
        level: piece.level,
        enhance_stars: 0,
        affixes,
        temp_enchant: None,
    });
    let uid = bag.equip_bag[0].item_uid;
    (service, uid)
}

fn give_materials(service: &mut V3RuntimeService, player: &PlayerState) {
    let bag = &mut service.ensure_player_record(player).bag;
    for material in ["妖骨", "一级矿藏"] {
        bag.add_item(material, 0, 500, false, vec![]);
    }
}

#[test]
fn every_character_can_wear_what_drops_for_them() {
    // Arrange
    let (table, mut rng) = (table(), SmallRng::seed_from_u64(1));
    let classes = [
        Profession::Buddhist,
        Profession::Taoist,
        Profession::Scholar,
    ];
    let genders = [Gender::Male, Gender::Female];

    for (profession, gender) in classes.iter().flat_map(|c| genders.map(|g| (*c, g))) {
        for level in [30, 60, 80, 100] {
            let player = PlayerState {
                profession,
                gender,
                ..swordsman(level)
            };
            for _ in 0..40 {
                // Act
                let piece = table.roll(Wearer::from(&player), &mut rng);
                let (mut service, uid) = owner(&player, &piece, vec![]);
                let mut wearer = player.clone();
                let (state, worn) = service.handle_wear(&mut wearer, test_items(), NOW, uid);

                // Assert
                assert!(worn, "{}: {}", piece.name, state.message);
                assert!(i32::from(level) - i32::from(piece.level) <= 20, "{piece:?}");
            }
        }
    }
}

#[test]
fn a_worn_piece_leaves_the_bag_and_gives_its_attributes() {
    // Arrange
    let mut player = swordsman(80);
    let sword = piece(&player, 0);
    let (mut service, uid) = owner(&player, &sword, vec![]);
    let mut plain = player.clone();
    service.handle_wear(&mut plain, test_items(), NOW, uid);
    let affixes = vec![affix("attack_pct", 50), affix("crit_rate", 7)];
    let (mut service, uid) = owner(&player, &sword, affixes);

    // Act
    let (state, worn) = service.handle_wear(&mut player, test_items(), NOW, uid);

    // Assert
    assert!(worn, "{}", state.message);
    assert!(service.players[&player.name].bag.equip_bag.is_empty());
    let item = player.inventory.equip[WEAPON].as_ref().expect("worn");
    assert_eq!(
        (item.name.as_str(), item.item_class),
        (sword.name.as_str(), 4)
    );
    let skills = crate::skills::SkillCatalogue::default();
    let [before, after] =
        [&plain, &player].map(|p| crate::effects::effective_player_stats(p, &skills));
    assert!(before.attack.physical > 0);
    let expected = (f64::from(before.attack.physical) * 1.5).round() as i32;
    assert_eq!(after.attack.physical, expected);
    assert_eq!(after.critical_bonus, before.critical_bonus + 7);
}

#[test]
fn what_was_worn_before_goes_into_the_ordinary_bag() {
    // Arrange
    let mut player = swordsman(80);
    let sword = piece(&player, 0);
    let (mut service, uid) = owner(&player, &sword, vec![affix("attack_pct", 1)]);
    service.handle_wear(&mut player, test_items(), NOW, uid);
    let (mut service, uid) = owner(&player, &sword, vec![affix("attack_pct", 2)]);

    // Act
    let (_, worn) = service.handle_wear(&mut player, test_items(), NOW, uid);

    // Assert
    assert!(worn);
    let value = |item: &ItemSlot| item.innate_affixes[0].value;
    assert_eq!(player.inventory.equip[WEAPON].as_ref().map(value), Some(2));
    let bag: Vec<_> = player.inventory.bag.iter().flatten().map(value).collect();
    assert_eq!(bag, [1]);
}

/// Everything a player can put into a piece, and 3.0's own bag cannot hold.
fn improved(piece: &Piece) -> ItemSlot {
    let mut item = test_items().new_slot(&piece.name, 1).expect("a real piece");
    (item.enchant, item.bound, item.gem_count) = (9, true, 2);
    (item.item_class, item.quality, item.appearance_flags) = (4, 3, 77);
    (item.wear_max, item.wear, item.hurt) = (500, 321, 5);
    item.expires_at_day = 40_000;
    item.cash_shop = true;
    item.inlay_stacks = vec![InlayStack {
        stat: InlayStat::Life,
        count: 3,
        bonus: 300,
    }];
    item.refine_lines = vec![RefineLine {
        stat: RefineStat::LifePercent,
        tier: RefineTier::Gold,
        value: 5,
    }];
    item.innate_affixes = vec![affix("attack_pct", 8)];
    item.v3_enchant_id = "breaker".into();
    item.v3_enchant_value = 16;
    item.v3_enchant_label = "破军".into();
    item.v3_enchant_expires_ms = NOW + DAY_MS;
    item
}

/// The equipment slot that a 3.0 place is worn in.
fn worn_in(piece: &Piece) -> usize {
    let mut player = swordsman(80);
    let (mut service, uid) = owner(&player, piece, vec![]);
    service.handle_wear(&mut player, test_items(), NOW, uid);
    let mut worn = player.inventory.equip.iter();
    worn.position(Option::is_some).expect("worn")
}

/// `player` in an improved piece for `place`, with a full ordinary bag but
/// for the last `free` places, and another such piece in 3.0's own bag.
fn in_improved_piece(place: u8, free: usize) -> (V3RuntimeService, PlayerState, u64, usize) {
    let mut player = swordsman(80);
    let new = piece(&player, place);
    let slot = worn_in(&new);
    player.inventory.equip[slot] = Some(improved(&new));
    if place == 6 {
        // The other hand, or the second ring would go there.
        player.inventory.equip[slot + 1] = Some(improved(&new));
    }
    let filler = test_items().new_slot("雪刃虎", 1).unwrap();
    let used = player.inventory.bag.len() - free;
    player
        .inventory
        .bag
        .iter_mut()
        .take(used)
        .for_each(|cell| *cell = Some(filler.clone()));
    let (service, uid) = owner(&player, &new, vec![affix("attack_pct", 2)]);
    (service, player, uid, slot)
}

#[test]
fn a_full_ordinary_bag_is_named_and_nothing_changes() {
    for place in 0..7 {
        // Arrange
        let (mut service, mut player, uid, _) = in_improved_piece(place, 0);
        let before = player.inventory.clone();

        // Act
        let (state, worn) = service.handle_wear(&mut player, test_items(), NOW, uid);

        // Assert
        assert!(!worn && !state.ok);
        assert_eq!(state.message, "普通背包已满（1000/1000），请先腾出一格");
        assert_eq!(player.inventory.bag, before.bag);
        assert_eq!(player.inventory.equip, before.equip);
        assert_eq!(service.players[&player.name].bag.equip_bag[0].item_uid, uid);
    }
}

#[test]
fn one_free_place_on_the_last_page_takes_the_old_piece_whole() {
    for place in 0..7 {
        // Arrange
        let (mut service, mut player, uid, slot) = in_improved_piece(place, 1);
        let before = player.inventory.equip[slot].clone().unwrap();

        // Act
        let (state, worn) = service.handle_wear(&mut player, test_items(), NOW, uid);

        // Assert
        assert!(worn, "{place}: {}", state.message);
        let new = player.inventory.equip[slot].as_ref().unwrap();
        assert_eq!(new.innate_affixes, [affix("attack_pct", 2)]);
        let returned = player.inventory.bag[999].clone().expect("the old piece");
        // The number is given out when an item is worn.
        let source_instance_id = returned.source_instance_id;
        assert_eq!(returned, ItemSlot { source_instance_id, ..before });
        assert!(service.players[&player.name].bag.equip_bag.is_empty());
    }
}

#[test]
fn a_piece_of_too_high_a_level_stays_in_the_bag() {
    // Arrange
    let mut beginner = swordsman(20);
    let sword = piece(&swordsman(80), 0);
    let (mut service, uid) = owner(&beginner, &sword, vec![]);

    // Act
    let (state, worn) = service.handle_wear(&mut beginner, test_items(), NOW, uid);

    // Assert
    assert!(!worn && !state.ok);
    assert_eq!(state.message, "等级不足，还不能使用");
    assert_eq!(service.players[&beginner.name].bag.equip_bag.len(), 1);
    assert!(beginner.inventory.equip.iter().all(Option::is_none));
    assert!(beginner.inventory.bag.iter().all(Option::is_none));
}

#[test]
fn a_worn_piece_takes_an_enchantment_and_loses_it_after_a_day() {
    // Arrange
    let mut player = swordsman(80);
    player.gold = 10_000_000;
    let sword = piece(&player, 0);
    let (mut service, uid) = owner(&player, &sword, vec![]);
    service.handle_wear(&mut player, test_items(), NOW, uid);
    give_materials(&mut service, &player);
    let enchant = |service: &mut V3RuntimeService, player: &mut PlayerState| {
        let mut rng = SmallRng::seed_from_u64(1);
        let kind = V3ActionKind::TempEnchant24h;
        let place = format!("breaker@equip:{WEAPON}");
        let rng = &mut rng;
        let (state, _) = service.handle_session_action(player, NOW, kind, &place, 0, 0, 0, 0, rng);
        let today = crate::inventory::source_local_day_at(NOW);
        crate::equipment::recalculate_player(player, test_items(), today);
        state.ok
    };

    // Act
    let first = enchant(&mut service, &mut player);
    let with = player.perks.attack_pct;
    let second = enchant(&mut service, &mut player);
    let early = refresh_enchants(&mut player, test_items(), NOW + DAY_MS / 2);
    let halfway = player.perks.attack_pct;
    let late = refresh_enchants(&mut player, test_items(), NOW + DAY_MS);

    // Assert: 800,000 钱 once, 16% attack until the day is over.
    assert_eq!((first, second), (true, false));
    assert_eq!(player.gold, 9_200_000);
    assert_eq!((with, halfway, player.perks.attack_pct), (16.0, 16.0, 0.0));
    assert!(early && late);
    let sword = player.inventory.equip[WEAPON].as_ref().unwrap();
    assert!(sword.v3_enchant_label.is_empty());
    assert!(!refresh_enchants(
        &mut player,
        test_items(),
        NOW + DAY_MS + 1_000
    ));
}

#[test]
fn a_piece_is_the_same_item_every_time_it_is_looked_at() {
    // Arrange
    let player = swordsman(80);
    let sword = piece(&player, 0);
    let (service, _) = owner(&player, &sword, vec![affix("attack_pct", 9)]);
    let piece = &service.players[&player.name].bag.equip_bag[0];

    // Act
    let made: Vec<_> = (0..10)
        .map(|_| ordinary_equipment(test_items(), piece, NOW).expect("a real piece"))
        .collect();

    // Assert
    assert!(made.iter().all(|item| *item == made[0]));
}

#[test]
fn a_boss_leaves_equipment_for_the_character_who_gets_it() {
    // Arrange
    let mut service = V3RuntimeService::without_storage().with_gear(table());
    let player = swordsman(80);
    let mut rng = SmallRng::seed_from_u64(5);
    service.tick(NOW, &mut rng);
    let boss = service.bosses.values().find(|boss| boss.kind == BossKind::Fixed).unwrap();
    let boss = boss.boss_id.clone();
    let hits = [(player.name.clone(), 100)];
    let wearer = |_: &str| Some(Wearer::from(&player));

    // Act
    for _ in 0..20 {
        service.bosses.get_mut(&boss).unwrap().alive = true;
        service.settle_live_world_boss_kill(&boss, "妖王", &hits, &wearer, NOW, &mut rng);
    }

    // Assert
    let pieces = service.players[&player.name].bag.equip_bag.clone();
    assert!(pieces.len() >= 20);
    for piece in pieces {
        assert!(test_items().definition(&piece.name).is_some(), "{piece:?}");
        assert!((60..=80).contains(&piece.level), "{piece:?}");
    }
}

#[test]
fn a_stall_shows_the_piece_itself() {
    // Arrange
    let mut player = swordsman(80);
    let sword = piece(&player, 0);
    let (mut service, uid) = owner(&player, &sword, vec![affix("attack_pct", 9)]);
    let kind = V3ActionKind::ListEquipToStall;

    // Act
    let (state, listed) =
        service.handle_stall_list_action(&mut player, test_items(), NOW, kind, "", uid);

    // Assert
    assert!(listed, "{}", state.message);
    let shown = player.inventory.sale[0].as_ref().expect("on the stall");
    assert_eq!(
        (shown.name.as_str(), shown.item_uid),
        (sword.name.as_str(), uid)
    );
    assert_eq!(shown.innate_affixes, [affix("attack_pct", 9)]);
}

#[test]
fn attributes_heal_every_second_and_make_running_faster() {
    // Arrange
    let skills = crate::skills::SkillCatalogue::default();
    let runner = |percent: f64| {
        let mut player = swordsman(80);
        player.speed = 5;
        player.life_max = 1_000;
        player.perks.hp_regen = 40.0;
        player.perks.move_speed_pct = percent;
        player
    };

    // Act
    let mut healed = runner(0.0);
    crate::effects::tick_player_effects(&mut healed, &skills, 2);
    let speeds = [0.0, 3.0, 4.0, 19.0, 20.0]
        .map(|percent| crate::effects::effective_player_speed(&runner(percent)));

    // Assert
    assert_eq!(healed.life, 180);
    assert_eq!(speeds, [5, 5, 6, 6, 7]);
}

#[test]
fn elemental_attributes_strengthen_the_strongest_element() {
    // Arrange
    let mut player = swordsman(80);
    (player.fire_atk, player.ice_atk, player.ice_def) = (10, 50, 20);
    player.perks.wuxing_atk = 100.0;
    player.perks.wuxing_atk_pct = 10.0;
    player.perks.wuxing_def = 30.0;

    // Act
    let skills = crate::skills::SkillCatalogue::default();
    let stats = crate::effects::effective_player_stats(&player, &skills);

    // Assert
    assert_eq!((stats.attack.fire, stats.attack.ice), (11, 165));
    assert_eq!((stats.defence.fire, stats.defence.ice), (30, 50));
}

/// The other half is `it_is_the_item_that_the_server_makes_of_the_piece` in
/// the client's `view/v3_piece_tooltip_tests.rs`: the client works the item out
/// itself, for the hint of a piece that is still in 3.0's own bag.
#[test]
fn a_piece_becomes_the_item_that_the_client_shows_for_it() {
    // Arrange
    let piece = |tier| V3EquipmentItem {
        item_uid: 7,
        name: "寒戈杖".into(),
        slot_kind: 0,
        tier,
        level: 60,
        enhance_stars: 0,
        affixes: vec![affix("lifesteal", 6), affix("crit_rate", 7)],
        temp_enchant: None,
    };
    let base = test_items().definition("寒戈杖").expect("it drops").stats.durability_max;
    let item = |tier| ordinary_equipment(test_items(), &piece(tier), NOW).expect("an item");

    // Act
    let (treasure, mortal) = (item(EquipTier::Treasure), item(EquipTier::Mortal));

    // Assert
    assert_eq!((treasure.item_class, treasure.quality), (2, 4));
    assert_eq!(treasure.appearance_flags, 9_999_999);
    assert_eq!(treasure.wear_max, base + 14 * base / 10);
    assert_eq!(treasure.wu_xing, WuXing::Fire);
    assert_eq!((mortal.item_class, mortal.quality), (0, 4));
    assert_eq!(mortal.appearance_flags, 0);
    assert!(!treasure.bound);
}

#[test]
fn every_piece_that_drops_has_attributes_to_show() {
    // Arrange
    let table = table();

    // Act
    let empty: Vec<_> = table
        .pieces()
        .filter(|piece| {
            let definition = test_items().definition(&piece.name).expect("in the catalogue");
            let stats = &definition.stats;
            stats.attack.iter().chain(&stats.defend).all(|value| *value == 0)
                && stats.accuracy == 0
                && stats.dodge == 0
        })
        .map(|piece| &piece.name)
        .collect();

    // Assert
    assert!(empty.is_empty(), "nothing to show for {empty:?}");
}
