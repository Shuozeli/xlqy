use super::*;
use crate::dungeon::TowerCatalogue;
use std::path::PathBuf;

fn repo_tower() -> TowerCatalogue {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/dungeons/tower.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn looks(phys_atk: i32, magic_atk: i32, fire_atk: i32) -> NpcTemplate {
    NpcTemplate { life_max: 860_000, phys_atk, magic_atk, fire_atk, phys_def: 100, exp_reward: 500, ..NpcTemplate::default() }
}

#[test]
fn every_floor_is_harder_than_the_one_below_and_none_by_a_jump() {
    // Arrange
    let tower = repo_tower();

    // Act
    let floors: Vec<_> = (1..=tower.top_floor()).map(|floor| tower.strength.at(floor)).collect();

    // Assert
    for pair in floors.windows(2) {
        assert!(pair[1].life > pair[0].life && pair[1].attack > pair[0].attack, "{pair:?}");
        assert!(pair[1].life < pair[0].life * 3 / 2, "{pair:?}");
    }
}

#[test]
fn a_monster_lends_its_looks_and_not_its_life() {
    // Arrange
    let tower = repo_tower();

    // Act
    let monster = tower.strength.monster(&looks(9_000, 4_500, 900), 1);

    // Assert
    let floor = tower.strength.at(1);
    assert_eq!((monster.life_max, monster.level), (floor.life, floor.level));
    assert_eq!((monster.phys_atk, monster.magic_atk), (floor.attack, floor.attack / 2));
    assert_eq!(monster.exp_reward, 0);
}

#[test]
fn all_monsters_have_the_same_element_attack_whatever_their_own_is() {
    // Arrange
    let strength = repo_tower().strength;
    let whole = i64::from(strength.at(20).attack) * i64::from(strength.element_attack_pct) / 100;
    let mut mixed = looks(1_000, 1_000, 300);
    mixed.ice_atk = 100;

    // Act
    let [fiery, mixed, plain] = [looks(1_000, 1_000, 9), mixed, looks(1_000, 1_000, 0)]
        .map(|looks| strength.monster(&looks, 20))
        .map(|monster| (monster.fire_atk, monster.ice_atk));

    // Assert
    let whole = whole as i32;
    assert_eq!((fiery, plain), ((whole, 0), (0, 0)));
    assert_eq!(mixed, (whole * 3 / 4, whole / 4));
}

#[test]
fn a_gatekeeper_and_a_party_make_the_boss_live_longer() {
    // Arrange
    let strength = repo_tower().strength;
    let life = |gatekeeper, bonus| strength.boss(&looks(1, 0, 0), 10, gatekeeper, bonus).life_max;

    // Act
    let (alone, gate, five) = (life(false, 0), life(true, 0), life(false, 200));

    // Assert
    assert_eq!(gate, alone * strength.gatekeeper_life_pct as i32 / 100);
    assert_eq!(five, alone * 3);
}

#[test]
fn a_declaration_that_falls_or_stops_early_is_refused() {
    // Arrange
    let tower = repo_tower();
    let mut falling = tower.strength.clone();
    falling.floors[1].life = 1;
    let mut short = tower.strength.clone();
    short.floors.pop();

    // Act
    let answers = [&tower.strength, &falling, &short].map(|strength| strength.validate(tower.top_floor()).is_ok());

    // Assert
    assert_eq!(answers, [true, false, false]);
}
