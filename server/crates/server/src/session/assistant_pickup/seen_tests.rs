//! What the assistant sees, checked against the plain definition: every
//! actor and item of the map, minus those its connection does not have.
use super::observe;
use crate::{
    assistant::{self, TargetCapability, WorldObservation},
    session::assistant_scenarios::setup,
    world::{floor_item_view, load_maps_lazy, npc_view, SessionVisibility, World},
};
use rand::{rngs::StdRng, seq::SliceRandom, Rng, SeedableRng};
use xlqy3_shared::models::{
    EntityKind, EntityState, ItemSlot, NpcInstance, PlayerState, S2cMsg,
    SkillEntry,
};

const NAME: &str = "看客";

/// The plain definition: all of the map that is in sight, one by one.
fn by_definition(
    player: &PlayerState,
    world: &World,
    visibility: &SessionVisibility,
) -> WorldObservation {
    let sees = |id: &str| visibility.source_npc_visible(&player.map, id);
    let mut all = assistant::observe_world(player, world, None);
    let (items, mut targets): (Vec<_>, Vec<_>) = (all.targets.into_iter())
        .partition(|target| target.capability == TargetCapability::PickupItem);
    targets.retain(|target| sees(&target.entity_id));
    let list = visibility.source_floor_items(&player.map);
    targets.extend(list.iter().filter_map(|item| {
        let lying = items.iter().find(|target| target.entity_id == item.id);
        lying.cloned()
    }));
    all.targets = targets;
    all.player.capture.capturable.retain(|id| sees(id));
    let npcs = world.maps[&player.map].npcs.iter();
    let npcs: Vec<&NpcInstance> = npcs.filter(|npc| sees(&npc.id)).collect();
    all.player.protection = assistant::protection::observe(player, world, &npcs);
    all.player.pending_resource_target_presence = (player.pending_resource_action.as_ref())
        .map(|pending| (pending.npc_id.clone(), sees(&pending.npc_id)));
    all
}

/// A character who catches, on a map with its own population.
fn arrive(world: &mut World, map: &str) -> PlayerState {
    world.ensure_map_populated(map);
    let catching = (world.data.skills.by_id.values())
        .find(|skill| {
            crate::skills::source_skill_function(skill)
                == Some(crate::skills::SourceSkillFunction::Catch)
        })
        .expect("a catching skill");
    let mut player = PlayerState {
        name: NAME.into(),
        map: map.into(),
        level: 120,
        life: 100,
        life_max: 100,
        ..Default::default()
    };
    player.skills = vec![SkillEntry {
        skill_id: catching.id.clone(),
        name: catching.name.clone(),
        level: 10,
        ..Default::default()
    }]
    .into();
    player.assistant_profile.config.auto_capture = true;
    let at = &world.maps[map].npcs[0];
    (player.x, player.y) = (at.x, at.y);
    world.online.insert(player.name.clone(), player.clone());
    player
}

/// One change of the world, as a frame or somebody else may make it.
fn disturb(world: &mut World, player: &mut PlayerState, rng: &mut StdRng) {
    let map = world.maps.get_mut(&player.map).unwrap();
    let slot = rng.gen_range(0..map.npcs.len());
    match rng.gen_range(0..9) {
        0 => {
            let gone = map.remove_npc_at(slot);
            if gone.owner_name.is_empty() {
                map.push_npc(gone);
            }
        }
        1 => map.npcs[slot].state = EntityState::Dead,
        2 => map.npcs[slot].state = EntityState::Stand,
        3 => map.npcs[slot].target_player = NAME.into(),
        4 => {
            let mut pet = map.npcs[slot].clone();
            pet.id = format!("companion-{}", rng.gen::<u32>());
            pet.entity_kind = *[EntityKind::Pet, EntityKind::Summon].choose(rng).unwrap();
            pet.owner_name = [NAME, "旁人"].choose(rng).unwrap().to_string();
            pet.hp = rng.gen_range(0..2);
            map.push_npc(pet);
        }
        5 => {
            let item = ItemSlot {
                name: "铁矿石".into(),
                quantity: 1,
                ..Default::default()
            };
            let near = |at: u16, rng: &mut StdRng| at.saturating_add(rng.gen_range(0..900));
            let (x, y) = (near(player.x, rng), near(player.y, rng));
            map.drop_item(item, x, y, String::new());
        }
        6 if !map.floor_items.is_empty() => {
            let item = rng.gen_range(0..map.floor_items.len());
            map.floor_items.remove(item);
        }
        _ => {
            let npc = &map.npcs[slot];
            (player.x, player.y) = (npc.x, npc.y);
        }
    }
}

/// What the connection has been told, a little behind the world and in an
/// order of its own; now and then with a team mate from far away.
fn tell(world: &World, player: &PlayerState, rng: &mut StdRng) -> SessionVisibility {
    let view = world.client_view(&player.map, player.x, player.y);
    let mut npcs = world.visible_entities_in(&player.map, &view, NAME);
    npcs.shuffle(rng);
    let map = &world.maps[&player.map];
    let mut items: Vec<_> = map.floor_items.iter().map(floor_item_view).collect();
    items.shuffle(rng);
    let mut visibility =
        SessionVisibility::new_with_items(NAME, &player.map, view, &npcs, &items);
    if rng.gen_bool(0.3) {
        let mut npc = npc_view(map.npcs.choose(rng).unwrap());
        npc.entity_kind = EntityKind::Player;
        visibility.observe_private_event(&S2cMsg::NpcSpawned { npc });
    }
    visibility
}

#[test]
fn the_assistant_sees_what_its_connection_has_in_the_order_of_the_map() {
    // Arrange
    let mut world = setup::build_world(&[]).unwrap();
    load_maps_lazy(&mut world, &setup::data_dir()).unwrap();
    let mut rng = StdRng::seed_from_u64(20_261_230);
    let (mut seen, mut caught, mut items, mut companions) = (0, 0, 0, 0);
    for map in ["太湖", "仙霞岭"] {
        let mut player = arrive(&mut world, map);
        let mut visibility = tell(&world, &player, &mut rng);
        for step in 0..2_000 {
            disturb(&mut world, &mut player, &mut rng);
            if step % 7 == 0 {
                visibility = tell(&world, &player, &mut rng);
            }

            // Act
            let observed = observe(&player, &world, &visibility);

            // Assert
            let expected = by_definition(&player, &world, &visibility);
            assert_eq!(observed.player, expected.player, "{map}, step {step}");
            assert_eq!(observed.targets, expected.targets, "{map}, step {step}");
            assert_eq!(observed.skills, expected.skills, "{map}, step {step}");
            seen += observed.targets.len();
            caught += observed.player.capture.capturable.len();
            let floor = |target: &&_| {
                let target: &assistant::TargetObservation = target;
                target.capability == TargetCapability::PickupItem
            };
            items += observed.targets.iter().filter(floor).count();
            companions += usize::from(observed.player.has_living_companions);
        }
    }
    // Every part of the comparison had something to compare.
    assert!(seen > 10_000 && items > 300, "{seen} {items}");
    assert!(caught > 0 && companions > 0, "{caught} {companions}");
}
