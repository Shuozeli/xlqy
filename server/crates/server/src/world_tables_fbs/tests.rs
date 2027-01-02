//! Parity and fail-closed verification tests for `data/world_tables.fbs` (`"XWT1"`).

use std::path::PathBuf;

use xlqy3_shared::v3::config::V3ConfigBundle;

use super::{
    crafting, declarations, equipment, goals_gifts, items_shops, monsters, pets_mounts, verify,
    world_maps, world_passability, WORLD_TABLES_FILE,
};

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn world_tables_bytes() -> Vec<u8> {
    std::fs::read(data_dir().join(WORLD_TABLES_FILE)).expect("read data/world_tables.fbs")
}

#[test]
fn world_tables_decodes_all_domains_non_empty() {
    let bytes = world_tables_bytes();
    let root = verify(&bytes).expect("verify shipped world_tables.fbs");
    assert_eq!(root.schema_version(), 1);
    assert!(root.strings().is_some_and(|s| !s.is_empty()));

    let templates = monsters::decode_npc_templates(&bytes).expect("npc_templates");
    assert!(templates.len() > 1_000, "templates={}", templates.len());
    let (fixed, pops) = monsters::decode_map_spawns(&bytes).expect("map_spawns");
    assert!(!fixed.is_empty() && !pops.is_empty());
    let qts = monsters::decode_quest_target_spawns(&bytes).expect("quest_target_spawns");
    assert!(!qts.groups.is_empty());
    let drops = monsters::decode_source_drops(&bytes).expect("source_drops");
    assert!(!drops.drop_sections.is_empty());
    let scripts = monsters::decode_death_scripts(&bytes).expect("death_scripts");
    assert!(!scripts.scripts.is_empty());

    let shops = items_shops::decode_shops(&bytes).expect("shops");
    assert!(!shops.shops.is_empty());
    let changes = items_shops::decode_shop_changes(&bytes).expect("shop_changes");
    assert!(!changes.never_sell.is_empty());
    let ext = items_shops::decode_extension_items(&bytes).expect("item_extensions");
    assert!(!ext.items.is_empty());
    let potions = items_shops::decode_potion_scaling(&bytes).expect("potion_scaling");
    assert!(!potions.items.is_empty());

    let craft = crafting::decode_crafting(&bytes).expect("crafting");
    assert!(!craft.recipes.is_empty());
    let fixes = crafting::decode_recipe_fixes(&bytes).expect("recipe_fixes");
    assert!(!fixes.fixes.is_empty());
    let enh = crafting::decode_enhancement_rules(&bytes).expect("enhancement_rules");
    assert!(!enh.rules_by_star.is_empty());

    let mounts = pets_mounts::decode_mounts(&bytes).expect("mounts");
    assert!(!mounts.mounts.is_empty());
    let mount_render = pets_mounts::decode_mount_render(&bytes).expect("mount_render");
    assert!(!mount_render.visuals.is_empty());
    let pets = pets_mounts::decode_pets(&bytes).expect("pets");
    assert!(!pets.pets.is_empty());
    let summons = pets_mounts::decode_summons(&bytes).expect("summons");
    assert!(!summons.skills.is_empty());

    let (gathering, peeling, v3_tables) = world_maps::decode_gathering(&bytes).expect("gathering");
    assert!(!gathering.categories.is_empty() && peeling.schema_version == 1 && !v3_tables.is_empty());
    let herbs = world_maps::decode_herb_additions(&bytes).expect("herb_additions");
    assert!(!herbs.additions.is_empty());
    let flowers = world_maps::decode_flowers(&bytes).expect("flowers");
    assert!(!flowers.flowers.is_empty());
    let teleport = world_maps::decode_teleport(&bytes).expect("teleport");
    assert!(!teleport.maps.is_empty());

    let pass = world_passability::decode_obstacles(&bytes).expect("passability");
    assert!(!pass.maps.is_empty());
    let (_, obs) = world_passability::decode_client_obstacles(&bytes).expect("client_obstacles");
    assert!(!obs.maps.is_empty());
    let (_, traps) = world_passability::decode_client_traps(&bytes).expect("client_traps");
    assert!(traps.counts.maps > 0);
    let sprites = world_passability::decode_actor_sprites(&bytes).expect("actor_sprites");
    assert!(sprites.entry_count() > 0);

    let pk = declarations::decode_pk_rules(&bytes).expect("pk_rules");
    assert_eq!(pk.version, 1);
    let qb = declarations::decode_default_quick_bar(&bytes).expect("default_quick_bar");
    assert_eq!(qb.professions.len(), 3);
    let tower = declarations::decode_tower(&bytes).expect("tower");
    assert!(!tower.floors.is_empty());
    let pm = declarations::decode_pet_mount_progression(&bytes).expect("pet_mount_progression");
    assert!(!pm.mount_upgrade.lines.is_empty());
    let trials = declarations::decode_trials(&bytes).expect("trials");
    assert!(!trials.trials.is_empty());

    let lines = equipment::decode_equipment_lines(&bytes).expect("equipment_lines");
    assert!(!lines.lines.is_empty());
    let inlay = equipment::decode_equipment_inlay(&bytes).expect("equipment_inlay");
    assert!(!inlay.stats.is_empty());
    let recycle = equipment::decode_equipment_recycle(&bytes).expect("equipment_recycle");
    assert!(!recycle.classes.is_empty());
    let refine = equipment::decode_equipment_refine(&bytes).expect("equipment_refine");
    assert!(!refine.tiers.is_empty());

    let act = goals_gifts::decode_activity_tasks(&bytes).expect("activity_tasks");
    assert!(!act.tasks.is_empty());
    let daily = goals_gifts::decode_daily_commissions(&bytes).expect("daily_commissions");
    assert!(!daily.stages.is_empty());
    let (ws, ach) = goals_gifts::decode_goals(&bytes).expect("goals");
    assert!(!ws.weekly_chests.is_empty() && !ach.achievements.is_empty());
    let cal = goals_gifts::decode_event_calendar(&bytes).expect("event_calendar");
    assert!(!cal.events.is_empty());
    let old_gifts = goals_gifts::decode_old_player_gifts(&bytes).expect("old_player_gifts");
    assert!(!old_gifts.batch.is_empty());
    let hol = goals_gifts::decode_holiday_gifts(&bytes).expect("holiday_gifts");
    assert!(!hol.gifts.is_empty());
}

#[test]
fn v3_config_bundle_decodes_from_world_tables_fbs() {
    let fbs_bundle =
        V3ConfigBundle::from_world_tables_bytes(&world_tables_bytes()).expect("fbs v3 bundle");
    assert_eq!(
        fbs_bundle.economy.currency.max_balance,
        1_000_000_000_000_000_000
    );
    assert!(!fbs_bundle.economy.always_bound_items.is_empty());
    assert!(!fbs_bundle.map_policy.maps.is_empty());
    assert_eq!(fbs_bundle.world_bosses.schema_version, 1);
    assert!(!fbs_bundle.titles.titles.is_empty());
}

#[test]
fn world_tables_rejects_corrupted_or_unidentified_buffers_fail_closed() {
    assert!(verify(&[]).is_err(), "empty buffer must fail");
    assert!(verify(&[0u8; 7]).is_err(), "short buffer must fail");

    let mut bad_ident = world_tables_bytes();
    bad_ident[4..8].copy_from_slice(b"BAD!");
    assert!(verify(&bad_ident).is_err(), "wrong file_identifier must fail");

    let truncated = &world_tables_bytes()[..64];
    assert!(verify(truncated).is_err(), "truncated buffer must fail");

    let mut garbled = vec![0xFFu8; 128];
    garbled[4..8].copy_from_slice(b"XWT1");
    assert!(verify(&garbled).is_err(), "corrupted flatbuffer must fail");
}
