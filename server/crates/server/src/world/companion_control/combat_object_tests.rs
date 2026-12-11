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
    assert_eq!(world.online["owner"].attack.combat_object, target);
    assert!(player.attack.basic_attack_target.is_empty());
    let (pet_target, state, _) = pet_after_tick(world).await;
    assert_eq!(pet_target, target);
    assert_eq!(state, EntityState::Run);
    assert_eq!((player.location.x, player.location.y), (160, 80));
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
        player.attack.combat_object = "previous".into();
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
            _ => player.actor.dead = true,
        }
        // Act
        let selected = world.set_combat_object(&mut player, map, id);
        // Assert
        assert!(!selected);
        assert!(player.attack.combat_object.is_empty());
        assert!(world.online["owner"].attack.combat_object.is_empty());
    }
}
