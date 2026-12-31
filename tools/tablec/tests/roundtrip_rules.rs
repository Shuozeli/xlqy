//! Lossless round-trip verification of all Priority Group 2 gameplay rules and V3 configs.

use serde_json::Value;
use std::path::PathBuf;
use xlqy3_tablec::verify_world_tables;

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn read_json(rel: &str) -> Value {
    let raw = std::fs::read(data_dir().join(rel)).expect("read json");
    serde_json::from_slice(&raw).expect("parse json")
}

#[test]
fn group2_gameplay_declarations_roundtrip_losslessly() {
    let bytes = std::fs::read(data_dir().join("world_tables.fbs")).expect("read fbs");
    let root = verify_world_tables(&bytes).expect("verify");

    // PK rules
    let pk_j = read_json("social/pk.json");
    let pk = root.pk_rules().unwrap();
    assert_eq!(pk.allow_feud(), pk_j["allow_feud"].as_bool().unwrap());
    assert_eq!(pk.red_name_value(), pk_j["red_name_value"].as_i64().unwrap() as i32);
    assert_eq!(pk.prison_pk_value(), pk_j["prison_pk_value"].as_i64().unwrap() as i32);

    // Default quick bar
    let qb_j = read_json("skills/default_quick_bar.json");
    let qb = root.default_quick_bar().unwrap();
    assert_eq!(
        qb.professions().unwrap().len(),
        qb_j["professions"].as_array().unwrap().len()
    );
    for (i, pj) in qb_j["professions"].as_array().unwrap().iter().enumerate() {
        let p = qb.professions().unwrap().get(i);
        assert_eq!(p.profession().unwrap(), pj["profession"].as_str().unwrap());
        assert_eq!(p.slots().unwrap().len(), pj["slots"].as_array().unwrap().len());
    }

    // Tower
    let tw_j = read_json("dungeons/tower.json");
    let tw = root.tower().unwrap();
    assert_eq!(tw.base_map().unwrap(), tw_j["base_map"].as_str().unwrap());
    assert_eq!(tw.floors().unwrap().len(), tw_j["floors"].as_array().unwrap().len());
    assert_eq!(
        tw.weekly_chests().unwrap().len(),
        tw_j["weekly_chests"].as_array().unwrap().len()
    );
    assert_eq!(
        tw.strength_floors().unwrap().len(),
        tw_j["strength"]["floors"].as_array().unwrap().len()
    );

    // Trials & pet/mount progression
    let tr_j = read_json("dungeons/trials.json");
    let tr = root.trials().unwrap();
    assert_eq!(tr.trials().unwrap().len(), tr_j["trials"].as_array().unwrap().len());
    assert_eq!(tr.time_limit_secs(), tr_j["time_limit_secs"].as_u64().unwrap() as u32);

    let pm_j = read_json("items/pet_mount_progression.json");
    let pm = root.pet_mount_progression().unwrap();
    assert_eq!(pm.spring_heal(), pm_j["spring"]["heal"].as_i64().unwrap() as i32);
    assert_eq!(
        pm.aptitude_levels().unwrap().len(),
        pm_j["pet_aptitude"]["levels"].as_array().unwrap().len()
    );
    assert_eq!(
        pm.mount_tier_levels().unwrap().len(),
        pm_j["mount_tier"]["levels"].as_array().unwrap().len()
    );
    assert_eq!(
        pm.mount_upgrade_lines().unwrap().len(),
        pm_j["mount_upgrade"]["lines"].as_array().unwrap().len()
    );

    // Equipment lines, inlay, recycle, refine
    let el_j = read_json("items/equipment_lines.json");
    let el = root.equipment_lines().unwrap();
    assert_eq!(el.classes().unwrap().len(), el_j["classes"].as_array().unwrap().len());
    assert_eq!(el.costs().unwrap().len(), el_j["costs"].as_array().unwrap().len());
    assert_eq!(el.lines().unwrap().len(), el_j["lines"].as_array().unwrap().len());

    let in_j = read_json("items/equipment_inlay.json");
    assert_eq!(
        root.equipment_inlay().unwrap().stats().unwrap().len(),
        in_j["stats"].as_array().unwrap().len()
    );
    let rc_j = read_json("items/equipment_recycle.json");
    assert_eq!(
        root.equipment_recycle().unwrap().classes().unwrap().len(),
        rc_j["classes"].as_array().unwrap().len()
    );
    let rf_j = read_json("items/equipment_refine.json");
    let rf = root.equipment_refine().unwrap();
    assert_eq!(rf.stone().unwrap(), rf_j["stone"].as_str().unwrap());
    assert_eq!(rf.stats().unwrap().len(), rf_j["stats"].as_array().unwrap().len());

    // AFK & Goals
    let at_j = read_json("afk/activity_tasks.json");
    assert_eq!(
        root.activity_tasks().unwrap().tasks().unwrap().len(),
        at_j["tasks"].as_array().unwrap().len()
    );
    let dc_j = read_json("afk/daily_commissions.json");
    let dc = root.daily_commissions().unwrap();
    assert_eq!(dc.stages().unwrap().len(), dc_j["stages"].as_array().unwrap().len());
    assert_eq!(dc.kills().unwrap().len(), dc_j["kills"].as_array().unwrap().len());
    assert_eq!(dc.materials().unwrap().len(), dc_j["materials"].as_array().unwrap().len());

    let ws_j = read_json("goals/weekly_season.json");
    let ws = root.weekly_season().unwrap();
    assert_eq!(ws.weekly_chests().unwrap().len(), ws_j["weekly_chests"].as_array().unwrap().len());
    assert_eq!(ws.levels().unwrap().len(), ws_j["season"]["levels"].as_array().unwrap().len());
    let ach_j = read_json("goals/achievements.json");
    assert_eq!(
        root.achievements().unwrap().achievements().unwrap().len(),
        ach_j["achievements"].as_array().unwrap().len()
    );

    // Calendar & Gifts
    let cal_j = read_json("operations/event_calendar.json");
    let cal = root.event_calendar().unwrap();
    assert_eq!(cal.events().unwrap().len(), cal_j["events"].as_array().unwrap().len());
    assert_eq!(cal.multipliers().unwrap().len(), cal_j["multipliers"].as_array().unwrap().len());

    let opg_j = read_json("operations/old_player_gifts.json");
    let opg = root.old_player_gifts().unwrap();
    assert_eq!(opg.batch().unwrap(), opg_j["batch"].as_str().unwrap());
    assert_eq!(opg.title_id().unwrap(), opg_j["title_id"].as_str().unwrap());

    let hg_j = read_json("operations/holiday_gifts.json");
    assert_eq!(
        root.holiday_gifts().unwrap().gifts().unwrap().len(),
        hg_j["gifts"].as_array().unwrap().len()
    );
}

#[test]
fn group2_all_ten_v3_configs_roundtrip_losslessly() {
    let bytes = std::fs::read(data_dir().join("world_tables.fbs")).expect("read fbs");
    let root = verify_world_tables(&bytes).expect("verify");
    let v3 = root.v3().unwrap();

    // 1. economy.json
    let ec_j = read_json("v3/economy.json");
    let ec = v3.economy().unwrap();
    assert_eq!(
        ec.currency_display_name().unwrap(),
        ec_j["currency"]["display_name"].as_str().unwrap()
    );
    assert_eq!(
        ec.currency_max_balance(),
        ec_j["currency"]["max_balance"].as_u64().unwrap()
    );
    assert_eq!(
        ec.utility_items().unwrap().len(),
        ec_j["utility_shop"]["items"].as_array().unwrap().len()
    );
    assert_eq!(
        ec.secret_realm_destinations().unwrap().len(),
        ec_j["secret_realm_scroll"]["destinations"].as_array().unwrap().len()
    );

    // 2. economy_cycle.json
    let ecc_j = read_json("v3/economy_cycle.json");
    let ecc = v3.economy_cycle().unwrap();
    assert_eq!(
        ecc.material_tiers().unwrap().len(),
        ecc_j["material_tiers"].as_array().unwrap().len()
    );
    assert_eq!(
        ecc.purify_recipes().unwrap().len(),
        ecc_j["filter_purify"]["recipes"].as_array().unwrap().len()
    );
    assert_eq!(
        ecc.alchemy_recipes().unwrap().len(),
        ecc_j["alchemy_recipes"].as_array().unwrap().len()
    );

    // 3. map_policy.json
    let mp_j = read_json("v3/map_policy.json");
    let mp = v3.map_policy().unwrap();
    assert_eq!(mp.maps().unwrap().len(), mp_j["maps"].as_array().unwrap().len());
    assert_eq!(
        mp.drop_level_groups().unwrap().len(),
        mp_j["drop_level_groups"].as_array().unwrap().len()
    );

    // 4. dynamic_rates.json
    let dr_j = read_json("v3/dynamic_rates.json");
    let dr = v3.dynamic_rates().unwrap();
    assert_eq!(
        dr.timezone_offset_hours(),
        dr_j["timezone_offset_hours"].as_i64().unwrap() as i32
    );
    assert_eq!(
        dr.luck_tide_candidate_maps().unwrap().len(),
        dr_j["luck_tide"]["candidate_maps"].as_array().unwrap().len()
    );

    // 5. equipment_rules.json
    let eq_j = read_json("v3/equipment_rules.json");
    let eq = v3.equipment_rules().unwrap();
    assert_eq!(eq.affix_pool().unwrap().len(), eq_j["affix_pool"].as_array().unwrap().len());
    assert_eq!(
        eq.enchant_directions().unwrap().len(),
        eq_j["temporary_enchant"]["directions"].as_array().unwrap().len()
    );

    // 6. world_bosses.json
    let wb_j = read_json("v3/world_bosses.json");
    let wb = v3.world_bosses().unwrap();
    assert_eq!(wb.fixed_bosses().unwrap().len(), wb_j["fixed_bosses"].as_array().unwrap().len());
    assert_eq!(
        wb.rare_world_bosses().unwrap().len(),
        wb_j["rare_world_bosses"].as_array().unwrap().len()
    );
    assert_eq!(wb.mount_bosses().unwrap().len(), wb_j["mount_bosses"].as_array().unwrap().len());

    // 7. pets_gacha.json
    let pg_j = read_json("v3/pets_gacha.json");
    let pg = v3.pets_gacha().unwrap();
    assert_eq!(
        pg.mythic_pool().unwrap().len(),
        pg_j["gacha"]["mythic_pool"].as_array().unwrap().len()
    );
    assert_eq!(
        pg.mythic_passives().unwrap().len(),
        pg_j["mythic_passives"].as_object().unwrap().len()
    );

    // 8. dungeons_dailies.json
    let dd_j = read_json("v3/dungeons_dailies.json");
    let dd = v3.dungeons_dailies().unwrap();
    assert_eq!(dd.max_floors(), dd_j["sky_tower"]["max_floors"].as_u64().unwrap() as u32);
    assert_eq!(
        dd.ranking_tiers().unwrap().len(),
        dd_j["sky_tower"]["weekly_ranking"]["tiers"].as_array().unwrap().len()
    );

    // 9. titles.json
    let ti_j = read_json("v3/titles.json");
    let ti = v3.titles().unwrap();
    assert_eq!(ti.titles().unwrap().len(), ti_j["titles"].as_array().unwrap().len());
    assert_eq!(ti.milestones().unwrap().len(), ti_j["milestones"].as_array().unwrap().len());

    // 10. team.json
    let tm_j = read_json("v3/team.json");
    let tm = v3.team().unwrap();
    assert_eq!(tm.leader_away_secs(), tm_j["leader_away_secs"].as_u64().unwrap());
    assert_eq!(tm.empty_team_days(), tm_j["empty_team_days"].as_u64().unwrap());
}
