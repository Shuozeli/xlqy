//! One blow of a pet or a summoned creature on another player, both as they
//! are in the game: every class in its best equipment
//! (`docs/design/pet-stars.md`).
#![cfg(test)]

use std::sync::Arc;

use super::player::{Hero, Pet, Sim, Trained};
use crate::pet_rules::PetRules;
use crate::social::{PK_MODE_DUEL, PK_MODE_FEUD};
use crate::world::{OwnedSummonAttack, World};
use xlqy3_shared::models::{EntityKind, EntityState, NpcInstance, NpcTemplate};

const OTHER: &str = "宠物主人";
const BLOWS: usize = 60;
const CLASSES: [(&str, &str); 3] = [
    ("道家", "geared-taoist"),
    ("儒家", "geared-scholar"),
    ("释家", "geared-buddhist"),
];

#[derive(Debug, Clone, Copy)]
enum Fight {
    Duel,
    Hunt,
}

/// A character of 四飞 with his own pet beside him.
async fn dressed(profession: &str, gear: &str, enchant: u8) -> Sim {
    let hero = Hero::Trained(Trained {
        profession: profession.into(),
        stage: 4,
        gear: Some(gear.into()),
        enchant,
    });
    let mut sim = Sim::new(&hero).await.expect("a world");
    sim.get_ready(&hero).await.expect("dressed");
    sim
}

fn pet<'a>(world: &'a mut World, map: &str) -> &'a mut NpcInstance {
    let map = world.maps.get_mut(map).expect("his map");
    let mut npcs = map.npcs.iter();
    let pet = npcs.find(|npc| matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon));
    let id = pet.expect("the pet").id.clone();
    map.find_npc_mut(&id).expect("the pet")
}

/// The hardest of many blows on the player, in percent of his full life,
/// when his pet follows somebody else who may fight him.
async fn hardest_blow(sim: &Sim, how: Fight, rules: PetRules) -> f64 {
    let mut world = sim.world.lease().await;
    world.pet_rules = rules;
    let mut victim = sim.hero.player.clone();
    let mut owner = victim.clone();
    owner.name = OTHER.into();
    let map_mode = match how {
        Fight::Duel => {
            (victim.pk, owner.pk) = (PK_MODE_DUEL, PK_MODE_DUEL);
            0
        }
        Fight::Hunt => {
            owner.pk = PK_MODE_FEUD;
            1
        }
    };
    let life = crate::effects::effective_player_stats(&victim, &world.data.skills).life_max;
    victim.life = life;
    let (name, map_id) = (victim.name.clone(), victim.map.clone());
    world.maps.get_mut(&map_id).expect("his map").pk_mode = map_mode;
    let target_id = crate::world::player_entity_id(&name);
    let striker = pet(&mut world, &map_id);
    (striker.x, striker.y) = (victim.x, victim.y);
    striker.owner_name = OTHER.into();
    striker.owned_target_id = target_id.clone();
    striker.state = EntityState::Attack;
    let attack = OwnedSummonAttack {
        owner_name: OTHER.into(),
        map_id: map_id.clone(),
        summon_id: striker.id.clone(),
        target_id,
        target_kind: EntityKind::Player,
        target_player: name.clone(),
    };
    world.online.insert(name.clone(), victim);
    world.online.insert(OTHER.into(), owner);
    let blows = (0..BLOWS).map(|_| {
        let hit = crate::combat::prepare_owned_summon_pvp_hit(&world, &attack);
        hit.expect("they may fight").damage
    });
    let hardest = blows.max().unwrap_or(0);
    world.online.remove(OTHER);
    pet(&mut world, &map_id).owner_name = name;
    f64::from(hardest) * 100.0 / f64::from(life)
}

#[tokio::test]
async fn one_blow_of_a_pet_takes_at_most_a_twentieth_of_a_players_life() {
    // Arrange
    let without = PetRules {
        most_player_life_pct: 100,
        ..PetRules::default()
    };
    let mut blows = Vec::new();

    // Act
    for (profession, gear) in CLASSES {
        for enchant in [8, 16] {
            let mut sim = dressed(profession, gear, enchant).await;
            for stars in [11, 16] {
                let brought = Pet {
                    level: 120,
                    stars,
                    aptitude: 6,
                };
                sim.bring(Some(&brought)).await.expect("the pet");
                for how in [Fight::Duel, Fight::Hunt] {
                    let bare = hardest_blow(&sim, how, without).await;
                    let now = hardest_blow(&sim, how, PetRules::default()).await;
                    println!("{profession}+{enchant} pet {stars} {how:?}: {bare:.0}% -> {now:.1}%");
                    blows.push((profession, enchant, stars, bare, now));
                }
            }
        }
    }

    // Assert: the rule is needed everywhere, and kept.
    let kept = |&(.., bare, now): &(_, _, _, f64, f64)| bare > 5.0 && now <= 5.0 && now > 4.5;
    assert!(blows.iter().all(kept), "{blows:?}");
}

/// Every creature a player can summon by a skill, at the skill's last level.
/// Those from items are far weaker.
async fn creatures(sim: &Sim) -> Vec<NpcTemplate> {
    let world = sim.world.lease().await;
    let player = &sim.hero.player;
    let creature = |number: &str| {
        let id = format!("道家/咒术/{number}");
        let skill = world.data.skills.get_by_id(&id).expect("a summon skill");
        let level = skill.levels.last().expect("a level");
        let learned = u8::try_from(skill.levels.len()).expect("few levels");
        let (map, x, y) = (&player.map, player.x, player.y);
        let intent = crate::summons::resolve_player_skill_intent(
            OTHER, 120, map, x, y, 0, skill, level, learned,
        );
        intent.expect("a creature").template
    };
    ["001", "003", "006", "008", "015"].map(creature).into()
}

#[tokio::test]
async fn a_summoned_creature_needs_no_rule_of_its_own() {
    // Arrange
    let mut blows = Vec::new();

    // Act
    for (profession, gear) in CLASSES {
        for enchant in [8, 16] {
            let sim = dressed(profession, gear, enchant).await;
            for creature in creatures(&sim).await {
                let (name, map) = (creature.name.clone(), &sim.hero.player.map);
                let mut world = sim.world.lease().await;
                let striker = pet(&mut world, map);
                (striker.entity_kind, striker.template) = (EntityKind::Summon, Arc::new(creature));
                drop(world);
                let blow = hardest_blow(&sim, Fight::Duel, PetRules::default()).await;
                println!("{profession}+{enchant} {name}: {blow:.1}%");
                blows.push((profession, enchant, name, blow));
            }
        }
    }

    // Assert: otherwise it belongs into the rules of the pets.
    assert!(blows.iter().all(|(.., blow)| *blow <= 10.0), "{blows:?}");
}
