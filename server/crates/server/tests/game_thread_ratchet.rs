//! The game thread never waits for input or output (docs/design/xlqy-3.0-fix-list.md, B5).
//!
//! `game_thread::may_block` catches a wait while it happens. This finds new
//! waiting code before it runs: each file that waits or reads files must be
//! listed here, with the thread that does it.

use quote::ToTokens;
use std::{fs, path::Path};
use syn::Item;

/// Waits for another thread. Awaiting a tokio channel is fine and not listed.
const WAITS: &[&str] = &[
    ".recv_timeout(",
    ".blocking_recv(",
    ".blocking_send(",
    ".blocking_lock(",
    "thread::sleep(",
    ".block_on(",
    "Handle::block_on(",
    "Command::new(",
];

/// Locks. Game data belongs to the game thread and has none (B6).
const LOCKS: &[&str] = &["Mutex", "RwLock"];

/// Reads or writes files, or opens the database.
const FILES: &[&str] = &["fs::", "File::open(", "File::create(", "Connection::open"];

fn rust_files(root: &Path, output: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(root).expect("read source directory") {
        let path = entry.expect("source entry").path();
        if path.is_dir() {
            rust_files(&path, output);
        } else if path.extension().is_some_and(|value| value == "rs") {
            output.push(path);
        }
    }
}

fn is_test(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("cfg")
            && attr
                .parse_args::<syn::Path>()
                .is_ok_and(|path| path.is_ident("test"))
    })
}

/// The code the server runs, without spaces, tests and comments.
fn production_code(items: &[Item], code: &mut String) {
    for item in items {
        let attrs = match item {
            Item::Fn(item) => &item.attrs,
            Item::Impl(item) => &item.attrs,
            Item::Mod(item) => &item.attrs,
            Item::Use(item) => &item.attrs,
            Item::Const(item) => &item.attrs,
            _ => &Vec::new(),
        };
        if is_test(attrs) {
            continue;
        }
        if let Item::Mod(syn::ItemMod {
            content: Some((_, items)),
            ..
        }) = item
        {
            production_code(items, code);
            continue;
        }
        let tokens = item.to_token_stream().to_string();
        code.extend(tokens.chars().filter(|ch| !ch.is_whitespace()));
        code.push('\n');
    }
}

/// `cfg(test)` modules in files of their own.
fn test_files(root: &Path, files: &[std::path::PathBuf]) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    for path in files {
        let source = syn::parse_file(&fs::read_to_string(path).unwrap()).unwrap();
        let stem = path.file_stem().unwrap().to_str().unwrap();
        let dir = match stem {
            "mod" | "lib" | "main" => path.parent().unwrap().to_path_buf(),
            _ => path.with_extension(""),
        };
        for item in &source.items {
            let Item::Mod(module) = item else { continue };
            if is_test(&module.attrs) && module.content.is_none() {
                let name = module.ident.to_string();
                found.push(dir.join(format!("{name}.rs")));
                found.push(dir.join(name));
            }
        }
    }
    found.retain(|path| path.starts_with(root));
    found
}

/// Files of the server whose code outside tests is one that `matches`.
fn files_where(matches: impl Fn(&str) -> bool) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    let tests = test_files(&root, &files);
    let mut found: Vec<String> = files
        .iter()
        .filter(|path| !tests.iter().any(|test| path.starts_with(test)))
        .filter(|path| !path.to_str().unwrap().ends_with("_tests.rs"))
        .filter(|path| {
            let source = syn::parse_file(&fs::read_to_string(path).unwrap()).unwrap();
            let mut code = String::new();
            production_code(&source.items, &mut code);
            matches(&code)
        })
        .map(|path| path.strip_prefix(&root).unwrap().display().to_string())
        .collect();
    found.sort();
    found
}

fn files_with(patterns: &[&str]) -> Vec<String> {
    files_where(|code| patterns.iter().any(|pattern| code.contains(pattern)))
}

/// Waits for a thread's channel: a `recv` that is neither awaited nor an arm
/// of `select!`.
fn has_blocking_recv(code: &str) -> bool {
    code.match_indices(".recv()").any(|(at, call)| {
        let after = &code[at + call.len()..];
        ![".await", "=>", ",if"]
            .iter()
            .any(|then| after.starts_with(then))
    })
}

#[test]
fn only_reviewed_files_wait_for_other_threads() {
    // Arrange
    let reviewed = [
        // The phone app's own thread waits for its server to start and stop.
        "embedded.rs",
        "game_thread.rs",
        // The writer thread waits for work, the end of the server for it.
        "item_ledger/mod.rs",
        "main.rs",
        "player_log/store.rs",
    ];

    // Act
    let found =
        files_where(|code| has_blocking_recv(code) || WAITS.iter().any(|wait| code.contains(wait)));

    // Assert
    assert_eq!(
        found, reviewed,
        "does the game thread wait here? Hand the work to a worker"
    );
}

#[test]
fn only_reviewed_files_touch_files_or_the_database() {
    // Arrange
    let at_the_start = [
        "afk/daily_declaration.rs",
        "afk/declaration.rs",
        "crafting/catalogue.rs",
        "crafting/enhancement_rules.rs",
        "crafting/recipe_fixes.rs",
        "db/gift_codes.rs",
        "death_scripts.rs",
        "default_quick_bar.rs",
        "dungeon.rs",
        "embedded.rs",
        "equipment_lines/catalogue.rs",
        "equipment_progression/inlay_declaration.rs",
        "equipment_progression/recycle_declaration.rs",
        "equipment_progression/refine_declaration.rs",
        "feedback/rules.rs",
        "flowers.rs",
        "gathering.rs",
        "gathering/herb_additions.rs",
        "item_ledger/rules.rs",
        // A command of its own, not the server.
        "gift_codes/claims.rs",
        "gift_codes/issue.rs",
        "gift_codes/rules.rs",
        "goals/declaration.rs",
        "holiday_gifts/rules.rs",
        "item_extensions.rs",
        "items.rs",
        // Read again while people play, by tokio's file threads.
        "live_file.rs",
        "login_addresses.rs",
        "login_catalogue.rs",
        "loot.rs",
        "map_transport.rs",
        "mount_render.rs",
        "mounts.rs",
        "npc_task_marks/catalogue.rs",
        "old_save.rs",
        "operations/calendar.rs",
        "passability.rs",
        "passability/client_obstacles.rs",
        "passability/client_traps.rs",
        "pet_mount/declaration.rs",
        "pets.rs",
        "potion_scaling.rs",
        "shop.rs",
        "shop/changes.rs",
        "skills/catalogue.rs",
        "snapshot/sprite_catalogue.rs",
        "social.rs",
        "storage_snapshot/rules.rs",
        "summons.rs",
        "task_ir/ir_types.rs",
        "task_objectives.rs",
        "teleport.rs",
        "test_world_materializer.rs",
        "workers/rules.rs",
        "world/npc_catalogue.rs",
        "world/quest_target_spawns.rs",
        "ws.rs",
    ];
    // Writer threads, or refused on the game thread by `may_block`.
    let workers = [
        // The names of system users, by tokio's file threads.
        "admin/socket.rs",
        "db/backup.rs",
        // The save itself, by the saver's blocking threads.
        "db/save_file.rs",
        "feedback/store.rs",
        // The ledger's own thread; the admin tool's file threads.
        "item_ledger/book.rs",
        "item_ledger/query.rs",
        "player_log/store.rs",
    ];
    let mut reviewed: Vec<_> = at_the_start.into_iter().chain(workers).collect();
    reviewed.sort_unstable();

    // Act
    let found = files_with(FILES);

    // Assert
    assert_eq!(
        found, reviewed,
        "is this read while people play? Read it at the start or in a worker"
    );
}

/// `game_thread::may_compute` refuses it while it happens; this finds the
/// call before it runs.
#[test]
fn routes_are_planned_by_workers() {
    // Arrange
    let reviewed = [
        "passability.rs",
        // Scenes of the debug simulation.
        "session/debug_fixture.rs",
        "world/pickup_showcase/arrange.rs",
        "world/pickup_showcase/unreachable.rs",
        // The question a worker answers.
        "world/route_planning.rs",
    ];

    // Act
    let found = files_with(&["find_source_path("]);

    // Assert
    assert_eq!(
        found, reviewed,
        "ask a worker for the route (`World::plan_route`)"
    );
}

#[test]
fn game_data_has_no_locks() {
    // Arrange: none of these hold game data.
    let reviewed = [
        // What the phone app reads about its server: loading, ready, failed.
        "embedded.rs",
        // Whom a full queue left out; used by the threads that save.
        "item_ledger/mod.rs",
        // Which log files are open; used by workers only.
        "player_log/store.rs",
        // How the server was asked to stop.
        "runtime.rs",
        // Connections still open while the desktop game closes.
        "ws.rs",
    ];

    // Act
    let found = files_with(LOCKS);

    // Assert
    assert_eq!(
        found, reviewed,
        "game data belongs to the game thread: use a plain field"
    );
}
