use super::*;
use crate::item_catalogue::{ItemDef, ItemReq};

const TARGET: WorkshopTarget = WorkshopTarget::Equip(6);

fn world(star: i64, gems: i64) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.gold = 10_000_000;
    world.char.numen = 1_000_000;
    world.item_defs = vec![ItemDef {
        name: "玄铁剑".into(),
        req: ItemReq {
            level: 60,
            ..Default::default()
        },
        ..Default::default()
    }]
    .into();
    world.equip = vec![ItemInstance {
        i: 6,
        name: "玄铁剑".into(),
        item_class: 4,
        enchant: star,
        qty: 1,
        ..Default::default()
    }];
    world.bag = vec![ItemInstance {
        i: 0,
        name: "强化宝石".into(),
        qty: gems,
        ..Default::default()
    }];
    world
}

fn begun(world: &WorldSnapshot, run: bool) -> Forge {
    let mut forge = Forge::default();
    forge.start(TARGET, &world.equip[0], run, 10.0);
    forge
}

#[test]
fn the_order_goes_out_once_when_the_bar_is_full() {
    // Arrange
    let world = world(3, 99);
    let mut forge = begun(&world, false);

    // Act
    let orders = [10.5, 10.76, 10.8].map(|now| forge.tick(Some(&world), now));

    // Assert
    assert_eq!(
        orders,
        [None, Some("workshop:enhance:equip:6:3:玄铁剑".to_owned()), None]
    );
}

#[test]
fn a_run_goes_on_until_its_goal() {
    // Arrange
    let mut world = world(5, 99);
    let mut forge = begun(&world, true);
    forge.goal = 7;
    let mut orders = 0;
    let mut now = 10.0;

    // Act: every order gains a star.
    while forge.running && now < 60.0 {
        now += 0.1;
        if forge.tick(Some(&world), now).is_some() {
            orders += 1;
            world.equip[0].enchant += 1;
        }
    }

    // Assert
    assert_eq!(orders, 2);
    assert!(forge.notice.is_some_and(|(done, _)| done));
}

#[test]
fn a_run_ends_when_the_gems_are_gone() {
    // Arrange
    let mut world = world(5, 6);
    let mut forge = begun(&world, true);

    // Act
    forge.tick(Some(&world), 10.5);
    world.bag.clear();
    forge.tick(Some(&world), 11.0);

    // Assert
    assert!(!forge.running);
    let (done, why) = forge.notice.expect("a reason");
    assert!(!done);
    assert!(why.contains("强化宝石不足"), "{why}");
}

#[test]
fn a_piece_in_the_new_bag_is_not_begun() {
    // Arrange
    let world = world(0, 9);
    let mut forge = Forge::default();

    // Act
    forge.start(WorkshopTarget::V3Equip(5), &world.equip[0], true, 1.0);

    // Assert
    assert!(forge.cast.is_none() && !forge.running);
}

#[test]
fn a_run_waits_for_a_slow_answer_instead_of_ordering_again() {
    // Arrange
    let world = world(6, 99);
    let mut forge = begun(&world, true);
    forge.tick(Some(&world), 10.5);

    // Act: two seconds without an answer.
    let orders = [11.0, 11.5, 12.0, 12.5].map(|now| forge.tick(Some(&world), now));

    // Assert
    assert_eq!(orders, [None, None, None, None]);
    assert!(forge.running);
}

#[test]
fn a_failure_that_costs_no_star_is_seen_by_the_gems() {
    // Arrange
    let mut world = world(6, 99);
    let mut forge = begun(&world, true);
    forge.tick(Some(&world), 10.5);

    // Act
    world.bag[0].qty -= 2;
    forge.tick(Some(&world), 10.6);
    let next = forge.tick(Some(&world), 11.1);

    // Assert
    assert!(next.is_some());
}

#[test]
fn a_run_ends_when_the_server_makes_no_try() {
    // Arrange
    let world = world(6, 99);
    let mut forge = begun(&world, true);
    forge.tick(Some(&world), 10.5);

    // Act
    let order = forge.tick(Some(&world), 16.0);

    // Assert
    assert!(order.is_none() && !forge.running && forge.cast.is_none());
    assert!(forge.notice.is_some_and(|(done, _)| !done));
}

#[test]
fn a_run_does_not_go_on_with_another_piece_in_its_place() {
    // Arrange
    let mut world = world(5, 99);
    world.equip[0].pet_name = "小白".into();
    let mut forge = begun(&world, true);

    // Act: the same kind of pet, but another one.
    world.equip[0].pet_name = "小黑".into();
    let order = forge.tick(Some(&world), 10.5);

    // Assert
    assert!(order.is_none() && !forge.running);
    assert!(forge.notice.is_some_and(|(done, _)| !done));
}

#[test]
fn a_pet_that_gains_a_level_is_still_the_same_pet() {
    // Arrange
    let mut world = world(5, 99);
    world.equip[0].pet_level = 80;
    let mut forge = begun(&world, true);

    // Act
    world.equip[0].pet_level = 81;
    let order = forge.tick(Some(&world), 10.5);

    // Assert
    assert!(order.is_some());
}
