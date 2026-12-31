//! Build-time: where NPCs, monsters and quest materials are, for the links in
//! quest texts, 自动寻路 and 自动任务. Compiled from `data/` so no client parses
//! these files.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use serde_json::Value;

/// Name -> map -> points. An empty list means anywhere on the map.
type Places = BTreeMap<String, BTreeMap<String, BTreeSet<(i64, i64)>>>;

fn read_json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("failed to parse {}: {error}", path.display()))
}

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
        read_json(&path)
    };
    let fixed = read("monsters/by_map.json");
    let quest_spawns = read("monsters/quest_target_spawns.json");
    let populations = read("monsters/populations.json");
    let drops = read("monsters/source_drops.json");
    let gathering = read("gathering/catalogue.json");
    let objectives = read("tasks/task_objectives.json");
    let portals = read("maps/interactions/catalogue.json");
    let grounds = read("maps/obstacles/catalogue.json");
    let spellings = read("tasks/quest_link_names.json");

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
    link_names(&mut out, repo_root, &npcs, &monsters, &objectives, &drops, &grounds, &spellings);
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
    out.push_str("];\n/// A boat or coach: the map it leaves from, who runs it, where to.\n");
    out.push_str("pub(super) static FERRIES: &[(&str, &str, &str)] = &[\n");
    let ferries: BTreeSet<_> = rows(&portals["npc_portals"])
        .filter(|ferry| ferry["action_kind"] == "transition")
        .filter_map(|ferry| {
            let from = ferry["map"].as_str()?;
            let to = ferry["destination"]["map"].as_str()?;
            Some((from, ferry["provider"].as_str()?, to)).filter(|_| from != to)
        })
        .chain(rows(&spellings["ferries"]).map(|ferry| {
            let field = |key: &str| ferry[key].as_str().unwrap_or_else(|| panic!("ferry: {key}"));
            assert!(
                rows(&portals["npc_portals"]).any(|row| {
                    row["map"] == ferry["map"]
                        && row["provider"] == ferry["person"]
                        && row["script"] == ferry["script"]
                }),
                "quest_link_names.json: {} has no such script",
                field("person")
            );
            (field("map"), field("person"), field("to"))
        }))
        .collect();
    for (from, provider, to) in &ferries {
        assert!(
            npcs.get(*provider).is_some_and(|maps| maps.contains_key(*from)),
            "ferry {provider} does not stand on {from}"
        );
        writeln!(out, "    ({from:?}, {provider:?}, {to:?}),").unwrap();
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

/// The names a quest text may link to, besides people and monsters.
#[allow(clippy::too_many_arguments)]
fn link_names(
    out: &mut String,
    repo_root: &Path,
    npcs: &Places,
    monsters: &Places,
    objectives: &Value,
    drops: &Value,
    grounds: &Value,
    spellings: &Value,
) {
    let maps: BTreeSet<&str> =
        rows(&grounds["maps"]).map(|map| map["name"].as_str().expect("map name")).collect();
    let known = |name: &str| {
        npcs.contains_key(name) || monsters.contains_key(name) || maps.contains(name)
    };
    out.push_str("pub(super) static MAP_NAMES: &[&str] = &[\n");
    for map in &maps {
        writeln!(out, "    {map:?},").unwrap();
    }
    out.push_str("];\n/// Another spelling in a quest text, and the name it stands for.\n");
    out.push_str("pub(super) static OTHER_NAMES: &[(&str, &str)] = &[\n");
    for row in rows(&spellings["names"]) {
        let (text, name) = (row["text"].as_str(), row["name"].as_str());
        let (text, name) = (text.expect("text"), name.expect("name"));
        assert!(known(name), "quest_link_names.json: nothing is called {name}");
        assert!(!known(text), "quest_link_names.json: {text} is a name of its own");
        writeln!(out, "    ({text:?}, {name:?}),").unwrap();
    }
    // 「山羊毛」 is not the animal 山羊.
    let items: BTreeSet<&str> = rows(&objectives["tasks"])
        .flat_map(|task| rows(&task["steps"]))
        .flat_map(|step| rows(&step["requirements"]))
        .filter_map(|requirement| requirement["name"].as_str())
        .chain(
            rows(&drops["task_sections"])
                .chain(rows(&drops["drop_sections"]))
                .flat_map(|section| rows(&section["rows"]))
                .filter_map(|row| row["item_name"].as_str()),
        )
        .chain(rows(&spellings["not_a_place"]).filter_map(Value::as_str))
        .filter(|item| !known(item))
        .filter(|item| {
            npcs.keys().chain(monsters.keys()).any(|name| item.contains(name.as_str()))
                || maps.iter().any(|map| item.contains(map))
        })
        .collect();
    out.push_str("];\n/// Things whose name holds the name of a place or a person.\n");
    out.push_str("pub(super) static THINGS: &[&str] = &[\n");
    for item in &items {
        writeln!(out, "    {item:?},").unwrap();
    }
    // Two people share a name (韩闯 of 杭州城 and of 江陵府): the one whose own
    // talk script has the quest is meant.
    let quests: BTreeSet<&str> = rows(&objectives["tasks"])
        .filter_map(|task| task["id"].as_str().map(str::trim))
        .collect();
    out.push_str("];\n/// Quest, person with namesakes on other maps, the map meant.\n");
    out.push_str("pub(super) static QUEST_MAPS: &[(&str, &str, &str)] = &[\n");
    let mut meant = BTreeSet::new();
    for (name, at) in npcs.iter().filter(|(_, at)| at.len() > 1) {
        for map in at.keys() {
            let path = repo_root.join(format!("data/dialogues/maps/{map}/{name}.json"));
            println!("cargo:rerun-if-changed={}", path.display());
            let Ok(script) = std::fs::read_to_string(&path) else {
                continue;
            };
            meant.extend(
                quests
                    .iter()
                    .filter(|quest| {
                        script.contains(&format!("\\\"{quest}\\\""))
                            || script.contains(&format!("${quest}"))
                    })
                    .map(|quest| (*quest, name.as_str(), map.as_str())),
            );
        }
    }
    for row in rows(&spellings["quest_maps"]) {
        let field = |key: &str| row[key].as_str().unwrap_or_else(|| panic!("quest_maps: {key}"));
        let (quest, name, map) = (field("quest"), field("name"), field("map"));
        assert!(quests.contains(quest), "quest_link_names.json: no quest {quest}");
        assert!(
            npcs.get(name).or_else(|| monsters.get(name)).is_some_and(|at| at.contains_key(map)),
            "quest_link_names.json: {name} is not on {map}"
        );
        meant.insert((quest, name, map));
    }
    for (quest, name, map) in &meant {
        writeln!(out, "    ({quest:?}, {name:?}, {map:?}),").unwrap();
    }
    out.push_str("];\n");
}
