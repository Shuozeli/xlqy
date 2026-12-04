//! 画面缩放 edge visibility on production maps: with the camera clamped at a
//! map edge or corner, everything inside the client's view at 50/60/70% is
//! introduced (snapshot and later spawn), nearby motion still reaches it, and
//! the assistant's source `m_NpcList` stays the player-centred box.

use std::path::Path;

use rand::SeedableRng;
use xlqy3_shared::models::{EntityKind, NpcView, S2cMsg};

use super::{
    load_npc_templates, npc_view, ClientView, MapInstance, SessionVisibility,
    SourceMapNpcCatalogue, World, SOURCE_NPC_VIEW_WIDTH,
};

const MAPS: [&str; 3] = ["杭州城", "天目山", "小比武场"];
const ZOOMS: [u16; 3] = [50, 60, 70];
const VIEWER: &str = "边缘观察者";

fn production_world() -> World {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let templates = load_npc_templates(&data_dir).expect("load templates");
    let passability = crate::passability::PassabilityMap::load(&data_dir);
    let mut world = World::new(
        templates,
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().source_map_npcs =
        SourceMapNpcCatalogue::load(&data_dir).expect("load catalogue");
    let mut rng = rand::rngs::StdRng::seed_from_u64(11);
    for map_name in MAPS {
        let npcs = world
            .data
            .source_map_npcs
            .instantiate_map(
                map_name,
                &world.data.npc_templates,
                &world.data.passability,
                false,
                &mut rng,
            )
            .unwrap_or_default();
        let mut map = MapInstance::new(map_name.to_string());
        map.npcs = npcs;
        world.maps.insert(map_name.to_string(), map);
    }
    world
}

/// Player positions 40 px inside every edge midpoint and every corner.
fn edge_positions(width: u16, height: u16) -> Vec<(&'static str, u16, u16)> {
    let (l, t, r, b) = (40, 40, width - 40, height - 40);
    let (mx, my) = (width / 2, height / 2);
    vec![
        ("left", l, my),
        ("right", r, my),
        ("top", mx, t),
        ("bottom", mx, b),
        ("top-left", l, t),
        ("top-right", r, t),
        ("bottom-left", l, b),
        ("bottom-right", r, b),
    ]
}

/// Probe actors just inside the four corners and four edge midpoints of the
/// client's visible rectangle: the far strip is where the gap was.
fn probe_points(rect: (f64, f64, f64, f64)) -> Vec<(u16, u16)> {
    let (left, top, right, bottom) = rect;
    let xs = [left + 2.0, (left + right) / 2.0, right - 2.0];
    let ys = [top + 2.0, (top + bottom) / 2.0, bottom - 2.0];
    let mut points = Vec::new();
    for x in xs {
        for y in ys {
            points.push((x.max(0.0) as u16, y.max(0.0) as u16));
        }
    }
    points
}

fn inside(rect: (f64, f64, f64, f64), x: u16, y: u16) -> bool {
    let (left, top, right, bottom) = rect;
    (left..right).contains(&f64::from(x)) && (top..bottom).contains(&f64::from(y))
}

/// Add probe NPCs (copies of a production NPC) at `points`; returns the
/// population length before them so the caller can drop them again.
fn add_probes(world: &mut World, map: &str, points: &[(u16, u16)]) -> usize {
    let template = world.maps["杭州城"].npcs[0].clone();
    let npcs = &mut world.maps.get_mut(map).unwrap().npcs;
    let before = npcs.len();
    for (index, &(x, y)) in points.iter().enumerate() {
        let mut probe = template.clone();
        probe.id = format!("entity/probe/{index}");
        probe.spawn_id = format!("probe/{index}");
        probe.x = x;
        probe.y = y;
        npcs.push(probe);
    }
    before
}

fn far_player(x: u16, y: u16, template: &NpcView) -> NpcView {
    let mut player = template.clone();
    player.id = crate::world::player_entity_id("远处玩家");
    player.name = "远处玩家".into();
    player.entity_kind = EntityKind::Player;
    player.x = x;
    player.y = y;
    player
}

#[test]
fn clamped_camera_view_at_every_edge_and_corner_is_fully_introduced() {
    // Arrange
    let mut world = production_world();
    let mut failures = Vec::new();
    let mut checked = 0usize;

    for map in MAPS {
        let size = world
            .data
            .passability
            .world_size(map)
            .unwrap_or_else(|| panic!("{map} has an obstacle grid"));
        let (width, height) = (size.width as u16, size.height as u16);
        for (edge, x, y) in edge_positions(width, height) {
            for zoom in ZOOMS {
                let rect = ClientView::at(Some(size), x, y).camera_rect(zoom);
                let points = probe_points(rect);
                let population = add_probes(&mut world, map, &points);
                let probed = &world;

                // Act: the introduction snapshot a refresh sends here.
                let npcs = probed.visible_entities_at(map, x, y, VIEWER);
                let items = probed.visible_floor_items_at(map, x, y);
                let view = probed.client_view(map, x, y);
                let mut visibility = SessionVisibility::new_with_items(VIEWER, map, view, &[], &[]);
                let snapshot = visibility.replace_with_items(map, view, &npcs, &items);

                // Assert: every production or probe NPC inside the view.
                let S2cMsg::NpcVisibility { npcs: sent, .. } = snapshot else {
                    panic!("snapshot is a near list");
                };
                for npc in &probed.maps[map].npcs {
                    checked += 1;
                    if inside(rect, npc.x, npc.y) && !sent.iter().any(|v| v.id == npc.id) {
                        failures.push(format!(
                            "{map} {edge} ({x},{y}) {zoom}%: {} at ({},{}) not introduced",
                            npc.id, npc.x, npc.y
                        ));
                    }
                }
                world.maps.get_mut(map).unwrap().npcs.truncate(population);
            }
        }
    }

    assert!(checked > 10_000, "only {checked} entity checks ran");
    assert!(
        failures.is_empty(),
        "{} gaps:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn far_strip_spawns_and_player_motion_reach_a_clamped_viewer() {
    // Arrange
    let world = production_world();
    let mut failures = Vec::new();
    for map in MAPS {
        let size = world
            .data
            .passability
            .world_size(map)
            .expect("obstacle grid");
        let (width, height) = (size.width as u16, size.height as u16);
        let template = npc_view(&world.maps["杭州城"].npcs[0]);
        for (edge, x, y) in edge_positions(width, height) {
            let view = world.client_view(map, x, y);
            let rect = view.camera_rect(50);
            for (index, (px, py)) in probe_points(rect).into_iter().enumerate() {
                let mut visibility = SessionVisibility::new_with_items(VIEWER, map, view, &[], &[]);
                let mut spawned = template.clone();
                spawned.id = format!("entity/probe/spawn/{index}");
                spawned.x = px;
                spawned.y = py;
                let player = far_player(px, py, &template);

                // Act: a later spawn, then a nearby player's run.
                let spawn =
                    visibility.filter_map_event(S2cMsg::NpcSpawned { npc: spawned }, map, x, y);
                let introduced = visibility.filter_map_event(
                    S2cMsg::NpcSpawned {
                        npc: player.clone(),
                    },
                    map,
                    x,
                    y,
                );
                let run = visibility.filter_map_event(
                    S2cMsg::PlayerRun {
                        id: player.id.clone(),
                        x: px,
                        y: py,
                        dest_x: px,
                        dest_y: py,
                        speed: 9,
                    },
                    map,
                    x,
                    y,
                );

                // Assert
                if spawn.is_none() || introduced.is_none() || run.is_none() {
                    failures.push(format!(
                        "{map} {edge} ({x},{y}): probe ({px},{py}) spawn {} player {} run {}",
                        spawn.is_some(),
                        introduced.is_some(),
                        run.is_some()
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} gaps:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn assistant_near_list_stays_the_source_player_box_at_a_corner() {
    // Arrange: a viewer in the top-left corner of 杭州城. One NPC sits in the
    // far strip that only the zoomed camera shows, one inside the source box.
    let world = production_world();
    let map = "杭州城";
    let (x, y) = (40, 40);
    let template = npc_view(&world.maps[map].npcs[0]);
    let mut far = template.clone();
    far.id = "entity/probe/far-strip".into();
    (far.x, far.y) = (40 + SOURCE_NPC_VIEW_WIDTH + 300, 600);
    let mut near = template.clone();
    near.id = "entity/probe/source-box".into();
    (near.x, near.y) = (500, 300);
    let view = world.client_view(map, x, y);

    // Act
    let visibility =
        SessionVisibility::new_with_items(VIEWER, map, view, &[far.clone(), near.clone()], &[]);

    // Assert: the client gets both; the assistant scans only the source box.
    assert!(view.introduces(far.x, far.y));
    assert!(!view.source_introduces(far.x, far.y));
    assert!(visibility.wire_visible(map, &far.id));
    assert!(!visibility.source_npc_visible(map, &far.id));
    assert!(visibility.source_npc_visible(map, &near.id));
}

#[test]
fn view_box_is_the_source_box_away_from_edges() {
    // Arrange
    let world = production_world();

    // Act
    let view = world.client_view("杭州城", 10_000, 9_000);

    // Assert
    assert_eq!((view.centre_x, view.centre_y), (10_000, 9_000));
    assert_eq!(view.camera_rect(50), (9_200.0, 8_400.0, 10_800.0, 9_600.0));
}

#[test]
fn view_box_shifts_to_the_clamped_50_percent_camera_at_a_corner() {
    // Arrange
    let world = production_world();
    let size = world.data.passability.world_size("杭州城").expect("grid");

    // Act
    let top_left = world.client_view("杭州城", 40, 40);
    let bottom_right = world.client_view("杭州城", size.width as u16 - 40, size.height as u16 - 40);

    // Assert: 800 x 600 half extents at 50%, clamped into the map.
    assert_eq!((top_left.centre_x, top_left.centre_y), (800, 600));
    assert_eq!(
        (bottom_right.centre_x, bottom_right.centre_y),
        (size.width as u16 - 800, size.height as u16 - 600)
    );
    assert_eq!(top_left.camera_rect(50), (0.0, 0.0, 1_600.0, 1_200.0));
    assert_eq!(top_left.camera_rect(70).2.round(), 1_143.0);
}
