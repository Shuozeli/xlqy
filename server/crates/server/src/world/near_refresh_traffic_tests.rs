//! 画面缩放 near-list refresh cost: walking the production 杭州城 / 天目山
//! populations, compare the source `UpdateNearList` thresholds (512 x 384)
//! with the ones covering the widest (50%) view, in refresh count and encoded
//! `NpcVisibility` bytes. Run with `--nocapture` to print the measurement.
//!
//! Three policies are measured on the same walks:
//! - `source`: the original player-centred box, refreshed after 512 x 384;
//! - `player`: the player-centred box refreshed after 112 x 84 (1e717786c);
//! - `camera`: the production box centred on the clamped 50% camera
//!   (`World::client_view`), refreshed by `SessionVisibility::needs_refresh`.

use std::path::Path;

use rand::SeedableRng;

use super::{
    load_npc_templates, ClientView, MapInstance, SessionVisibility, SourceMapNpcCatalogue, World,
    SOURCE_NEAR_REFRESH_X, SOURCE_NEAR_REFRESH_Y,
};

const SOURCE_THRESHOLDS: (u16, u16) = (512, 384);
const MAPS: [&str; 2] = ["杭州城", "天目山"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Policy {
    Source,
    Player,
    Camera,
}

fn production_world(maps: &[&str]) -> World {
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
    let mut rng = rand::rngs::StdRng::seed_from_u64(7);
    for map_name in maps {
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
            .expect("instantiate map");
        let mut map = MapInstance::new((*map_name).to_string());
        map.npcs = npcs;
        world.maps.insert((*map_name).to_string(), map);
    }
    world
}

fn view(world: &World, policy: Policy, map: &str, x: u16, y: u16) -> ClientView {
    match policy {
        Policy::Source | Policy::Player => ClientView::player_centred(x, y),
        Policy::Camera => world.client_view(map, x, y),
    }
}

/// Refreshes and encoded snapshot bytes for one walk under `policy`.
fn walk_cost(world: &World, map: &str, path: &[(u16, u16)], policy: Policy) -> (usize, usize) {
    let snapshot = |visibility: &mut SessionVisibility, x: u16, y: u16| {
        let view = view(world, policy, map, x, y);
        let npcs = world.visible_entities_in(map, &view, "测量者");
        let items = world.maps[map].floor_item_views_in(&view);
        let message = visibility.replace_with_items(map, view, &npcs, &items);
        xlqy3_shared::encode::encode_s2c(&message).len()
    };
    let (x0, y0) = path[0];
    let mut visibility = SessionVisibility::new_with_items(
        "测量者",
        map,
        view(world, policy, map, x0, y0),
        &[],
        &[],
    );
    let (mut origin, mut refreshes) = (path[0], 0);
    let mut bytes = snapshot(&mut visibility, x0, y0);
    for &(x, y) in &path[1..] {
        let refresh = match policy {
            Policy::Source => {
                origin.0.abs_diff(x) > SOURCE_THRESHOLDS.0
                    || origin.1.abs_diff(y) > SOURCE_THRESHOLDS.1
            }
            Policy::Player | Policy::Camera => visibility.needs_refresh(map, x, y),
        };
        if refresh {
            origin = (x, y);
            refreshes += 1;
            bytes += snapshot(&mut visibility, x, y);
        }
    }
    (refreshes, bytes)
}

fn measure(world: &World, label: &str, walks: &[(&str, Vec<(u16, u16)>)]) -> [(usize, usize); 3] {
    let mut totals = [(0usize, 0usize); 3];
    for (map, path) in walks {
        let costs = [Policy::Source, Policy::Player, Policy::Camera]
            .map(|policy| walk_cost(world, map, path, policy));
        println!(
            "{label} {map}: {}-step walk, source {:?}, player-centred {:?}, camera-centred {:?}",
            path.len(),
            costs[0],
            costs[1],
            costs[2]
        );
        for (total, cost) in totals.iter_mut().zip(costs) {
            *total = (total.0 + cost.0, total.1 + cost.1);
        }
    }
    println!(
        "{label} total (refreshes, bytes): source {:?}, player-centred {:?}, camera-centred {:?}",
        totals[0], totals[1], totals[2]
    );
    totals
}

#[test]
fn zoom_covering_near_refresh_costs_about_four_and_a_half_times_the_source() {
    // Arrange: straight walks across the populated part of each map.
    let world = production_world(&MAPS);
    let mut walks = Vec::new();
    for map in MAPS {
        let npcs = &world.maps[map].npcs;
        let (min_x, max_x) = npcs.iter().fold((u16::MAX, 0), |(lo, hi), npc| {
            (lo.min(npc.x), hi.max(npc.x))
        });
        let (min_y, max_y) = npcs.iter().fold((u16::MAX, 0), |(lo, hi), npc| {
            (lo.min(npc.y), hi.max(npc.y))
        });
        let mid_y = min_y / 2 + max_y / 2;
        let mid_x = min_x / 2 + max_x / 2;
        walks.push((
            map,
            (min_x..=max_x).step_by(8).map(|x| (x, mid_y)).collect(),
        ));
        walks.push((
            map,
            (min_y..=max_y).step_by(4).map(|y| (mid_x, y)).collect(),
        ));
    }

    // Act
    let totals = measure(&world, "interior", &walks);

    // Assert: covering the 50% view refreshes about 4.6x as often (512/112,
    // 384/84) at the same ~5 KB per refresh. Measured 2026-11-25: source 197
    // refreshes / 1.01 MB, 70% cover 301 / 1.53 MB, 50% cover 872 / 4.42 MB
    // (4.37x the source, 2.9x the 70% cover); design doc decision 35. The
    // camera-centred box (decision 36) only differs where these walks touch
    // an edge: measured 837 refreshes / 4.26 MB, 4.22x the source.
    let ratio = totals[2].1 as f64 / totals[0].1.max(1) as f64;
    println!("interior camera-centred / source byte ratio {ratio:.2}");
    assert!(totals[2].0 > totals[0].0);
    assert!(ratio < 5.0, "near-list traffic grew {ratio:.2}x");
}

#[test]
fn edge_walks_refresh_no_more_often_and_carry_the_far_strip() {
    // Arrange: walk each map's whole perimeter 40 px inside the edge, plus
    // one 400 px in (inside the clamp band at 50%): the routes where the
    // camera rests against an edge and the box shifts inward.
    let world = production_world(&MAPS);
    let mut walks = Vec::new();
    for map in MAPS {
        let size = world
            .data
            .passability
            .world_size(map)
            .expect("obstacle grid");
        let (w, h) = (size.width as u16, size.height as u16);
        for inset in [40_u16, 400] {
            let (l, t, r, b) = (inset, inset, w - inset, h - inset);
            let mut perimeter: Vec<(u16, u16)> = (l..r).step_by(8).map(|x| (x, t)).collect();
            perimeter.extend((t..b).step_by(4).map(|y| (r, y)));
            perimeter.extend((l..r).rev().step_by(8).map(|x| (x, b)));
            perimeter.extend((t..b).rev().step_by(4).map(|y| (l, y)));
            walks.push((map, perimeter));
        }
    }

    // Act
    let totals = measure(&world, "edge", &walks);

    // Assert: a camera clamped against an edge does not move across it, so
    // edge walks refresh no more often than the player-centred 112 x 84
    // policy. Each refresh carries more: a player-centred box at an edge is
    // up to half off the map, the shifted box is all map, and the extra
    // actors are exactly the far strip the client draws (the gap this
    // fixes). Measured 2026-11-26 (decision 36): source 788 / 3.55 MB,
    // player-centred 3 464 / 15.5 MB, camera-centred 3 332 / 22.5 MB, i.e.
    // 1.45x the player box and 6.3x the source on these perimeter walks
    // (interior walks stay 4.2x). Bound: no more refreshes, at most 1.6x the
    // player box and 7x the source here.
    let versus_player = totals[2].1 as f64 / totals[1].1.max(1) as f64;
    let versus_source = totals[2].1 as f64 / totals[0].1.max(1) as f64;
    println!(
        "edge camera-centred bytes: {versus_player:.2}x player-centred, {versus_source:.2}x source"
    );
    assert!(
        totals[2].0 <= totals[1].0,
        "camera refreshes {:?} > player {:?}",
        totals[2],
        totals[1]
    );
    assert!(
        versus_player < 1.6,
        "edge traffic grew {versus_player:.2}x over the player box"
    );
    assert!(
        versus_source < 7.0,
        "edge traffic grew {versus_source:.2}x over the source"
    );
}

#[test]
fn refresh_thresholds_cover_the_widest_view() {
    // Arrange + Act: the compile-time thresholds.
    let thresholds = (SOURCE_NEAR_REFRESH_X, SOURCE_NEAR_REFRESH_Y);

    // Assert
    assert_eq!(thresholds, (112, 84));
}
