//! Build-time: where NPCs, monsters and quest materials are, for 自动寻路 and
//! 自动任务. Compiled from `data/` so the phone never parses these files.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use serde_json::Value;

/// Name -> map -> points. An empty list means anywhere on the map.
type Places = BTreeMap<String, BTreeMap<String, BTreeSet<(i64, i64)>>>;

fn rows(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn add(places: &mut Places, name: &str, map: &str, point: Option<(i64, i64)>) {
    if name.is_empty() || map.is_empty() {
        return;
    }
    let points =
        places.entry(name.to_owned()).or_default().entry(map.to_owned()).or_default();
    points.extend(point);
}

fn point(x: &Value, y: &Value) -> Option<(i64, i64)> {
    Some((x.as_i64()?, y.as_i64()?)).filter(|(x, y)| *x >= 0 && *y >= 0)
}

pub fn write(repo_root: &Path, output: &Path) {
    let read = |name: &str| {
        let path = repo_root.join("data").join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        super::read_json(&path)
    };
    let fixed = read("monsters/by_map.json");
    let quest_spawns = read("monsters/quest_target_spawns.json");
    let populations = read("monsters/populations.json");
    let drops = read("monsters/source_drops.json");
    let gathering = read("gathering/catalogue.json");
    let objectives = read("tasks/task_objectives.json");
    let portals = read("maps/interactions/catalogue.json");
    let grounds = read("maps/obstacles/catalogue.json");

    let (mut npcs, mut monsters) = (Places::new(), Places::new());
    for (map, entries) in fixed.as_object().expect("by_map") {
        for entry in rows(entries) {
            let name = entry["name"].as_str().unwrap_or_default();
            let point = point(&entry["x"], &entry["y"]);
            match entry["interaction"].as_str() {
                Some("Talk") => add(&mut npcs, name, map, point),
                Some("PassiveAttack" | "ActiveAttack") => add(&mut monsters, name, map, point),
                _ => {}
            }
        }
    }
    for group in rows(&quest_spawns["groups"]) {
        let first = &group["positions"][0];
        add(
            &mut monsters,
            group["name"].as_str().unwrap_or_default(),
            group["map"].as_str().unwrap_or_default(),
            point(&first[0], &first[1]),
        );
    }
    for row in rows(&populations["rows"]) {
        add(
            &mut monsters,
            row["name"].as_str().unwrap_or_default(),
            row["map_name"].as_str().unwrap_or_default(),
            None,
        );
    }

    // Quest materials only: which monster drops them, or which node gives them.
    let wanted: BTreeSet<&str> = rows(&objectives["tasks"])
        .flat_map(|task| rows(&task["steps"]))
        .flat_map(|step| rows(&step["requirements"]))
        .filter_map(|requirement| requirement["name"].as_str())
        .collect();
    let mut sources = BTreeSet::new();
    for section in rows(&drops["task_sections"]).chain(rows(&drops["drop_sections"])) {
        let from = section["name"].as_str().unwrap_or_default();
        for row in rows(&section["rows"]) {
            let item = row["item_name"].as_str().unwrap_or_default();
            if wanted.contains(item) && monsters.contains_key(from) {
                sources.insert((item, from, false));
            }
        }
    }
    let mut nodes = BTreeSet::new();
    for table in rows(&gathering["categories"]).flat_map(|category| rows(&category["tables"])) {
        let from = table["name"].as_str().unwrap_or_default();
        nodes.insert(from);
        for entry in rows(&table["entries"]) {
            let item = entry["name"].as_str().unwrap_or_default();
            if wanted.contains(item) && monsters.contains_key(from) {
                sources.insert((item, from, true));
            }
        }
    }

    let mut out = String::new();
    for (table, places) in [("NPC_PLACES", &npcs), ("MONSTER_PLACES", &monsters)] {
        writeln!(out, "pub(super) static {table}: &[(&str, &str, i32, i32)] = &[").unwrap();
        for (name, maps) in places {
            for (map, points) in maps {
                if points.is_empty() {
                    writeln!(out, "    ({name:?}, {map:?}, -1, -1),").unwrap();
                }
                for (x, y) in points {
                    writeln!(out, "    ({name:?}, {map:?}, {x}, {y}),").unwrap();
                }
            }
        }
        out.push_str("];\n");
    }
    out.push_str("/// Item, what gives it, and whether that is a gathering node.\n");
    out.push_str("pub(super) static ITEM_SOURCES: &[(&str, &str, bool)] = &[\n");
    for (item, from, node) in &sources {
        writeln!(out, "    ({item:?}, {from:?}, {node}),").unwrap();
    }
    out.push_str("];\npub(super) static GATHER_NODES: &[&str] = &[\n");
    for node in &nodes {
        writeln!(out, "    {node:?},").unwrap();
    }
    out.push_str("];\npub(super) static PORTALS: &[(&str, i32, i32, &str, bool)] = &[\n");
    for region in rows(&portals["regions"]) {
        if region["action_kind"] != "transition" {
            continue;
        }
        let (Some(map), Some(to)) = (region["map"].as_str(), region["destination"]["map"].as_str())
        else {
            continue;
        };
        let quad: Vec<_> = rows(&region["quad"]).collect();
        assert_eq!(quad.len(), 4, "portal {map}: quad must have four points");
        let mean = |axis: usize| {
            quad.iter().map(|point| point[axis].as_i64().expect("quad point")).sum::<i64>() / 4
        };
        let gated = region["requirements"].as_object().is_some_and(|needs| !needs.is_empty());
        writeln!(out, "    ({map:?}, {}, {}, {to:?}, {gated}),", mean(0), mean(1)).unwrap();
    }
    out.push_str("];\n/// City ground, as top, left, bottom and right corner: the server puts no\n");
    out.push_str("/// wandering monsters there.\n");
    out.push_str("pub(super) static CITIES: &[(&str, [(f32, f32); 4])] = &[\n");
    for map in rows(&grounds["maps"]) {
        let corners: Vec<(i64, i64)> = rows(&map["city_quad"])
            .filter_map(|corner| point(&corner[0], &corner[1]))
            .collect();
        let (Some(top), Some(left), Some(bottom), Some(right)) = (
            corners.iter().min_by_key(|corner| corner.1),
            corners.iter().min_by_key(|corner| corner.0),
            corners.iter().max_by_key(|corner| corner.1),
            corners.iter().max_by_key(|corner| corner.0),
        ) else {
            continue;
        };
        if top.1 == bottom.1 {
            continue;
        }
        write!(out, "    ({:?}, [", map["name"].as_str().expect("map name")).unwrap();
        for (x, y) in [top, left, bottom, right] {
            write!(out, "({x}.0, {y}.0), ").unwrap();
        }
        out.push_str("]),\n");
    }
    out.push_str("];\n");
    std::fs::write(output.join("guide_places.rs"), out).expect("write guide_places.rs");
}
