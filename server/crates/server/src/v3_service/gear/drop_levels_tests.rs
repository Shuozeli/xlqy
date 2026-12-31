//! Up to which level equipment falls on a map, from both sources.
#![cfg(test)]

use super::*;
use crate::pet_mount::test_items;
use rand::rngs::SmallRng;
use rand::SeedableRng;
use std::collections::HashSet;
use xlqy3_shared::models::Profession;

const LIMIT: Option<u16> = Some(48);
/// The level of the piece before 60 for each place.
const BELOW_THE_LIMIT: [u16; 7] = [40, 42, 40, 48, 44, 46, 48];

fn table() -> GearTable {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let lines = EquipmentLineCatalogue::load(&data, test_items()).expect("the lines");
    GearTable::new(test_items(), &lines)
}

fn player(level: u8, profession: Profession, gender: Gender) -> PlayerState {
    PlayerState {
        name: "挂机人".into(),
        level,
        profession,
        gender,
        ..PlayerState::default()
    }
}

fn everybody(level: u8) -> Vec<Wearer> {
    let classes = [
        Profession::Buddhist,
        Profession::Taoist,
        Profession::Scholar,
    ];
    let genders = [Gender::Male, Gender::Female];
    let pairs = classes.iter().flat_map(|c| genders.map(|g| (*c, g)));
    let players = pairs.map(|(class, gender)| player(level, class, gender));
    players.map(|player| Wearer::from(&player)).collect()
}

/// What this many kills with a drop leave for `wearer`.
fn drops(table: &GearTable, wearer: Wearer, count: usize) -> Vec<Piece> {
    let mut rng = SmallRng::seed_from_u64(7);
    let rolls = std::iter::repeat_with(|| table.roll(wearer, &mut rng));
    rolls.take(count).collect()
}

/// Every piece 3.0 or an original monster can drop for a character's places.
fn every_piece() -> impl Iterator<Item = &'static crate::items::ItemDefinition> {
    let table: &'static GearTable = Box::leak(Box::new(table()));
    let names = table.pieces.iter().map(|piece| piece.name.as_str());
    names.filter_map(|name| test_items().definition(name))
}

#[test]
fn a_high_character_gets_the_best_pieces_up_to_the_limit() {
    // Arrange
    let table = table();

    for level in [48, 50, 60, 80, 100] {
        for wearer in everybody(level) {
            // Act
            let pieces = drops(&table, wearer.up_to(LIMIT), 100);

            // Assert
            for piece in pieces {
                let expected = BELOW_THE_LIMIT[usize::from(piece.place)];
                assert_eq!(piece.level, expected, "{} for {level}", piece.name);
            }
        }
    }
}

#[test]
fn up_to_level_48_the_limit_changes_nothing() {
    // Arrange
    let table = table();

    for level in [10, 25, 39, 40, 44, 48] {
        for wearer in everybody(level) {
            // Act
            let free = drops(&table, wearer, 60);
            let limited = drops(&table, wearer.up_to(LIMIT), 60);

            // Assert
            let names = |pieces: &[Piece]| -> Vec<String> {
                pieces.iter().map(|piece| piece.name.clone()).collect()
            };
            assert_eq!(names(&free), names(&limited), "level {level}");
        }
    }
}

#[test]
fn the_limit_keeps_the_places_that_drop() {
    // Arrange
    let table = table();
    let places =
        |pieces: Vec<Piece>| -> Vec<u8> { pieces.iter().map(|piece| piece.place).collect() };

    for wearer in everybody(90) {
        // Act
        let free = places(drops(&table, wearer, 200));
        let limited = places(drops(&table, wearer.up_to(LIMIT), 200));

        // Assert
        assert_eq!(free, limited);
    }
}

#[test]
fn the_map_decides_about_the_limit() {
    // Arrange
    let table = table();
    let hunter = Wearer::from(&player(90, Profession::Taoist, Gender::Female));
    let highest = |map: &str| {
        let pieces = drops(&table, hunter.hunting_on(map), 200);
        pieces.iter().map(|piece| piece.level).max().unwrap()
    };

    // Act
    let limited = ["天目山", "泰山", "武陵源"].map(highest);
    let free = ["桐柏山", "万邪岭", "江陵府", "小比武场@tower:3"].map(highest);

    // Assert
    assert_eq!(limited, [48; 3]);
    assert!(free.iter().all(|level| *level > 80), "{free:?}");
}

#[test]
fn an_original_piece_above_the_limit_becomes_one_of_the_same_kind_below() {
    // Arrange
    let (table, items) = (table(), test_items());
    let mut replaced = 0;

    for before in every_piece().filter(|item| item.requirements.level > 48) {
        // Act
        let after = table.instead_of(items, LIMIT, &before.name);

        // Assert
        let after = items.definition(after).expect("a real item");
        let kind = before.kind.source_id;
        let place = PLACE_KINDS.iter().position(|own| *own == kind).unwrap();
        assert_eq!(after.kind.source_id, kind, "{}", before.name);
        assert_eq!(after.requirements.level, i32::from(BELOW_THE_LIMIT[place]));
        let fits = |after: i32, before: i32| after == 0 || after == before;
        let (after, before) = (&after.requirements, &before.requirements);
        assert!(fits(after.profession, before.profession));
        assert!(fits(after.gender, before.gender));
        replaced += 1;
    }
    assert!(replaced > 100, "{replaced}");
}

#[test]
fn everything_else_an_original_monster_drops_stays() {
    // Arrange
    let (table, items) = (table(), test_items());
    let low = every_piece().filter(|item| item.requirements.level <= 48);
    let low = low.map(|item| item.name.as_str());

    for name in low.chain(["妖骨", "天兽令", "没有这个东西"]) {
        // Act
        let after = table.instead_of(items, LIMIT, name);

        // Assert
        assert_eq!(after, name);
    }
}

#[test]
fn without_a_limit_an_original_piece_stays() {
    // Arrange
    let (table, items) = (table(), test_items());
    let high = every_piece().filter(|item| item.requirements.level > 48);

    for item in high {
        // Act
        let after = table.instead_of(items, None, &item.name);

        // Assert
        assert_eq!(after, item.name);
    }
}

fn monster_data(file: &str) -> serde_json::Value {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data/monsters");
    let text = std::fs::read_to_string(dir.join(file)).expect("the monsters");
    serde_json::from_str(&text).expect("a table of monsters")
}

#[test]
fn every_original_drop_above_the_limit_finds_its_replacement() {
    // Arrange
    let policy = &v3_config::current().map_policy;
    let tables = tables_of_monsters_on(|map| policy.highest_drop_level(map).is_some());
    let drops = monster_data("source_drops.json");
    let (table, items) = (table(), test_items());
    let rows = drops["drop_sections"].as_array().unwrap().iter();
    let rows = rows
        .filter(|section| tables.contains(section["name"].as_str().unwrap()))
        .flat_map(|section| section["rows"].as_array().unwrap())
        .filter_map(|row| items.definition(row["item_name"].as_str().unwrap()));
    let high: Vec<_> = rows
        .filter(|item| PLACE_KINDS.contains(&item.kind.source_id))
        .filter(|item| item.requirements.level > 48)
        .collect();
    assert!(high.len() > 30, "{}", high.len());

    for item in high {
        // Act
        let after = table.instead_of(items, LIMIT, &item.name);

        // Assert
        let after = items.definition(after).unwrap();
        assert!(after.requirements.level <= 48, "{}", item.name);
    }
}

/// The drop tables of the monsters that live on the maps `wanted` names.
fn tables_of_monsters_on(wanted: impl Fn(&str) -> bool) -> HashSet<String> {
    let placed = monster_data("by_map.json");
    let populations = monster_data("populations.json");
    let placed = placed.as_object().unwrap().values();
    let placed = placed.flat_map(|spawns| spawns.as_array().unwrap());
    let living: HashSet<&str> = placed
        .chain(populations["rows"].as_array().unwrap())
        .filter(|spawn| wanted(spawn["map_name"].as_str().unwrap()))
        .map(|spawn| spawn["template_id"].as_str().unwrap())
        .collect();
    let templates = monster_data("templates.json");
    let templates = templates.as_array().unwrap().iter();
    templates
        .filter(|template| living.contains(template["template_id"].as_str().unwrap()))
        .filter_map(|template| template["drop_table"].as_str().map(str::to_string))
        .collect()
}

#[test]
fn a_limit_without_equipment_for_every_place_is_refused() {
    // Arrange
    let table = table();

    // Act
    let levels = [1, 48, 100].map(|highest| table.has_all_up_to(highest));

    // Assert
    assert_eq!(levels, [false, true, true]);
}
