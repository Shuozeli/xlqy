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

fn owned_pet(id: &str, x: u16) -> NpcInstance {
    let mut pet = sturdy(id, x);
    pet.entity_kind = EntityKind::Pet;
    pet.owner_name = KILLER.into();
    pet.template = Arc::new(NpcTemplate {
        name: "齐天大圣".into(),
        level: 80,
        life_max: 1_000_000,
        accuracy: 20_000,
        phys_atk: 600,
        ..(*pet.template).clone()
    });
    pet
}

async fn pet_strike(
    player: &mut PlayerState,
    world: &SharedWorld,
    pet_id: &str,
    target_id: &str,
) -> AttackResult {
    {
        let mut w = world.lease().await;
        let map = w.maps.get_mut(&player.map).unwrap();
        map.find_npc_mut(pet_id).unwrap().owned_target_id = target_id.into();
    }
    let attack = crate::world::OwnedSummonAttack {
        owner_name: KILLER.into(),
        map_id: player.map.clone(),
        summon_id: pet_id.into(),
        target_id: target_id.into(),
        target_kind: EntityKind::Enemy,
        target_player: String::new(),
    };
    process_owned_summon_attack(&attack, player, world)
        .await
        .expect("pet hit settles")
        .expect("pet hit result")
}

#[tokio::test]
async fn mythic_pet_gets_independent_sixth_hit_sure_crit_and_boss_bonus() {
    // Arrange: Sun Wukong passive (every 6th hit sure crit + 15% boss damage).
    let mut player = owner(Perks {
        boss_damage_pct: 15.0,
        sure_crit_every: 6,
        ..Perks::default()
    });
    let pet_id = "entity/pet/wukong";
    let mut floor_boss = sturdy("npc/tower", 1_000);
    floor_boss.spawn_id = "dungeon/通天塔#1/floor-3/boss".into();
    let world = arena(
        Default::default(),
        vec![
            owned_pet(pet_id, 1_000),
            sturdy("npc/plain", 1_000),
            sturdy("v3_boss_wudang", 1_000),
            floor_boss,
        ],
    );

    // Act 1: 18 pet hits -> hits 6, 12, 18 are guaranteed critical, and player's own hits stays 0.
    let mut pet_crits = Vec::new();
    for _ in 0..18 {
        let res = pet_strike(&mut player, &world, pet_id, "npc/plain").await;
        pet_crits.push(damage_and_critical(&res).1);
    }
    assert!(
        pet_crits[5] && pet_crits[11] && pet_crits[17],
        "pet 6th/12th/18th hits must be sure crit: {pet_crits:?}"
    );
    assert!(pet_crits.contains(&false));
    assert_eq!(
        player.perk_state.hits, 0,
        "pet strikes must not perturb the owner's own 6-hit counter"
    );

    // Act 2: boss damage +15% on pet sure-crit hits (deterministic with sure_crit_every=1).
    player.perks.sure_crit_every = 1;
    let plain_dmg = damage_and_critical(&pet_strike(&mut player, &world, pet_id, "npc/plain").await).0;
    let world_boss_dmg =
        damage_and_critical(&pet_strike(&mut player, &world, pet_id, "v3_boss_wudang").await).0;
    let tower_boss_dmg =
        damage_and_critical(&pet_strike(&mut player, &world, pet_id, "npc/tower").await).0;

    // Assert
    let expected_boss = (f64::from(plain_dmg) * 1.15).round() as i32;
    assert!(plain_dmg > 100, "plain_dmg={plain_dmg}");
    assert_eq!(world_boss_dmg, expected_boss);
    assert_eq!(tower_boss_dmg, expected_boss);
}

#[tokio::test]
async fn immune_target_does_not_waste_sure_crit_counter() {
    // Arrange: both owner and pet are primed at 5/6 hits; target has physical immunity.
    let mut player = owner(Perks {
        sure_crit_every: 6,
        ..Perks::default()
    });
    player.perk_state.hits = 5;
    player.perk_state.pet_hits = 5;
    let pet_id = "entity/pet/wukong";
    let mut target = sturdy("npc/immune", 1_000);
    target.effects.timers[effects::TIMER_IMMUNITY] = 10;
    let world = arena(Default::default(), vec![owned_pet(pet_id, 1_000), target]);

    // Act 1: striking an immune target suppresses crit and preserves both counters at 5.
    let owner_immune = melee(&mut player, &world, "npc/immune").await;
    assert!(!damage_and_critical(&owner_immune).1);
    assert_eq!(player.perk_state.hits, 5);

    let pet_immune = pet_strike(&mut player, &world, pet_id, "npc/immune").await;
    assert!(!damage_and_critical(&pet_immune).1);
    assert_eq!(player.perk_state.pet_hits, 5);

    // Act 2: once immunity expires, the next hit from each consumes the stored 6th-hit crit.
    {
        let mut w = world.lease().await;
        let map = w.maps.get_mut(&player.map).unwrap();
        map.find_npc_mut("npc/immune")
            .unwrap()
            .effects
            .timers[effects::TIMER_IMMUNITY] = 0;
    }
    let owner_crit = melee(&mut player, &world, "npc/immune").await;
    assert!(damage_and_critical(&owner_crit).1);
    assert_eq!(player.perk_state.hits, 0);

    let pet_crit = pet_strike(&mut player, &world, pet_id, "npc/immune").await;
    assert!(damage_and_critical(&pet_crit).1);
    assert_eq!(player.perk_state.pet_hits, 0);
}

#[tokio::test]
async fn pet_strike_triggers_lifesteal_and_cleave_with_flame_bird_ability_name() {
    // Arrange: 雪刃虎 / 噬炎鸟 passives (lifesteal + cleave).
    let mut player = owner(Perks {
        lifesteal_pct: 50.0,
        cleave_chance: 1.0,
        cleave_pct: 60.0,
        ..Perks::default()
    });
    player.life = 100;
    player.life_max = 10_000;
    player.inventory.equip[9] = Some(xlqy3_shared::models::ItemSlot {
        name: "噬炎鸟".into(),
        kind: 8,
        quantity: 1,
        pet_life: 500,
        ..Default::default()
    });
    let pet_id = "entity/pet/flame";
    let world = arena(
        Default::default(),
        vec![
            owned_pet(pet_id, 1_000),
            sturdy("npc/target", 1_000),
            sturdy("npc/near", 1_100),
        ],
    );

    // Act 1: pet attack heals owner via lifesteal (`drain_life`) and marks `by_pet`.
    let hit = pet_strike(&mut player, &world, pet_id, "npc/target").await;
    assert!(hit.by_pet);
    let dmg = damage_and_critical(&hit).0;
    assert!(dmg > 100, "dmg={dmg}");
    assert!(
        player.life > 100,
        "pet hit must trigger owner lifesteal: life={}",
        player.life
    );

    // Act 2: splash from pet hit strikes nearby enemy using 噬炎鸟's 「烈焰溅射」 label.
    let splashed = crate::session::world_job::turn::in_one_go(
        "pet splash",
        splash(&hit.action_result, &mut player, &world),
    )
    .await
    .expect("pet splash settles");
    assert_eq!(splashed.len(), 1);
    match &splashed[0].action_result {
        S2cMsg::ActionResult {
            ability, damage, ..
        } => {
            assert_eq!(ability, "烈焰溅射");
            assert_eq!(*damage, (f64::from(dmg) * 0.6).round() as i32);
        }
        other => panic!("expected splash ActionResult, got {other:?}"),
    }
}

#[tokio::test]
async fn classic_map_boss_and_pet_pvp_damage_reduce_honor_perks() {
    // Arrange: classic map boss (`source_class = 2`) receives +15% boss damage.
    let mut player = owner(Perks {
        boss_damage_pct: 15.0,
        sure_crit_every: 1,
        ..Perks::default()
    });
    let mut classic_boss = sturdy("npc/classic_boss", 1_000);
    classic_boss.template = Arc::new(NpcTemplate {
        source_class: 2,
        ..(*classic_boss.template).clone()
    });
    let world = arena(
        Default::default(),
        vec![sturdy("npc/plain", 1_000), classic_boss],
    );

    // Act
    let plain = damage_and_critical(&melee(&mut player, &world, "npc/plain").await).0;
    let boss = damage_and_critical(&melee(&mut player, &world, "npc/classic_boss").await).0;
    assert_eq!(boss, (f64::from(plain) * 1.15).round() as i32);

    // PvP pet hit honors defender's `damage_reduce_pct` (冬之仙子 / 冬之幻灵).
    let attacker_owner = owner(Perks::default());
    let pet = owned_pet("entity/pet/pvp", 1_000);
    let mut defender = fighter("受击者");
    defender.life = 100_000;
    defender.life_max = 100_000;
    let skills = crate::skills::SkillCatalogue::default();
    let mut rng_a = rand::rngs::SmallRng::seed_from_u64(42);
    let mut rng_b = rand::rngs::SmallRng::seed_from_u64(42);
    let raw = resolve_owned_summon_player_hit(&attacker_owner, &pet, &defender, &skills, &mut rng_a);
    defender.perks.damage_reduce_pct = 50.0;
    let reduced =
        resolve_owned_summon_player_hit(&attacker_owner, &pet, &defender, &skills, &mut rng_b);
    assert!(raw.damage > 10, "raw={}", raw.damage);
    assert_eq!(reduced.damage, defender.perks.reduce(raw.damage));
}
