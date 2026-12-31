use rand::rngs::StdRng;
use rand::SeedableRng;

use super::*;

const MINUTE: u64 = 60_000;
/// A Wednesday in Shanghai: every wait is as long as declared.
const NOON: u64 = 1_798_689_600_000;
const FIXED: &str = "boss_wudang";
const RARE: &str = "world_boss_xianxia";

fn rng() -> StdRng {
    StdRng::seed_from_u64(7)
}

/// All bosses have appeared at [`NOON`].
fn first_server() -> V3RuntimeService {
    let mut service = V3RuntimeService::without_storage();
    service.tick(NOON, &mut rng());
    service
}

fn kill(service: &mut V3RuntimeService, id: &str, now_ms: u64) {
    service.record_boss_damage(id, "甲", 10).unwrap();
    service.finish_boss_kill(id, now_ms, &mut rng()).unwrap();
}

/// A server that starts `later_ms` after `last` stopped at `stop_ms`.
fn next_server(last: &V3RuntimeService, stop_ms: u64, later_ms: u64) -> V3RuntimeService {
    let mut next = V3RuntimeService::without_storage();
    next.bring_bosses_back(last.kept_bosses(stop_ms), stop_ms + later_ms);
    next
}

/// What is announced of the fixed and the rare bosses.
fn announced(service: &mut V3RuntimeService, now_ms: u64) -> Vec<String> {
    let mut lines = service.tick(now_ms, &mut rng());
    lines.retain(|line| line.contains("首领") || line.contains("Boss"));
    lines.retain(|line| !line.starts_with("【坐骑首领】"));
    lines
}

#[test]
fn a_restart_lets_no_boss_appear() {
    // Arrange
    let mut last = first_server();
    let minute = NOON + MINUTE;
    kill(&mut last, FIXED, minute);
    kill(&mut last, RARE, minute);

    // Act
    let mut next = next_server(&last, minute + 5_000, 3_000);
    let lines = announced(&mut next, minute + 9_000);

    // Assert
    assert!(lines.is_empty(), "{lines:?}");
    assert!(!next.bosses[FIXED].alive && !next.bosses[RARE].alive);
    for (id, boss) in &next.bosses {
        let before = &last.bosses[id];
        assert_eq!((boss.alive, boss.coord), (before.alive, before.coord), "{id}");
        assert_eq!(boss.kind, before.kind);
    }
}

#[test]
fn a_dead_boss_comes_back_at_its_old_time_and_the_wave_too() {
    // Arrange
    let mut last = first_server();
    let killed = NOON + MINUTE;
    kill(&mut last, FIXED, killed);
    kill(&mut last, RARE, killed);
    let mut next = next_server(&last, killed + 5_000, 3_000);
    let (hour, wave) = (killed + 60 * MINUTE, NOON + 240 * MINUTE);

    // Act
    let early = announced(&mut next, hour - 1).len();
    let fixed = announced(&mut next, hour).len();
    let before_wave = announced(&mut next, wave - 1).len();
    let rare = announced(&mut next, wave);

    // Assert
    assert_eq!((early, fixed, before_wave), (0, 1, 0));
    assert!(!rare.is_empty());
    assert!(next.bosses[RARE].alive);
}

#[test]
fn what_fell_due_during_the_stop_appears_once() {
    // Arrange
    let mut last = first_server();
    kill(&mut last, FIXED, NOON);
    let mut next = next_server(&last, NOON + 59 * MINUTE, 2 * MINUTE);

    // Act
    let first = announced(&mut next, NOON + 61 * MINUTE).len();
    let second = announced(&mut next, NOON + 61 * MINUTE + 1_000).len();

    // Assert
    assert_eq!((first, second), (1, 0));
}

#[test]
fn after_a_long_stop_everything_starts_anew() {
    // Arrange
    let last = first_server();
    let stopped = NOON + MINUTE;

    // Act
    let mut next = next_server(&last, stopped, STALE_MS + 1);
    let known = next.bosses.len();
    let lines = announced(&mut next, stopped + STALE_MS + 1);

    // Assert
    assert_eq!(known, 0);
    assert!(!lines.is_empty());
    let mut others = next.bosses.values().filter(|boss| boss.kind != BossKind::Mount);
    assert!(others.all(|boss| boss.alive));
}

#[test]
fn a_mount_boss_keeps_its_hour_over_a_restart() {
    // Arrange: noon has passed; the next one of 天台山 comes at one o'clock.
    const LOW: &str = "mount_boss_tiantai";
    let mut last = first_server();
    last.mount_bosses_are_due();
    last.tick(NOON, &mut rng());
    kill(&mut last, LOW, NOON);
    let due = last.bosses[LOW].next_spawn_ms;

    // Act
    let mut next = next_server(&last, NOON + MINUTE, 5_000);
    let mut announced = |now_ms| {
        let lines = next.tick(now_ms, &mut rng());
        lines.iter().filter(|line| line.contains("衔云蜂王")).count()
    };
    let (early, there) = (announced(due - 1), announced(due));

    // Assert
    assert_eq!((early, there), (0, 1));
    assert_eq!(next.bosses[LOW].kind, BossKind::Mount);
    assert!(next.bosses["mount_boss_taishan"].alive, "a living one stands where it stood");
    assert_eq!(next.bosses["mount_boss_taishan"].coord, last.bosses["mount_boss_taishan"].coord);
}

#[test]
fn a_clock_that_was_set_back_holds_no_boss_longer_than_usual() {
    // Arrange
    let mut last = first_server();
    kill(&mut last, FIXED, NOON);
    let back = NOON - 3 * 60 * MINUTE;

    // Act
    let mut next = V3RuntimeService::without_storage();
    next.bring_bosses_back(last.kept_bosses(NOON), back);

    // Assert
    assert_eq!(next.bosses[FIXED].next_spawn_ms, back + 60 * MINUTE);
    assert_eq!(next.next_rare_wave_ms, Some(back + 240 * MINUTE));
}

#[test]
fn a_boss_that_is_no_longer_declared_is_forgotten_and_a_moved_one_appears_anew() {
    // Arrange
    let last = first_server();
    let mut kept = last.kept_bosses(NOON);
    kept.bosses[0].id = "no such boss".into();
    let gone = last.bosses.keys().next().unwrap();
    let moved = kept.bosses.iter_mut().find(|boss| boss.id == FIXED);
    moved.unwrap().coord = [1, 1];

    // Act
    let mut next = V3RuntimeService::without_storage();
    next.bring_bosses_back(kept, NOON);

    // Assert
    assert!(!next.bosses.contains_key("no such boss"));
    assert!(!next.bosses.contains_key(gone));
    assert!(!next.bosses[FIXED].alive);
    next.tick(NOON, &mut rng());
    assert!(next.bosses[FIXED].alive && next.bosses[gone].alive);
}
