//! Every 坐骑首领 leaves one good mount, for the one who earned it.

use super::*;
use crate::equipment_lines::EquipmentLineCatalogue;
use crate::equipment_progression::recycle::is_recyclable;
use crate::pet_mount::{test_items, test_rules_shared, MOUNT_KIND, MOUNT_SLOT};
use rand::rngs::SmallRng;
use rand::SeedableRng;
use xlqy3_shared::models::Profession::{self, Buddhist, Scholar, Taoist};
use xlqy3_shared::v3::bag::V3StackItem;

/// Midnight in China.
const MIDNIGHT: u64 = 1_798_646_400_000;
const HOUR: u64 = 3_600_000;
const LOW: &str = "mount_boss_tiantai";
const MIDDLE: &str = "mount_boss_wuxing";
const TOP: &str = "mount_boss_taishan";

/// A server on which every mount boss stands.
fn server() -> V3RuntimeService {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut lines = EquipmentLineCatalogue::load(&data, test_items()).expect("the lines");
    lines
        .install_mount_lines(test_rules_shared(), test_items())
        .expect("the mounts");
    let gear = GearTable::new(test_items(), &lines);
    let mut service = V3RuntimeService::without_storage().with_gear(gear);
    let mut rng = SmallRng::seed_from_u64(1);
    service.tick(MIDNIGHT, &mut rng);
    service.mount_bosses_are_due();
    service.tick(MIDNIGHT, &mut rng);
    service
}

fn rider(name: &str, profession: Profession, level: u8) -> PlayerState {
    PlayerState {
        name: name.into(),
        profession,
        level,
        ..PlayerState::default()
    }
}

fn mounts(service: &V3RuntimeService, name: &str) -> Vec<V3StackItem> {
    let stacks = service
        .players
        .get(name)
        .map(|record| record.bag.item_bag.clone());
    let mut stacks = stacks.unwrap_or_default();
    stacks.retain(|stack| !stack.mount_affixes.is_empty());
    stacks
}

/// `winner` kills `boss` alone, so many times, receiving drops straight into `world.bag`.
fn kill_online(
    service: &mut V3RuntimeService,
    boss: &str,
    winner: &mut PlayerState,
    times: usize,
) -> Vec<ItemSlot> {
    let mut rng = SmallRng::seed_from_u64(9);
    let hits = [(winner.name.clone(), 100)];
    let wearer_val = Wearer::from(&*winner);
    let online = |_: &str| Some(wearer_val);
    let mut all = Vec::new();
    for _ in 0..times {
        service.bosses.get_mut(boss).unwrap().alive = true;
        let settled = service
            .settle_live_world_boss_kill(
                boss,
                "首领",
                &hits,
                &online,
                test_items(),
                MIDNIGHT,
                &mut rng,
            )
            .expect("settled");
        assert_eq!(settled.owner, winner.name);
        all.extend(settled.items.clone());
        service.deliver_boss_items(winner, test_items(), settled.items);
    }
    all
}

/// `winner` kills `boss` while offline (`wearer` returns `None`), recording in drain-only `rec.bag`.
fn kill_offline(service: &mut V3RuntimeService, boss: &str, winner: &PlayerState, times: usize) {
    let mut rng = SmallRng::seed_from_u64(9);
    let hits = [(winner.name.clone(), 100)];
    service.see(winner);
    for _ in 0..times {
        service.bosses.get_mut(boss).unwrap().alive = true;
        let settled = service
            .settle_live_world_boss_kill(
                boss,
                "首领",
                &hits,
                &|_| None,
                test_items(),
                MIDNIGHT,
                &mut rng,
            )
            .expect("settled");
        assert_eq!(settled.owner, winner.name);
        assert!(settled.items.is_empty());
    }
}

#[test]
fn every_kill_gives_one_mount_and_a_few_feathers() {
    for boss in [LOW, MIDDLE, TOP] {
        let mut service = server();
        let mut winner = rider("得主", Taoist, 95);

        for kills in 1..=30 {
            kill_online(&mut service, boss, &mut winner, 1);
            let mount_cnt = winner
                .inventory
                .bag
                .iter()
                .flatten()
                .filter(|s| s.kind == MOUNT_KIND)
                .count();
            assert_eq!(mount_cnt, kills);
        }
        let feathers = world_bag::count_bag_item(&winner.inventory, FEATHER);
        assert!((60..=120).contains(&feathers), "{feathers} from 30 kills");
        assert!(service.players["得主"].bag.is_empty());
    }
}

#[test]
fn a_mount_is_a_treasure_and_about_one_in_seven_is_immortal() {
    let mut service = server();
    let winner = rider("得主", Scholar, 95);
    kill_offline(&mut service, TOP, &winner, 2_000);

    let won = mounts(&service, "得主");
    let class = |wanted| {
        won.iter()
            .filter(|stack| stack.mount_make.item_class == wanted)
            .count()
    };
    assert_eq!(class(2) + class(3), 2_000);
    assert!((240..=360).contains(&class(3)), "{} of 2000", class(3));
    let double = won
        .iter()
        .filter(|stack| stack.mount_affixes.len() == 2)
        .count();
    assert!(
        (420..=580).contains(&double),
        "{double} of 2000 have two attributes"
    );
}

#[test]
fn the_mount_is_the_best_of_its_boss_that_the_winner_can_use() {
    let wanted = [
        (LOW, Buddhist, 45, "雷霆"),
        (LOW, Buddhist, 59, "雷霆"),
        (LOW, Buddhist, 60, "灵风"),
        (LOW, Taoist, 95, "耀仙"),
        (MIDDLE, Scholar, 60, "青黛"),
        (MIDDLE, Scholar, 80, "风火"),
        (TOP, Buddhist, 90, "天灵焰"),
        (TOP, Taoist, 120, "化神剑"),
        (TOP, Scholar, 70, "云晶雀"),
    ];
    for (boss, profession, level, name) in wanted {
        let mut service = server();
        let mut winner = rider("得主", profession, level);
        kill_online(&mut service, boss, &mut winner, 3);

        let won: Vec<_> = winner
            .inventory
            .bag
            .iter()
            .flatten()
            .filter(|s| s.kind == MOUNT_KIND)
            .collect();
        assert_eq!(won.len(), 3);
        assert!(
            won.iter().all(|slot| slot.name == name),
            "{boss} {profession:?} {level}: {won:?}"
        );
        let definition = test_items().definition(name).expect("a real mount");
        assert!(
            definition.behavior.can_trade && definition.behavior.can_player_sell,
            "{name}"
        );
    }
}

#[test]
fn the_highest_damage_gets_it_also_when_he_is_away() {
    let mut service = server();
    let monk = rider("先走了", Buddhist, 92);
    service.see(&monk);
    let taoist = rider("最后一击", Taoist, 95);
    let hits = [("先走了".to_owned(), 900), ("最后一击".to_owned(), 100)];
    let online = |name: &str| (name == taoist.name).then(|| Wearer::from(&taoist));
    let mut rng = SmallRng::seed_from_u64(9);

    let settled = service
        .settle_live_world_boss_kill(
            TOP,
            "首领",
            &hits,
            &online,
            test_items(),
            MIDNIGHT,
            &mut rng,
        )
        .expect("settled");

    assert_eq!(settled.owner, "先走了");
    assert!(
        settled.notice.contains("先走了") && settled.notice.contains("天灵焰"),
        "{}",
        settled.notice
    );
    let names: Vec<_> = mounts(&service, "先走了")
        .into_iter()
        .map(|stack| stack.name)
        .collect();
    assert_eq!(names, ["天灵焰"], "a mount of his own profession");
    assert!(mounts(&service, "最后一击").is_empty());
}

#[test]
fn a_winner_nobody_knows_any_more_still_gets_a_mount() {
    let mut service = server();
    let hits = [("不在的人".to_owned(), 900)];
    let mut rng = SmallRng::seed_from_u64(9);

    service.settle_live_world_boss_kill(
        TOP,
        "首领",
        &hits,
        &|_| None,
        test_items(),
        MIDNIGHT,
        &mut rng,
    );

    let won = mounts(&service, "不在的人");
    assert_eq!(won.len(), 1);
    assert!(["天灵焰", "云晶雀", "化神剑"].contains(&won[0].name.as_str()));
}

#[test]
fn what_he_holds_is_the_mount_that_dropped_and_he_can_ride_it() {
    let mut service = server();
    let mut winner = rider("得主", Buddhist, 95);
    kill_online(&mut service, TOP, &mut winner, 1);

    let place = winner
        .inventory
        .bag
        .iter()
        .position(|slot| slot.as_ref().is_some_and(|slot| slot.kind == MOUNT_KIND))
        .expect("in the bag");
    let mount = winner.inventory.bag[place].clone().unwrap();
    let today = crate::inventory::source_local_day_at(MIDNIGHT);
    crate::equipment::equip_from_bag(&mut winner, test_items(), place as u16, today)
        .expect("ridden");

    assert!((2..=3).contains(&mount.item_class));
    assert_eq!(mount.quality, 4);
    assert_eq!(
        mount.appearance_flags.count_ones(),
        2 + mount.item_class as u32
    );
    assert!(!mount.innate_affixes.is_empty());
    assert!(!mount.bound, "he may sell it");
    assert_eq!(
        winner.inventory.equip[MOUNT_SLOT].as_ref().unwrap().name,
        "天灵焰"
    );
    assert!(mounts(&service, "得主").is_empty(), "it is not there twice");
}

#[test]
fn a_full_bag_overflows_the_mount_to_store() {
    let mut service = server();
    let mut winner = rider("得主", Taoist, 95);
    for place in &mut winner.inventory.bag {
        *place = Some(test_items().new_slot("雪刃虎", 1).unwrap());
    }
    kill_online(&mut service, TOP, &mut winner, 1);

    let stored: Vec<_> = winner
        .inventory
        .store
        .iter()
        .flatten()
        .filter(|s| s.kind == MOUNT_KIND)
        .collect();
    assert_eq!(stored.len(), 1);
    assert!(!stored[0].innate_affixes.is_empty());
    assert!(service.players["得主"].bag.is_empty());
}

#[test]
fn recycling_leaves_the_mount_alone() {
    let mut service = server();
    let mut winner = rider("得主", Taoist, 95);
    kill_online(&mut service, TOP, &mut winner, 20);
    let today = crate::inventory::source_local_day_at(MIDNIGHT);

    let held: Vec<_> = winner
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|s| s.kind == MOUNT_KIND)
        .cloned()
        .collect();

    assert_eq!(held.len(), 20);
    assert!(held.iter().all(|mount| !is_recyclable(mount, today)));
    let bought = ItemSlot {
        innate_affixes: Vec::new(),
        ..held[0].clone()
    };
    assert!(is_recyclable(&bought, today));
}

#[test]
fn they_come_by_the_clock_four_times_a_day_and_never_together() {
    // Arrange
    let mut service = V3RuntimeService::without_storage();
    let mut rng = SmallRng::seed_from_u64(4);
    service.tick(MIDNIGHT, &mut rng);
    let mut came = Vec::new();

    // Act: whoever comes is killed twenty minutes later.
    for minute in 1..=24 * 60 {
        let now = MIDNIGHT + minute * 60_000;
        service.tick(now, &mut rng);
        for id in [LOW, MIDDLE, TOP] {
            let last = came
                .iter()
                .rev()
                .find(|(boss, _)| *boss == id)
                .map(|(_, at)| *at);
            match (service.bosses[id].alive, last) {
                (true, Some(at)) if minute == at + 20 => {
                    service.record_boss_damage(id, "甲", 1).unwrap();
                    service.finish_boss_kill(id, now, &mut rng).unwrap();
                }
                (true, Some(at)) if minute < at + 20 => {}
                (true, _) => came.push((id, minute)),
                (false, _) => {}
            }
        }
    }

    // Assert
    let hours: Vec<_> = came.iter().map(|(_, at)| *at as f64 / 60.0).collect();
    assert_eq!(
        hours,
        (0..12)
            .map(|slot| f64::from(1 + 2 * slot))
            .collect::<Vec<_>>()
    );
    let order: Vec<_> = came.iter().map(|(boss, _)| *boss).collect();
    assert_eq!(order, [LOW, MIDDLE, TOP].repeat(4));
}

#[test]
fn a_boss_nobody_kills_stays_and_a_late_kill_costs_no_later_hour() {
    // Arrange
    let mut service = V3RuntimeService::without_storage();
    let mut rng = SmallRng::seed_from_u64(4);
    service.tick(MIDNIGHT, &mut rng);
    service.tick(MIDNIGHT + HOUR, &mut rng);
    let place = service.bosses[LOW].coord;

    // Act
    service.tick(MIDNIGHT + 8 * HOUR, &mut rng);
    let stands = (service.bosses[LOW].alive, service.bosses[LOW].coord);
    service.record_boss_damage(LOW, "甲", 1).unwrap();
    service
        .finish_boss_kill(LOW, MIDNIGHT + 8 * HOUR, &mut rng)
        .unwrap();

    // Assert
    assert_eq!(stands, (true, place));
    assert_eq!(service.bosses[LOW].next_spawn_ms, MIDNIGHT + 13 * HOUR);
}

#[test]
fn the_players_are_told_where_it_is_and_who_won() {
    // Arrange
    let mut service = V3RuntimeService::without_storage();
    let mut rng = SmallRng::seed_from_u64(4);
    service.tick(MIDNIGHT, &mut rng);

    // Act
    let told = service.tick(MIDNIGHT + HOUR, &mut rng);
    let lines = service.living_boss_lines();

    // Assert
    let told: Vec<_> = told
        .iter()
        .filter(|line| line.contains("天台衔云蜂王"))
        .collect();
    assert_eq!(told.len(), 1);
    assert!(told[0].contains("天台山"), "{}", told[0]);
    let lines: Vec<_> = lines
        .iter()
        .filter(|line| line.contains("天台衔云蜂王"))
        .collect();
    assert_eq!(lines.len(), 1);
    assert!(lines[0].starts_with("【坐骑首领】"), "{}", lines[0]);
}
