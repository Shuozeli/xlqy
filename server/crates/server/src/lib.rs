//! Shared production server implementation.
//!
//! The executable and production E2E harness link this same crate so tests do
//! not duplicate domain constructors or storage codecs.

mod activity_log;
pub mod admin;
mod afk;
mod ascension;
mod assistant;
mod character_names;
mod combat;
mod commands;
mod couple_rules;
mod crafting;
mod daily_limits;
mod db;
pub use db::set_strict_accounts;
mod death;
mod death_scripts;
mod default_quick_bar;
mod diag_log;
mod direct_trade;
mod dungeon;
pub mod embedded;
mod effects;
mod equipment;
mod equipment_lines;
mod equipment_progression;
mod feedback;
mod flowers;
mod gift_codes;
pub mod game_thread;
mod gathering;
mod goals;
mod gold;
mod guild;
mod holiday_gifts;
mod inventory;
mod item_commands;
mod item_description_fixes;
mod item_extensions;
mod item_ledger;
mod item_services;
mod items;
mod login_catalogue;
mod login_addresses;
mod login_guard;
mod live_file;
mod loot;
mod mailbox;
mod map_transport;
mod marriage;
mod mount_render;
mod mounts;
mod movement;
mod npc_task_marks;
pub mod old_save;
mod operations;
mod party;
mod passability;
mod pet_mount;
mod pet_rules;
mod pets;
mod player_log;
mod player_targets;
mod potion_scaling;
mod quest_ring;
mod ranking;
mod recovery;
mod reward_grant;
mod rewards;
mod runtime;
mod session;
mod shop;
mod skills;
mod snapshot;
mod social;
mod source_flags;
mod starter_pack;
mod storage_snapshot;
mod summons;
mod task_ir;
mod task_objectives;
mod task_state;
mod teleport;
mod travel_scrolls;
mod treasure;
mod trading;
pub mod v3_config;
pub mod v3_loot;
pub mod v3_rules;
pub mod v3_service;
pub mod v3_store;
mod vending;
mod workers;
mod world;
mod world_chat;
mod ws;

pub use runtime::{run_server, ServerConfig};

/// One-time maxed starter mount backfill (`--backfill-starter-mount`): run
/// against a stopped server's local SQLite storage. Returns the printed
/// summary; `dry_run` writes nothing.
pub fn backfill_starter_mount(
    storage_url: &str,
    data: &std::path::Path,
    dry_run: bool,
) -> anyhow::Result<String> {
    use starter_pack::backfill::{run, Gift};
    run(storage_url, data, Gift::Maxed, dry_run).map(|summary| summary.render())
}

/// Give every character made before 2026-12-26 the level-50 宝器 mount of
/// today's starter pack (`--give-starter-mount`): run against a stopped
/// server's local SQLite storage. `dry_run` writes nothing.
pub fn give_starter_mount(
    storage_url: &str,
    data: &std::path::Path,
    dry_run: bool,
) -> anyhow::Result<String> {
    use starter_pack::backfill::{run, Gift};
    run(storage_url, data, Gift::Starter, dry_run).map(|summary| summary.render())
}

/// Batch form of the login skill repairs (`--repair-skills`): run against a
/// stopped server's local SQLite storage. Returns the printed summary;
/// `dry_run` writes nothing, `restore_fight_points` also gives back 战斗点
/// missing from a whole reset.
pub fn repair_skills(
    storage_url: &str,
    data: &std::path::Path,
    dry_run: bool,
    restore_fight_points: bool,
) -> anyhow::Result<String> {
    let options = starter_pack::repair_skills::Options {
        dry_run,
        restore_fight_points,
    };
    starter_pack::repair_skills::run(storage_url, data, options).map(|summary| summary.render())
}

/// Make the 礼包码 for the players of 2.0 (`--make-old-player-codes`): read
/// `old_save`, a copy of the 2.0 save, without changing it, and write the
/// codes to `codes_out`, the list of the website to `claims_out` and the hashes
/// of the codes to the save of 3.0. `dry_run` writes
/// nothing. Returns the printed summary, which names nobody.
pub fn make_old_player_codes(
    storage_url: &str,
    data: &std::path::Path,
    old_save: &std::path::Path,
    codes_out: &std::path::Path,
    claims_out: &std::path::Path,
    dry_run: bool,
) -> anyhow::Result<String> {
    let out = gift_codes::issue::Files { codes: codes_out, claims: claims_out };
    gift_codes::issue::run(storage_url, data, old_save, out, dry_run)
}

/// Build-time static catalogue assets (`--export-catalogue`): write
/// `<assets>/catalogue/<locale>.fbs` from `data`. Returns (path, hash,
/// bytes) per locale.
pub fn export_catalogue_assets(
    data: &std::path::Path,
    assets: &std::path::Path,
) -> anyhow::Result<Vec<(std::path::PathBuf, u64, usize)>> {
    login_catalogue::export(data, assets)
}

/// Rebuild the `data/sprites` actor sprite declaration from an `assets/` checkout.
/// Returns the number of bytes written.
pub fn export_actor_sprites(
    assets: &std::path::Path,
    out: &std::path::Path,
) -> anyhow::Result<usize> {
    snapshot::export_actor_sprites(assets, out)
}

// Unit tests reuse the validated materializer for in-process assistant
// scenarios; only the feature exposes it (and its storage seeding) to binaries.
#[cfg(any(test, feature = "test-world-harness"))]
#[cfg_attr(not(feature = "test-world-harness"), allow(dead_code, unused_imports))]
#[path = "test_world_materializer.rs"]
pub mod test_world_harness;
