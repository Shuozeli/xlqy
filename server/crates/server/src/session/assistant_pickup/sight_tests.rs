//! The assistant gets nothing from beyond its sight, whatever the client has.
use super::observe;
use crate::assistant::{sight, ActivityKind, Runtime, TargetLease};
use crate::session::assistant_scenarios::setup;
use crate::world::{floor_item_view, load_maps_lazy, SessionVisibility, World};
use rand::{rngs::StdRng, Rng, SeedableRng};
use xlqy3_shared::models::{ItemSlot, PlayerState};

const NAME: &str = "看客";

fn standing_at(map: &str, x: u16, y: u16) -> PlayerState {
    PlayerState {
        name: NAME.into(),
        map: map.into(),
        x,
        y,
        ..Default::default()
    }
}

/// A map with its own population, and a client that was sent all it can be.
fn sent_everything(world: &World, player: &PlayerState) -> SessionVisibility {
    let view = world.client_view(&player.map, player.x, player.y);
    let npcs = world.visible_entities_in(&player.map, &view, NAME);
    let items = world.maps[&player.map].floor_items.iter().map(floor_item_view);
    SessionVisibility::new_with_items(NAME, &player.map, view, &npcs, &items.collect::<Vec<_>>())
}

#[test]
fn nothing_from_beyond_the_sight_reaches_a_decision() {
    // Arrange
    let mut world = setup::build_world(&[]).unwrap();
    load_maps_lazy(&mut world, &setup::data_dir()).unwrap();
    let mut rng = StdRng::seed_from_u64(20_261_230);
    let (mut decided_on, mut only_sent, mut held) = (0, 0, 0);
    for map in ["太湖", "仙霞岭", "花雨洞二层"] {
        world.ensure_map_populated(map);
        for _ in 0..1_500 {
            let npcs = &world.maps[map].npcs;
            let npc = &npcs[rng.gen_range(0..npcs.len())];
            let player = standing_at(map, npc.x, npc.y);
            // Best one just out of sight.
            let after = (npcs.iter())
                .find(|npc| (572..620).contains(&player.x.abs_diff(npc.x)))
                .map_or(String::new(), |npc| npc.id.clone());
            let far = |at: u16, rng: &mut StdRng| at.saturating_add(rng.gen_range(0..1_200));
            let (x, y) = (far(player.x, &mut rng), far(player.y, &mut rng));
            let item = ItemSlot { name: "铁矿石".into(), quantity: 1, ..Default::default() };
            world.maps.get_mut(map).unwrap().drop_item(item, x, y, String::new());
            let runtime = world.assistant_runtimes.entry(NAME.into());
            let runtime = runtime.or_insert_with(Runtime::default);
            runtime.target = Some(TargetLease {
                entity_id: after.clone(),
                activity: ActivityKind::Combat,
                acquired_at_ms: 0,
                last_observed_at_ms: 0,
            });
            let visibility = sent_everything(&world, &player);

            // Act
            let observed = observe(&player, &world, &visibility);

            // Assert
            for target in &observed.targets {
                let (dx, dy) = (player.x.abs_diff(target.x), player.y.abs_diff(target.y));
                let is_held = target.entity_id == after && dx <= 628 && dy <= 471;
                assert!(dx <= 571 && dy <= 429 || is_held, "{map}: {dx}, {dy} {target:?}");
                held += usize::from(dx > 571 || dy > 429);
            }
            decided_on += observed.targets.len();
            only_sent += visibility
                .source_npc_ids(map)
                .filter_map(|id| world.maps[map].find_npc(id))
                .filter(|npc| !world.assistant_sight.holds(&player, npc.x, npc.y))
                .count();
        }
    }
    // There was enough to see, and enough that must not be seen.
    assert!(decided_on > 5_000 && only_sent > 5_000 && held > 0, "{decided_on} {only_sent} {held}");
}

#[test]
fn what_it_is_after_is_lost_when_it_leaves_the_sight() {
    // Arrange
    let mut world = setup::build_world(&[]).unwrap();
    load_maps_lazy(&mut world, &setup::data_dir()).unwrap();
    world.ensure_map_populated("太湖");
    let id = world.maps["太湖"].npcs[0].id.clone();
    let player = standing_at("太湖", 3_000, 3_000);

    // Act
    let places = [3_571, 3_628, 3_629, 3_900].map(|x| {
        let npc = world.maps.get_mut("太湖").unwrap().find_npc_mut(&id).unwrap();
        (npc.x, npc.y) = (x, 3_000);
        sight::where_is(&world, &player, &id)
    });

    // Assert
    assert_eq!(places, [Some((3_571, 3_000)), Some((3_628, 3_000)), None, None]);
}
