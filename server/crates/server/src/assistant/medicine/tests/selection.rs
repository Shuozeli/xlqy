use super::super::*;
use xlqy3_shared::models::{Inventory, ItemContainer, ItemSlot};

fn fixture() -> (Config, Observation, Inventory) {
    let rule = Rule {
        enabled: true,
        interval_seconds: 2,
        item_name: "测试药".into(),
        ..Rule::default()
    };
    let config = Config {
        enabled: true,
        life: rule.clone(),
        thew: rule.clone(),
        mana: rule.clone(),
        pet_life: rule,
    };
    let vitals = Vitals {
        current: 100,
        maximum: 100,
    };
    let actor = Observation {
        life: vitals,
        thew: vitals,
        mana: vitals,
        pet_life: vitals,
        ..Observation::default()
    };
    let mut inventory = Inventory::default();
    inventory.bag[0] = Some(ItemSlot {
        name: "测试药".into(),
        quantity: 2,
        source_instance_id: 123,
        ..ItemSlot::default()
    });
    (config, actor, inventory)
}

fn vitals(actor: &mut Observation, resource: Resource) -> &mut Vitals {
    match resource {
        Resource::Life => &mut actor.life,
        Resource::Thew => &mut actor.thew,
        Resource::Mana => &mut actor.mana,
        Resource::PetLife => &mut actor.pet_life,
    }
}

const RESOURCES: [Resource; 4] = [
    Resource::Life,
    Resource::Thew,
    Resource::Mana,
    Resource::PetLife,
];

#[test]
fn each_resource_uses_strict_integer_percentage_not_less_or_equal_or_float() {
    for resource in RESOURCES {
        for current in [49, 50, 51] {
            // Arrange: 101*50/100 truncates to 50, not 50.5.
            let (config, mut actor, inventory) = fixture();
            *vitals(&mut actor, resource) = Vitals {
                current,
                maximum: 101,
            };
            // Act
            let decision = select(&config, 2, &actor, &inventory);
            // Assert
            if current < 50 {
                assert!(matches!(decision, Decision::Use(r, _) if r == resource));
            } else {
                assert_eq!(decision, Decision::Healthy, "{resource:?} at {current}");
            }
        }
    }
}

#[test]
fn zero_life_and_pet_life_are_not_healed_but_zero_thew_and_mana_are() {
    for resource in RESOURCES {
        // Arrange
        let (config, mut actor, inventory) = fixture();
        vitals(&mut actor, resource).current = 0;
        // Act
        let decision = select(&config, 2, &actor, &inventory);
        // Assert
        assert_eq!(
            matches!(decision, Decision::Use(..)),
            matches!(resource, Resource::Thew | Resource::Mana)
        );
    }
}

#[test]
fn interval_blocks_later_rows_even_when_first_resource_is_healthy() {
    // Arrange
    let (mut config, mut actor, inventory) = fixture();
    config.life.interval_seconds = 3;
    actor.mana.current = 1;
    // Act: mana is due at 2 but life is not.
    let decision = select(&config, 2, &actor, &inventory);
    // Assert
    assert_eq!(decision, Decision::WaitingForInterval(Resource::Life));
}

#[test]
fn all_enabled_rows_have_their_own_early_return_interval() {
    for resource in RESOURCES {
        // Arrange
        let (mut config, mut actor, inventory) = fixture();
        config.life.enabled = resource == Resource::Life;
        config.thew.enabled = resource == Resource::Thew;
        config.mana.enabled = resource == Resource::Mana;
        config.pet_life.enabled = resource == Resource::PetLife;
        vitals(&mut actor, resource).current = 1;
        // Act
        let decision = select(&config, 1, &actor, &inventory);
        // Assert
        assert_eq!(decision, Decision::WaitingForInterval(resource));
    }
}

#[test]
fn missing_first_medicine_does_not_fall_through_to_available_second_medicine() {
    // Arrange
    let (mut config, mut actor, inventory) = fixture();
    config.life.item_name = "没有的药".into();
    actor.life.current = 1;
    actor.mana.current = 1;
    // Act
    let decision = select(&config, 2, &actor, &inventory);
    // Assert
    assert_eq!(decision, Decision::MissingItem(Resource::Life));
}

#[test]
fn priority_is_life_thew_mana_pet_and_disabled_rows_do_not_block() {
    for (index, resource) in RESOURCES.into_iter().enumerate() {
        // Arrange
        let (mut config, mut actor, inventory) = fixture();
        for value in RESOURCES {
            vitals(&mut actor, value).current = 1;
        }
        for rule in [
            &mut config.life,
            &mut config.thew,
            &mut config.mana,
            &mut config.pet_life,
        ]
        .into_iter()
        .take(index)
        {
            rule.enabled = false;
            rule.interval_seconds = 3;
        }
        // Act
        let decision = select(&config, 2, &actor, &inventory);
        // Assert
        assert!(matches!(decision, Decision::Use(r, _) if r == resource));
    }
}

#[test]
fn zero_and_negative_intervals_bypass_modulo() {
    for interval in [0, -1] {
        // Arrange
        let (mut config, mut actor, inventory) = fixture();
        config.life.interval_seconds = interval;
        actor.life.current = 1;
        // Act
        let decision = select(&config, 1, &actor, &inventory);
        // Assert
        assert!(matches!(decision, Decision::Use(..)));
    }
}

#[test]
fn bag_precedes_quick_and_retains_authoritative_item_identity() {
    // Arrange
    let (config, mut actor, mut inventory) = fixture();
    actor.life.current = 1;
    inventory.quick[0] = inventory.bag[0].clone();
    inventory.quick[0].as_mut().unwrap().source_instance_id = 456;
    // Act
    let decision = select(&config, 2, &actor, &inventory);
    // Assert
    assert_eq!(
        decision,
        Decision::Use(
            Resource::Life,
            ItemUse {
                container: ItemContainer::Bag,
                slot: 0,
                item_name: "测试药".into(),
                source_instance_id: 123,
            }
        )
    );
    assert_eq!(inventory.bag[0].as_ref().unwrap().quantity, 2);
    assert_eq!(actor.life.current, 1); // Selection itself cannot fake healing.
}

#[test]
fn quick_is_used_only_when_no_nonempty_exact_name_stack_exists_in_bag() {
    for missing in [false, true] {
        // Arrange
        let (config, mut actor, mut inventory) = fixture();
        actor.life.current = 1;
        inventory.quick[3] = inventory.bag[0].clone();
        if missing {
            inventory.bag[0] = None;
        } else {
            inventory.bag[0].as_mut().unwrap().quantity = 0;
        }
        // Act
        let decision = select(&config, 2, &actor, &inventory);
        // Assert
        assert!(matches!(
            decision,
            Decision::Use(
                _,
                ItemUse {
                    container: ItemContainer::Quick,
                    slot: 3,
                    ..
                }
            )
        ));
    }
}

#[test]
fn names_are_exact_not_trimmed_fuzzy_or_catalogue_ids() {
    for name in ["", " 测试药", "测试药 ", "测试", "item/测试药"] {
        // Arrange
        let (mut config, mut actor, inventory) = fixture();
        config.life.item_name = name.into();
        actor.life.current = 1;
        // Act
        let decision = select(&config, 2, &actor, &inventory);
        // Assert
        assert_eq!(decision, Decision::MissingItem(Resource::Life));
    }
}

#[test]
fn disabled_master_and_dead_actor_never_request_item_use() {
    for dead in [false, true] {
        // Arrange
        let (mut config, mut actor, inventory) = fixture();
        config.enabled = dead;
        actor.dead = dead;
        actor.life.current = 1;
        // Act
        let decision = select(&config, 2, &actor, &inventory);
        // Assert
        assert_eq!(
            decision,
            if dead {
                Decision::Dead
            } else {
                Decision::Disabled
            }
        );
    }
}

#[test]
fn unusable_first_stack_is_not_silently_replaced_by_a_valid_quick_stack() {
    // Arrange: expiry belongs to ordinary use validation, not GetItem selection.
    let (config, mut actor, mut inventory) = fixture();
    actor.life.current = 1;
    inventory.quick[0] = inventory.bag[0].clone();
    inventory.bag[0].as_mut().unwrap().expires_at_day = 1;
    // Act
    let decision = select(&config, 2, &actor, &inventory);
    // Assert
    assert!(matches!(
        decision,
        Decision::Use(
            _,
            ItemUse {
                container: ItemContainer::Bag,
                ..
            }
        )
    ));
}
