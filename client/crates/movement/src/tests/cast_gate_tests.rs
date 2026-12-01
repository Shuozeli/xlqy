use std::sync::Arc;

use xlqy_core::{SkillActivation, SkillDef, SkillEntry, SkillLevel, WorldSnapshot};

use crate::cast::{check_cast, quick_slot_skill, CastClock, CastRefusal, CastResource, GateInput};

fn level(mana: i64, thew: i64, dander: i64) -> SkillLevel {
    SkillLevel {
        mana,
        thew,
        dander,
        ..Default::default()
    }
}

fn world() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "hero".into();
    world.char.x = 1_000;
    world.char.y = 1_000;
    world.char.life = [100, 100];
    world.char.mana = [50, 50];
    world.char.thew = [5, 20];
    world.char.dander = [0, 100];
    world.skills = ["fire", "rage", "tired", "passive", "off-bar"]
        .into_iter()
        .map(|id| SkillEntry {
            skill_id: id.into(),
            name: id.into(),
            level: 1,
            ..Default::default()
        })
        .collect();
    let def = |id: &str, level: SkillLevel, activation| {
        let mut definition = SkillDef {
            skill_id: id.into(),
            levels: vec![level],
            ..Default::default()
        };
        definition.automation.activation = activation;
        definition
    };
    world.skill_defs = Arc::new(vec![
        def("fire", level(10, 0, 0), SkillActivation::Active),
        def("rage", level(0, 0, 30), SkillActivation::Active),
        def("tired", level(0, 10, 0), SkillActivation::Active),
        def("passive", level(0, 0, 0), SkillActivation::Passive),
        def("off-bar", level(0, 0, 0), SkillActivation::Active),
    ]);
    for (slot, id) in ["fire", "rage", "tired", "passive"].into_iter().enumerate() {
        world.quick_skill_ids[slot] = id.into();
    }
    world
}

fn check(world: &WorldSnapshot, skill_id: &str, clock: &CastClock) -> Result<(), CastRefusal> {
    check_cast(
        world,
        GateInput {
            skill_id,
            clock,
            now_ms: 20_000,
            actions_locked: false,
            hero: (1_000, 1_000),
            target: None,
        },
    )
}

#[test]
fn a_ready_affordable_quick_bar_skill_may_cast() {
    // Arrange
    let world = world();

    // Act
    let result = check(&world, "fire", &CastClock::default());

    // Assert
    assert_eq!(result, Ok(()));
}

#[test]
fn off_bar_cooling_and_short_presses_are_refused_with_their_reason() {
    // Arrange
    let world = world();
    let mut cooling = CastClock::default();
    cooling.observe_skills(
        &[SkillEntry {
            skill_id: "fire".into(),
            cooldown: 2,
            ..Default::default()
        }],
        19_500,
    );

    // Act
    let results = [
        check(&world, "off-bar", &CastClock::default()),
        check(&world, "fire", &cooling),
        check(&world, "rage", &CastClock::default()),
        check(&world, "tired", &CastClock::default()),
        check(&world, "passive", &CastClock::default()),
    ];

    // Assert
    assert_eq!(
        results,
        [
            Err(CastRefusal::NotOnQuickBar),
            Err(CastRefusal::CoolingDown {
                remaining_ms: 1_500
            }),
            Err(CastRefusal::ShortOf(CastResource::Dander)),
            Err(CastRefusal::ShortOf(CastResource::Thew)),
            Err(CastRefusal::NotCastable),
        ]
    );
}

#[test]
fn a_cast_in_flight_blocks_the_next_press() {
    // Arrange
    let world = world();
    let mut clock = CastClock::default();
    clock.begin("fire", 1, 19_900);

    // Act
    let result = check(&world, "fire", &clock);

    // Assert
    assert_eq!(result, Err(CastRefusal::Casting));
}

#[test]
fn a_target_beyond_the_magic_window_is_out_of_range() {
    // Arrange
    let world = world();

    // Act
    let result = check_cast(
        &world,
        GateInput {
            skill_id: "fire",
            clock: &CastClock::default(),
            now_ms: 20_000,
            actions_locked: false,
            hero: (1_000, 1_000),
            target: Some((1_000, 1_301)),
        },
    );

    // Assert
    assert_eq!(result, Err(CastRefusal::OutOfRange));
}

#[test]
fn a_skill_that_needs_a_target_is_refused_without_one() {
    // Arrange: 目标 1 (ENTITY) skills need an aimed actor.
    let mut world = world();
    let mut defs = (*world.skill_defs).clone();
    defs[0].automation.target = xlqy_core::SkillTarget::Entity;
    world.skill_defs = Arc::new(defs);

    // Act
    let result = check(&world, "fire", &CastClock::default());

    // Assert
    assert_eq!(result, Err(CastRefusal::NoTarget));
}

#[test]
fn the_range_is_measured_from_the_walker_not_the_stale_placement() {
    // Arrange: the world still holds the spawn point 1000,1000.
    let world = world();

    // Act
    let result = check_cast(
        &world,
        GateInput {
            skill_id: "fire",
            clock: &CastClock::default(),
            now_ms: 20_000,
            actions_locked: false,
            hero: (1_000, 1_600),
            target: Some((1_000, 1_800)),
        },
    );

    // Assert
    assert_eq!(result, Ok(()));
}

#[test]
fn an_empty_slot_names_no_skill() {
    // Arrange
    let world = world();

    // Act
    let (bound, empty) = (quick_slot_skill(&world, 0), quick_slot_skill(&world, 9));

    // Assert
    assert_eq!((bound, empty), (Ok("fire"), Err(CastRefusal::EmptySlot)));
}

#[test]
fn every_refusal_has_a_kind_and_a_line() {
    // Arrange
    let refusals = [
        CastRefusal::EmptySlot,
        CastRefusal::NotOnQuickBar,
        CastRefusal::CoolingDown { remaining_ms: 1 },
        CastRefusal::ShortOf(CastResource::Mana),
        CastRefusal::OutOfRange,
    ];

    // Act
    let described: Vec<_> = refusals.iter().map(|r| (r.kind(), r.text())).collect();

    // Assert
    assert!(described
        .iter()
        .all(|(kind, text)| !kind.is_empty() && !text.is_empty()));
    assert_eq!(described[1].1, "请先把技能放到快捷栏");
}
