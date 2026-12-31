use super::super::rules_tests::rules;
use super::*;

fn item(i: i64, kind: i64, name: &str) -> ItemInstance {
    ItemInstance {
        i,
        name: name.into(),
        equippable: true,
        equip_slot: kind,
        qty: 1,
        ..Default::default()
    }
}

#[test]
fn a_key_names_the_same_place_again() {
    for target in [
        WorkshopTarget::Equip(9),
        WorkshopTarget::Bag(31),
        WorkshopTarget::V3Equip(77),
    ] {
        assert_eq!(WorkshopTarget::from_key(&target.key()), Some(target));
    }
    assert_eq!(WorkshopTarget::from_key("bag:x"), None);
}

#[test]
fn a_piece_in_the_new_bag_has_no_workshop_command() {
    assert_eq!(WorkshopTarget::V3Equip(1).command("enhance"), None);
    assert_eq!(
        WorkshopTarget::Bag(3).command("enhance").as_deref(),
        Some("workshop:enhance:bag:3")
    );
}

#[test]
fn a_layer_costs_twice_the_one_before() {
    assert_eq!([0, 1, 2, 3].map(|layers| inlay_cost(3, layers)), [3, 6, 12, 24]);
}

/// A mount in the bag was listed as gear: its kind is 7, its place on the body 8.
#[test]
fn mounts_and_pets_are_told_apart_in_the_bag_too() {
    // Arrange
    let world = WorldSnapshot {
        equip: vec![item(8, 7, "耀仙"), item(9, 8, "雪刃虎"), item(7, 6, "玄铁剑")],
        bag: vec![item(0, 7, "御天"), item(1, 8, "金猪"), item(2, 5, "踏云靴")],
        ..Default::default()
    };

    // Act
    let kinds: Vec<_> = workshop_rows(Some(&world), None)
        .into_iter()
        .map(|row| (row.name, row.kind))
        .collect();

    // Assert
    let expected = [
        ("耀仙", WorkshopKind::Mount),
        ("雪刃虎", WorkshopKind::Pet),
        ("玄铁剑", WorkshopKind::Gear),
        ("御天", WorkshopKind::Mount),
        ("金猪", WorkshopKind::Pet),
        ("踏云靴", WorkshopKind::Gear),
    ];
    assert_eq!(kinds, expected.map(|(name, kind)| (name.to_owned(), kind)));
}

#[test]
fn a_worn_piece_is_enchanted_by_its_place() {
    // Act
    let action = enchant_request(WorkshopTarget::Equip(7), "gale");

    // Assert
    assert_eq!(
        action,
        V3ActionRequest::TempEnchantOrdinary("gale@equip:7".into())
    );
}

#[test]
fn pets_and_mounts_cost_what_the_server_says() {
    // Arrange
    let rules = rules("items/pet_mount_progression.json");
    let column = |table: &str, name: &str| -> Vec<u64> {
        let levels = rules[table]["levels"].as_array().expect("a list");
        levels.iter().map(|level| level[name].as_u64().expect("a number")).collect()
    };

    // Act
    let aptitude = APTITUDE_COSTS.map(u64::from);
    let gains = APTITUDE_PCTS.map(u64::from);
    let mount = MOUNT_TIER_COSTS.map(u64::from);

    // Assert
    assert_eq!(aptitude.to_vec(), column("pet_aptitude", "count"));
    assert_eq!(gains[1..].to_vec(), column("pet_aptitude", "bonus_pct"));
    assert_eq!(mount.to_vec(), column("mount_tier", "count"));
}

/// 7 of the 19 were missing, so nobody could set them in the workshop.
#[test]
fn every_gem_of_the_rules_can_be_set() {
    // Arrange
    let rules = rules("items/equipment_inlay.json");

    // Act
    let shown: Vec<_> = inlay_gems()
        .map(|gem| (gem.stat, gem.name.to_owned(), u64::from(gem.first_cost), gem.effect))
        .collect();

    // Assert: the list of the rules is in the order of the attributes.
    let stats = rules["stats"].as_array().expect("a list");
    let expected: Vec<_> = (0..)
        .zip(stats)
        .map(|(stat, gem)| {
            let number = |key: &str| gem[key].as_u64().expect("a number");
            let label = InlayStat::ALL[stat].label();
            let effect = format!("{label} +{}", number("value_per_stack"));
            let name = gem["gem"].as_str().expect("a name").to_owned();
            (stat, name, number("base_cost"), effect)
        })
        .collect();
    assert_eq!(shown, expected);
}
