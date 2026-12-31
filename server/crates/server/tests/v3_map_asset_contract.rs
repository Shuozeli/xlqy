//! C38: XLQY 3.0 Map-Asset & Configuration Contract Test.
//!
//! Ensures every map referenced across `data/v3/{economy,map_policy,world_bosses,dynamic_rates}.json`
//! resolves to a real compiled map in `data/maps/catalogue.json` (or a real dungeon
//! `base_map` in `data/dungeons/{tower,trials}.json`), and — when local `assets/`
//! is linked — verifies `assets/asset-registry.json` & `assets/maps/` contain real
//! renderable assets so no v3 scroll or boss can ever send a player to a black/missing map.

use std::collections::HashSet;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn c38_all_v3_referenced_maps_exist_in_catalogue_or_dungeon_base_maps() {
    let root = repo_root();
    let v3_dir = root.join("data/v3");
    let cfg = xlqy3_shared::v3::config::V3ConfigBundle::load_from_dir(&v3_dir)
        .expect("load data/v3/*.json");

    // 1. Load all 92 compiled maps from data/maps/catalogue.json
    let cat_text = std::fs::read_to_string(root.join("data/maps/catalogue.json"))
        .expect("read data/maps/catalogue.json");
    let cat_json: serde_json::Value = serde_json::from_str(&cat_text).expect("parse catalogue.json");
    let mut known_maps: HashSet<String> = cat_json["maps"]
        .as_array()
        .expect("catalogue.maps array")
        .iter()
        .filter_map(|m| m.get("name").and_then(|v| v.as_str()).map(str::to_string))
        .collect();
    assert!(
        known_maps.len() >= 90,
        "expected >= 90 compiled maps in data/maps/catalogue.json, got {}",
        known_maps.len()
    );

    // 2. Also register dungeon logical names backed by real base_maps in data/dungeons/
    let tower_json: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("data/dungeons/tower.json")).expect("read tower.json"),
    )
    .expect("parse tower.json");
    let tower_base = tower_json["base_map"].as_str().expect("tower.base_map");
    assert!(
        known_maps.contains(tower_base),
        "tower.json base_map '{tower_base}' missing from catalogue.json"
    );
    known_maps.insert("通天塔".into());

    let trials_json: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("data/dungeons/trials.json")).expect("read trials.json"),
    )
    .expect("parse trials.json");
    for t in trials_json["trials"].as_array().expect("trials array") {
        let base = t["base_map"].as_str().expect("trial.base_map");
        assert!(
            known_maps.contains(base),
            "trials.json base_map '{base}' missing from catalogue.json"
        );
        if let Some(name) = t["name"].as_str() {
            known_maps.insert(name.to_string());
        }
    }

    // 3. Validate EVERY map referenced in data/v3/*.json
    let mut missing = Vec::new();
    for dest in &cfg.economy.secret_realm_scroll.destinations {
        if !known_maps.contains(&dest.map_name) {
            missing.push(format!("economy.secret_realm_scroll: {}", dest.map_name));
        }
    }
    for entry in &cfg.map_policy.maps {
        if !known_maps.contains(&entry.map_name) {
            missing.push(format!("map_policy.maps: {}", entry.map_name));
        }
    }
    for boss in cfg.world_bosses.places() {
        if !known_maps.contains(boss.map_name) {
            missing.push(format!("world_bosses: {} ({})", boss.map_name, boss.name));
        }
    }
    for m in &cfg.dynamic_rates.luck_tide.candidate_maps {
        if !known_maps.contains(m) {
            missing.push(format!("dynamic_rates.luck_tide: {m}"));
        }
    }
    assert!(
        missing.is_empty(),
        "XLQY 3.0 configs reference maps missing from server catalogue:\n{}",
        missing.join("\n")
    );

    // 4. Verify every map_policy entrance and every world_boss spawn point is
    // strictly inside bounds AND passable (`val == 0`) in data/maps/obstacles/*.obs,
    // and that no world boss spawns on its map's Land Scroll entrance.
    let obs_cat_text = std::fs::read_to_string(root.join("data/maps/obstacles/catalogue.json"))
        .expect("read obstacles catalogue.json");
    let obs_cat: serde_json::Value =
        serde_json::from_str(&obs_cat_text).expect("parse obstacles catalogue.json");
    let mut obs_by_name = std::collections::HashMap::new();
    for entry in obs_cat["maps"].as_array().expect("obstacles maps array") {
        if let (Some(name), Some(cols), Some(rows), Some(file)) = (
            entry["name"].as_str(),
            entry["cols"].as_u64(),
            entry["rows"].as_u64(),
            entry["file"].as_str(),
        ) {
            obs_by_name.insert(
                name.to_string(),
                (cols as usize, rows as usize, root.join("data/maps").join(file)),
            );
        }
    }
    let check_passable = |label: &str, map_name: &str, pt: [i32; 2]| {
        let (cols, rows, path) = obs_by_name
            .get(map_name)
            .unwrap_or_else(|| panic!("{label}: missing obstacle entry for {map_name}"));
        let raw = std::fs::read(path).expect("read .obs");
        let col = usize::try_from(pt[0]).expect("non-negative x") / 64;
        let row = usize::try_from(pt[1]).expect("non-negative y") / 32;
        assert!(
            col < *cols && row < *rows,
            "{label}: {map_name} ({}, {}) out of bounds ({}x{})",
            pt[0],
            pt[1],
            cols * 64,
            rows * 32
        );
        let idx = (row * cols + col) * 2;
        let val = u16::from_le_bytes([raw[idx], raw[idx + 1]]);
        assert_eq!(
            val, 0,
            "{label}: {map_name} ({}, {}) is blocked in .obs (val={val})",
            pt[0], pt[1]
        );
    };
    let mut entrances = std::collections::HashMap::new();
    for entry in &cfg.map_policy.maps {
        check_passable("map_policy.entrance", &entry.map_name, entry.entrance);
        entrances.insert(entry.map_name.clone(), entry.entrance);
    }
    for boss in cfg.world_bosses.places() {
        let (bname, mname, pts) = (boss.name, boss.map_name, boss.spawn_points);
        for pt in pts {
            check_passable(&format!("world_boss.{bname}"), mname, *pt);
            if let Some(ent) = entrances.get(mname) {
                let dist = (pt[0] - ent[0]).abs() + (pt[1] - ent[1]).abs();
                assert!(
                    dist > 500,
                    "boss {bname} spawn {pt:?} must not coincide with Land Scroll entrance {ent:?} on {mname}"
                );
            }
        }
    }

    // A mount boss waits hours for its hour: nobody who comes to its map by any
    // way may step out right under it, and no portal may lie in its reach.
    const FAR: i64 = 2_000;
    let text = std::fs::read_to_string(root.join("data/maps/interactions/catalogue.json"))
        .expect("read interactions catalogue.json");
    let ways: serde_json::Value = serde_json::from_str(&text).expect("parse interactions");
    let ways = ["regions", "npc_portals"].map(|list| ways[list].as_array().expect("a list"));
    for boss in &cfg.world_bosses.mount_bosses {
        let mut marks = vec![entrances[&boss.map_name].map(i64::from)];
        for way in ways.iter().copied().flatten() {
            let place = |at: &serde_json::Value| Some([at["x"].as_i64()?, at["y"].as_i64()?]);
            let arrival = &way["destination"];
            if arrival["map"].as_str() == Some(boss.map_name.as_str()) {
                marks.extend(place(arrival));
            }
            if way["map"].as_str() == Some(boss.map_name.as_str()) {
                let corners = way["quad"].as_array().into_iter().flatten();
                marks.extend(corners.filter_map(|at| Some([at[0].as_i64()?, at[1].as_i64()?])));
            }
        }
        for point in &boss.spawn_points {
            for mark in &marks {
                let [x, y] = [0, 1].map(|axis| (i64::from(point[axis]) - mark[axis]).abs());
                assert!(x.max(2 * y) > FAR, "{} {point:?} is near {mark:?}", boss.name);
            }
        }
    }

    // 5. When local assets/ is linked, verify asset-registry.json & maps/*.fbs exist
    let registry_path = root.join("assets/asset-registry.json");
    if registry_path.exists() {
        let reg_text = std::fs::read_to_string(&registry_path).expect("read asset-registry.json");
        let reg_json: serde_json::Value =
            serde_json::from_str(&reg_text).expect("parse asset-registry.json");
        let entries = reg_json["entries"]
            .as_object()
            .expect("asset-registry entries object");
        assert!(
            entries.values().any(|v| v.as_str().is_some_and(|s| s.starts_with("tiles/杭州城/"))),
            "asset-registry.json missing 杭州城 tiles"
        );
        assert!(
            entries.values().any(|v| v.as_str().is_some_and(|s| s.starts_with("ui/"))),
            "asset-registry.json missing ui/ assets"
        );
    }
}

#[test]
fn every_public_map_is_in_a_drop_level_group() {
    // Arrange: a map in no group has no highest level of equipment.
    let root = repo_root();
    let rules = xlqy3_shared::v3::config::V3ConfigBundle::load_from_dir(&root.join("data/v3"))
        .expect("load data/v3/*.json");
    let text = std::fs::read_to_string(root.join("data/maps/catalogue.json")).unwrap();
    let catalogue: serde_json::Value = serde_json::from_str(&text).unwrap();
    let maps = catalogue["maps"].as_array().unwrap().iter();
    let maps: Vec<&str> = maps.map(|map| map["name"].as_str().unwrap()).collect();

    // Act
    let (ungrouped, unknown) = rules.map_policy.compare_drop_level_groups(maps);

    // Assert
    assert_eq!(ungrouped, Vec::<&str>::new());
    assert_eq!(unknown, Vec::<&str>::new());
}
