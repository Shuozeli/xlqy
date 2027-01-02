//! 3.0 equipment drops as real pieces directly into `world.bag`, is worn, and does what it says.

use super::gear::{ordinary_equipment, GearTable, Piece};
use super::*;
use crate::equipment_lines::EquipmentLineCatalogue;
use crate::pet_mount::test_items;
use rand::rngs::SmallRng;
use rand::SeedableRng;
use xlqy3_shared::models::{Gender, Profession};
use xlqy3_shared::v3::equipment::{V3Affix, V3EquipmentItem};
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

fn piece(player: &PlayerState, place: u8) -> Piece {
    let (table, mut rng) = (table(), SmallRng::seed_from_u64(3));
    std::iter::repeat_with(|| table.roll(Wearer::from(player), &mut rng))
        .find(|piece| piece.place == place)
        .expect("every place drops")
}

fn make_slot(piece: &Piece, affixes: Vec<V3Affix>) -> ItemSlot {
    let eq = V3EquipmentItem {
        item_uid: 0,
        name: piece.name.clone(),
        slot_kind: piece.place,
        tier: EquipTier::Divine,
        level: piece.level,
        enhance_stars: 0,
        affixes,
        temp_enchant: None,
    };
    ordinary_equipment(test_items(), &eq, NOW).expect("ordinary slot")
}

fn equip_piece(player: &mut PlayerState, piece: &Piece, affixes: Vec<V3Affix>) -> Result<(), &'static str> {
    let slot = make_slot(piece, affixes);
    let added = crate::inventory::add_to_bag(&mut player.inventory, test_items(), slot)
        .map_err(|e| e.0)?;
    let today = crate::inventory::source_local_day_at(NOW);
    crate::equipment::equip_from_bag(player, test_items(), added.slot, today)
        .map(|_| ())
        .map_err(|e| e.0)
}

fn give_materials(player: &mut PlayerState) {
    for material in ["妖骨", "一级矿藏"] {
        assert_eq!(
            world_bag::add_stack_to_bag_or_store(&mut player.inventory, test_items(), material, 500, false),
            0
        );
    }
}

#[test]
fn every_character_can_wear_what_drops_for_them() {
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
                let piece = table.roll(Wearer::from(&player), &mut rng);
                let mut wearer = player.clone();
                let res = equip_piece(&mut wearer, &piece, vec![]);
                assert!(res.is_ok(), "{}: {:?}", piece.name, res);
                assert!(i32::from(level) - i32::from(piece.level) <= 20, "{piece:?}");
            }
        }
    }
}

#[test]
fn a_worn_piece_gives_its_innate_attributes() {
    let mut player = swordsman(80);
    let sword = piece(&player, 0);
    let mut plain = player.clone();
    equip_piece(&mut plain, &sword, vec![]).unwrap();
    let affixes = vec![affix("attack_pct", 50), affix("crit_rate", 7)];
    equip_piece(&mut player, &sword, affixes).unwrap();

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
fn a_worn_piece_takes_an_enchantment_and_loses_it_after_a_day() {
    let mut service = V3RuntimeService::without_storage();
    let mut player = swordsman(80);
    player.gold = 10_000_000;
    let sword = piece(&player, 0);
    equip_piece(&mut player, &sword, vec![]).unwrap();
    give_materials(&mut player);

    let enchant = |service: &mut V3RuntimeService, player: &mut PlayerState| {
        let mut rng = SmallRng::seed_from_u64(1);
        let kind = V3ActionKind::TempEnchant24h;
        let place = format!("breaker@equip:{WEAPON}");
        let (state, _) = service.handle_session_action(
            player,
            test_items(),
            NOW,
            kind,
            &place,
            0,
            0,
            0,
            0,
            &mut rng,
        );
        let today = crate::inventory::source_local_day_at(NOW);
        crate::equipment::recalculate_player(player, test_items(), today);
        state.ok
    };

    let first = enchant(&mut service, &mut player);
    let with = player.perks.attack_pct;
    let second = enchant(&mut service, &mut player);
    let early = refresh_enchants(&mut player, test_items(), NOW + DAY_MS / 2);
    let halfway = player.perks.attack_pct;
    let late = refresh_enchants(&mut player, test_items(), NOW + DAY_MS);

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
fn a_boss_leaves_equipment_for_the_character_who_gets_it() {
    let mut service = V3RuntimeService::without_storage().with_gear(table());
    let mut player = swordsman(80);
    let mut rng = SmallRng::seed_from_u64(5);
    service.tick(NOW, &mut rng);
    let boss = service
        .bosses
        .values()
        .find(|boss| boss.kind == BossKind::Fixed)
        .unwrap()
        .boss_id
        .clone();
    let hits = [(player.name.clone(), 100)];
    let wearer_val = Wearer::from(&player);
    let wearer = |_: &str| Some(wearer_val);

    for _ in 0..20 {
        service.bosses.get_mut(&boss).unwrap().alive = true;
        let settled = service
            .settle_live_world_boss_kill(&boss, "妖王", &hits, &wearer, test_items(), NOW, &mut rng)
            .expect("settled");
        service.deliver_boss_items(&mut player, test_items(), settled.items);
    }

    let pieces: Vec<_> = player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|it| it.kind <= 6)
        .collect();
    assert!(pieces.len() >= 20);
    assert!(pieces.iter().filter(|s| s.item_class == 4).count() >= 20);
    for slot in pieces {
        let def = test_items().definition(&slot.name).expect("in catalogue");
        assert!((60..=80).contains(&def.requirements.level), "{slot:?}");
        assert!(slot.item_class >= 3, "{slot:?}");
    }
}

#[test]
fn attributes_heal_every_second_and_make_running_faster() {
    let skills = crate::skills::SkillCatalogue::default();
    let runner = |percent: f64| {
        let mut player = swordsman(80);
        player.speed = 5;
        player.life_max = 1_000;
        player.perks.hp_regen = 40.0;
        player.perks.move_speed_pct = percent;
        player
    };

    let mut healed = runner(0.0);
    crate::effects::tick_player_effects(&mut healed, &skills, 2);
    let speeds = [0.0, 3.0, 4.0, 19.0, 20.0]
        .map(|percent| crate::effects::effective_player_speed(&runner(percent)));

    assert_eq!(healed.life, 180);
    assert_eq!(speeds, [5, 5, 6, 6, 7]);
}

#[test]
fn elemental_attributes_strengthen_the_strongest_element() {
    let mut player = swordsman(80);
    (player.fire_atk, player.ice_atk, player.ice_def) = (10, 50, 20);
    player.perks.wuxing_atk = 100.0;
    player.perks.wuxing_atk_pct = 10.0;
    player.perks.wuxing_def = 30.0;

    let skills = crate::skills::SkillCatalogue::default();
    let stats = crate::effects::effective_player_stats(&player, &skills);

    assert_eq!((stats.attack.fire, stats.attack.ice), (11, 165));
    assert_eq!((stats.defence.fire, stats.defence.ice), (30, 50));
}

#[test]
fn a_piece_becomes_the_item_that_the_client_shows_for_it() {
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
    let base = test_items()
        .definition("寒戈杖")
        .expect("it drops")
        .stats
        .durability_max;
    let item = |tier| ordinary_equipment(test_items(), &piece(tier), NOW).expect("an item");

    let (treasure, mortal) = (item(EquipTier::Treasure), item(EquipTier::Mortal));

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
    let table = table();
    let empty: Vec<_> = table
        .pieces()
        .filter(|piece| {
            let definition = test_items()
                .definition(&piece.name)
                .expect("in the catalogue");
            let stats = &definition.stats;
            stats
                .attack
                .iter()
                .chain(&stats.defend)
                .all(|value| *value == 0)
                && stats.accuracy == 0
                && stats.dodge == 0
        })
        .map(|piece| &piece.name)
        .collect();

    assert!(empty.is_empty(), "nothing to show for {empty:?}");
}
