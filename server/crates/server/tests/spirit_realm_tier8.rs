//! Integration tests for Track N1:
//! - Brand-new procedural map 「灵材秘境」 (registration, `.obs` passability, 4-quadrant spawns)
//! - Tier 8 (`八级`) items & high-value 3.0 purify/alchemy recipes via `V3RuntimeService`
//! - Timed secret-realm ticket purchase, free re-entry, in-place renewal, cap, and FlatBuffers round-trip.

use std::collections::HashSet;
use std::path::PathBuf;

use rand::rngs::SmallRng;
use rand::SeedableRng;
use xlqy3_server::items::ItemCatalogue;
use xlqy3_server::v3_config;
use xlqy3_server::v3_service::V3RuntimeService;
use xlqy3_shared::models::{ItemSlot, PlayerState};
use xlqy3_shared::v3::codec::{decode_state_frame, encode_state_frame, V3ActionKind};

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn ensure_v3_config() {
    let _ = v3_config::init_global(data_dir());
}

#[test]
fn spirit_realm_map_registration_passability_and_four_quadrant_spawns() {
    ensure_v3_config();
    let root = data_dir();
    let cfg = v3_config::current();

    let policy = cfg.policy_for_map("灵材秘境");
    assert!(policy.allow_afk);
    assert!(policy.allow_gathering);
    assert!(policy.allow_death_immunity);
    assert!(!policy.allow_wild_pet_capture);
    assert!(!policy.land_scroll_selectable);
    assert!(!policy.scale_monsters);
    assert_eq!(policy.entrance, [6400, 4800]);

    // Verify .obs grid bytes directly for entrance & all 476 spawns (including 16 遗落宝箱).
    let obs_cat: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("maps/obstacles/catalogue.json")).expect("obs cat"),
    )
    .expect("parse obs cat");
    let rec = obs_cat["maps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "灵材秘境")
        .expect("灵材秘境 in obstacles catalogue");
    let cols = rec["cols"].as_u64().unwrap() as usize;
    let rows = rec["rows"].as_u64().unwrap() as usize;
    assert_eq!((cols, rows), (200, 300));
    let obs_raw =
        std::fs::read(root.join("maps").join(rec["file"].as_str().unwrap())).expect("read .obs");
    let cell_val = |x: usize, y: usize| -> u16 {
        let idx = ((y / 32) * cols + (x / 64)) * 2;
        u16::from_le_bytes([obs_raw[idx], obs_raw[idx + 1]])
    };
    assert_eq!(cell_val(6400, 4800), 0, "entrance (6400,4800) must be passable");

    let pop_text =
        std::fs::read_to_string(root.join("monsters/population_by_map.json")).expect("population");
    let pop_json: serde_json::Value = serde_json::from_str(&pop_text).expect("parse population");
    let spawns = pop_json["灵材秘境"].as_array().expect("灵材秘境 spawns");
    assert_eq!(spawns.len(), 476, "expected 476 spawns (460 + 16 遗落宝箱)");
    let lost_chest_count = spawns
        .iter()
        .filter(|sp| sp["name"].as_str() == Some("遗落宝箱"))
        .count();
    assert_eq!(lost_chest_count, 16, "expected 16 遗落宝箱 across 4 quadrants");

    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    for sp in spawns {
        let sid = sp["spawn_id"].as_str().expect("spawn_id");
        assert!(ids.insert(sid.to_string()), "duplicate spawn_id {sid}");
        let name = sp["name"].as_str().expect("name");
        names.insert(name.to_string());
        let x = sp["x"].as_u64().expect("x") as usize;
        let y = sp["y"].as_u64().expect("y") as usize;
        assert_eq!(
            cell_val(x, y),
            0,
            "spawn {sid} at ({x},{y}) must be passable (val == 0)"
        );
    }
    for required in [
        "五级矿藏", "六级矿藏", "七级矿藏", "八级矿藏", "八级灵石",
        "五级药草", "六级药草", "七级药草", "八级药草",
        "紫檀木", "金刚木", "晨露水", "八级神木", "八级灵泉",
        "白豹", "黑熊", "雪熊", "灵境雪麟", "太古玄龟",
        "遗落宝箱",
    ] {
        assert!(names.contains(required), "missing spawn '{required}' in 灵材秘境");
    }

    // Verify 遗落宝箱 template respawn is reduced to 20 minutes (1200s).
    let templates_text =
        std::fs::read_to_string(root.join("monsters/templates.json")).expect("templates.json");
    let templates_json: serde_json::Value =
        serde_json::from_str(&templates_text).expect("parse templates.json");
    let lost_chest = templates_json
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["template_id"].as_str() == Some("npc-template/npc-list/遗落宝箱"))
        .expect("遗落宝箱 template");
    assert_eq!(lost_chest["respawn_secs"].as_u64(), Some(1200));
}

#[test]
fn tier8_materials_and_recipes_execute_through_v3_service() {
    ensure_v3_config();
    let root = data_dir();
    let items = ItemCatalogue::load(&root).expect("items");

    for mat in [
        "玄天陨铁", "太古星晶", "太初灵石",
        "九叶还魂草", "太清灵芝", "建木神枝", "瑶池仙露",
        "太古兽皮", "神兽灵筋",
    ] {
        let def = items.definition(mat).unwrap_or_else(|| panic!("missing Tier 8 item {mat}"));
        assert!(def.behavior.stack.enabled, "{mat} must stack");
        assert!(def.behavior.can_trade, "{mat} must be tradable");
        assert!(!def.kind.equipment, "{mat} must not be equipment");
    }

    let mut svc = V3RuntimeService::without_storage();
    let mut rng = SmallRng::seed_from_u64(42);
    let mut player = PlayerState::default();
    player.name = "八级炼器师".into();
    player.map = "杭州城".into();
    player.life = 100;
    player.gold = 100_000;

    let give = |player: &mut PlayerState, name: &str, count: u32| {
        let def = items.definition(name).expect(name);
        let mut slot = ItemSlot::default();
        slot.name = def.name.clone();
        slot.kind = def.kind.source_id;
        slot.quantity = count as u16;
        let idx = player
            .inventory
            .bag
            .iter()
            .position(|s| s.is_none())
            .expect("bag slot");
        player.inventory.bag[idx] = Some(slot);
    };
    give(&mut player, "玄天陨铁", 20);
    give(&mut player, "太古星晶", 20);
    give(&mut player, "太初灵石", 20);
    give(&mut player, "滤鼎催化液", 10);

    let now_ms = 1_700_000_000_000u64;
    let (st_purify, _) = svc.handle_session_action(
        &mut player,
        &items,
        now_ms,
        V3ActionKind::FilterPurify,
        "ore_t8_sand",
        1,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_purify.ok, "ore_t8_sand failed: {}", st_purify.message);
    assert!(st_purify.message.contains("神阶灵砂"));

    let (st_craft, _) = svc.handle_session_action(
        &mut player,
        &items,
        now_ms,
        V3ActionKind::AlchemyCraft,
        "t8_enhance_gem",
        1,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_craft.ok, "t8_enhance_gem failed: {}", st_craft.message);
    assert!(st_craft.message.contains("强化宝石×2"));
    assert_eq!(player.gold, 70_000);
}

#[test]
fn timed_ticket_purchase_reentry_inplace_renewal_cap_and_wire_roundtrip() {
    ensure_v3_config();
    let items = ItemCatalogue::load(&data_dir()).expect("items");
    let mut svc = V3RuntimeService::without_storage();
    let mut rng = SmallRng::seed_from_u64(7);
    let mut player = PlayerState::default();
    player.name = "灵材试炼客".into();
    player.map = "杭州城".into();
    player.life = 100;
    player.gold = 2_000_000;
    let now_ms = 1_700_000_000_000u64;

    // 1. Invalid duration rejected with 0 gold deducted.
    let (st_bad, tp_bad) = svc.handle_session_action(
        &mut player,
        &items,
        now_ms,
        V3ActionKind::SecretRealmTravel,
        "spirit_material_realm",
        45,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(!st_bad.ok);
    assert!(tp_bad.is_none());
    assert_eq!(player.gold, 2_000_000);

    // 2. Buy 30-min tier (30,000 钱) -> teleports to 灵材秘境 (6400, 4800).
    let (st_buy, tp_buy) = svc.handle_session_action(
        &mut player,
        &items,
        now_ms,
        V3ActionKind::SecretRealmTravel,
        "spirit_material_realm",
        30,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_buy.ok, "buy failed: {}", st_buy.message);
    assert_eq!(tp_buy, Some(("灵材秘境".into(), 6400, 4800)));
    assert_eq!(player.gold, 1_970_000);
    assert_eq!(
        svc.timed_realm_expires_at(&player.name, "灵材秘境"),
        now_ms + 30 * 60_000
    );

    // 3. Free re-entry (`param_u64 == 0`) while outside with active ticket costs 0 钱.
    let (st_re, tp_re) = svc.handle_session_action(
        &mut player,
        &items,
        now_ms + 60_000,
        V3ActionKind::SecretRealmTravel,
        "spirit_material_realm",
        0,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_re.ok);
    assert_eq!(tp_re, Some(("灵材秘境".into(), 6400, 4800)));
    assert_eq!(player.gold, 1_970_000);

    // 4. Inside 灵材秘境: in-place renewal (60 min = 50,000 钱) produces NO teleport and extends time!
    player.map = "灵材秘境".into();
    let (st_renew, tp_renew) = svc.handle_session_action(
        &mut player,
        &items,
        now_ms + 60_000,
        V3ActionKind::SecretRealmTravel,
        "spirit_material_realm",
        60,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_renew.ok);
    assert!(tp_renew.is_none(), "in-place renewal must not teleport");
    assert_eq!(player.gold, 1_920_000);
    assert_eq!(
        svc.timed_realm_expires_at(&player.name, "灵材秘境"),
        now_ms + 90 * 60_000
    );
    assert_eq!(st_renew.active_timed_realm_map, "灵材秘境");
    assert_eq!(st_renew.active_timed_realm_remaining_secs, 89 * 60);

    // Wire round-trip preserves timed_tiers & active_timed_realm HUD fields.
    let wire_bytes = encode_state_frame(&st_renew);
    let decoded = decode_state_frame(&wire_bytes).expect("decode S2cV3State");
    assert_eq!(decoded.active_timed_realm_map, "灵材秘境");
    assert_eq!(decoded.active_timed_realm_remaining_secs, 89 * 60);
    let opt = decoded
        .realm_options
        .iter()
        .find(|o| o.id == "spirit_material_realm")
        .expect("spirit_material_realm option");
    assert_eq!(opt.timed_tiers.len(), 5);
    assert_eq!(opt.active_remaining_secs, 89 * 60);

    // 5. Accumulation cap: extending up to 720 min caps at now + 720 min; further renewal refuses without charging.
    let (st_cap1, _) = svc.handle_session_action(
        &mut player,
        &items,
        now_ms + 60_000,
        V3ActionKind::SecretRealmTravel,
        "spirit_material_realm",
        480,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_cap1.ok);
    let (st_cap2, _) = svc.handle_session_action(
        &mut player,
        &items,
        now_ms + 60_000,
        V3ActionKind::SecretRealmTravel,
        "spirit_material_realm",
        480,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_cap2.ok);
    assert_eq!(
        svc.timed_realm_expires_at(&player.name, "灵材秘境"),
        now_ms + 60_000 + 720 * 60_000
    );
    let gold_at_cap = player.gold;
    let (st_over, _) = svc.handle_session_action(
        &mut player,
        &items,
        now_ms + 60_000,
        V3ActionKind::SecretRealmTravel,
        "spirit_material_realm",
        30,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(!st_over.ok);
    assert_eq!(player.gold, gold_at_cap, "must not charge when already at cap");
}
