//! What a mythic pet adds to its owner's hits on monsters.

use super::kill_settlement_lifecycle_tests::{arena, fighter, melee, monster, KILLER};
use super::*;
use std::sync::Arc;
use xlqy3_shared::v3::perks::Perks;

/// A monster that survives every hit here.
fn sturdy(id: &str, x: u16) -> NpcInstance {
    let mut npc = monster(id, x, "");
    npc.hp = 100_000_000;
    npc.template = Arc::new(NpcTemplate {
        life_max: 100_000_000,
        ..(*npc.template).clone()
    });
    npc
}

fn owner(perks: Perks) -> PlayerState {
    PlayerState {
        perks,
        ..fighter(KILLER)
    }
}

fn damage_and_critical(result: &AttackResult) -> (i32, bool) {
    match &result.action_result {
        S2cMsg::ActionResult {
            damage, critical, ..
        } => (*damage, *critical),
        other => panic!("not a hit: {other:?}"),
    }
}

#[tokio::test]
async fn bosses_take_more_damage_and_ordinary_monsters_do_not() {
    // Arrange: every hit is critical, so that chance has no part in it.
    let mut player = owner(Perks {
        boss_damage_pct: 15.0,
        sure_crit_every: 1,
        ..Perks::default()
    });
    let mut floor_boss = sturdy("npc/tower", 1_000);
    floor_boss.spawn_id = "dungeon/通天塔#1/floor-3/boss".into();
    let npcs = vec![
        sturdy("npc/plain", 1_000),
        sturdy("v3_boss_wudang", 1_000),
        floor_boss,
    ];
    let world = arena(Default::default(), npcs);

    // Act
    let mut damage = Vec::new();
    for id in ["npc/plain", "v3_boss_wudang", "npc/tower"] {
        damage.push(damage_and_critical(&melee(&mut player, &world, id).await).0);
    }

    // Assert
    let more = (f64::from(damage[0]) * 1.15).round() as i32;
    assert!(damage[0] > 100, "{damage:?}");
    assert_eq!(damage[1..], [more, more]);
}

#[tokio::test]
async fn the_sixth_hit_is_critical() {
    // Arrange
    let mut player = owner(Perks {
        sure_crit_every: 6,
        ..Perks::default()
    });
    let world = arena(Default::default(), vec![sturdy("npc/plain", 1_000)]);

    // Act: chance may add critical hits but never take the sixth away.
    let mut critical = Vec::new();
    for _ in 0..18 {
        let result = melee(&mut player, &world, "npc/plain").await;
        critical.push(damage_and_critical(&result).1);
    }

    // Assert
    assert!(critical[5] && critical[11] && critical[17], "{critical:?}");
    assert!(critical.contains(&false));
}

#[tokio::test]
async fn a_splash_strikes_the_monsters_around_the_target() {
    // Arrange
    let mut player = owner(Perks {
        cleave_chance: 1.0,
        cleave_pct: 60.0,
        ..Perks::default()
    });
    let npcs = vec![
        sturdy("npc/target", 1_000),
        sturdy("npc/near", 1_100),
        monster("npc/weak", 1_150, ""),
        sturdy("npc/far", 1_300),
    ];
    let world = arena(Default::default(), npcs);
    let hit = melee(&mut player, &world, "npc/target").await;

    // Act
    let splash = crate::session::world_job::turn::in_one_go(
        "a splash",
        splash(&hit.action_result, &mut player, &world),
    )
    .await
    .expect("the splash settles");

    // Assert
    let share = (f64::from(damage_and_critical(&hit).0) * 0.6).round() as i32;
    let struck: Vec<_> = splash
        .iter()
        .map(|result| (damage_and_critical(result).0, result.killed))
        .collect();
    assert_eq!(struck, [(share, false), (1, true)]);
}

#[tokio::test]
async fn nothing_splashes_without_the_pet() {
    // Arrange
    let mut player = owner(Perks::default());
    let npcs = vec![sturdy("npc/target", 1_000), sturdy("npc/near", 1_100)];
    let world = arena(Default::default(), npcs);
    let hit = melee(&mut player, &world, "npc/target").await;

    // Act
    let splash = splash(&hit.action_result, &mut player, &world).await;

    // Assert
    assert!(splash.expect("no error").is_empty());
}
