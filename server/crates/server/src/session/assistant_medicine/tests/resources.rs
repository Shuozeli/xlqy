use super::fixture::{items, Fixture};
use xlqy3_shared::models::*;

#[tokio::test]
async fn all_four_resources_use_real_food_from_bag_and_quick_then_recover_the_correct_pool() {
    for resource in 0..4 {
        for quick in [false, true] {
            // Arrange
            let mut fixture = Fixture::new().await;
            let kind = if resource == 3 { 12 } else { 11 };
            let amount = |item: &crate::items::ItemDefinition| match resource {
                0 | 3 => item.stats.life,
                1 => item.stats.thew,
                _ => item.stats.mana,
            };
            let definition = items()
                .definitions()
                .filter(|item| {
                    item.kind.source_id == kind
                        && item.requirements.level == 0
                        && item.requirements.gender == 0
                        && item.requirements.profession == 0
                        && amount(item) / item.behavior.duration_seconds.max(1) > 0
                })
                .min_by(|a, b| a.name.cmp(&b.name))
                .unwrap();
            let rate = amount(definition) / definition.behavior.duration_seconds.max(1);
            let config = &mut fixture.player.assistant_profile.config.medicine;
            config.life.enabled = false;
            let rule = match resource {
                0 => &mut config.life,
                1 => &mut config.thew,
                2 => &mut config.mana,
                _ => &mut config.pet_life,
            };
            rule.enabled = true;
            rule.item_name = definition.name.clone();
            fixture.player.inventory.bag[0] = None;
            let slot = items().new_slot(&definition.name, 2).unwrap();
            if quick {
                fixture.player.inventory.quick[1] = Some(slot);
            } else {
                fixture.player.inventory.bag[3] = Some(slot);
            }
            let pet_definition = items()
                .definitions()
                .filter(|item| item.kind.source_id == 8)
                .min_by(|a, b| a.name.cmp(&b.name))
                .unwrap();
            let mut pet = items().new_slot(&pet_definition.name, 1).unwrap();
            pet.pet_life = 1;
            let pet_max = crate::crafting::source_pet_life_max(
                &pet,
                pet_definition,
                Some(crate::pet_mount::test_rules_shared()),
            );
            fixture.player.inventory.equip[9] = Some(pet);
            fixture.player.inventory.normalize_source_item_order();
            fixture.step(0).await;
            fixture.step(1_000).await;
            // Act: real selected-session path, not a direct call to inventory.
            let messages = fixture.step(1_000).await;
            // Assert
            let slot = if quick {
                &fixture.player.inventory.quick[1]
            } else {
                &fixture.player.inventory.bag[3]
            };
            assert_eq!(
                slot.as_ref().unwrap().quantity,
                1,
                "resource={resource},quick={quick}"
            );
            assert!(messages.iter().any(|message| matches!(message, S2cMsg::ActionResult {
                kind: ActionKind::ItemUse, result: ActionResultKind::Accepted, item_name, quantity: 1, ..
            } if item_name == &definition.name)));
            crate::effects::tick_player_effects_with_item_catalogue(
                &mut fixture.player,
                &crate::skills::SkillCatalogue::default(),
                items(),
                1,
            );
            let actual = match resource {
                0 => fixture.player.pools.life,
                1 => fixture.player.pools.thew,
                2 => fixture.player.pools.mana,
                _ => fixture.player.inventory.equip[9].as_ref().unwrap().pet_life,
            };
            let maximum = if resource == 3 { pet_max } else { 10_000 };
            assert_eq!(actual, (1 + rate).min(maximum));
        }
    }
}

#[tokio::test]
async fn live_threshold_is_strictly_below_not_equal_or_above() {
    for life in [4_999, 5_000, 5_001] {
        // Arrange
        let mut fixture = Fixture::new().await;
        fixture.player.pools.life = life;
        fixture.step(0).await;
        fixture.step(1_000).await;
        // Act
        fixture.step(1_000).await;
        // Assert
        assert_eq!(
            fixture.player.inventory.bag[0].as_ref().unwrap().quantity,
            if life < 5_000 { 1 } else { 2 }
        );
    }
}
