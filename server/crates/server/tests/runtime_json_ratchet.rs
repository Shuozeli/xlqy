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
        // Versioned 每日任务 declaration (daily tasks v2, beside the goals of
        // `declaration.rs` below).
        "server/src/afk/daily_declaration.rs",
        // Versioned 活动任务 declaration: format/version, every
        // field, live fixed-spawn targets, yields and reward items are
        // validated fail-closed; players see them only in FlatBuffers
        // `S2cAfkStatus` and the 活动大使 dialogue.
        "server/src/afk/declaration.rs",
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
        // Versioned recipe repairs: format/version, every field, the observed
        // source defect and every replacement item are validated fail-closed.
        "server/src/crafting/enhancement_rules.rs",
        "server/src/crafting/recipe_fixes.rs",
        "server/src/crafting.rs",
        // Durable log of the admin tool, in the save: an item that was taken
        // is kept whole, in the form the save has for it; never served.
        "server/src/db/admin_log.rs",
        // Reads the former names out of a character's save; never served.
        "server/src/db/local_sqlite.rs",
        "server/src/db.rs",
        "server/src/death_scripts.rs",
        // Versioned new-character F1–F10 declaration: format/version, every
        // field, profession and skill are validated fail-closed against the
        // skill catalogue; the bar reaches clients inside FlatBuffers state.
        "server/src/default_quick_bar.rs",
        // Versioned 通天塔 declaration, validated fail-closed at startup.
        "server/src/dungeon/strength_tests.rs",
        "server/src/dungeon.rs",
        // Versioned equipment line declaration: format/version, every field
        // and every item are validated fail-closed into typed lines.
        "server/src/equipment_lines/declaration.rs",
        // Versioned 洗练 declaration (equipment progression v2): format/
        // version, every field, tier, stat and value range are validated
        // fail-closed into typed rules; lines reach clients over FlatBuffers.
        // Versioned 镶嵌 declaration (single-attribute gem inlay):
        // format/version, deny_unknown_fields, every stat key, gem identity,
        // tier, cost, value and weight are validated fail-closed into typed
        // `InlayRules`; inlay state reaches clients only over FlatBuffers.
        "server/src/equipment_progression/inlay_declaration.rs",
        // Versioned batch 回收 declaration: format/version,
        // deny_unknown_fields, item_class coverage 1..=4, ppm ranges and
        // every reward item are validated fail-closed into typed
        // `RecycleRules`; results reach clients only over FlatBuffers.
        "server/src/equipment_progression/recycle_declaration.rs",
        // Test-only (`#[cfg(test)] mod recycle_decompose_tests`, aefa128bd):
        // round-trips the versioned 自动回收 save record through serde_json.
        "server/src/equipment_progression/recycle_decompose_tests.rs",
        "server/src/equipment_progression/refine_declaration.rs",
        // Versioned operations rules (how much feedback an account may send), as above.
        "server/src/feedback/rules.rs",
        "server/src/flowers.rs",
        // Versioned herb-table additions, validated fail-closed against the
        // source tables and the item catalogue.
        "server/src/gathering/herb_additions.rs",
        "server/src/gathering.rs",
        // Versioned gifts for the players of 2.0: format/version,
        // deny_unknown_fields, every tier, item and the title are validated
        // fail-closed at start-up; never served. Its tests break the file.
        "server/src/gift_codes/rules.rs",
        "server/src/gift_codes/tests.rs",
        // Versioned batch-4 declarations (周活跃 chests, 赛季 track, 成就):
        // format/version, every field, season dates, level table, condition
        // kinds and reward items are validated fail-closed; players see them
        // only inside FlatBuffers `S2cWelfareStatus` and the 活动大使 dialogue.
        "server/src/goals/declaration.rs",
        // XLQY 3.0 currency cap references `data/v3/economy.json` declaration.
        "server/src/gold.rs",
        // Versioned operations rules (gifts of holidays): format/version,
        // deny_unknown_fields, every item, day, count and text are validated
        // fail-closed at start-up; never served.
        "server/src/holiday_gifts/rules.rs",
        // Versioned remake-only item declaration: format/version,
        // every field, identity and base item are validated fail-closed into
        // typed definitions; clients get them in the FlatBuffers catalogue.
        "server/src/item_extensions.rs",
        // Versioned operations rules (what the item ledger keeps): format,
        // version, deny_unknown_fields and every number are validated
        // fail-closed at start-up; never served.
        "server/src/item_ledger/rules.rs",
        // Versioned operations rules (how long login addresses are kept):
        // format/version, deny_unknown_fields and the range are validated
        // fail-closed at start-up; never served.
        "server/src/login_addresses.rs",
        "server/src/loot.rs",
        "server/src/mount_render.rs",
        "server/src/mounts.rs",
        // Versioned event calendar (operations): format/version, every field,
        // event ids, dates and multiplier ranges are validated fail-closed;
        // it only gates server-side minute-script events and is never served.
        "server/src/operations/calendar.rs",
        // Reviewed local map declarations: both readers pin the source bytes,
        // check the declared version, and retain only typed collision geometry.
        "server/src/passability/client_obstacles.rs",
        "server/src/passability/client_traps.rs",
        "server/src/passability.rs",
        // Versioned pet/mount declarations (灵泉, 宠物资质, 坐骑升阶, 坐骑升级
        // lines; 灵兽谷/御风台): format/version, every field, item, monster,
        // level order and grade order are validated fail-closed into typed
        // rules; item values reach clients only inside FlatBuffers item slots.
        "server/src/pet_mount/declaration.rs",
        // Versioned limits of pets (stars, blows on players): format/version
        // and every field are validated fail-closed; a broken change keeps
        // the old rules; never served.
        "server/src/pet_rules.rs",
        "server/src/pets.rs",
        // Versioned potion scaling declaration: format/version, every field,
        // item identity, kind, flat value and ladder are validated fail-closed
        // into a typed table; clients get the percentages over FlatBuffers.
        "server/src/potion_scaling.rs",
        // XLQY 3.0 startup-loaded `data/v3/*.json` config manager.
        // Versioned odds of the 八仙 ring: format/version and every field are
        // validated fail-closed; a broken change keeps the old rules; never
        // served. Its tests parse the shipped file.
        "server/src/quest_ring.rs",
        "server/src/quest_ring_tests.rs",
        "server/src/runtime.rs",
        // Test-only (`#[cfg(test)] mod answer_after_save_tests`): compares the
        // stored character with the one before.
        "server/src/session/answer_after_save_tests.rs",
        "server/src/session.rs",
        // Versioned remake shop changes (added/removed/repriced goods, the
        // never-sell list): format/version, deny_unknown_fields, every item,
        // shop and price are validated fail-closed against the original
        // shops; shelves reach clients only over FlatBuffers.
        "server/src/shop/changes.rs",
        "server/src/shop.rs",
        "server/src/snapshot/sprite_catalogue.rs",
        // Versioned PK rules declaration (`data/social/pk.json`, 允许仇杀模式 /
        // 最低红名数值 / 自动流放数值): format/version and every field are
        // validated fail-closed into `PkRules`; never served.
        "server/src/social.rs",
        // XLQY 3.0 starter pack declaration (`data/v3/economy.json`); never served.
        "server/src/starter_pack/open.rs",
        // Versioned operations rules (time limits of saves), as above.
        "server/src/storage_snapshot/rules.rs",
        "server/src/summons.rs",
        // Test-only (`#[cfg(test)] mod maze_route_tests`): reads the door
        // quads of the production interaction catalogue to walk the maze.
        "server/src/task_ir/maze_route_tests.rs",
        "server/src/teleport.rs",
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
        // XLQY 3.0 startup-loaded `data/v3/*.json` declaration loader
        // and SQLite v3 durable store (`v3_store.rs`); never served over HTTP/WS.
        "server/src/v3_config.rs",
        "server/src/v3_store.rs",
        "server/src/v3_store_tests.rs",
        // Versioned operations rules (worker threads), as above.
        "server/src/workers/rules.rs",
        // The monster templates and spawn tables, moved out of world.rs;
        // read once at start-up.
        "server/src/world/npc_catalogue.rs",
        // Versioned remake quest-target overlay: format/version, every field,
        // map, template (enemy) and passable position are validated
        // fail-closed into typed fixed spawns; clients see them only inside
        // the FlatBuffers map frames and live NPC events.
        "server/src/world/quest_target_spawns.rs",
        "server/src/world.rs",
        // Test-only (`#[cfg(test)] mod tests` of the 邮箱, 2026-11-30):
        // round-trips the versioned mailbox save record through serde_json
        // and proves unknown fields fail closed.
        "shared/src/mailbox/tests.rs",
        // XLQY 3.0 fail-closed validated `data/v3/*.json` declaration schemas
        // (loaded strictly on disk / server-side; never served as JSON).
        "shared/src/v3/config.rs",
        "shared/src/v3/equipment.rs",
        "shared/src/v3/pets_gacha.rs",
    ]
    .into_iter()
    .map(std::path::PathBuf::from)
    .collect();
    assert_eq!(
        json_files, expected,
        "new production JSON reader requires declaration-boundary review"
    );
    assert!(
        // production: 2 in world/quest_target_spawns.rs, 2 in dungeon.rs,
        // 2 each in item_extensions.rs and equipment_progression/refine_declaration.rs;
        // pet_mount/declaration.rs (2 readers and their 2 paths) moved the
        // census from 129 to 134; + 2 in afk/declaration.rs;
        // + 3 in the test-only maze_route_tests.rs; batch 4 adds 4 in
        // goals/declaration.rs (2 readers, 2 paths) and 2 in
        // operations/calendar.rs (1 reader, 1 path); + 2 in
        // npc_task_marks/catalogue.rs (1 reader, 1 path); - 2 when
        // questions.rs (1 reader, 1 path) was deleted with the quiz; + 2 in
        // afk/declaration.rs for the 活动任务 declaration (1 reader, 1 path)
        // + 3 in social.rs for the PK rules declaration (1 reader, 1 path)
        // + 7 in equipment_progression/inlay_declaration.rs (file reader,
        // embedded reader, their paths and the embedded include) and + 2 in
        // recycle_declaration.rs (1 reader, 1 path); + 6 in db.rs for the
        // v11 -> v12 durable-save migration over `serde_json::Value`; + 1 in
        // task_objectives.rs (a doc reference to task_presentation.json);
        // + 2 in the test-only recycle_decompose_tests.rs (aefa128bd)
        // + 3 in the test-only shared/src/mailbox/tests.rs (邮箱 save record)
        // + 2 in shop/changes.rs (1 reader, 1 path)
        // + 45 in XLQY 3.0 reviewed `data/v3/*.json` declaration & SQLite store modules
        // + 14 in XLQY 3.0 reviewed `economy_cycle.json` / `titles.json` loaders and `v3_store` columns
        // + 3 for gift_codes/rules.rs (1 reader, 1 path; 1 path in its tests)
        // + 5 for the 强化 table (crafting/enhancement_rules.rs) and the
        // test-only dungeon/strength_tests.rs
        // + 2 for trading.rs (1 reader, 1 path)
        // feedback/rules.rs (1 reader, 1 path): measured 238
        // + 2 for db/admin_log.rs (reads and writes an item it keeps)
        // + 3 for quest_ring.rs (1 reader, 2 paths), 1 path in its tests
        // + 3 for task_ir/eight_immortals.rs (typed instructions)
        // + 2 in task_objectives.rs for the people the maps place, read once
        // at the start (1 reader, 1 path)
        // + 2 for item_ledger/rules.rs (1 reader, 1 path; 2 paths in its tests)
        // + 2 for holiday_gifts/rules.rs (1 reader, 1 path)
        // + 3 for pet_rules.rs (1 reader, 2 paths)
        // + 4 for team.json in shared/src/v3/config.rs (1 reader, 1 path, 2
        // error texts)
        // + 1 each for couple_rules.rs and db/local_sqlite.rs (former names)
        // + 2 for travel_scrolls/mod.rs (1 reader, 1 path), 4 in its tests
        // + 3 for assistant/sight.rs (1 reader, 1 path) and assistant/sight_tests.rs (1 path)
        // - 20 for Script IR v2 Phase 2: folded task_objectives, npc_task_marks,
        //   dialogue_assets into scripts.fbs and eliminated serde_json from
        //   task_ir.rs, task_ir/eight_immortals.rs, task_objectives.rs,
        //   and npc_task_marks/catalogue.rs (273 -> 253 across 72 files).
        occurrences <= 253,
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
        dsl_count >= 1_000,
        "expected >= 1000 migrated .xlqy scripts in data/scripts/, found {dsl_count}"
    );
}
