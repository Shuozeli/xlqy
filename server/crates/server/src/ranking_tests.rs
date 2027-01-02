//! Unit tests for Track N3: ranking-linked #1 crown titles, anti-PK-griefing
//! red-name exclusion, 华中击杀榜 (#7), 装备收集榜 (#8), permanent grinder
//! titles (`万器归宗` & `四象天成`), live online expiry, and SQLite v3 scans.

use super::*;
use crate::guild::GuildRegistry;
use crate::world::{MapInstance, World};
use rand::rngs::SmallRng;
use rand::SeedableRng;
use xlqy3_shared::models::{AscClass, ItemSlot, Profession, S2cMsg};
use xlqy3_shared::v3::equipment::V3Affix;
use xlqy3_shared::v3::titles::{equip_title, unlock_title};

const T0: u64 = 1_780_365_600_000; // Tuesday in a normal week
const SEVEN_DAYS_MS: u64 = 7 * 86_400 * 1_000;

fn gold_affix(id: &str) -> V3Affix {
    V3Affix {
        id: id.into(),
        label: id.into(),
        value: 10,
        unit: "%".into(),
        is_gold: true,
    }
}

fn make_gear(name: &str, kind: u8, item_class: i32, gold_count: usize, bound: bool) -> ItemSlot {
    let ids = ["attack_pct", "defense_pct", "max_hp_pct", "crit_rate"];
    ItemSlot {
        name: name.into(),
        kind,
        item_class,
        bound,
        quantity: 1,
        innate_affixes: ids.iter().take(gold_count).map(|id| gold_affix(id)).collect(),
        ..ItemSlot::default()
    }
}

fn test_world() -> World {
    let mut w = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    w.maps
        .insert("杭州城".into(), MapInstance::new("杭州城".to_string()));
    w
}

fn hero(name: &str, level: u8) -> PlayerState {
    PlayerState {
        name: name.into(),
        map: "杭州城".into(),
        level,
        profession: Profession::Taoist,
        ..PlayerState::default()
    }
}

#[test]
fn central_china_kills_weekly_roll_and_non_central_or_instance_exclusion() {
    let items = crate::pet_mount::test_items();
    let mut service = crate::v3_service::V3RuntimeService::without_storage();
    let mut rng = SmallRng::seed_from_u64(42);
    let mut player = hero("华中猎手", 80);

    // 2 kills in 华中 (1 normal, 1 blue elite) -> both counted.
    service.on_live_monster_kill_notice(&mut player, items, "武当山", "怪", 0, T0, &mut rng);
    service.on_live_monster_kill_notice(&mut player, items, "武当山", "精英怪", 1, T0, &mut rng);
    // Non-华中 (华东) kill -> NOT counted.
    service.on_live_monster_kill_notice(&mut player, items, "仙霞岭", "怪", 2, T0, &mut rng);
    // Dungeon instance key of a 华中 map -> NOT counted.
    service.on_live_monster_kill_notice(
        &mut player,
        items,
        "武当山@tower:1",
        "怪",
        2,
        T0,
        &mut rng,
    );

    let week0 = crate::dungeon::week_id_for_day(crate::dungeon::local_day_at(T0));
    let stats = &service.players["华中猎手"].central_china_kills;
    assert_eq!(stats.total, 2);
    assert_eq!(stats.elite_total, 1);
    assert_eq!(stats.weekly_for(week0), 2);

    // Next week: weekly_for reports 0 before any kill; next kill rolls weekly to 1 while keeping totals.
    let t_next_week = T0 + SEVEN_DAYS_MS;
    let week1 = crate::dungeon::week_id_for_day(crate::dungeon::local_day_at(t_next_week));
    assert_ne!(week0, week1);
    assert_eq!(stats.weekly_for(week1), 0);

    service.on_live_monster_kill_notice(
        &mut player,
        items,
        "衡山",
        "红名精英",
        2,
        t_next_week,
        &mut rng,
    );
    let stats = &service.players["华中猎手"].central_china_kills;
    assert_eq!(stats.total, 3);
    assert_eq!(stats.elite_total, 2);
    assert_eq!(stats.weekly_for(week1), 1);

    // Category 7 ranking rows format weekly + elite count.
    let entries = vec![RankingPlayerSnapshot {
        player,
        v3: Some(service.players["华中猎手"].clone()),
    }];
    let rows = central_china_kill_rows(&entries, week1);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].item0, "华中猎手");
    assert_eq!(rows[0].item3, "1 (精英2)");
}

#[test]
fn equip_codex_self_found_scoring_backfill_and_anti_cheese() {
    let mut codex = EquipCollectionCodex::default();
    // Mortal (0) and Spirit (1) do not score.
    assert!(!codex.record_drop("木剑", 0, 1));
    assert!(!codex.record_drop("铁剑", 1, 1));
    assert_eq!(codex.total_score(), 0);

    // 宝(2) = 5 (gold affixes on tier 2 do not add gold bonus).
    assert!(codex.record_drop("玄铁剑", 2, 2));
    assert_eq!(codex.total_score(), 5);
    // 仙(3) with 2 gold = 25 + 60 = 85.
    assert!(codex.record_drop("紫霞冠", 3, 2));
    assert_eq!(codex.total_score(), 90);
    // 神(4) with 3 gold = 100 + 90 = 190.
    assert!(codex.record_drop("太古神刃", 4, 3));
    assert_eq!(codex.total_score(), 280);
    // Duplicate same template at lower/equal tier does NOT inflate score.
    assert!(!codex.record_drop("太古神刃", 4, 2));
    assert_eq!(codex.total_score(), 280);
    // Upgrading same template to 4 gold adds +30 -> 310.
    assert!(codex.record_drop("太古神刃", 4, 4));
    assert_eq!(codex.total_score(), 310);
    assert_eq!(codex.divine_count(), 1);
    assert_eq!(codex.total_count(), 3);

    // One-time veteran backfill: counts worn equip[0..8] + bound bag/store,
    // NEVER unbound bag/store (anti-trade-cheese), and never runs twice!
    let mut vet = hero("移形换影", 90);
    vet.inventory.equip[0] = Some(make_gear("浑天帽", 0, 4, 2, false)); // worn -> 160
    vet.inventory.bag[0] = Some(make_gear("认主仙甲", 4, 3, 1, true)); // bound -> 55
    vet.inventory.bag[1] = Some(make_gear("借来神器", 6, 4, 4, false)); // unbound -> IGNORED!
    vet.inventory.store[0] = Some(make_gear("未认主仙靴", 5, 3, 3, false)); // unbound -> IGNORED!

    let mut vet_codex = EquipCollectionCodex::default();
    assert!(vet_codex.backfill_veteran_once(&vet));
    assert_eq!(vet_codex.total_score(), 160 + 55);
    assert_eq!(vet_codex.divine_count(), 1);
    assert_eq!(vet_codex.total_count(), 2);

    // Subsequent trade/equip does NOT trigger backfill again.
    vet.inventory.equip[7] = Some(make_gear("借来神器", 6, 4, 4, false));
    assert!(!vet_codex.backfill_veteran_once(&vet));
    assert_eq!(vet_codex.total_score(), 215);

    // Auto-recycled self-found drops in process_monster_kill still register in equip_codex.
    let items = crate::pet_mount::test_items();
    let mut service = crate::v3_service::V3RuntimeService::without_storage();
    let mut rng = SmallRng::seed_from_u64(99);
    let mut grinder = hero("自爆打宝人", 80);
    // Force recycle of everything (no tier kept, min_gold=0).
    {
        let rule = &mut service.ensure_player_record(&grinder).filter_rule;
        rule.auto_recycle_enabled = true;
        rule.tier_mask = xlqy3_shared::v3::equipment::TIER_MASK_EXPLICIT;
        rule.min_gold_affixes = 0;
        rule.min_affix_count = 0;
    }
    for _ in 0..200 {
        service.on_live_monster_kill_notice(
            &mut grinder,
            items,
            "武当山",
            "精英",
            2,
            T0,
            &mut rng,
        );
    }
    assert!(
        service.players["自爆打宝人"].equip_codex.total_score() > 0,
        "self-found drops must record in equip_codex even when auto-recycled"
    );
}

#[test]
fn permanent_grinder_titles_full_divine_gear_and_quad_gold_artisan() {
    let mut service = crate::v3_service::V3RuntimeService::without_storage();
    let mut player = hero("神器大宗师", 90);

    // 7/8 main slots filled with divine gear + divine item in pet slot -> NOT full_divine_gear yet.
    let slot_kinds = [0u8, 1, 2, 2, 3, 4, 5, 6];
    for i in 0..7 {
        player.inventory.equip[i] = Some(make_gear(&format!("神器{i}"), slot_kinds[i], 4, 3, true));
    }
    player.inventory.equip[9] = Some(make_gear("神兽", 8, 4, 0, true));

    let unlocked = service.sync_player_titles(&mut player, T0);
    assert!(unlocked.iter().any(|u| u.title_id == "triple_gold_artisan"));
    assert!(!unlocked.iter().any(|u| u.title_id == "full_divine_gear"));
    assert!(!unlocked.iter().any(|u| u.title_id == "quad_gold_artisan"));

    // Fill the 8th main wearable slot (weapon, index 7) with a 4-gold divine weapon -> unlocks BOTH!
    player.inventory.equip[7] = Some(make_gear("四象神剑", 6, 4, 4, true));
    let unlocked2 = service.sync_player_titles(&mut player, T0);
    let ids: Vec<&str> = unlocked2.iter().map(|u| u.title_id.as_str()).collect();
    assert!(ids.contains(&"full_divine_gear"), "got {ids:?}");
    assert!(ids.contains(&"quad_gold_artisan"), "got {ids:?}");
}

#[test]
fn reconcile_ranking_crowns_enforces_thresholds_red_name_exclusion_and_live_takeover() {
    let mut world = test_world();
    let mut map_rx = world.maps["杭州城"].observe();

    // Verify 杀手榜 is never in crown list.
    assert!(!ALL_RANKING_CROWN_IDS.contains(&"rank1_killer"));

    let mut p_red = hero("红名大佬", 99);
    p_red.honor_v2 = 30; // Red-named! Must be skipped!
    p_red.numen = 9999;

    let mut p_a = hero("白名甲", 80);
    p_a.numen = 500;
    p_a.favor = 50; // Below MIN_CROWN_FAVOR (100) -> no favor crown.

    let mut p_b = hero("白名乙", 70);
    p_b.numen = 400;

    let mut p_offline = hero("离线前辈", 60);
    p_offline.favor = 300;

    // Register p_a and p_b online with mailboxes.
    world.online.insert(p_a.name.clone(), p_a.clone());
    world.online.insert(p_b.name.clone(), p_b.clone());
    let mut rx_a = world.mailboxes.messages.open_owned(&p_a.name);
    let mut rx_b = world.mailboxes.messages.open_owned(&p_b.name);
    let _later_a = world.mailboxes.later.open_owned(&p_a.name);
    let _later_b = world.mailboxes.later.open_owned(&p_b.name);

    // Guild ranking: GuildRed has red master -> skipped; GuildSmall has 1 member (< 2) -> skipped;
    // GuildOk has 2 members and white master 白名甲 -> wins 天下第一帮主!
    let member = |name: &str| crate::guild::GuildMember {
        name: name.into(),
        rank: "帮众".into(),
        title: String::new(),
        level: 50,
        online: true,
        contribution: 0,
        online_client: Default::default(),
    };
    let mut guilds = GuildRegistry::new();
    let mut founder_red = p_red.clone();
    founder_red.fame = 30;
    guilds.create("红名帮", &mut founder_red).unwrap();
    guilds
        .guilds
        .get_mut("红名帮")
        .unwrap()
        .members
        .insert("帮众甲".into(), member("帮众甲"));
    guilds.guilds.get_mut("红名帮").unwrap().level = 5;

    let mut founder_ok = p_a.clone();
    founder_ok.fame = 30;
    guilds.create("正道盟", &mut founder_ok).unwrap();
    guilds
        .guilds
        .get_mut("正道盟")
        .unwrap()
        .members
        .insert("白名乙".into(), member("白名乙"));
    world.guilds = guilds;

    let db_rows = vec![
        (p_red.clone(), None),
        (p_a.clone(), None),
        (p_b.clone(), None),
        (p_offline.clone(), None),
    ];
    apply_ranking_snapshot(&mut world, db_rows.clone());

    // Red-named player skipped -> 白名甲 wins Level, Numen, GuildMaster; 离线前辈 wins Favor.
    assert_eq!(world.v3.current_crowns.get(CROWN_LEVEL).map(String::as_str), Some("白名甲"));
    assert_eq!(world.v3.current_crowns.get(CROWN_NUMEN).map(String::as_str), Some("白名甲"));
    assert_eq!(
        world.v3.current_crowns.get(CROWN_GUILD_MASTER).map(String::as_str),
        Some("白名甲")
    );
    assert_eq!(
        world.v3.current_crowns.get(CROWN_FAVOR).map(String::as_str),
        Some("离线前辈")
    );
    assert!(!world.v3.current_crowns.contains_key(CROWN_HUAZHONG_KILLS));
    assert!(!world.v3.current_crowns.contains_key(CROWN_EQUIP_COLLECTION));

    // Online winner 白名甲 got overhead title, NpcChanged, StateUpdate, and congrats chat!
    assert_eq!(world.online["白名甲"].active_title, "九州第一仙");
    let mut got_npc_changed = false;
    while let Ok(msg) = map_rx.try_recv() {
        if matches!(msg, S2cMsg::NpcChanged { ref npc } if npc.name == "白名甲" && npc.active_title == "九州第一仙")
        {
            got_npc_changed = true;
        }
    }
    assert!(got_npc_changed, "expected NpcChanged broadcast for new crown holder");
    let mut a_msgs = Vec::new();
    while let Ok(m) = rx_a.try_recv() {
        a_msgs.push(m);
    }
    assert!(a_msgs.iter().any(|m| matches!(m, S2cMsg::StateUpdate { .. })));
    assert!(a_msgs.iter().any(|m| matches!(m, S2cMsg::Chat { text, .. } if text.contains("九州第一仙"))));

    // Offline winner 离线前辈 gets crown cleanly upon login sync_player_titles.
    world.v3.sync_player_titles(&mut p_offline, T0);
    assert_eq!(p_offline.active_title, "倾世知音");

    // Now 白名乙 overtakes 白名甲 on Level (ascends to First!), AND 白名甲 turns red-named!
    world.online.get_mut("白名乙").unwrap().asc_class = AscClass::First;
    world.online.get_mut("白名乙").unwrap().level = 10;
    world.online.get_mut("白名甲").unwrap().honor_v2 = 30; // Turned red!

    apply_ranking_snapshot(&mut world, db_rows);

    // 白名甲 loses ALL crowns immediately (overtaken on level + red-named on numen & guild).
    assert_eq!(world.v3.current_crowns.get(CROWN_LEVEL).map(String::as_str), Some("白名乙"));
    assert_eq!(world.v3.current_crowns.get(CROWN_NUMEN).map(String::as_str), Some("白名乙"));
    assert!(!world.v3.current_crowns.contains_key(CROWN_GUILD_MASTER));
    assert!(
        world.online["白名甲"].active_title.is_empty(),
        "displaced/red-named holder overhead must clear immediately"
    );
    assert_eq!(world.online["白名乙"].active_title, "九州第一仙");

    let mut a_revoke_msgs = Vec::new();
    while let Ok(m) = rx_a.try_recv() {
        a_revoke_msgs.push(m);
    }
    assert!(a_revoke_msgs
        .iter()
        .any(|m| matches!(m, S2cMsg::Chat { text, .. } if text.contains("收回"))));
    let mut b_win_msgs = Vec::new();
    while let Ok(m) = rx_b.try_recv() {
        b_win_msgs.push(m);
    }
    assert!(b_win_msgs
        .iter()
        .any(|m| matches!(m, S2cMsg::Chat { text, .. } if text.contains("九州第一仙"))));

    // Offline displaced holder: remove 离线前辈 from current_crowns -> next login revokes it!
    world.v3.current_crowns.remove(CROWN_FAVOR);
    world.v3.sync_player_titles(&mut p_offline, T0 + 1_000);
    assert!(
        p_offline.active_title.is_empty(),
        "offline displaced crown must revoke on login"
    );
}

#[test]
fn live_online_title_expiry_clears_overhead_and_bonuses() {
    let mut service = crate::v3_service::V3RuntimeService::without_storage();
    let cfg = crate::v3_config::current();
    let mut player = hero("限时称号测试", 80);

    {
        let rec = service.ensure_player_record(&player);
        unlock_title(&mut rec.titles, &cfg.titles, "boss_slayer_rare", T0).unwrap();
        equip_title(&mut rec.titles, &cfg.titles, Some("boss_slayer_rare"), T0).unwrap();
    }
    assert!(service.sync_online_titles_changed(&mut player, T0));
    assert_eq!(player.active_title, "五神镇压者");
    assert!(player.title_bonuses.attack_pct > 0.0);

    // Still active at +6 days -> unchanged.
    assert!(!service.sync_online_titles_changed(&mut player, T0 + 6 * 86_400 * 1_000));
    assert_eq!(player.active_title, "五神镇压者");

    // Past 7-day TTL -> pruned, overhead cleared, bonuses zeroed!
    assert!(service.sync_online_titles_changed(&mut player, T0 + SEVEN_DAYS_MS + 1_000));
    assert!(player.active_title.is_empty());
    assert_eq!(player.active_title_tier, 0);
    assert_eq!(player.title_bonuses.attack_pct, 0.0);
}

#[test]
fn db_active_players_with_v3_round_trips_kill_stats_and_equip_codex() {
    let dir = std::env::temp_dir().join(format!("xlqy3-n3-db-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}", dir.join("save.sqlite3").display());
    crate::db::init_schema(&url).unwrap();

    let p1 = hero("排行测试甲", 85);
    let p2 = hero("排行测试乙", 40);
    crate::db::save_player(&url, "acc1", &p1).unwrap();
    crate::db::save_player(&url, "acc2", &p2).unwrap();

    // Write V3 record for p1 with central_china_kills + equip_codex.
    let mut rec = V3PlayerRecord {
        player_name: p1.name.clone(),
        ..Default::default()
    };
    rec.central_china_kills.record_kill(100, true);
    rec.equip_codex.record_drop("太古神刃", 4, 3);
    let v3_json = crate::v3_store::encode(&rec).unwrap();
    let conn = rusqlite::Connection::open(dir.join("save.sqlite3")).unwrap();
    crate::v3_store::write_record(&conn, "acc1", &p1.name, &v3_json).unwrap();
    drop(conn);

    let rows = crate::db::active_players_with_v3(&url).unwrap();
    assert_eq!(rows.len(), 2);
    let row1 = rows.iter().find(|(p, _)| p.name == "排行测试甲").unwrap();
    let loaded_v3 = row1.1.as_ref().expect("v3 record decoded");
    assert_eq!(loaded_v3.central_china_kills.total, 1);
    assert_eq!(loaded_v3.central_china_kills.elite_total, 1);
    assert_eq!(loaded_v3.equip_codex.total_score(), 190);
    let row2 = rows.iter().find(|(p, _)| p.name == "排行测试乙").unwrap();
    assert!(row2.1.is_none());

    let _ = std::fs::remove_dir_all(&dir);
}
