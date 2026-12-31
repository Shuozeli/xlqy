//! Schedule-order snapshot.
//!
//! Bevy does not check system order at compile time, so module moves can
//! silently reorder systems. This test builds the registered plugins in a
//! bare `App`, records each schedule's flattened system dependency graph
//! (sets collapsed, sync points removed), and compares its transitive
//! reduction with `schedule_snapshot.txt`. The reduction is unique for a
//! DAG, so registration order and module paths do not affect it, while any
//! added, removed, or reordered constraint does — including pairs that are
//! deliberately unordered today (no path between them).
//!
//! Regenerate after an intentional schedule change with
//! `XLQY_UPDATE_SCHEDULE_SNAPSHOT=1 cargo test schedule_order`.

use std::collections::{BTreeSet, HashMap, HashSet};

use bevy::ecs::schedule::{ApplyDeferred, NodeId, ScheduleGraph, SystemKey};
use bevy::prelude::*;

const SNAPSHOT_PATH: &str = "src/game_render/frame_schedule/schedule_snapshot.txt";

/// Systems contained (transitively) in a hierarchy node.
fn member_systems(graph: &ScheduleGraph, node: NodeId) -> Vec<SystemKey> {
    let hierarchy = graph.hierarchy().graph();
    let mut systems = Vec::new();
    let mut stack = vec![node];
    let mut seen = HashSet::new();
    while let Some(current) = stack.pop() {
        if !seen.insert(current) {
            continue;
        }
        match current {
            NodeId::System(key) => systems.push(key),
            NodeId::Set(_) => stack.extend(hierarchy.neighbors(current)),
        }
    }
    systems
}

/// `a.pipe(b)` runs as one system called `Pipe(a, b)`; it is listed as `a`.
fn first_of_pipe(name: &str) -> &str {
    name.strip_prefix("Pipe(")
        .and_then(|piped| piped.split(',').next())
        .unwrap_or(name)
}

/// Transitive reduction of the flattened order among this crate's systems
/// (sets collapsed the way Bevy flattens them; sync points and engine systems
/// only relay reachability), as sorted text lines.
fn reduced_order(graph: &ScheduleGraph) -> String {
    let is_real = |key: SystemKey| {
        graph.systems.get(key).is_some_and(|system| {
            system.system_type() != std::any::TypeId::of::<ApplyDeferred>()
                && first_of_pipe(&system.name().to_string())
                    .starts_with(env!("CARGO_CRATE_NAME"))
        })
    };
    let mut successors: HashMap<SystemKey, HashSet<SystemKey>> = HashMap::new();
    for (from, to) in graph.dependency().graph().all_edges() {
        let targets = member_systems(graph, to);
        for source in member_systems(graph, from) {
            successors
                .entry(source)
                .or_default()
                .extend(targets.iter().copied());
        }
    }
    let systems: Vec<SystemKey> = graph.systems.iter().map(|(key, _, _)| key).collect();
    let reach: HashMap<SystemKey, HashSet<SystemKey>> = systems
        .iter()
        .map(|&start| {
            let mut seen = HashSet::new();
            let mut stack = vec![start];
            while let Some(node) = stack.pop() {
                for &next in successors.get(&node).into_iter().flatten() {
                    if seen.insert(next) {
                        stack.push(next);
                    }
                }
            }
            (start, seen)
        })
        .collect();
    let name = |key: SystemKey| {
        first_of_pipe(&graph.systems[key].name().shortname().to_string()).to_string()
    };
    let mut names = BTreeSet::new();
    let mut edges = BTreeSet::new();
    for &from in systems.iter().filter(|key| is_real(**key)) {
        names.insert(name(from));
        for &to in reach[&from].iter().filter(|key| is_real(**key)) {
            let implied = reach[&from]
                .iter()
                .any(|middle| *middle != to && reach.get(middle).is_some_and(|r| r.contains(&to)));
            if !implied {
                edges.insert(format!("{} -> {}", name(from), name(to)));
            }
        }
    }
    let mut text = String::new();
    for system in names {
        text.push_str(&format!("system {system}\n"));
    }
    for edge in edges {
        text.push_str(&format!("order {edge}\n"));
    }
    text
}

/// Registers what `main` registers, except `DefaultPlugins` and
/// `ScreenUiPlugin` (egui; its only system, `screen_frame`, runs in
/// `EguiPrimaryContextPass` outside these schedules).
fn snapshot_app() -> App {
    let mut app = App::new();
    // The title shader's material registers itself with the asset server.
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()));
    app.add_plugins((
        crate::game_render::GameRenderPlugin,
        crate::game_ui::GameUiPlugin,
    ));
    crate::register_client_systems(&mut app);
    app
}

fn schedule_snapshot(app: &App) -> String {
    let mut sections: Vec<(String, String)> = app
        .world()
        .resource::<Schedules>()
        .iter()
        .map(|(label, schedule)| (format!("{label:?}"), reduced_order(schedule.graph())))
        .filter(|(_, order)| !order.is_empty())
        .collect();
    sections.sort();
    sections
        .into_iter()
        .map(|(label, order)| format!("[{label}]\n{order}"))
        .collect()
}

#[test]
fn schedule_order_matches_the_recorded_snapshot() {
    // Arrange
    let app = snapshot_app();
    let expected = include_str!("schedule_snapshot.txt");

    // Act
    let actual = schedule_snapshot(&app);

    // Assert
    if std::env::var_os("XLQY_UPDATE_SCHEDULE_SNAPSHOT").is_some() {
        std::fs::write(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT_PATH),
            &actual,
        )
        .expect("write schedule snapshot");
        return;
    }
    assert_eq!(
        actual, expected,
        "system order changed; if intentional, regenerate {SNAPSHOT_PATH}"
    );
}
