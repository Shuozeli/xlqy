//! What a kill gives depends on the monster's class and on the pet.

use super::*;
use rand::rngs::SmallRng;
use rand::SeedableRng;
use xlqy3_shared::models::ItemSlot;

/// A Tuesday, without weekend bonuses.
const NOW: u64 = 1_780_365_600_000;
const KILLS: usize = 400;

fn hunter(pet: Option<(&str, i32)>) -> PlayerState {
    let mut player = PlayerState {
        name: "猎手".into(),
        level: 80,
        ..PlayerState::default()
    };
    player.inventory.equip[crate::pet_mount::PET_SLOT] = pet.map(|(name, life)| ItemSlot {
        name: name.into(),
        kind: crate::pet_mount::PET_KIND,
        quantity: 1,
        pet_life: life,
        ..ItemSlot::default()
    });
    player
}

/// Pieces of equipment from the same number of kills.
fn pieces(map: &str, npc_class: u8, pet: Option<(&str, i32)>) -> usize {
    bag_after_hunting(map, npc_class, pet).equip_bag.len()
}

fn bag_after_hunting(map: &str, npc_class: u8, pet: Option<(&str, i32)>) -> V3InfiniteBag {
    let mut service = V3RuntimeService::without_storage();
    let mut rng = SmallRng::seed_from_u64(11);
    let mut player = hunter(pet);
    let filter = &mut service.ensure_player_record(&player).filter_rule;
    filter.auto_recycle_enabled = false;
    for _ in 0..KILLS {
        service.on_live_monster_kill_notice(&mut player, map, "怪", npc_class, NOW, &mut rng);
    }
    V3InfiniteBag::clone(&service.players[&player.name].bag)
}

#[test]
fn elites_drop_more_than_ordinary_monsters_in_central_china() {
    // Act: the settings say 28, 55 and 85 of a hundred.
    let [ordinary, blue, red] = [0, 1, 2].map(|class| pieces("桐柏山", class, None));

    // Assert
    assert!(blue * 10 > ordinary * 13, "{blue} against {ordinary}");
    assert!(red * 10 > blue * 11, "{red} against {blue}");
}

#[test]
fn elites_elsewhere_drop_like_every_monster() {
    // Act
    let [ordinary, red] = [0, 2].map(|class| pieces("仙霞岭", class, None));

    // Assert
    assert_eq!(ordinary, red);
}

#[test]
fn a_boss_drops_like_a_red_elite() {
    // Act
    let [red, boss] = [2, 4].map(|class| pieces("桐柏山", class, None));

    // Assert
    assert_eq!(red, boss);
}

#[test]
fn a_living_pet_with_a_drop_bonus_helps() {
    // Act
    let without = pieces("桐柏山", 0, None);
    let dead = pieces("桐柏山", 0, Some(("金猪", 0)));
    let alive = pieces("桐柏山", 0, Some(("金猪", 100)));

    // Assert
    assert_eq!(without, dead);
    assert!(alive > without, "{alive} against {without}");
}

#[test]
fn monsters_in_east_china_leave_every_enchantment_material() {
    // Arrange
    let config = v3_config::current();
    let materials: Vec<&str> = config
        .equipment_rules
        .temporary_enchant
        .directions
        .iter()
        .map(|direction| direction.mob_material.as_str())
        .collect();

    // Act
    let [east, central] = ["仙霞岭", "桐柏山"].map(|map| {
        let bag = bag_after_hunting(map, 0, None);
        materials
            .iter()
            .map(|name| bag.count_item(name))
            .collect::<Vec<_>>()
    });

    // Assert
    assert!(east.iter().all(|count| *count > 0), "{east:?}");
    assert_eq!(central, vec![0; materials.len()]);
}

#[test]
fn a_lucky_pig_brings_more_money() {
    // Arrange: every piece is recycled at once.
    let money = |pet| {
        let mut service = V3RuntimeService::without_storage();
        let mut rng = SmallRng::seed_from_u64(11);
        let mut player = hunter(pet);
        service
            .ensure_player_record(&player)
            .filter_rule
            .auto_recycle_enabled = true;
        for _ in 0..KILLS {
            service.on_live_monster_kill_notice(&mut player, "仙霞岭", "怪", 0, NOW, &mut rng);
        }
        player.gold
    };

    // Act
    let (without, with) = (money(None), money(Some(("金猪", 100))));

    // Assert: 25% for kills, 15% for recycling, 10% more pieces.
    assert!(without > 0);
    assert!(with * 10 > without * 14, "{with} against {without}");
}

/// 魔魄 a character finds in its bag after 6000 kills on `map`.
fn souls(map: &str) -> (u64, bool) {
    let mut service = V3RuntimeService::without_storage();
    let mut rng = SmallRng::seed_from_u64(7);
    let mut player = hunter(None);
    for _ in 0..6_000 {
        service.on_live_monster_kill_notice(&mut player, map, "怪", 0, NOW, &mut rng);
    }
    let bag = &service.players[&player.name].bag.item_bag;
    let found: Vec<_> = bag.iter().filter(|stack| stack.name == "魔魄").collect();
    let bound = found.iter().all(|stack| stack.bound);
    (found.iter().map(|stack| stack.quantity).sum(), bound)
}

#[test]
fn every_thirtieth_monster_of_an_ordinary_map_leaves_a_bound_soul() {
    // Act: 七星洞 has no entry of its own in the map settings.
    let found = ["天目山", "桐柏山", "七星洞"].map(souls);

    // Assert
    for (count, bound) in found {
        assert!((150..=250).contains(&count), "{count} of 6000");
        assert!(bound);
    }
}

#[test]
fn dungeons_and_treasure_caves_leave_no_extra_soul() {
    // Act
    let found = ["七星洞二层", "试炼幻境", "小比武场@tower:7"].map(|map| souls(map).0);

    // Assert
    assert_eq!(found, [0, 0, 0]);
}

#[test]
fn a_new_character_keeps_only_better_pieces_and_is_told_once() {
    // Arrange
    let mut service = V3RuntimeService::without_storage();
    let mut rng = SmallRng::seed_from_u64(11);
    let mut player = hunter(None);
    let mut notices = Vec::new();

    // Act
    for _ in 0..KILLS {
        notices.extend(service.on_live_monster_kill_notice(&mut player, "桐柏山", "怪", 1, NOW, &mut rng));
    }

    // Assert
    let bag = &service.players[&player.name].bag;
    assert!(!bag.equip_bag.is_empty());
    assert!(bag.equip_bag.iter().all(|piece| piece.tier >= EquipTier::Immortal || piece.gold_affix_count() > 0));
    use xlqy3_shared::models::{S2cMsg, SystemLineKind};
    let mut explained = 0;
    let mut recycled = 0;
    let mut rare = 0;
    for notice in notices {
        match notice {
            S2cMsg::SystemLine { kind: SystemLineKind::Gain, text } => {
                assert!(text.starts_with("【自动回收】") && !text.contains("滤装"));
                recycled += 1;
            }
            S2cMsg::Chat { text, .. } if text.contains("滤装") => explained += 1,
            S2cMsg::Chat { text, .. } if text.starts_with("【极品掉落】") => rare += 1,
            _ => panic!("unexpected kill notification"),
        }
    }
    assert_eq!(explained, 1);
    assert!(recycled > 0 && rare > 0);
}
