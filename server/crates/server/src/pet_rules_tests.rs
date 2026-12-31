use super::*;
use rand::{rngs::StdRng, SeedableRng};
use xlqy3_shared::models::PlayerState;
use xlqy3_shared::proto::wrapper::xlqy3::proto::S2cWrapper;

use crate::live_file::LiveFile;

fn file(most_stars: u32, most_player_life_pct: u32) -> Vec<u8> {
    format!(
        r#"{{"format":"{FORMAT}","version":{VERSION},"most_stars":{most_stars},"most_player_life_pct":{most_player_life_pct}}}"#
    )
    .into_bytes()
}

fn rules(most_stars: u8) -> PetRules {
    PetRules {
        most_stars,
        ..PetRules::default()
    }
}

fn data() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

/// A world with the shipped items and crafting rules, and somebody whose 神兽
/// with `stars` lies in the enhancement box, with all it takes for many tries.
fn world_and_player(stars: u8) -> (World, PlayerState) {
    let mut world = crate::pet_mount::trials_tests::world();
    let items = crate::items::ItemCatalogue::load(&data()).expect("items");
    let crafting = crate::crafting::CraftingCatalogue::load(&data(), &items).expect("crafting");
    let mut player = PlayerState {
        gold: 1_000_000_000,
        numen: 1_000_000_000,
        ..PlayerState::default()
    };
    let mut pet = items.new_slot("雪刃虎", 1).expect("pet");
    pet.item_class = 4;
    pet.enchant = stars;
    player.inventory.craft[0] = Some(pet);
    for slot in 0..20 {
        player.inventory.bag[slot] = Some(items.new_slot("强化宝石", 100).expect("gems"));
    }
    player.equipment_progress.enhance_pity_points =
        crate::equipment_progression::enhance_pity::THRESHOLD;
    world.data_mut().items = items;
    world.data_mut().crafting = crafting;
    (world, player)
}

/// The stars after one try that cannot fail.
fn stars_after_a_try(world: &World, player: &mut PlayerState) -> u8 {
    world
        .data
        .crafting
        .enhance_source_equipment(
            player,
            &world.data.items,
            20_000,
            &mut StdRng::seed_from_u64(0),
        )
        .expect("enhancement");
    player.inventory.craft[0].as_ref().expect("the pet").enchant
}

#[test]
fn the_shipped_rules_are_the_ones_that_were_decided() {
    // Arrange
    let shipped = LiveFile::<PetRules>::open(&data(), None);

    // Act
    let shipped = *shipped.expect("rules").rules();

    // Assert: as far as equipment, and twenty blows for a full life.
    assert_eq!((shipped.most_stars, shipped.most_player_life_pct), (16, 5));
}

#[test]
fn only_numbers_that_make_sense_are_accepted() {
    // Arrange
    let numbers = [(0, 5), (1, 1), (16, 100), (17, 5), (16, 0), (16, 101)];

    // Act
    let read = numbers.map(|(stars, pct)| PetRules::parse(&file(stars, pct)).is_ok());

    // Assert
    assert_eq!(read, [false, true, true, false, false, false]);
}

#[test]
fn a_divine_pet_gets_its_sixteenth_star_and_no_more() {
    // Arrange
    let (world, mut player) = world_and_player(15);

    // Act: with the points that make the first try a success.
    let stars = [(); 2].map(|()| stars_after_a_try(&world, &mut player));

    // Assert
    assert_eq!(stars, [16, 16]);
}

#[test]
fn a_new_limit_counts_at_once_and_takes_no_star_away() {
    // Arrange
    let (mut world, mut player) = world_and_player(14);

    // Act: lowered under the pet, then lifted again. The world's data is
    // shared while the game runs.
    let shared = world.data.clone();
    rules(11).install(&mut world);
    let refused = stars_after_a_try(&world, &mut player);
    rules(16).install(&mut world);
    let tried = stars_after_a_try(&world, &mut player);

    // Assert
    assert_eq!((refused, tried), (14, 15));
    assert_eq!(shared.crafting.pet_star_limit(), 16);
}

#[test]
fn a_client_hears_of_the_limit_at_login() {
    // Arrange
    let (mut world, player) = world_and_player(14);
    rules(13).install(&mut world);

    // Act
    let frame = crate::snapshot::encode_world_snapshot(&player, &[], None, &world.data, &[]);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<S2cWrapper>(&frame).expect("a frame");
    let snapshot = wrapper.msg_as_s2c_world_snapshot().expect("a snapshot");
    assert_eq!(snapshot.pet_star_cap(), 13);
}

#[test]
fn a_blow_on_a_player_takes_a_twentieth_of_shield_and_life_together() {
    // Arrange: 10,000 life, so 500 at most. What the formula made of a blow
    // of 9,000 with this shield, and of a small one.
    let cases = [
        (0, 9_000, 0),
        (300, 8_700, 0),
        (20_000, 120, 11_000),
        (300, 120, 200),
    ];
    let blow = |(shield, damage, shield_remaining)| {
        let mut hit = HitResult {
            damage,
            is_miss: false,
            is_crit: false,
            element: xlqy3_shared::wu_xing::WuXing::None,
            element_bonus: false,
            shield_remaining,
        };
        PetRules::default().against_player(&mut hit, shield, 10_000);
        (hit.damage, hit.shield_remaining)
    };

    // Act
    let left = cases.map(blow);

    // Assert
    assert_eq!(left, [(500, 0), (200, 0), (1, 19_501), (120, 200)]);
}
