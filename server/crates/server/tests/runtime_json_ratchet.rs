use std::{fs, path::Path};
#[path = "support/json_reader_census.rs"]
mod json_reader_census;

fn rust_files(root: &Path, output: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(root).expect("read source directory") {
        let path = entry.expect("source entry").path();
        if path.is_dir() {
            rust_files(&path, output);
        } else if path.extension().and_then(|value| value.to_str()) == Some("rs") {
            output.push(path);
        }
    }
}

#[test]
fn production_json_readers_are_confined_to_reviewed_modules() {
    let package = Path::new(env!("CARGO_MANIFEST_DIR"));
    let crates = package.parent().expect("crates directory");
    let roots = [package.join("src"), crates.join("shared/src")];
    let mut files = Vec::new();
    for root in &roots {
        rust_files(root, &mut files);
    }

    let mut json_files = Vec::new();
    let mut occurrences = 0;
    for path in files {
        let source = fs::read_to_string(&path).expect("read Rust source");
        let count = json_reader_census::production_occurrences(&source);
        occurrences += count;
        if count > 0 {
            json_files.push(path.strip_prefix(crates).unwrap().to_path_buf());
        }
    }
    json_files.sort();
    eprintln!(
        "Production JSON census: {occurrences} occurrences in {} files",
        json_files.len()
    );
    let expected: Vec<_> = [
        // Versioned operations rules (assistant sight range): format/version,
        // deny_unknown_fields and bounds are validated fail-closed; never
        // served. `sight_tests.rs` includes the shipped JSON file at module
        // scope to test `Sight::parse`.
        "server/src/assistant/sight.rs",
        "server/src/assistant/sight_tests.rs",
        // Versioned rules of couples: format/version and every field are
        // validated fail-closed; a broken change keeps the old rules; never
        // served.
        "server/src/couple_rules.rs",
        // Durable log of the admin tool, in the save: an item that was taken
        // is kept whole, in the form the save has for it; never served.
        "server/src/db/admin_log.rs",
        // Reads the former names out of a character's save; never served.
        "server/src/db/local_sqlite.rs",
        "server/src/db.rs",
        // Test-only (`#[cfg(test)] mod strength_tests`): checks tower strength curves.
        "server/src/dungeon/strength_tests.rs",
        // Test-only (`#[cfg(test)] mod recycle_decompose_tests`, aefa128bd):
        // round-trips the versioned 自动回收 save record through serde_json.
        "server/src/equipment_progression/recycle_decompose_tests.rs",
        // Versioned operations rules (how much feedback an account may send), as above.
        "server/src/feedback/rules.rs",
        // Test-only (`#[cfg(test)] mod tests`): tests malformed gift rules payloads.
        "server/src/gift_codes/tests.rs",
        // Versioned operations rules (what the item ledger keeps): format,
        // version, deny_unknown_fields and every number are validated
        // fail-closed at start-up; never served.
        "server/src/item_ledger/rules.rs",
        // Versioned operations rules (how long login addresses are kept):
        // format/version, deny_unknown_fields and the range are validated
        // fail-closed at start-up; never served.
        "server/src/login_addresses.rs",
        // Versioned limits of pets (stars, blows on players): format/version
        // and every field are validated fail-closed; a broken change keeps
        // the old rules; never served.
        "server/src/pet_rules.rs",
        // Versioned odds of the 八仙 ring: format/version and every field are
        // validated fail-closed; a broken change keeps the old rules; never
        // served. Its tests parse the shipped file.
        "server/src/quest_ring.rs",
        "server/src/quest_ring_tests.rs",
        // Test-only (`#[cfg(test)] mod answer_after_save_tests`): compares the
        // stored character with the one before.
        "server/src/session/answer_after_save_tests.rs",
        // Durable-save dirty-comparison (`serde_json::to_vec(player)`) split from `session.rs`.
        "server/src/session/attack_cycle.rs",
        "server/src/session/authenticated_input.rs",
        "server/src/session/combat_pvp_summon.rs",
        "server/src/session/effect_tick.rs",
        "server/src/session/item_use.rs",
        "server/src/session/lobby_auth.rs",
        "server/src/session/teammate_mutations.rs",
        // Versioned operations rules (time limits of saves), as above.
        "server/src/storage_snapshot/rules.rs",
        // Test-only (`#[cfg(test)] mod maze_route_tests`): reads the door
        // quads of the production interaction catalogue to walk the maze.
        "server/src/task_ir/maze_route_tests.rs",
        "server/src/test_world_materializer.rs",
        // Versioned trade limit of new characters: format/version and every
        // field are validated fail-closed; a broken change keeps the old
        // rules; never served.
        "server/src/trading.rs",
        // Test-only: what a server from before the travel scrolls keeps of
        // the note in a save.
        "server/src/travel_scrolls/gift_tests.rs",
        // Versioned rules of the travel scrolls: format/version and every
        // field are validated fail-closed; a broken change keeps the old
        // rules; never served.
        "server/src/travel_scrolls/mod.rs",
        // SQLite v3 durable store (`v3_store.rs`); never served over HTTP/WS.
        "server/src/v3_store.rs",
        "server/src/v3_store_tests.rs",
        // Versioned operations rules (worker threads), as above.
        "server/src/workers/rules.rs",
        // Test-only (`#[cfg(test)] mod tests` of the 邮箱, 2026-11-30):
        // round-trips the versioned mailbox save record through serde_json
        // and proves unknown fields fail closed.
        "shared/src/mailbox/tests.rs",
    ]
    .into_iter()
    .map(std::path::PathBuf::from)
    .collect();
    assert_eq!(
        json_files, expected,
        "new production JSON reader requires declaration-boundary review"
    );
    assert!(
        // - 20 for Script IR v2 Phase 2: folded task_objectives, npc_task_marks,
        //   dialogue_assets into scripts.fbs (273 -> 253 across 72 files).
        // - 160 for Zero-JSON World Tables (Step 4B): folded all 50 static world,
        //   gameplay declaration, and data/v3/*.json tables into data/world_tables.fbs
        //   ("XWT1"), eliminating 45 production JSON reader modules
        //   (253 -> 93 occurrences across 27 remaining reviewed files).
        occurrences <= 93,
        "reviewed JSON usage exceeded the recorded baseline: {occurrences}"
    );
}

#[test]
fn production_serving_boundary_cannot_emit_json() {
    let package = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source_root = package.join("src");
    let mut files = Vec::new();
    rust_files(&source_root, &mut files);
    // The engine (Shuozeli/realmkit) holds its own sources, the serving
    // guard and the connection pump to the same rule in its engine-net
    // tests (`tests/no_json_serving.rs`).
    for path in files {
        let source = fs::read_to_string(&path).expect("read production source");
        for forbidden in [
            "application/json",
            "text/json",
            "axum::Json",
            "socket.send(Message::Text",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} contains forbidden JSON serving token {forbidden:?}",
                path.display(),
            );
        }
    }

    let ws = fs::read_to_string(source_root.join("ws.rs")).expect("read ws adapter");
    assert!(ws.contains("forbid_json_serving"));
    let project_rules =
        fs::read_to_string(package.join("../../../AGENTS.md")).expect("read repository rules");
    assert!(project_rules.contains("Production servers must never return a JSON data structure"));
}

#[test]
fn production_maps_are_flatbuffers_only() {
    let package = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = fs::read_to_string(package.join("src/map_transport.rs"))
        .expect("read production map transport");
    assert!(!source.contains("serde_json"));
    assert!(!source.contains(".json"));

    // The open-source tree has no original art (assets/): the source check
    // above still runs; XLQY_REQUIRE_PRIVATE_INPUTS=1 makes a missing package fail.
    let assets = package.join("../../../assets");
    if !assets.exists() && std::env::var("XLQY_REQUIRE_PRIVATE_INPUTS").as_deref() != Ok("1") {
        eprintln!("skipped the map package half: assets/ is not checked out");
        return;
    }
    let maps = assets.join("maps");
    let mut typed_count = 0;
    for entry in fs::read_dir(&maps).expect("read production map assets") {
        let path = entry.expect("map asset entry").path();
        let extension = path.extension().and_then(|value| value.to_str());
        assert_ne!(
            extension,
            Some("json"),
            "JSON map source remains: {}",
            path.display()
        );
        if extension == Some("fbs") {
            typed_count += 1;
        }
    }
    assert_eq!(typed_count, 92, "typed map catalogue is incomplete");
    assert!(!package.join("../../../assets/manifest.json").exists());
}

#[test]
fn production_item_and_skill_catalogues_are_flatbuffers_only() {
    let package = Path::new(env!("CARGO_MANIFEST_DIR"));
    for module in ["items.rs", "skills.rs", "effects.rs"] {
        let source = fs::read_to_string(package.join("src").join(module)).expect("read module");
        assert!(
            !source.contains("serde_json"),
            "{module} retains dynamic JSON"
        );
        assert!(!source.contains(".json"), "{module} retains a JSON path");
    }
    let data = package.join("../../../data");
    for domain in ["items", "skills"] {
        assert!(data.join(domain).join("catalogue.fbs").is_file());
        assert!(!data.join(domain).join("catalogue.json").exists());
    }
    assert!(!data.join("items/catalogue.web.json").exists());
}

#[test]
fn static_skill_catalogue_has_one_flatbuffers_schema() {
    let package = Path::new(env!("CARGO_MANIFEST_DIR"));
    let protocol = package.join("../../../schema/protocol");
    let mut owners = Vec::new();

    for entry in fs::read_dir(&protocol).expect("read protocol schemas") {
        let path = entry.expect("protocol schema entry").path();
        if path.extension().and_then(|value| value.to_str()) != Some("fbs") {
            continue;
        }
        let source = fs::read_to_string(&path).expect("read protocol schema");
        if source.contains("table SkillCatalogueStorage")
            || source.contains("table SkillCatalogue {")
            || source.contains("table SkillDef {")
        {
            owners.push(path.file_name().expect("schema name").to_owned());
        }
    }

    assert_eq!(
        owners,
        [std::ffi::OsString::from("catalogue_storage.fbs")],
        "static skill definitions must have exactly one FlatBuffers schema owner"
    );
}

fn count_xlqy_files(root: &Path) -> usize {
    let mut total = 0;
    let Ok(entries) = fs::read_dir(root) else {
        return 0;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            total += count_xlqy_files(&path);
        } else if path.extension().and_then(|e| e.to_str()) == Some("xlqy") {
            total += 1;
        }
    }
    total
}

#[test]
fn production_task_scripts_are_flatbuffers_only() {
    let package = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src = package.join("src");

    // Direct production task modules must have zero production JSON readers.
    let mut checked_files = vec![src.join("task_ir.rs"), src.join("task_objectives.rs")];
    rust_files(&src.join("npc_task_marks"), &mut checked_files);
    rust_files(&src.join("task_ir"), &mut checked_files);

    for path in checked_files {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name == "tests.rs" || name.ends_with("_tests.rs") {
            continue;
        }
        let source = fs::read_to_string(&path).expect("read task module source");
        let count = json_reader_census::production_occurrences(&source);
        assert_eq!(
            count,
            0,
            "{} must have zero production JSON readers (found {count})",
            path.display()
        );
    }

    let data = package.join("../../../data");
    let scripts_fbs = data.join("tasks/scripts.fbs");
    assert!(
        scripts_fbs.is_file(),
        "compiled task script catalogue missing: {}",
        scripts_fbs.display()
    );
    assert!(
        fs::metadata(&scripts_fbs).expect("scripts.fbs metadata").len() > 0,
        "scripts.fbs must not be empty"
    );

    let dsl_count = count_xlqy_files(&data.join("scripts"));
    assert!(
        dsl_count >= 3_588,
        "expected >= 3588 migrated .xlqy scripts in data/scripts/, found {dsl_count}"
    );
    assert!(
        !data.join("tasks/task_ir.json").exists(),
        "legacy data/tasks/task_ir.json must remain retired"
    );
}

#[test]
fn production_static_world_tables_are_flatbuffers_only() {
    let package = Path::new(env!("CARGO_MANIFEST_DIR"));
    let crates = package.parent().expect("crates directory");
    let server_src = package.join("src");
    let shared_src = crates.join("shared/src");

    // All migrated static world catalogues, gameplay declarations, and v3 config
    // modules must have zero production JSON readers.
    let mut checked_files: Vec<_> = [
        "afk/daily_declaration.rs",
        "afk/declaration.rs",
        "crafting/enhancement_rules.rs",
        "crafting/recipe_fixes.rs",
        "crafting.rs",
        "death_scripts.rs",
        "default_quick_bar.rs",
        "dungeon.rs",
        "equipment_lines/catalogue.rs",
        "equipment_lines/declaration.rs",
        "equipment_progression/inlay_declaration.rs",
        "equipment_progression/recycle_declaration.rs",
        "equipment_progression/refine_declaration.rs",
        "flowers.rs",
        "gathering/herb_additions.rs",
        "gathering.rs",
        "gift_codes/rules.rs",
        "goals/declaration.rs",
        "gold.rs",
        "holiday_gifts/rules.rs",
        "item_extensions.rs",
        "loot.rs",
        "mount_render.rs",
        "mounts.rs",
        "operations/calendar.rs",
        "passability/client_obstacles.rs",
        "passability/client_traps.rs",
        "passability.rs",
        "pet_mount/declaration.rs",
        "pets.rs",
        "potion_scaling.rs",
        "runtime.rs",
        "shop/changes.rs",
        "shop.rs",
        "snapshot/sprite_catalogue.rs",
        "social.rs",
        "starter_pack/open.rs",
        "summons.rs",
        "teleport.rs",
        "v3_config.rs",
        "world/npc_catalogue.rs",
        "world/quest_target_spawns.rs",
        "world.rs",
    ]
    .into_iter()
    .map(|rel| server_src.join(rel))
    .collect();
    rust_files(&server_src.join("world_tables_fbs"), &mut checked_files);
    checked_files.push(shared_src.join("world_tables_fb.rs"));
    rust_files(&shared_src.join("v3"), &mut checked_files);

    for path in checked_files {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name == "tests.rs" || name.ends_with("_tests.rs") {
            continue;
        }
        let source = fs::read_to_string(&path).expect("read migrated module source");
        let count = json_reader_census::production_occurrences(&source);
        assert_eq!(
            count,
            0,
            "{} must have zero production JSON readers (found {count})",
            path.display()
        );
    }

    let world_tables_fbs = package.join("../../../data/world_tables.fbs");
    let bytes = fs::read(&world_tables_fbs).expect("read compiled data/world_tables.fbs");
    assert!(
        bytes.len() >= 8 && &bytes[4..8] == b"XWT1",
        "data/world_tables.fbs must be a non-empty FlatBuffers bundle with file_identifier \"XWT1\""
    );
}
