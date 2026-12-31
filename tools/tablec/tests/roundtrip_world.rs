//! Lossless round-trip verification of all Priority Group 1 static world catalogues.

use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use xlqy3_tablec::common::fnv1a64;
use xlqy3_tablec::verify_world_tables;

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn read_json(rel: &str) -> Value {
    let raw = std::fs::read(data_dir().join(rel)).expect("read json");
    serde_json::from_slice(&raw).expect("parse json")
}

#[test]
fn group1_npcs_loot_and_death_scripts_roundtrip_losslessly() {
    let bytes = std::fs::read(data_dir().join("world_tables.fbs")).expect("read fbs");
    let root = verify_world_tables(&bytes).expect("verify");
    let pool = root.strings().unwrap();
    let s = |idx: u32| pool.get(idx as usize);

    // 1. NPC templates + fixed spawns + population spawns
    let npc = root.npc_catalogue().unwrap();
    let tpl_json = read_json("monsters/templates.json");
    let tpl_arr = tpl_json.as_array().unwrap();
    let fb_tpls = npc.templates().unwrap();
    assert_eq!(fb_tpls.len(), tpl_arr.len());
    for (i, j) in tpl_arr.iter().enumerate() {
        let t = fb_tpls.get(i);
        assert_eq!(s(t.template_id_idx()), j["template_id"].as_str().unwrap_or(""));
        assert_eq!(s(t.name_idx()), j["name"].as_str().unwrap());
        assert_eq!(t.level(), j["level"].as_u64().unwrap() as u8);
        assert_eq!(t.life_max(), j["life_max"].as_i64().unwrap() as i32);
        assert_eq!(t.exp_reward(), j["exp_reward"].as_i64().unwrap());
        assert_eq!(s(t.drop_table_idx()), j["drop_table"].as_str().unwrap());
        let mf_j = j["magic_files"].as_array().map_or(0, Vec::len);
        assert_eq!(t.magic_file_indices().map_or(0, |v| v.len()), mf_j);
    }

    let by_map_j: BTreeMap<String, Vec<Value>> =
        serde_json::from_value(read_json("monsters/by_map.json")).unwrap();
    let fb_fixed = npc.fixed_by_map().unwrap();
    assert_eq!(fb_fixed.len(), by_map_j.len());
    for ((map, rows), i) in by_map_j.iter().zip(0..fb_fixed.len()) {
        let m = fb_fixed.get(i);
        assert_eq!(s(m.map_name_idx()), map.as_str());
        let sp = m.spawns().unwrap();
        assert_eq!(sp.len(), rows.len());
        for (row, r_idx) in rows.iter().zip(0..sp.len()) {
            let rec = sp.get(r_idx);
            assert_eq!(s(rec.spawn_id_idx()), row["spawn_id"].as_str().unwrap());
            assert_eq!(s(rec.template_id_idx()), row["template_id"].as_str().unwrap());
            assert_eq!(rec.x(), row["x"].as_u64().unwrap() as u16);
            assert_eq!(rec.y(), row["y"].as_u64().unwrap() as u16);
        }
    }

    let pop_j: BTreeMap<String, Vec<Value>> =
        serde_json::from_value(read_json("monsters/population_by_map.json")).unwrap();
    let fb_pop = npc.populations_by_map().unwrap();
    assert_eq!(fb_pop.len(), pop_j.len());
    for ((map, rows), i) in pop_j.iter().zip(0..fb_pop.len()) {
        let m = fb_pop.get(i);
        assert_eq!(s(m.map_name_idx()), map.as_str());
        let sp = m.spawns().unwrap();
        assert_eq!(sp.len(), rows.len());
        for (row, r_idx) in rows.iter().zip(0..sp.len()) {
            let rec = sp.get(r_idx);
            let reconstructed = if rec.spawn_id_override_idx() == 0 {
                format!(
                    "npc-spawn/population/{}/{}/{:04}",
                    map,
                    s(rec.name_idx()),
                    rec.source_slot()
                )
            } else {
                s(rec.spawn_id_override_idx()).to_owned()
            };
            assert_eq!(reconstructed, row["spawn_id"].as_str().unwrap());
            assert_eq!(rec.x(), row["x"].as_u64().unwrap() as u16);
            assert_eq!(rec.y(), row["y"].as_u64().unwrap() as u16);
            assert_eq!(rec.source_row(), row["source_row"].as_u64().unwrap() as u32);
        }
    }

    // 2. Quest target spawns
    let qts_j = read_json("monsters/quest_target_spawns.json");
    let qts = root.quest_target_spawns().unwrap();
    assert_eq!(qts.respawn_secs(), qts_j["respawn_secs"].as_u64().unwrap() as u32);
    assert_eq!(qts.groups().unwrap().len(), qts_j["groups"].as_array().unwrap().len());

    // 3. Loot drops
    let loot_j = read_json("monsters/source_drops.json");
    let loot = root.loot().unwrap();
    assert_eq!(loot.drop_sections().unwrap().len(), loot_j["drop_sections"].as_array().unwrap().len());
    assert_eq!(loot.task_sections().unwrap().len(), loot_j["task_sections"].as_array().unwrap().len());
    assert_eq!(loot.task_completion().unwrap().len(), loot_j["task_completion"].as_array().unwrap().len());

    // 4. Death scripts
    let ds_j = read_json("monsters/source_death_scripts.json");
    let ds = root.death_scripts().unwrap();
    let ds_arr = ds_j["scripts"].as_array().unwrap();
    assert_eq!(ds.scripts().unwrap().len(), ds_arr.len());
    assert_eq!(
        ds.supported_host_commands().unwrap().len(),
        ds_j["supported_host_commands"].as_array().unwrap().len()
    );
    for (i, sj) in ds_arr.iter().enumerate() {
        let sc = ds.scripts().unwrap().get(i);
        assert_eq!(s(sc.requested_path_idx()), sj["requested_path"].as_str().unwrap());
        assert_eq!(sc.resolved(), sj["resolved"].as_bool().unwrap());
        assert_eq!(
            sc.instructions().unwrap().len(),
            sj["instructions"].as_array().unwrap().len()
        );
    }
}

#[test]
fn group1_shops_crafting_and_items_roundtrip_losslessly() {
    let bytes = std::fs::read(data_dir().join("world_tables.fbs")).expect("read fbs");
    let root = verify_world_tables(&bytes).expect("verify");

    let sh_j = read_json("items/shops.json");
    let sh = root.shops().unwrap();
    assert_eq!(sh.shops().unwrap().len(), sh_j["shops"].as_array().unwrap().len());
    assert_eq!(sh.cash_items().unwrap().len(), sh_j["cash_items"].as_array().unwrap().len());

    let sc_j = read_json("items/shop_changes.json");
    let sc = root.shop_changes().unwrap();
    assert_eq!(sc.never_sell().unwrap().len(), sc_j["never_sell"].as_array().unwrap().len());
    assert_eq!(sc.removed_pages().unwrap().len(), sc_j["removed_pages"].as_array().unwrap().len());
    assert_eq!(sc.removed().unwrap().len(), sc_j["removed"].as_array().unwrap().len());
    assert_eq!(sc.replaced().unwrap().len(), sc_j["replaced"].as_array().unwrap().len());
    assert_eq!(sc.added().unwrap().len(), sc_j["added"].as_array().unwrap().len());
    assert_eq!(sc.prices().unwrap().len(), sc_j["prices"].as_array().unwrap().len());

    let cr_j = read_json("items/crafting.json");
    let cr = root.crafting().unwrap();
    assert_eq!(cr.recipes().unwrap().len(), cr_j["recipes"].as_array().unwrap().len());
    assert_eq!(cr.decomposition().unwrap().len(), cr_j["decomposition"].as_array().unwrap().len());
    assert_eq!(cr.epuration().unwrap().len(), cr_j["epuration"].as_array().unwrap().len());
    assert_eq!(cr.enchantments().unwrap().len(), cr_j["enchantments"].as_array().unwrap().len());
    assert_eq!(cr.refinement().unwrap().len(), cr_j["refinement"].as_array().unwrap().len());
    assert_eq!(cr.life_skills().unwrap().len(), cr_j["life_skills"].as_array().unwrap().len());

    let rf_j = read_json("items/recipe_fixes.json");
    assert_eq!(
        root.recipe_fixes().unwrap().fixes().unwrap().len(),
        rf_j["fixes"].as_array().unwrap().len()
    );
    let er_j = read_json("items/enhancement_rules.json");
    assert_eq!(
        root.enhancement_rules().unwrap().rules_by_star().unwrap().len(),
        er_j["rules_by_star"].as_array().unwrap().len()
    );

    let ext_j = read_json("items/extension_items.json");
    assert_eq!(
        root.item_extensions().unwrap().items().unwrap().len(),
        ext_j["items"].as_array().unwrap().len()
    );

    let ps_j = read_json("items/potion_scaling.json");
    let ps = root.potion_scaling().unwrap();
    assert_eq!(ps.items().unwrap().len(), ps_j["items"].as_array().unwrap().len());
    assert_eq!(ps.unscaled().unwrap().len(), ps_j["unscaled"].as_array().unwrap().len());
}

#[test]
fn group1_companions_gathering_maps_and_sprites_roundtrip_losslessly() {
    let bytes = std::fs::read(data_dir().join("world_tables.fbs")).expect("read fbs");
    let root = verify_world_tables(&bytes).expect("verify");
    let pool = root.strings().unwrap();

    // Mounts (gameplay + render)
    let m_j = read_json("items/mounts.json");
    let m = root.mounts().unwrap();
    assert_eq!(m.mounts().unwrap().len(), m_j["mounts"].as_array().unwrap().len());
    assert_eq!(m.visuals().unwrap().len(), m_j["visuals"].as_object().unwrap().len());
    assert_eq!(m.rider_visuals().unwrap().len(), m_j["rider_visuals"].as_object().unwrap().len());
    assert_eq!(m.layer_orders().unwrap().len(), m_j["layer_orders"].as_object().unwrap().len());

    // Pets & summons
    let pet_j = read_json("pets/catalogue.json");
    assert_eq!(root.pets().unwrap().pets().unwrap().len(), pet_j["pets"].as_array().unwrap().len());
    let sum_j = read_json("summons/catalogue.json");
    let sum = root.summons().unwrap();
    assert_eq!(sum.skills().unwrap().len(), sum_j["skills"].as_array().unwrap().len());
    assert_eq!(sum.visuals().unwrap().len(), sum_j["visuals"].as_array().unwrap().len());

    // Gathering, peeling, herb additions, flowers
    let g_j = read_json("gathering/catalogue.json");
    let p_j = read_json("gathering/peeling.json");
    let g = root.gathering().unwrap();
    assert_eq!(g.categories().unwrap().len(), g_j["categories"].as_array().unwrap().len());
    assert_eq!(
        g.peeling_category().unwrap().tables().unwrap().len(),
        p_j["category"]["tables"].as_array().unwrap().len()
    );
    let ha_j = read_json("gathering/herb_additions.json");
    assert_eq!(
        root.herb_additions().unwrap().additions().unwrap().len(),
        ha_j["additions"].as_array().unwrap().len()
    );
    let fl_j = read_json("social/flowers.json");
    let fl = root.flowers().unwrap();
    assert_eq!(fl.flowers().unwrap().len(), fl_j["flowers"].as_array().unwrap().len());
    assert_eq!(fl.flowers().unwrap().get(0).name().unwrap(), fl_j["flowers"][0]["name"].as_str().unwrap());

    // Teleport, obstacles, client traps
    let tp_j = read_json("maps/interactions/catalogue.json");
    let tp = root.teleport().unwrap();
    assert_eq!(tp.maps().unwrap().len(), tp_j["maps"].as_array().unwrap().len());
    assert_eq!(tp.regions().unwrap().len(), tp_j["regions"].as_array().unwrap().len());
    assert_eq!(tp.npc_portals().unwrap().len(), tp_j["npc_portals"].as_array().unwrap().len());

    let obs_raw = std::fs::read(data_dir().join("maps/obstacles/catalogue.json")).unwrap();
    let obs_j: Value = serde_json::from_slice(&obs_raw).unwrap();
    let obs = root.obstacles().unwrap();
    assert_eq!(obs.source_fnv1a64(), fnv1a64(&obs_raw));
    assert_eq!(obs.maps().unwrap().len(), obs_j["maps"].as_array().unwrap().len());

    let ct_raw = std::fs::read(data_dir().join("maps/client_traps/catalogue.json")).unwrap();
    let ct_j: Value = serde_json::from_slice(&ct_raw).unwrap();
    let ct = root.client_traps().unwrap();
    assert_eq!(ct.source_fnv1a64(), fnv1a64(&ct_raw));
    assert_eq!(ct.maps().unwrap().len(), ct_j["maps"].as_array().unwrap().len());

    // Actor sprites
    let sp_j = read_json("sprites/actor_sprites.json");
    let sp = root.actor_sprites().unwrap();
    assert_eq!(sp.enemies().unwrap().len(), sp_j["enemies"].as_object().unwrap().len());
    assert_eq!(sp.npcs().unwrap().len(), sp_j["npcs"].as_object().unwrap().len());
    assert_eq!(sp.supplemental().unwrap().len(), sp_j["supplemental"].as_object().unwrap().len());
    assert_eq!(sp.players().unwrap().len(), sp_j["players"].as_object().unwrap().len());
    let first_enemy_key = sp_j["enemies"].as_object().unwrap().keys().next().unwrap();
    assert_eq!(pool.get(sp.enemies().unwrap().get(0).key_idx() as usize), first_enemy_key.as_str());
}
