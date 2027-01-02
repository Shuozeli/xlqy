//! `xlqy3-tablec`: Offline FlatBuffers compiler for XLQY 3.0 static world catalogues
//! and declarative gameplay rules (`data/world_tables.fbs`).

#[allow(dead_code, unused_imports, clippy::all)]
pub mod schema {
    include!(concat!(env!("OUT_DIR"), "/world_tables_generated.rs"));
}

pub mod common;
mod enums;
mod rules_afk;
mod rules_calendar;
mod rules_equip_lines;
mod rules_equip_prog;
mod rules_gifts;
mod rules_goals;
mod rules_pet_mount;
mod rules_tower;
mod rules_trials;
mod v3_economy;
mod v3_economy_cycle;
mod v3_equip_rules;
mod v3_map_policy;
mod v3_misc;
mod v3_pets_titles;
mod v3_world_bosses;
mod world_crafting;
mod world_crafting_extras;
mod world_crafting_types;
mod world_death_scripts;
mod world_gathering;
mod world_loot;
mod world_mounts;
mod world_npcs;
mod world_passability;
mod world_pets;
mod world_quest_spawns;
mod world_item_extras;
mod world_shop_changes;
mod world_shops;
mod world_sprites;
mod world_summons;
mod world_teleport;

use crate::common::{
    InputLoader, StringPool, WORLD_TABLES_IDENTIFIER, WORLD_TABLES_SCHEMA_VERSION,
};
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{bail, ensure, Result};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct CompileReport {
    pub source_file_count: usize,
    pub total_json_bytes: u64,
    pub flatbuffers_bytes: usize,
    pub string_pool_entries: usize,
    pub npc_templates: usize,
    pub fixed_spawns: usize,
    pub population_spawns: usize,
}

pub fn verifier_options() -> flatbuffers::VerifierOptions {
    flatbuffers::VerifierOptions {
        max_depth: 64,
        max_tables: 2_000_000,
        max_apparent_size: 1 << 30,
        ignore_missing_null_terminator: false,
    }
}

pub fn verify_world_tables(bytes: &[u8]) -> Result<fb::WorldTables<'_>> {
    ensure!(
        bytes.len() >= 8,
        "world_tables buffer too short ({} bytes)",
        bytes.len()
    );
    ensure!(
        fb::world_tables_buffer_has_identifier(bytes),
        "world_tables buffer missing expected file identifier '{WORLD_TABLES_IDENTIFIER}'"
    );
    let opts = verifier_options();
    let root = flatbuffers::root_with_opts::<fb::WorldTables>(&opts, bytes)
        .map_err(|e| anyhow::anyhow!("FlatBuffers verification failed: {e}"))?;
    ensure!(
        root.schema_version() == WORLD_TABLES_SCHEMA_VERSION,
        "unsupported world_tables schema_version {}",
        root.schema_version()
    );
    Ok(root)
}

pub fn compile_data_dir(data_dir: &Path) -> Result<(Vec<u8>, CompileReport)> {
    let mut loader = InputLoader::new(data_dir);
    let mut pool = StringPool::new();
    let mut b = flatbuffers::FlatBufferBuilder::with_capacity(8 * 1024 * 1024);

    // Group 1: Static World Catalogues
    let (npc_catalogue, npc_templates, fixed_spawns, population_spawns) =
        world_npcs::compile_npc_catalogue(&mut loader, &mut b, &mut pool)?;
    let quest_target_spawns = world_quest_spawns::compile_quest_target_spawns(&mut loader, &mut b)?;
    let loot = world_loot::compile_loot(&mut loader, &mut b, &mut pool)?;
    let death_scripts = world_death_scripts::compile_death_scripts(&mut loader, &mut b, &mut pool)?;
    let shops = world_shops::compile_shops(&mut loader, &mut b)?;
    let shop_changes = world_shop_changes::compile_shop_changes(&mut loader, &mut b)?;
    let crafting = world_crafting::compile_crafting(&mut loader, &mut b)?;
    let recipe_fixes = world_crafting_extras::compile_recipe_fixes(&mut loader, &mut b)?;
    let enhancement_rules = world_crafting_extras::compile_enhancement_rules(&mut loader, &mut b)?;
    let item_extensions = world_item_extras::compile_item_extensions(&mut loader, &mut b)?;
    let potion_scaling = world_item_extras::compile_potion_scaling(&mut loader, &mut b)?;
    let mounts = world_mounts::compile_mounts(&mut loader, &mut b)?;
    let pets = world_pets::compile_pets(&mut loader, &mut b)?;
    let summons = world_summons::compile_summons(&mut loader, &mut b)?;
    let gathering = world_gathering::compile_gathering(&mut loader, &mut b)?;
    let herb_additions = world_gathering::compile_herb_additions(&mut loader, &mut b)?;
    let flowers = world_gathering::compile_flowers(&mut loader, &mut b)?;
    let teleport = world_teleport::compile_teleport(&mut loader, &mut b)?;
    let obstacles = world_passability::compile_obstacles(&mut loader, &mut b)?;
    let client_traps = world_passability::compile_client_traps(&mut loader, &mut b)?;
    let actor_sprites = world_sprites::compile_actor_sprites(&mut loader, &mut b, &mut pool)?;

    // Group 2: Static Declarative Gameplay Rules
    let pk_rules = rules_calendar::compile_pk_rules(&mut loader, &mut b)?;
    let default_quick_bar = rules_calendar::compile_default_quick_bar(&mut loader, &mut b)?;
    let tower = rules_tower::compile_tower(&mut loader, &mut b)?;
    let trials = rules_trials::compile_trials(&mut loader, &mut b)?;
    let pet_mount_progression = rules_pet_mount::compile_pet_mount_progression(&mut loader, &mut b)?;
    let equipment_lines = rules_equip_lines::compile_equipment_lines(&mut loader, &mut b)?;
    let equipment_inlay = rules_equip_lines::compile_equipment_inlay(&mut loader, &mut b)?;
    let equipment_recycle = rules_equip_prog::compile_equipment_recycle(&mut loader, &mut b)?;
    let equipment_refine = rules_equip_prog::compile_equipment_refine(&mut loader, &mut b)?;
    let activity_tasks = rules_afk::compile_activity_tasks(&mut loader, &mut b)?;
    let daily_commissions = rules_afk::compile_daily_commissions(&mut loader, &mut b)?;
    let weekly_season = rules_goals::compile_weekly_season(&mut loader, &mut b)?;
    let achievements = rules_goals::compile_achievements(&mut loader, &mut b)?;
    let event_calendar = rules_calendar::compile_event_calendar(&mut loader, &mut b)?;
    let old_player_gifts = rules_gifts::compile_old_player_gifts(&mut loader, &mut b)?;
    let holiday_gifts = rules_gifts::compile_holiday_gifts(&mut loader, &mut b)?;

    // Group 2b: V3 Config Bundle
    let v3_economy = v3_economy::compile_v3_economy(&mut loader, &mut b)?;
    let v3_economy_cycle = v3_economy_cycle::compile_v3_economy_cycle(&mut loader, &mut b)?;
    let v3_map_policy = v3_map_policy::compile_v3_map_policy(&mut loader, &mut b)?;
    let v3_dynamic_rates = v3_map_policy::compile_v3_dynamic_rates(&mut loader, &mut b)?;
    let v3_equipment_rules = v3_equip_rules::compile_v3_equipment_rules(&mut loader, &mut b)?;
    let v3_world_bosses = v3_world_bosses::compile_v3_world_bosses(&mut loader, &mut b)?;
    let v3_pets_gacha = v3_pets_titles::compile_v3_pets_gacha(&mut loader, &mut b)?;
    let v3_dungeons_dailies = v3_misc::compile_v3_dungeons_dailies(&mut loader, &mut b)?;
    let v3_titles = v3_pets_titles::compile_v3_titles(&mut loader, &mut b)?;
    let v3_team = v3_misc::compile_v3_team(&mut loader, &mut b)?;
    let v3_wardrobe = v3_misc::compile_v3_wardrobe(&mut loader, &mut b)?;
    let v3 = fb::V3BundleTable::create(
        &mut b,
        &fb::V3BundleTableArgs {
            economy: Some(v3_economy),
            economy_cycle: Some(v3_economy_cycle),
            map_policy: Some(v3_map_policy),
            dynamic_rates: Some(v3_dynamic_rates),
            equipment_rules: Some(v3_equipment_rules),
            world_bosses: Some(v3_world_bosses),
            pets_gacha: Some(v3_pets_gacha),
            dungeons_dailies: Some(v3_dungeons_dailies),
            titles: Some(v3_titles),
            team: Some(v3_team),
            wardrobe: Some(v3_wardrobe),
        },
    );

    // Deterministic manifest sorted by relative_path
    loader.pins.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    let pin_offs: Vec<_> = loader
        .pins
        .iter()
        .map(|p| {
            let relative_path = Some(b.create_string(&p.relative_path));
            let sha256 = Some(b.create_string(&p.sha256));
            fb::SourceFilePin::create(
                &mut b,
                &fb::SourceFilePinArgs {
                    relative_path,
                    sha256,
                    fnv1a64: p.fnv1a64,
                    byte_len: p.byte_len,
                },
            )
        })
        .collect();
    let manifest = Some(b.create_vector(&pin_offs));

    let str_offs: Vec<_> = pool.values().iter().map(|s| b.create_string(s)).collect();
    let strings = Some(b.create_vector(&str_offs));

    let root = fb::WorldTables::create(
        &mut b,
        &fb::WorldTablesArgs {
            schema_version: WORLD_TABLES_SCHEMA_VERSION,
            manifest,
            strings,
            npc_catalogue: Some(npc_catalogue),
            quest_target_spawns: Some(quest_target_spawns),
            loot: Some(loot),
            death_scripts: Some(death_scripts),
            shops: Some(shops),
            shop_changes: Some(shop_changes),
            crafting: Some(crafting),
            recipe_fixes: Some(recipe_fixes),
            enhancement_rules: Some(enhancement_rules),
            item_extensions: Some(item_extensions),
            potion_scaling: Some(potion_scaling),
            mounts: Some(mounts),
            pets: Some(pets),
            summons: Some(summons),
            gathering: Some(gathering),
            herb_additions: Some(herb_additions),
            flowers: Some(flowers),
            teleport: Some(teleport),
            obstacles: Some(obstacles),
            client_traps: Some(client_traps),
            actor_sprites: Some(actor_sprites),
            pk_rules: Some(pk_rules),
            default_quick_bar: Some(default_quick_bar),
            tower: Some(tower),
            trials: Some(trials),
            pet_mount_progression: Some(pet_mount_progression),
            equipment_lines: Some(equipment_lines),
            equipment_inlay: Some(equipment_inlay),
            equipment_recycle: Some(equipment_recycle),
            equipment_refine: Some(equipment_refine),
            activity_tasks: Some(activity_tasks),
            daily_commissions: Some(daily_commissions),
            weekly_season: Some(weekly_season),
            achievements: Some(achievements),
            event_calendar: Some(event_calendar),
            old_player_gifts: Some(old_player_gifts),
            holiday_gifts: Some(holiday_gifts),
            v3: Some(v3),
        },
    );
    b.finish(root, Some(WORLD_TABLES_IDENTIFIER));
    let bytes = b.finished_data().to_vec();

    // Fail-closed self-verification before returning bytes.
    let verified = verify_world_tables(&bytes)?;
    if verified.manifest().map_or(0, |m| m.len()) != loader.pins.len() {
        bail!("verified manifest count mismatch");
    }

    let report = CompileReport {
        source_file_count: loader.pins.len(),
        total_json_bytes: loader.total_json_bytes,
        flatbuffers_bytes: bytes.len(),
        string_pool_entries: pool.values().len(),
        npc_templates,
        fixed_spawns,
        population_spawns,
    };
    Ok((bytes, report))
}
