use super::super::*;
use crate::{effects, inventory, items::ItemCatalogue, skills::SkillCatalogue};
use std::{path::Path, sync::OnceLock};
use xlqy3_shared::models::{Inventory, ItemContainer, PlayerState};

fn items() -> &'static ItemCatalogue {
    static ITEMS: OnceLock<ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(|| {
        ItemCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")).unwrap()
    })
}

fn config(name: &str, resource: Resource) -> Config {
    let mut config = Config {
        enabled: true,
        ..Config::default()
    };
    let rule = match resource {
        Resource::Life => &mut config.life,
        Resource::Thew => &mut config.thew,
        Resource::Mana => &mut config.mana,
        Resource::PetLife => &mut config.pet_life,
    };
    rule.enabled = true;
    rule.item_name = name.into();
    config
}

fn hungry() -> Observation {
    let value = Vitals {
        current: 1,
        maximum: 10_000,
    };
    Observation {
        dead: false,
        life: value,
        thew: value,
        mana: value,
        pet_life: value,
    }
}

#[test]
fn equal_stacks_follow_source_linked_list_order_not_visual_slot_order() {
    for container in [ItemContainer::Bag, ItemContainer::Quick] {
        // Arrange: lower slot was inserted later into the source item list.
        let mut inventory = Inventory::default();
        let mut first = items().new_slot("小还丹", 2).unwrap();
        first.source_instance_id = 11;
        let mut later = first.clone();
        later.source_instance_id = 22;
        let (slots, order) = match container {
            ItemContainer::Bag => (&mut inventory.bag, &mut inventory.bag_traversal_order),
            _ => (&mut inventory.quick, &mut inventory.quick_traversal_order),
        };
        slots[3] = Some(first);
        slots[0] = Some(later);
        *order = vec![11, 22];
        // Act
        let decision = select(&config("小还丹", Resource::Life), 2, &hungry(), &inventory);
        // Assert
        assert_eq!(
            decision,
            Decision::Use(
                Resource::Life,
                ItemUse {
                    container,
                    slot: 3,
                    item_name: "小还丹".into(),
                    source_instance_id: 11,
                }
            )
        );
    }
}

#[test]
fn each_resource_selection_uses_real_catalogue_item_consumption_and_timed_recovery() {
    for resource in [
        Resource::Life,
        Resource::Thew,
        Resource::Mana,
        Resource::PetLife,
    ] {
        for container in [ItemContainer::Bag, ItemContainer::Quick] {
            // Arrange: select a real source medicine with a nonzero per-second
            // effect for this resource. No fabricated item definition or heal.
            let definition = items()
                .definitions()
                .filter(|definition| {
                    let kind = if resource == Resource::PetLife {
                        12
                    } else {
                        11
                    };
                    let amount = match resource {
                        Resource::Life | Resource::PetLife => definition.stats.life,
                        Resource::Thew => definition.stats.thew,
                        Resource::Mana => definition.stats.mana,
                    };
                    definition.kind.source_id == kind
                        && definition.requirements.level == 0
                        && definition.requirements.gender == 0
                        && definition.requirements.profession == 0
                        && amount / definition.behavior.duration_seconds.max(1) > 0
                })
                .min_by(|left, right| left.name.cmp(&right.name))
                .expect("source medicine for resource");
            let name = &definition.name;
            // Kind-11 foods restore max(flat, pct × max) for the 100 000
            // maxima below (docs/potion-scaling-design.md); pet food is flat.
            let [life, thew, mana] = items().restore_amounts(definition, [100_000; 3]);
            let amount = match resource {
                Resource::Life => life,
                Resource::PetLife => definition.stats.life,
                Resource::Thew => thew,
                Resource::Mana => mana,
            };
            let rate = amount / definition.behavior.duration_seconds.max(1);
            let mut player = PlayerState::default();
            player.pools.life = 1;
            player.pools.thew = 1;
            player.pools.mana = 1;
            player.derived.life_max = 100_000;
            player.derived.thew_max = 100_000;
            player.derived.mana_max = 100_000;
            let pet_definition = items()
                .definitions()
                .filter(|definition| definition.kind.source_id == 8)
                .min_by(|left, right| left.name.cmp(&right.name))
                .unwrap();
            let mut pet = items().new_slot(&pet_definition.name, 1).unwrap();
            pet.pet_life = 1;
            let pet_max = crate::crafting::source_pet_life_max(
                &pet,
                pet_definition,
                Some(crate::pet_mount::test_rules_shared()),
            );
            player.inventory.equip[9] = Some(pet);
            let slots = if container == ItemContainer::Bag {
                &mut player.inventory.bag
            } else {
                &mut player.inventory.quick
            };
            slots[0] = Some(items().new_slot(name, 2).unwrap());
            player.inventory.normalize_source_item_order();
            let Decision::Use(selected_resource, request) =
                select(&config(name, resource), 2, &hungry(), &player.inventory)
            else {
                panic!("expected real use request")
            };
            assert_eq!(selected_resource, resource);
            // Act: the exact selected slot goes through the ordinary inventory
            // path, followed by the existing authoritative one-second effect.
            let xlqy3_shared::models::C2sMsg::UseItem {
                container: selected_container,
                slot: selected_slot,
            } = request
                .command(&player.inventory)
                .expect("current authoritative selection")
            else {
                panic!("expected ordinary use command")
            };
            let outcome = inventory::use_item(
                &mut player,
                items(),
                selected_container,
                selected_slot,
                20_000,
            )
            .unwrap();
            effects::tick_player_effects_with_item_catalogue(
                &mut player,
                &SkillCatalogue::default(),
                items(),
                1,
            );
            // Assert
            assert!(outcome.script.is_none());
            let slots = if container == ItemContainer::Bag {
                &player.inventory.bag
            } else {
                &player.inventory.quick
            };
            assert_eq!(slots[0].as_ref().unwrap().quantity, 1);
            let actual = match resource {
                Resource::Life => player.pools.life,
                Resource::Thew => player.pools.thew,
                Resource::Mana => player.pools.mana,
                Resource::PetLife => player.inventory.equip[9].as_ref().unwrap().pet_life,
            };
            let maximum = if resource == Resource::PetLife {
                pet_max
            } else {
                100_000
            };
            assert_eq!(
                actual,
                (1 + rate).min(maximum),
                "{resource:?} {container:?} {name}"
            );
        }
    }
}

#[test]
fn expired_selected_stack_is_rejected_without_consuming_the_valid_quick_stack() {
    // Arrange
    let mut player = PlayerState::default();
    let mut expired = items().new_slot("小还丹", 2).unwrap();
    expired.expires_at_day = 19_999;
    player.inventory.bag[0] = Some(expired);
    player.inventory.quick[0] = Some(items().new_slot("小还丹", 2).unwrap());
    let Decision::Use(Resource::Life, request) = select(
        &config("小还丹", Resource::Life),
        2,
        &hungry(),
        &player.inventory,
    ) else {
        panic!("expected source selection")
    };
    // Act
    let result = inventory::use_item(
        &mut player,
        items(),
        request.container,
        request.slot,
        20_000,
    );
    // Assert
    assert!(matches!(result, Err(inventory::InventoryError("expired"))));
    assert_eq!(player.inventory.bag[0].as_ref().unwrap().quantity, 2);
    assert_eq!(player.inventory.quick[0].as_ref().unwrap().quantity, 2);
    assert_eq!(player.effects.food_total, [0; 3]);
}

#[test]
fn observation_uses_effective_maxima_and_equipped_pet_not_a_cached_entity() {
    // Arrange
    let mut player = PlayerState::default();
    player.pools.life = 60;
    player.derived.life_max = 100;
    let source_skills =
        SkillCatalogue::load_required(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
            .unwrap();
    // Controlled adapter fixture, NOT a claim about a source skill's numbers.
    // The shipped catalogue has no Enhance/level-1 positive life-bonus row.
    // Keep item consumption tests above entirely source-catalogue-backed.
    let mut buff = source_skills
        .by_id
        .values()
        .min_by(|left, right| left.id.cmp(&right.id))
        .expect("source skill catalogue")
        .clone();
    buff.id = "test/medicine-life-buff".into();
    buff.name = "测试生命增益".into();
    buff.profession = "释家".into();
    buff.func = "1".into();
    buff.max_level = 1;
    buff.levels = vec![crate::skills::SkillLevel {
        stat_bonus: crate::skills::SkillStatBonus {
            bonus_life: 73,
            ..Default::default()
        },
        ..Default::default()
    }];
    let mut skills = SkillCatalogue::default();
    player.skills.push(xlqy3_shared::models::SkillEntry {
        skill_id: buff.id.clone(),
        name: buff.name.clone(),
        level: 1,
        exp: 0,
        cooldown_ticks: 0,
    });
    player.effects.active_skills.insert(buff.id.clone(), 10);
    skills.by_id.insert(buff.id.clone(), buff);
    let pet_definition = items()
        .definitions()
        .filter(|definition| definition.kind.source_id == 8)
        .min_by(|left, right| left.name.cmp(&right.name))
        .unwrap();
    let mut pet = items().new_slot(&pet_definition.name, 1).unwrap();
    pet.pet_life = 1;
    let pet_max = crate::crafting::source_pet_life_max(
        &pet,
        pet_definition,
        Some(crate::pet_mount::test_rules_shared()),
    );
    player.inventory.equip[9] = Some(pet);
    // Act
    let observation = observe(&player, items(), &skills);
    // Assert
    assert_eq!(
        observation.life,
        Vitals {
            current: 60,
            maximum: 173
        }
    );
    assert_eq!(
        observation.pet_life,
        Vitals {
            current: 1,
            maximum: pet_max
        }
    );
}

#[test]
fn missing_or_non_pet_equipment_produces_no_live_pet_observation() {
    for name in [None, Some("小还丹")] {
        // Arrange
        let mut player = PlayerState::default();
        player.inventory.equip[9] = name.map(|name| items().new_slot(name, 1).unwrap());
        // Act
        let observation = observe(&player, items(), &SkillCatalogue::default());
        // Assert
        assert_eq!(observation.pet_life, Vitals::default());
    }
}
