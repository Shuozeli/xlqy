//! Source `RecvNpcBeMagic` report allowances (GameServer GameMain.cpp:
//! 1973-1978, 4405-4438) and the server-owned `RecvSpcLife` mount knock-off
//! (GameClient GameMain.cpp:1259-1263).

use super::*;

fn caster() -> PlayerState {
    PlayerState {
        name: "法术测试者".into(),
        ..PlayerState::default()
    }
}

#[test]
fn magic_hit_pool_is_shared_capped_at_ten_and_carried_between_casts() {
    // Arrange: one earlier cast left three unspent reports (GameMain.cpp:1974).
    let mut player = caster();
    player.source_magic_hit_pool = 3;

    // Act: a second cast with 伤害上限 9 adds to the carried pool.
    charge_source_magic_hit_pool(&mut player, 9, 2);

    // Assert: m_Check[3] += 9, capped at 最大法攻次数 = 10 (1975-1976);
    // m_Check[4] is reloaded with 伤害次数 (1978).
    assert_eq!(player.source_magic_hit_pool, 10);
    assert_eq!(player.source_magic_repeat_hits, 2);
}

#[test]
fn after_the_hurt_count_only_a_repeat_on_the_last_recorded_target_is_refused() {
    // Arrange: 伤害次数 = 1 and an open window (GameMain.cpp:4410-4416).
    let mut player = caster();
    charge_source_magic_hit_pool(&mut player, 10, 1);
    player.source_magic_window_secs = SOURCE_MAGIC_WINDOW_SECS;

    // Act: A, then A again, then B, then A once more.
    let results = [
        reserve_source_skill_hit(&mut player, "npc/a"),
        reserve_source_skill_hit(&mut player, "npc/a"),
        reserve_source_skill_hit(&mut player, "npc/b"),
        reserve_source_skill_hit(&mut player, "npc/a"),
    ];

    // Assert: the first hit records A; once m_Check[4] is 0 only A is
    // refused and B does not become the recorded target. The refused report
    // still spent its pool hit (4407 precedes 4410).
    assert_eq!(results, [true, false, true, false]);
    assert_eq!(player.source_magic_last_target, "npc/a");
    assert_eq!(player.source_magic_hit_pool, 6);
}

#[test]
fn an_expired_magic_window_refuses_reports_without_spending_the_pool() {
    // Arrange: 法术有效时间 elapsed (GameMain.cpp:12099-12101).
    let mut player = caster();
    charge_source_magic_hit_pool(&mut player, 5, 5);
    player.source_magic_window_secs = 0;

    // Act.
    let accepted = reserve_source_skill_hit(&mut player, "npc/late");

    // Assert: `m_Check[6] == 0` returns before `m_Check[3]--` (4405-4407).
    assert!(!accepted);
    assert_eq!(player.source_magic_hit_pool, 5);
}

#[test]
fn a_monster_beyond_the_caster_report_range_is_resynchronized_not_damaged() {
    // Arrange: inside the cast destination, outside 400×300 of the caster.
    let (actor_in_range, destination_in_range, path_clear) = (false, true, true);

    // Act.
    let report = source_magic_report(actor_in_range, destination_in_range, path_clear);

    // Assert: `SendNpcRun(Npc, Spc)` (GameMain.cpp:4434-4438) rather than
    // the silent `m_CheckMagic++` drop used for a bad destination (4428).
    assert_eq!(report, SourceMagicReport::Resync);
    assert_eq!(
        source_magic_report(true, false, true),
        SourceMagicReport::Dropped
    );
}

#[tokio::test]
async fn a_rider_losing_life_is_knocked_off_on_a_one_in_five_roll() {
    // Arrange: a standing rider whose last toggle is long past.
    let map = "坐骑击落测试图";
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(map, 64, 64, vec![0; 64 * 64]);
    let world = crate::world::share(crate::world::World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    ));
    let mut player = PlayerState {
        name: "骑手".into(),
        map: map.into(),
        x: 320,
        y: 160,
        life: 90,
        life_max: 100,
        mount_active: true,
        mount_id: 1,
        entity_state: EntityState::Stand,
        ..PlayerState::default()
    };
    player.inventory.equip[8] = Some(xlqy3_shared::models::ItemSlot {
        name: "测试坐骑".into(),
        quantity: 1,
        kind: 7,
        ..Default::default()
    });
    // `GmRandom(1, 5) == 1`: find a seed whose first 1..=5 draw is 1.
    let seed = (0..)
        .find(|seed| {
            rand::Rng::gen_range(&mut rand::rngs::StdRng::seed_from_u64(*seed), 1..=5u8) == 1
        })
        .unwrap();
    let mut rng = rand::rngs::StdRng::seed_from_u64(seed);

    // The winning knock-off roll still leaves the rider mounted if the
    // only dry cell has no exit. Reuse that exact roll on open ground.
    let mut sealed = vec![crate::passability::LOW_OBST; 64 * 64];
    sealed[5 * 64 + 5] = 0;
    world.lease().await.data_mut().passability.insert_test_map(map, 64, 64, sealed);
    let mut same_roll = rng.clone();
    assert!(!knock_off_mount_after_hit(&mut player, 100, &world, &mut same_roll).await);
    assert!(player.mount_active);
    assert!(player.last_mount_toggle.is_none());
    world.lease().await.data_mut().passability.insert_test_map(map, 64, 64, vec![0; 64 * 64]);

    let knocked = knock_off_mount_after_hit(&mut player, 100, &world, &mut rng).await;

    // Assert: dismounted and the one-second toggle throttle restarted.
    assert!(knocked);
    assert!(!player.mount_active);
    assert!(player.last_mount_toggle.is_some());
    assert!(player.knocked_off_mount);
}

#[test]
fn the_mount_pause_names_a_knock_off_and_the_seconds_that_are_left() {
    // Arrange
    let start = std::time::Instant::now();
    let after = |millis| start + std::time::Duration::from_millis(millis);
    let changed = |knocked_off_mount| PlayerState {
        last_mount_toggle: Some(start),
        knocked_off_mount,
        ..PlayerState::default()
    };
    let refusals = |player: &PlayerState| {
        [0, 400, 999, 1000].map(|millis| crate::mounts::pause_refuses(player, after(millis)))
    };

    // Act
    let knocked_off = refusals(&changed(true));
    let own_change = refusals(&changed(false));
    let never_changed = crate::mounts::pause_refuses(&PlayerState::default(), start);

    // Assert
    let wait = Some("刚被打下坐骑，1 秒后才能再上".to_owned());
    assert_eq!(knocked_off, [wait.clone(), wait.clone(), wait, None]);
    let often = Some("上下坐骑过于频繁".to_owned());
    assert_eq!(own_change, [often.clone(), often.clone(), often, None]);
    assert_eq!(never_changed, None);
}

#[test]
fn skill_movement_skips_islands_and_sends_a_placement_on_land() {
    let mut actor = caster();
    actor.map = "练功场".into();
    (actor.x, actor.y) = (32, 16);
    let mut grid = vec![crate::passability::LOW_OBST; 20];
    grid[..3].fill(0);
    grid[7] = 0;
    let mut map = crate::passability::PassabilityMap::new();
    map.insert_test_map(&actor.map, 10, 2, grid);
    let mut level = crate::skills::SkillLevel::default();
    level.effects.insert("move".into(), 101);
    assert_eq!(super::skill_move_destination(&actor, &map, (128, 0), 50, 50), None);
    assert_eq!(super::skill_move_destination(&actor, &map, (128, 0), 50, 49), Some((160, 16)));
    assert_eq!((actor.x, actor.y), (32, 16));
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);
    assert!(!super::apply_source_enhance_relocation_with_rng(
        &mut actor, &map, &level, 1, 448, 0, &mut rng
    ));
    assert!(super::apply_source_enhance_relocation_with_rng(
        &mut actor, &map, &level, 1, 128, 0, &mut rng
    ));
    let xlqy3_shared::models::S2cMsg::MoveAck { ack } = super::skill_placement(&actor, 123) else {
        panic!("missing skill placement");
    };
    assert_eq!(ack.kind, xlqy3_shared::models::MoveAckKind::Resync);
    assert_eq!(ack.map_id, actor.map);
    assert_eq!((ack.position.x, ack.position.y), (160, 16));
}
