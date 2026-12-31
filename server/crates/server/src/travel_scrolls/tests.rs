use super::*;
use crate::live_file::LiveFile;
use crate::passability::PassabilityMap;
use crate::world::MapInstance;
use std::time::Duration;
use xlqy3_shared::models::ItemSlot;

const MAP: &str = "卷轴测试地图";
const NAME: &str = "卷轴旅人";
const START: u64 = 1_000_000;

fn world(pk_mode: u8) -> (World, engine_clock::SharedSimulationClock) {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    let clock = engine_clock::controlled_clock_at(START);
    clock.pause().unwrap();
    world.set_simulation_clock(clock.clone());
    let mut map = MapInstance::new(MAP.into());
    map.pk_mode = pk_mode;
    world.maps.insert(MAP.into(), map);
    (world, clock)
}

fn traveller() -> PlayerState {
    PlayerState {
        name: NAME.into(),
        map: MAP.into(),
        life: 1_000,
        ..PlayerState::default()
    }
}

fn reasons(player: &PlayerState, world: &World) -> [Option<&'static str>; 4] {
    [TOWN, RANDOM, LAND, RANDOM_TALISMAN]
        .map(|item| refusal(player, world, item).map(|refusal| refusal.reason))
}

#[test]
fn everything_works_among_monsters_and_other_items_are_no_business_of_this() {
    // Arrange
    let (world, _) = world(1);
    let player = traveller();

    // Act
    let refused = reasons(&player, &world);

    // Assert
    assert_eq!(refused, [None; 4]);
    assert_eq!(refusal(&player, &world, "回城符"), None);
}

#[test]
fn a_blow_between_players_keeps_both_for_ten_seconds() {
    // Arrange
    let (mut world, clock) = world(1);
    let player = traveller();
    let other = PlayerState {
        name: "对手".into(),
        ..traveller()
    };

    // Act
    world.travel.blow("对手", NAME, clock.unix_time_ms());
    clock.advance(Duration::from_millis(9_100)).unwrap();
    let kept = [reasons(&player, &world), reasons(&other, &world)];
    let words = refusal(&player, &world, TOWN).unwrap().text;
    clock.advance(Duration::from_millis(900)).unwrap();
    let free = reasons(&player, &world);

    // Assert: the talisman has its own rule in the bag code.
    let fight = Some(IN_A_FIGHT);
    assert_eq!(kept, [[fight, fight, fight, None]; 2]);
    assert_eq!(words, "刚和玩家交过手，1秒后才能使用回城卷轴");
    assert_eq!(free, [None; 4]);
}

#[test]
fn every_blow_begins_the_wait_anew() {
    // Arrange
    let (mut world, clock) = world(1);
    world.travel.blow(NAME, "对手", clock.unix_time_ms());
    clock.advance(Duration::from_millis(8_000)).unwrap();

    // Act
    world.travel.blow("第三人", NAME, clock.unix_time_ms());
    clock.advance(Duration::from_millis(8_000)).unwrap();

    // Assert
    assert_eq!(
        refusal(&traveller(), &world, TOWN).unwrap().reason,
        IN_A_FIGHT
    );
}

#[test]
fn neither_mode_for_fights_nor_a_stun_nor_exile_lets_anybody_go() {
    // Arrange
    let (world, _) = world(1);
    let with = |change: fn(&mut PlayerState)| {
        let mut player = traveller();
        change(&mut player);
        player
    };
    let cases = [
        (with(|player| player.pk = 1), IN_A_FIGHT),
        (with(|player| player.pk = 2), IN_A_FIGHT),
        (
            with(|player| player.effects.timers[crate::effects::TIMER_FAINT] = 1),
            NOT_NOW,
        ),
        (
            with(|player| player.source_flags[crate::source_flags::PUNISH] = 60),
            IN_EXILE,
        ),
    ];

    for (player, reason) in cases {
        // Act
        let refused = reasons(&player, &world);

        // Assert
        assert_eq!(refused, [Some(reason), Some(reason), Some(reason), None]);
    }
}

#[test]
fn where_nobody_lands_at_random_the_way_home_stays_open() {
    // Arrange
    let (world, _) = world(2);

    // Act
    let refused = reasons(&traveller(), &world);

    // Assert
    assert_eq!(refused, [None, Some(NOT_NOW), None, Some(NOT_NOW)]);
}

#[test]
fn each_scroll_rests_for_itself() {
    // Arrange
    let (mut world, clock) = world(1);
    let player = traveller();

    // Act
    world.travel.used(NAME, TOWN, clock.unix_time_ms());
    world.travel.used(NAME, LAND, clock.unix_time_ms());
    clock.advance(Duration::from_millis(1)).unwrap();
    let tired = refusal(&player, &world, TOWN);
    let others = [RANDOM, LAND].map(|item| refusal(&player, &world, item));
    clock.advance(Duration::from_millis(9_999)).unwrap();
    let rested = refusal(&player, &world, TOWN);

    // Assert
    let tired = tired.unwrap();
    assert_eq!(tired.reason, RESTING);
    assert_eq!(tired.text, "10秒后才能再次使用回城卷轴");
    assert_eq!(others, [None, None]);
    assert_eq!(rested, None);
}

#[test]
fn what_is_over_is_forgotten() {
    // Arrange
    let mut travel = Travel::default();
    for index in 0..FORGET_FROM {
        travel.blow(&format!("甲{index}"), &format!("乙{index}"), 1_000);
    }

    // Act
    travel.blow("新甲", "新乙", 60_000);

    // Assert
    assert_eq!(travel.fights.len(), 2);
}

#[test]
fn the_file_says_ten_and_ten_and_counts_when_it_changes() {
    // Arrange
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut file = LiveFile::<TravelRules>::open(&data, None).unwrap();
    let shipped = *file.rules();
    let text = |cooldown: u64| {
        format!(
            r#"{{"format":"{FORMAT}","version":{VERSION},"cooldown_seconds":{cooldown},"seconds_after_player_fight":0}}"#
        )
    };

    // Act
    let changed = file.changed(Ok(text(3).into_bytes())).unwrap();
    let too_long = file.changed(Ok(text(3_601).into_bytes()));

    // Assert
    assert_eq!(shipped, TravelRules::default());
    let wanted = TravelRules {
        cooldown_seconds: 3,
        seconds_after_player_fight: 0,
    };
    assert_eq!(changed, Some(wanted));
    assert!(too_long.is_err());
}

fn holding(names: &[&str]) -> PlayerState {
    let mut player = traveller();
    for (index, name) in names.iter().enumerate() {
        player.inventory.bag[index] = Some(ItemSlot {
            name: (*name).into(),
            quantity: 1,
            source_instance_id: index as u64 + 1,
            ..ItemSlot::default()
        });
    }
    player.inventory.normalize_source_item_order();
    player
}

#[test]
fn the_assistant_takes_the_scroll_then_the_talisman_then_nothing() {
    // Arrange
    let both = holding(&[RANDOM_TALISMAN, RANDOM]);
    let chosen = |player: &PlayerState, world: &World| {
        for_the_assistant(player, world).map(|it| it.item_name)
    };
    let (mut open, clock) = world(1);
    let (closed, _) = world(2);

    // Act
    let first = chosen(&both, &open);
    let only_talisman = chosen(&holding(&[RANDOM_TALISMAN]), &open);
    let nowhere = chosen(&both, &closed);
    open.travel.used(NAME, RANDOM, clock.unix_time_ms());
    let while_it_rests = chosen(&both, &open);

    // Assert
    assert_eq!(first.as_deref(), Some(RANDOM));
    assert_eq!(only_talisman.as_deref(), Some(RANDOM_TALISMAN));
    assert_eq!(nowhere, None);
    assert_eq!(while_it_rests.as_deref(), Some(RANDOM_TALISMAN));
}
