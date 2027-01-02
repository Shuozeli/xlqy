//! 3.0's rewards in the ordinary bag, where the services take them.

use super::*;
use crate::pet_mount::progression::{raise, Line};
use crate::pet_mount::{
    spring, test_items, test_rules_shared, MOUNT_KIND, MOUNT_SLOT, PET_KIND, PET_SLOT,
};
use rand::SeedableRng;
use xlqy3_shared::models::{ItemSlot, Profession};
use xlqy3_shared::v3::equipment::V3Affix;

const NOW: u64 = 1_800_000_000_000;

/// A character with these stacks in 3.0's own bag: name, kind, number.
fn owner(stacks: &[(&str, u8, u64)]) -> (V3RuntimeService, PlayerState) {
    let mut service = V3RuntimeService::without_storage();
    let player = PlayerState {
        name: "收纳测试".into(),
        level: 95,
        ..PlayerState::default()
    };
    let record = service.ensure_player_record(&player);
    for (name, kind, count) in stacks {
        record.bag.add_item(*name, *kind, *count, false, vec![]);
    }
    (service, player)
}

fn swift() -> V3Affix {
    V3Affix {
        id: "move_speed_pct".into(),
        label: "移速加成".into(),
        value: 15,
        unit: "%".into(),
        is_gold: true,
    }
}

fn held(player: &PlayerState, name: &str) -> u32 {
    let bag = player.inventory.bag.iter().flatten();
    bag.filter(|item| item.name == name)
        .map(|item| u32::from(item.quantity))
        .sum()
}

fn left(service: &V3RuntimeService, player: &PlayerState, name: &str) -> u64 {
    service.players[&player.name].bag.count_item(name)
}

fn fill(player: &mut PlayerState, free: usize) {
    let places = player.inventory.bag.len() - free;
    for place in player.inventory.bag.iter_mut().take(places) {
        *place = Some(test_items().new_slot("雪刃虎", 1).unwrap());
    }
}

fn position(player: &PlayerState, name: &str) -> u16 {
    let mut bag = player.inventory.bag.iter();
    bag.position(|slot| slot.as_ref().is_some_and(|item| item.name == name))
        .expect("in the bag") as u16
}

#[test]
fn a_dew_from_a_reward_gives_the_pet_its_days() {
    // Arrange
    let (mut service, mut player) = owner(&[("单宠灵泉露", 0, 1)]);
    let mut pet = test_items().new_slot("雪刃虎", 1).unwrap();
    pet.pet_life = 10;
    player.inventory.equip[PET_SLOT] = Some(pet);
    let today = crate::inventory::source_local_day_at(NOW);

    // Act
    let moved = service.hand_over(&mut player, test_items(), false);
    let rules = &test_rules_shared().spring;
    let done = spring::exchange(&mut player, rules, "single_dew", today);

    // Assert
    assert!(moved);
    assert_eq!(done.expect("exchanged").days, 1);
    let pet = player.inventory.equip[PET_SLOT].as_ref().unwrap();
    assert_eq!(pet.pet_spring_expires_day, today + 1);
    assert_eq!(held(&player, "单宠灵泉露"), 0);
    assert_eq!(left(&service, &player, "单宠灵泉露"), 0);
}

#[test]
fn a_boss_mount_keeps_its_attributes_when_it_is_upgraded() {
    // Arrange
    let (mut service, mut player) = owner(&[("坐骑灵羽", 0, 5)]);
    // 天灵焰 is the mount of the monks.
    player.profession = Profession::Buddhist;
    let bag = &mut service.ensure_player_record(&player).bag;
    bag.add_item("天灵焰", MOUNT_KIND, 1, false, vec![swift()]);
    let today = crate::inventory::source_local_day_at(NOW);

    // Act
    service.hand_over(&mut player, test_items(), false);
    let place = position(&player, "天灵焰");
    crate::equipment::equip_from_bag(&mut player, test_items(), place, today).expect("ridden");
    raise(&mut player, test_rules_shared(), Line::MountTier, today).expect("tier 1");

    // Assert
    let mount = player.inventory.equip[MOUNT_SLOT].as_ref().unwrap();
    assert_eq!((mount.name.as_str(), mount.mount_tier), ("天灵焰", 1));
    assert_eq!(mount.innate_affixes, [swift()]);
}

#[test]
fn a_boss_drops_its_mount_as_a_mount() {
    // Arrange
    const BOSS: &str = "world_boss_xianxia";
    let (mut service, player) = owner(&[]);
    let mut rng = rand::rngs::SmallRng::seed_from_u64(7);
    service.tick(NOW, &mut rng);
    let hits = [(player.name.clone(), 100)];

    // Act: about one kill in five gives a mount.
    for _ in 0..60 {
        service.bosses.get_mut(BOSS).unwrap().alive = true;
        service.settle_live_world_boss_kill(BOSS, "古藤魔", &hits, &|_| None, NOW, &mut rng);
    }

    // Assert
    let stacks = &service.players[&player.name].bag.item_bag;
    let mounts = stacks
        .iter()
        .filter(|stack| !stack.mount_affixes.is_empty());
    let kinds: Vec<_> = mounts.map(|stack| stack.category).collect();
    assert!(!kinds.is_empty());
    let expected = xlqy3_shared::v3::bag::ItemCategory::PetsMounts;
    assert!(kinds.iter().all(|kind| *kind == expected), "{kinds:?}");
}

#[test]
fn a_rare_boss_gives_a_treasure_and_a_mount_from_before_stays_what_it_was() {
    // Arrange: 天灵焰 dropped before 3.0.6 and still waits in the 3.0 bag.
    const BOSS: &str = "world_boss_xianxia";
    let (mut service, mut player) = owner(&[]);
    let bag = &mut service.ensure_player_record(&player).bag;
    let old = bag.add_item("天灵焰", MOUNT_KIND, 1, false, vec![swift()]);
    let mut rng = rand::rngs::SmallRng::seed_from_u64(7);
    service.tick(NOW, &mut rng);
    let hits = [(player.name.clone(), 100)];

    // Act
    for _ in 0..30 {
        service.bosses.get_mut(BOSS).unwrap().alive = true;
        service.settle_live_world_boss_kill(BOSS, "古藤魔", &hits, &|_| None, NOW, &mut rng);
    }
    let plain = service.players[&player.name].bag.item_bag.iter().find(|stack| stack.item_uid == old);
    assert!(plain.unwrap().mount_make.is_plain());
    service.hand_over(&mut player, test_items(), false);

    // Assert
    let bag = player.inventory.bag.iter().flatten();
    let mounts: Vec<_> = bag.filter(|item| item.kind == MOUNT_KIND).collect();
    let (plain, new): (Vec<&ItemSlot>, Vec<&ItemSlot>) = mounts.into_iter().partition(|mount| mount.item_class == 0);
    assert_eq!(plain.len(), 1);
    assert_eq!((plain[0].name.as_str(), &plain[0].innate_affixes), ("天灵焰", &vec![swift()]));
    assert!(!new.is_empty());
    for mount in new {
        assert_eq!((mount.item_class, mount.quality, mount.bound), (2, 4, false));
        assert_eq!(mount.appearance_flags.count_ones(), 4);
        assert!(!mount.innate_affixes.is_empty());
    }
}

#[test]
fn ten_places_stay_free_and_nothing_is_lost() {
    // Arrange: room for two more, three kinds of material.
    let stacks = [("灵泉露", 0, 3), ("兽魂石", 0, 4), ("坐骑灵羽", 0, 5)];
    let (mut service, mut player) = owner(&stacks);
    fill(&mut player, 12);

    // Act
    let first = service.hand_over(&mut player, test_items(), false);
    let unchanged = service.hand_over(&mut player, test_items(), false);
    let free = player.inventory.bag.iter().filter(|s| s.is_none()).count();
    player.inventory.bag[0] = None;
    let again = service.hand_over(&mut player, test_items(), true);

    // Assert
    assert!(first && !unchanged && again);
    assert_eq!(free, 10);
    for (name, _, count) in stacks {
        let total = u64::from(held(&player, name)) + left(&service, &player, name);
        assert_eq!(total, count, "{name}");
    }
    assert!(service.players[&player.name].bag.item_bag.is_empty());
}

#[test]
fn a_full_bag_still_takes_what_joins_a_stack_there() {
    // Arrange
    let (mut service, mut player) = owner(&[("兽魂石", 0, 4)]);
    fill(&mut player, 0);
    player.inventory.bag[3] = Some(test_items().new_slot("兽魂石", 2).unwrap());

    // Act
    let moved = service.hand_over(&mut player, test_items(), false);

    // Assert
    assert!(moved);
    assert_eq!(held(&player, "兽魂石"), 6);
}

#[test]
fn bound_items_stay_bound() {
    // Arrange
    let (mut service, mut player) = owner(&[]);
    let record = service.ensure_player_record(&player);
    record.bag.add_item("兽魂石", 0, 4, true, vec![]);

    // Act
    service.hand_over(&mut player, test_items(), false);

    // Assert
    let place = usize::from(position(&player, "兽魂石"));
    assert!(player.inventory.bag[place].as_ref().unwrap().bound);
}

/// A pet that was looked after: what a change of pets may not lose.
fn raised_pet() -> ItemSlot {
    let mut pet = test_items().new_slot("雪刃虎", 1).unwrap();
    (pet.pet_level, pet.pet_life, pet.pet_aptitude) = (60, 500, 4);
    pet.pet_spring_expires_day = 30_000;
    pet
}

#[test]
fn the_pet_before_goes_back_whole() {
    // Arrange
    let (mut service, mut player) = owner(&[("冬之仙子", PET_KIND, 1)]);
    player.inventory.equip[PET_SLOT] = Some(raised_pet());

    // Act
    let (state, changed) =
        service.handle_summon_v3_pet(&mut player, test_items(), NOW, 0, "冬之仙子");

    // Assert
    assert!(changed, "{}", state.message);
    let worn = player.inventory.equip[PET_SLOT].as_ref().unwrap();
    assert_eq!(worn.name, "冬之仙子");
    let place = usize::from(position(&player, "雪刃虎"));
    let returned = player.inventory.bag[place].clone().unwrap();
    // The number is given out when an item is worn.
    let source_instance_id = returned.source_instance_id;
    let expected = ItemSlot {
        source_instance_id,
        ..raised_pet()
    };
    assert_eq!(returned, expected);
    assert_eq!(left(&service, &player, "冬之仙子"), 0);
}

#[test]
fn a_pet_cannot_come_out_when_the_bag_is_full() {
    // Arrange
    let (mut service, mut player) = owner(&[("冬之仙子", PET_KIND, 1)]);
    fill(&mut player, 0);
    let before = player.inventory.bag.clone();

    // Act
    let (state, changed) =
        service.handle_summon_v3_pet(&mut player, test_items(), NOW, 0, "冬之仙子");

    // Assert
    assert!(!changed && !state.ok);
    assert_eq!(state.message, "普通背包已满（1000/1000），请先腾出一格");
    assert_eq!(player.inventory.bag, before);
    assert!(player.inventory.equip[PET_SLOT].is_none());
    assert_eq!(left(&service, &player, "冬之仙子"), 1);
}

#[test]
fn a_mount_is_not_exchanged_while_riding_and_the_refusal_says_so() {
    // Arrange
    let (mut service, mut player) = owner(&[("天灵焰", MOUNT_KIND, 1)]);
    player.inventory.equip[MOUNT_SLOT] = Some(test_items().new_slot("天灵焰", 1).unwrap());
    (player.mount_active, player.mount_id) = (true, 1);

    // Act
    let (state, changed) =
        service.handle_summon_v3_pet(&mut player, test_items(), NOW, 0, "天灵焰");

    // Assert
    assert!(!changed && !state.ok);
    assert_eq!(state.message, "请下坐骑后再更换坐骑");
}

#[test]
fn a_bag_that_is_broken_is_not_called_full() {
    // Arrange
    let (mut service, mut player) = owner(&[("冬之仙子", PET_KIND, 1)]);
    player.inventory.bag.truncate(40);

    // Act
    let (state, changed) =
        service.handle_summon_v3_pet(&mut player, test_items(), NOW, 0, "冬之仙子");

    // Assert
    assert!(!changed && !state.ok);
    assert_eq!(state.message, "物品栏数据异常");
}
