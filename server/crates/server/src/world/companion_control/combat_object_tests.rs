//! Plain-click pet engagement. `GameMain.cpp:686` stores the clicked object in
//! `m_Spc.m_Object` before the owner walks; the owner's TYPE_PET/TYPE_SMN AI
//! (`KmNpc.cpp:1137-1146`) adopts it while idle and runs/attacks at once.
use super::test_scene as scene;
use crate::world::{tick_once, World};
use xlqy3_shared::models::{EntityInteraction, EntityState, PlayerState};

fn online(world: &mut World, player: &PlayerState) {
    world.online.insert(player.name.clone(), player.clone());
}

async fn pet_after_tick(world: World) -> (String, EntityState, u16) {
    let world = crate::world::share(world);
    tick_once(&world).await;
    let world = world.lease().await;
    let pet = world.maps["test"].find_npc("pet").unwrap();
    (pet.owned_target_id.clone(), pet.state, pet.x)
}

#[tokio::test]
async fn clicking_a_monster_sends_the_idle_pet_before_the_owner_arrives() {
    // Arrange
    let (mut world, mut player, target) = scene();
    online(&mut world, &player);
    // Act
    let selected = world.set_combat_object(&mut player, "test", &target);
    // Assert: selection only; the owner neither moves nor starts swinging.
    assert!(selected);
    assert_eq!(world.online["owner"].combat_object, target);
    assert!(player.basic_attack_target.is_empty());
    let (pet_target, state, _) = pet_after_tick(world).await;
    assert_eq!(pet_target, target);
    assert_eq!(state, EntityState::Run);
    assert_eq!((player.x, player.y), (160, 80));
}

#[tokio::test]
async fn without_a_combat_object_the_pet_stays_with_its_owner() {
    // Arrange
    let (mut world, player, _) = scene();
    online(&mut world, &player);
    // Act
    let (pet_target, state, x) = pet_after_tick(world).await;
    // Assert
    assert!(pet_target.is_empty());
    assert_eq!((state, x), (EntityState::Stand, 160));
}

#[tokio::test]
async fn a_pet_in_range_of_the_clicked_monster_attacks_it_immediately() {
    // Arrange
    let (mut world, mut player, target) = scene();
    online(&mut world, &player);
    world
        .maps
        .get_mut("test")
        .unwrap()
        .npcs
        .iter_mut()
        .find(|npc| npc.id == "pet")
        .unwrap()
        .x = 300;
    world.set_combat_object(&mut player, "test", &target);
    // Act
    let (pet_target, state, _) = pet_after_tick(world).await;
    // Assert: `X <= 80 && Y <= 40` reaches `DoAttack` in the same pass.
    assert_eq!(pet_target, target);
    assert_eq!(state, EntityState::Attack);
}

#[test]
fn non_combat_clicks_and_invalid_owners_clear_the_combat_object() {
    for case in 0..5 {
        // Arrange
        let (mut world, mut player, target) = scene();
        player.combat_object = "previous".into();
        online(&mut world, &player);
        let mut map = "test";
        let mut id = target.as_str();
        match case {
            0 => id = "",
            1 => id = "pet",
            2 => {
                world.maps.get_mut("test").unwrap().npcs[0].interaction = EntityInteraction::Talk;
            }
            3 => map = "stale-map",
            _ => player.dead = true,
        }
        // Act
        let selected = world.set_combat_object(&mut player, map, id);
        // Assert
        assert!(!selected);
        assert!(player.combat_object.is_empty());
        assert!(world.online["owner"].combat_object.is_empty());
    }
}

fn pet_mut<'a>(world: &'a mut World, id: &str) -> &'a mut xlqy3_shared::models::NpcInstance {
    world
        .maps
        .get_mut("test")
        .unwrap()
        .npcs
        .iter_mut()
        .find(|npc| npc.id == id)
        .unwrap()
}

/// The owner clicks the monster, then clicks the ground to retreat before the
/// one-second owned-AI pass: the ground click clears only the owner's
/// `m_Object` (`GameMain.cpp:667`), and the pet adopted the monster on the
/// frame after the click (`KmNpc.cpp:1136-1146`).
#[tokio::test]
async fn the_pet_engages_the_clicked_monster_after_the_owner_retreats() {
    // Arrange
    let (mut world, mut player, target) = scene();
    online(&mut world, &player);
    world.set_combat_object(&mut player, "test", &target);
    world.set_combat_object(&mut player, "test", "");
    player.x = 96;
    online(&mut world, &player);
    // Act
    let (pet_target, state, _) = pet_after_tick(world).await;
    // Assert
    assert!(player.combat_object.is_empty());
    assert_eq!(pet_target, target);
    assert_eq!(state, EntityState::Run);
}

#[tokio::test]
async fn the_pet_drops_the_target_once_the_owner_is_beyond_the_fighting_leash() {
    // Arrange
    let (mut world, mut player, target) = scene();
    online(&mut world, &player);
    world.set_combat_object(&mut player, "test", &target);
    world.set_combat_object(&mut player, "test", "");
    // The monster stands at x = 352; the owner is gone past 352 + 2400.
    player.x = 352 + 2_401;
    pet_mut(&mut world, "pet").x = 380;
    online(&mut world, &player);
    // Act
    let (pet_target, state, _) = pet_after_tick(world).await;
    // Assert
    assert!(pet_target.is_empty());
    assert_ne!(state, EntityState::Attack);
}

#[tokio::test]
async fn the_pet_drops_the_target_when_it_dies() {
    // Arrange
    let (mut world, mut player, target) = scene();
    online(&mut world, &player);
    world.set_combat_object(&mut player, "test", &target);
    let monster = pet_mut(&mut world, &target);
    monster.hp = 0;
    monster.state = EntityState::Dead;
    // Act
    let (pet_target, _, _) = pet_after_tick(world).await;
    // Assert
    assert!(pet_target.is_empty());
}

#[test]
fn a_pet_already_fighting_goes_for_the_monster_its_owner_clicks() {
    // Arrange: the source filled only an idle companion (`if (!m_Object)`).
    let (mut world, mut player, target) = scene();
    online(&mut world, &player);
    let mut other = pet_mut(&mut world, &target).clone();
    other.id = "other-monster".into();
    world.maps.get_mut("test").unwrap().npcs.push(other);
    pet_mut(&mut world, "pet").owned_target_id = "other-monster".into();
    // Act
    world.set_combat_object(&mut player, "test", &target);
    // Assert
    assert_eq!(pet_mut(&mut world, "pet").owned_target_id, target);
    assert_eq!(pet_mut(&mut world, "summon").owned_target_id, target);
}

#[test]
fn a_pet_fighting_a_monster_is_not_called_away_by_a_click_on_a_player() {
    // Arrange
    let (mut world, mut player, target) = scene();
    online(&mut world, &player);
    let rival = PlayerState {
        name: "rival".into(),
        x: 200,
        ..player.clone()
    };
    online(&mut world, &rival);
    pet_mut(&mut world, "pet").owned_target_id.clone_from(&target);
    // Act
    world.set_combat_object(&mut player, "test", "entity/player/rival");
    // Assert
    assert_eq!(pet_mut(&mut world, "pet").owned_target_id, target);
    assert_eq!(
        pet_mut(&mut world, "summon").owned_target_id,
        "entity/player/rival"
    );
}

#[test]
fn only_the_owners_living_companions_adopt_the_click() {
    // Arrange
    let (mut world, mut player, target) = scene();
    online(&mut world, &player);
    // Act
    world.set_combat_object(&mut player, "test", &target);
    // Assert
    for id in ["other-pet", "dead-pet", "dying-pet"] {
        assert_ne!(pet_mut(&mut world, id).owned_target_id, target, "{id}");
    }
    assert_eq!(pet_mut(&mut world, "pet").owned_target_id, target);
}
