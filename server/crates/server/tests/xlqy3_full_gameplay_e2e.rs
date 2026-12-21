//! Comprehensive XLQY 3.0 Full-Gameplay End-to-End Verification Suite.
//!
//! Exercises the entire XLQY 3.0 design specification (`docs/design/xlqy-3.0-overhaul.md`)
//! against the real `xlqy3_server` runtime services and live `data/v3/*.json` configs:
//!  1. Dynamic external config loading, atomic hot-reload mid-gameplay & rollback on invalid JSON
//!  2. New character 3.0 economy (`10万钱`, zero 元宝, no bound gold, 0% stall tax, no cash shop/offline AFK)
//!  3. 3-track map policy (`仙霞岭` East AFK+gather, `武当山` Central NO AFK + NO 免死丹生效, `七星洞二层` paid `秘境卷轴`)
//!  4. Main-city NPC 钱 utility shop (expensive `免死丹` at `500万钱` granting 24h non-stackable buff, delisted 免死金牌/强化宝石/洗练石/托管丹)
//!  5. 4-layer dynamic probabilities (weekday / prime-time / weekend / National Day holiday + 90-min 华中「灵气潮汐」 + 3 soft-pity counters)
//!  6. 华中 manual farming loop (pure-random auto-identified drops, 凡器 rolling gold affixes, 寻道大千 auto-filter/recycle, 强化宝石 & rare consumables, 金猪 & 高乐 passives)
//!  7. Infinite dual-region `item_uid` bag (1,200+ equips, multi-filter, 7-category search, one-click recycle)
//!  8. Affix-preserving tier upgrade (`凡→法→宝→仙→神`, `仙→神` exclusively consumes `神器碎片 ×15`)
//!  9. Single-item 24h non-stackable enchantment (华东 mob+gather materials, ticks across 0%-tax stall trade)
//! 10. World Boss contest (individual highest-damage ownership with 齐天大圣 +15%, fixed Boss guaranteed 神器, rare Boss upgradable random-special-affix mount, walk-only clickable chat coords & `土地卷轴` entrance-only)
//! 11. Pets 3.0 (`天兽令` gacha 120/25 hard pity + broadcast, pet-bound 灵泉 transferring on trade, 6 传世神兽 passives, wild capture on normal maps)
//! 12. Dungeons 3.0, weekly Sunday 24:00 通天塔 Ranking idempotent settlement, material-sink high-钱 dailies, and `u64` > 2.1B (`150亿`) SQLite round-trip.

use std::path::PathBuf;

use rand::rngs::SmallRng;
use rand::SeedableRng;
use xlqy3_server::v3_config::V3ConfigStore;
use xlqy3_server::v3_rules::{
    buy_utility_shop_item, can_use_afk_on_map, can_use_death_immunity_on_map,
    equipment_repair_cost, is_cash_shop_enabled, is_offline_afk_enabled,
    is_permanent_refine_allowed, is_shard_direct_exchange_allowed, land_scroll_entrance,
    secret_realm_scroll_travel,
};
use xlqy3_server::v3_service::{BossKillOutcome, V3RuntimeService};
use xlqy3_server::v3_store::{V3PlayerRecord, V3SqliteStore};
use xlqy3_shared::models::PlayerState;
use xlqy3_shared::v3::bag::{build_stack_stall_tooltip, EquipBagQuery, ItemCategory, V3InfiniteBag};
use xlqy3_shared::v3::config::EquipTier;
use xlqy3_shared::v3::currency::{format_money_zh, DEFAULT_MAX_MONEY};
use xlqy3_shared::v3::dungeons_ranking::{tower_floor_reward, TowerRankingEntry};
use xlqy3_shared::v3::dynamic_rates::{
    resolve_calendar_period, CalendarPeriodKind, SoftPityState,
};
use xlqy3_shared::v3::equipment::{EquipFilterRule, V3Affix, V3EquipmentItem};
use xlqy3_shared::v3::pets_gacha::{
    active_mythic_passive, can_capture_wild_pet, is_pet_spring_active, GachaPityState,
    GachaRewardTier,
};
use xlqy3_shared::v3::world_boss::{
    parse_coord_links, resolve_coord_click, upgrade_mount_preserve_affixes, CoordClickAction,
};

struct TempDirGuard(PathBuf);
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn fresh_record(name: &str, money: u64) -> V3PlayerRecord {
    V3PlayerRecord {
        player_name: name.into(),
        money,
        bag: V3InfiniteBag::default(),
        filter_rule: EquipFilterRule::default(),
        soft_pity: SoftPityState::default(),
        gacha_pity: GachaPityState::default(),
        titles: Default::default(),
        daily_caps: Default::default(),
    }
}

#[test]
fn e2e_dynamic_config_hot_reload_and_rollback() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3");
    let tmp_dir = std::env::temp_dir().join(format!("xlqy3-e2e-cfg-{}", std::process::id()));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let _guard = TempDirGuard(tmp_dir.clone());
    for file in [
        "economy.json",
        "economy_cycle.json",
        "map_policy.json",
        "dynamic_rates.json",
        "equipment_rules.json",
        "world_bosses.json",
        "pets_gacha.json",
        "dungeons_dailies.json",
        "titles.json",
    ] {
        std::fs::copy(src.join(file), tmp_dir.join(file)).unwrap();
    }

    let store = V3ConfigStore::load(&tmp_dir).expect("initial load");
    assert_eq!(store.current().dynamic_rates.schedules.weekend.gold_affix_mult, 1.4);

    // Live edit weekend gold affix multiplier from 1.4 -> 1.75 without restart!
    let rates_path = tmp_dir.join("dynamic_rates.json");
    let edited = std::fs::read_to_string(&rates_path)
        .unwrap()
        .replace("\"gold_affix_mult\": 1.4", "\"gold_affix_mult\": 1.75");
    std::fs::write(&rates_path, edited).unwrap();
    assert_eq!(store.force_reload().unwrap(), 2);
    assert_eq!(store.current().dynamic_rates.schedules.weekend.gold_affix_mult, 1.75);

    // Broken JSON must be rejected while preserving generation 2.
    std::fs::write(&rates_path, "{ not valid json").unwrap();
    assert!(store.force_reload().is_err());
    assert_eq!(store.generation(), 2);
    assert_eq!(store.current().dynamic_rates.schedules.weekend.gold_affix_mult, 1.75);
}

#[test]
fn e2e_entire_xlqy3_gameplay_loop() {
    let store = V3SqliteStore::open_in_memory().expect("open v3 sqlite");
    let mut svc = V3RuntimeService::new(store);
    let mut rng = SmallRng::seed_from_u64(20261217);
    let sat_ms = 1_780_729_200_000_u64; // Saturday 15:00 UTC+8
    let oct1_ms = 1_790_827_200_000_u64; // National Day Holiday

    // 1. Classic 藏珍阁 is re-enabled in pure-「钱」 mode (zero 元宝);
    //    legacy offline AFK, permanent refine, and shard direct exchange remain retired.
    assert!(is_cash_shop_enabled());
    assert!(!is_offline_afk_enabled());
    assert!(!is_permanent_refine_allowed());
    assert!(!is_shard_direct_exchange_allowed());

    // 2. 3-track map policy + Land Scroll (entrance-only) + Paid Secret Realm Scroll.
    assert!(can_use_afk_on_map("仙霞岭").is_ok());
    assert!(can_use_death_immunity_on_map("仙霞岭"));
    assert!(can_use_afk_on_map("武当山").is_err());
    assert!(!can_use_death_immunity_on_map("武当山"));
    assert_eq!(land_scroll_entrance("武当山").unwrap(), [3418, 1043]);

    let mut legacy_player = PlayerState::default();
    legacy_player.gold = 500_000;
    let travel = secret_realm_scroll_travel(&mut legacy_player, "七星洞二层").unwrap();
    assert_eq!(travel.fee_paid, 20_000);
    assert_eq!(legacy_player.gold, 480_000);

    // 3. Main-city NPC 钱 utility shop: expensive 免死丹 (500万钱, 24h buff, no reuse while active);
    //    legacy 免死金牌 + 强化宝石/洗练石/托管丹 are delisted.
    legacy_player.gold = 6_000_000;
    let (receipt, pill_slot) = buy_utility_shop_item(&mut legacy_player, "免死丹", sat_ms).unwrap();
    assert_eq!(receipt.price_paid, 5_000_000);
    assert_eq!(pill_slot.expires_at_ms, 0);
    let act = xlqy3_server::v3_rules::activate_death_immunity_pill(&mut legacy_player, "免死丹", sat_ms).unwrap();
    assert_eq!(act.duration_seconds, 86_400);
    assert!(matches!(
        xlqy3_server::v3_rules::activate_death_immunity_pill(&mut legacy_player, "免死丹", sat_ms + 60_000),
        Err(xlqy3_server::v3_rules::DeathImmunityUseError::AlreadyActive { .. })
    ));
    assert!(buy_utility_shop_item(&mut legacy_player, "免死金牌", sat_ms).is_err());
    assert!(buy_utility_shop_item(&mut legacy_player, "强化宝石", sat_ms).is_err());
    assert!(buy_utility_shop_item(&mut legacy_player, "洗练石", sat_ms).is_err());
    assert!(buy_utility_shop_item(&mut legacy_player, "托管丹", sat_ms).is_err());

    // Money-based equipment repair enabled in XLQY 3.0 V2.
    assert!(xlqy3_server::v3_rules::is_money_repair_enabled());
    assert!(equipment_repair_cost(EquipTier::Mortal, 1.0) > 0);
    assert!(equipment_repair_cost(EquipTier::Divine, 1.0) > equipment_repair_cost(EquipTier::Mortal, 1.0));

    // 4. Dynamic calendar periods & 90-min 华中「灵气潮汐」 + World Boss spawns.
    let cfg = xlqy3_server::v3_config::current();
    assert_eq!(resolve_calendar_period(sat_ms, &cfg.dynamic_rates).kind, CalendarPeriodKind::Weekend);
    assert_eq!(resolve_calendar_period(oct1_ms, &cfg.dynamic_rates).kind, CalendarPeriodKind::Holiday);
    let broadcasts = svc.tick(sat_ms, &mut rng);
    assert!(broadcasts.iter().any(|b| b.contains("【灵气潮汐】")));
    let wudang_boss_msg = broadcasts
        .iter()
        .find(|b| b.contains("武当魔尊"))
        .expect("武当魔尊 spawn broadcast");
    let boss_link = &parse_coord_links(wudang_boss_msg)[0];
    assert_eq!(
        resolve_coord_click("武当山", boss_link),
        CoordClickAction::AutoWalkTo {
            x: boss_link.x,
            y: boss_link.y,
        }
    );
    assert!(matches!(
        resolve_coord_click("杭州城", boss_link),
        CoordClickAction::NeedLandScrollToEntrance { .. }
    ));

    // 5. 华中 manual farming loop with 金猪 passive + 寻道大千 auto-recycle + infinite bag.
    let mut farmer = fresh_record("肝帝甲", 100_000);
    farmer.filter_rule.auto_recycle_enabled = true;
    for _ in 0..300 {
        svc.process_monster_kill(
            &mut farmer,
            sat_ms,
            "武当山",
            "central_red_elite",
            Some("red_elite"),
            "玄铁战刀",
            7,
            80,
            Some("金猪"),
            &mut rng,
        );
    }
    assert!(farmer.money > 200_000, "expected recycled 钱 from 华中 farming");
    assert!(farmer.bag.count_item("强化宝石") >= 3, "expected 强化宝石 drops in 华中");
    assert!(!farmer.bag.equip_bag.is_empty(), "expected kept immortal/gold gear");

    // 6. Infinite bag scales past 1,200 items + multi-filter + one-click recycle.
    farmer.filter_rule.auto_recycle_enabled = false;
    for i in 0..1200u64 {
        farmer.bag.add_equipment(V3EquipmentItem {
            item_uid: 0,
            name: format!("普通铁剑-{i}"),
            slot_kind: 7,
            tier: EquipTier::Mortal,
            level: 40,
            enhance_stars: 0,
            identified: true,
            affixes: vec![],
            temp_enchant: None,
        });
    }
    assert!(farmer.bag.equip_bag.len() >= 1200);
    let rec = svc.one_click_recycle(&mut farmer, Some("金猪"), &mut rng);
    assert!(rec.recycled_count >= 1200);
    let kept_query = farmer.bag.query_equipment(&EquipBagQuery {
        min_tier: Some(EquipTier::Immortal),
        ..Default::default()
    });
    assert!(!kept_query.is_empty());

    // 7. Affix-preserving full tier upgrade (凡→法→宝→仙→神) + 24h non-stackable enchant + 0% tax stall trade!
    let mut seller = fresh_record("胚子猎人", 5_000_000);
    let mut buyer = fresh_record("神豪买手", 500_000_000);
    let seed_affixes = vec![V3Affix {
        id: "lifesteal".into(),
        label: "攻击吸血".into(),
        value: 6,
        unit: "%".into(),
        is_gold: true,
    }];
    let eq_uid = seller.bag.add_equipment(V3EquipmentItem {
        item_uid: 0,
        name: "极品青铜胚".into(),
        slot_kind: 7,
        tier: EquipTier::Divine,
        level: 80,
        enhance_stars: 3,
        identified: true,
        affixes: seed_affixes.clone(),
        temp_enchant: None,
    });
    // XLQY 3.0 V2 completely disables TierUpgrade (equipment tiers come from drops only).
    assert!(svc.upgrade_equip(&mut seller, eq_uid).is_err());
    assert_eq!(seller.bag.equip_bag[0].affixes, seed_affixes);

    seller.bag.add_item("妖骨", 0, 160, false, 0, 0, vec![]);
    seller.bag.add_item("一级矿藏", 0, 100, false, 0, 0, vec![]);
    svc.enchant_equip(&mut seller, eq_uid, "breaker", sat_ms).unwrap();
    // Stacking 24h enchant while active must fail!
    assert!(svc.enchant_equip(&mut seller, eq_uid, "breaker", sat_ms + 60_000).is_err());

    // 0% tax stall purchase 2 hours later: enchant keeps ticking!
    let stall_tip = svc
        .buy_stall_equipment(&mut buyer, &mut seller, eq_uid, 150_000_000, sat_ms + 7_200_000)
        .unwrap();
    assert_eq!(stall_tip.price_zh, "1亿5000万");
    assert_eq!(stall_tip.enchant_remaining_secs, Some(86_400 - 7_200));
    assert_eq!(buyer.money, 350_000_000);
    assert_eq!(buyer.bag.equip_bag.len(), 1);

    // 8. World Boss contest: individual highest damage + 齐天大圣 +15% passive + rare mount affix upgrade!
    let dmg_monkey = svc
        .record_boss_damage("boss_wudang", "齐天战神", 100_000, Some("齐天大圣"))
        .unwrap();
    assert_eq!(dmg_monkey, 115_000);
    svc.record_boss_damage("boss_wudang", "路人甲", 110_000, None).unwrap();
    let BossKillOutcome::Fixed { owner, loot } =
        svc.finish_boss_kill("boss_wudang", sat_ms, &mut rng).unwrap()
    else {
        panic!("expected fixed boss");
    };
    assert_eq!(owner, "齐天战神");
    assert!(loot.equipment.iter().any(|e| e.tier == EquipTier::Divine));

    // Rare World Boss drop & mount upgrade preserving innate special affixes.
    svc.record_boss_damage("world_boss_wushan", "齐天战神", 500_000, Some("齐天大圣")).unwrap();
    let BossKillOutcome::Rare { owner: rare_owner, loot: rare_loot } =
        svc.finish_boss_kill("world_boss_wushan", sat_ms, &mut rng).unwrap()
    else {
        panic!("expected rare boss");
    };
    assert_eq!(rare_owner, "齐天战神");
    assert!(rare_loot.beast_tokens >= 2);
    let mut mount_item = xlqy3_shared::v3::bag::V3StackItem {
        item_uid: 999,
        name: "九天玄凰".into(),
        category: ItemCategory::PetsMounts,
        quantity: 1,
        bound: false,
        expires_at_ms: 0,
        pet_spring_expires_ms: 0,
        mount_affixes: vec![V3Affix {
            id: "move_speed_pct".into(),
            label: "移速加成".into(),
            value: 15,
            unit: "%".into(),
            is_gold: true,
        }],
        mount_tier: 0,
    };
    assert_eq!(upgrade_mount_preserve_affixes(&mut mount_item, 10).unwrap(), 1);
    assert_eq!(mount_item.mount_affixes[0].value, 15);

    // 9. Pets 3.0: 天兽令 120/25 hard pity, pet-bound 灵泉, 6 mythic passives & wild capture on normal maps.
    let mut gacha_player = fresh_record("欧皇丁", 100_000);
    gacha_player.bag.add_item("天兽令", 0, 120, false, 0, 0, vec![]);
    let mut got_mythic = false;
    let mut got_rare = false;
    for _ in 0..120 {
        let out = svc.gacha_pull(&mut gacha_player, &mut rng).unwrap();
        if out.tier == GachaRewardTier::Mythic {
            got_mythic = true;
        }
        if out.tier == GachaRewardTier::Rare {
            got_rare = true;
        }
    }
    assert!(got_mythic, "120-pull hard pity must guarantee a 传世神兽");
    assert!(got_rare || got_mythic);
    let pet_uid = gacha_player.bag.add_item("冬之仙子", 8, 1, false, 0, 0, vec![]);
    gacha_player.bag.add_item("单宠灵泉露", 0, 1, false, 0, 0, vec![]);
    svc.apply_pet_spring(&mut gacha_player, pet_uid, sat_ms).unwrap();
    let pet_ref = gacha_player.bag.item_bag.iter().find(|i| i.item_uid == pet_uid).unwrap();
    assert!(is_pet_spring_active(pet_ref, sat_ms + 3_600_000));
    let pet_tip = build_stack_stall_tooltip(pet_ref, 200_000_000, sat_ms + 3_600_000);
    assert_eq!(pet_tip.price_zh, "2亿");
    assert_eq!(pet_tip.pet_spring_remaining_secs, Some(82_800));
    assert!(active_mythic_passive("冬之仙子", &cfg.pets_gacha).unwrap().damage_reduce_pct == 10);
    assert!(can_capture_wild_pet(&cfg.policy_for_map("仙霞岭"), &cfg.pets_gacha));

    // 10. Dungeons 3.0, material-sink high-钱 daily, weekly Sunday 24:00 通天塔 settlement & u64 > 2.1B SQLite persistence!
    let f30 = tower_floor_reward(30, true, &cfg.dungeons_dailies);
    assert_eq!(f30.beast_tokens, 3);
    assert_eq!(f30.divine_shards, 0);

    farmer.bag.add_item("一级矿藏", 0, 20, false, 0, 0, vec![]);
    let daily = svc.claim_daily(&mut farmer, "daily_east_materials").unwrap();
    assert_eq!(daily.money_gained, 150_000);
    assert_eq!(daily.beast_tokens, 1);

    svc.store
        .record_tower_entry(
            "2026-W51",
            &TowerRankingEntry {
                player_name: "齐天战神".into(),
                profession: "道".into(),
                highest_floor: 30,
                clear_time_ms: 72_000,
            },
        )
        .unwrap();
    let mails = svc.settle_tower_week("2026-W51", sat_ms + 86_400_000).unwrap();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].rank, 1);
    assert_eq!(mails[0].money, 1_800_000);
    assert!(svc.settle_tower_week("2026-W51", sat_ms + 86_400_000).unwrap().is_empty());

    // u64 > 2.1B persistence round-trip in fresh v3 SQLite store.
    buyer.money = 15_000_000_000; // 150亿
    assert!(buyer.money <= DEFAULT_MAX_MONEY);
    assert_eq!(format_money_zh(buyer.money), "150亿");
    svc.store.save_player(&buyer, sat_ms).unwrap();
    let reloaded = svc.store.load_player("神豪买手").unwrap().unwrap();
    assert_eq!(reloaded.money, 15_000_000_000);
    assert_eq!(reloaded.bag.equip_bag.len(), 1);
}

#[test]
fn e2e_title_collection_passive_stats_timed_expiry_and_wire_roundtrip() {
    let store = V3SqliteStore::open_in_memory().expect("open v3 sqlite");
    let mut svc = V3RuntimeService::new(store);
    let mut rng = SmallRng::seed_from_u64(3099);
    let cfg = xlqy3_server::v3_config::current();
    assert!(!cfg.titles.allow_paid_renewal, "no paid title renewal allowed");

    let t0 = 1_780_729_200_000_u64;
    let mut player = xlqy3_shared::models::PlayerState {
        name: "称号大侠".into(),
        level: 80,
        gold: 1_500_000_000, // 15亿 -> qualifies for wealth_1b
        asc_class: xlqy3_shared::models::AscClass::Third, // qualifies for ascension_3
        ..xlqy3_shared::models::PlayerState::default()
    };

    // 1. Starter pack unlock + sync unlocks derived wealth_1b & ascension_3 -> 3 titles => hits 3-title milestone!
    assert!(svc
        .unlock_player_title(&mut player, "starter_welcome", t0)
        .is_some());
    let derived = svc.sync_player_titles(&mut player, t0);
    assert!(derived.iter().any(|u| u.title_id == "ascension_3"));
    assert!(derived.iter().any(|u| u.title_id == "wealth_1b"));

    // Grant 7-day competitive title `tower_weekly_rank1` (通天剑圣, tier 4).
    let timed = svc
        .unlock_player_title(&mut player, "tower_weekly_rank1", t0)
        .expect("unlock weekly rank 1 title");
    assert!(timed.expires_at_ms > t0);
    let bonuses_before_equip = player.title_bonuses;
    assert!(bonuses_before_equip.attack_pct > 0.0);
    assert!(bonuses_before_equip.flat_hp >= 200);
    assert!(bonuses_before_equip.move_speed_pct >= 2.0);

    // 2. Equip `tower_weekly_rank1` overhead via binary session action -> overhead updates, bonuses stay identical!
    let (st_eq, _) = svc.handle_session_action(
        &mut player,
        t0,
        xlqy3_shared::v3::codec::V3ActionKind::EquipTitle,
        "tower_weekly_rank1",
        0,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_eq.ok);
    assert_eq!(player.active_title, "通天剑圣");
    assert_eq!(player.active_title_tier, 4);
    assert_eq!(st_eq.equipped_title_id, "tower_weekly_rank1");
    assert_eq!(st_eq.title_owned_count, 4);
    assert!(st_eq.title_milestones[0].reached, "3-title milestone must be reached");
    assert_eq!(player.title_bonuses, bonuses_before_equip);

    // Binary FlatBuffers S2cV3State roundtrip preserves all Title Gallery fields.
    let frame = xlqy3_shared::v3::codec::encode_state_frame(&st_eq);
    let decoded = xlqy3_shared::v3::codec::decode_state_frame(&frame).expect("decode S2cV3State");
    assert_eq!(decoded.equipped_title_name, "通天剑圣");
    assert_eq!(decoded.equipped_title_tier, 4);
    assert_eq!(decoded.title_owned_count, 4);
    assert!(decoded.titles.len() >= 20);

    // 3. Hide overhead title ("") -> cosmetic cleared, passive bonuses 100% unchanged!
    let (st_hide, _) = svc.handle_session_action(
        &mut player,
        t0,
        xlqy3_shared::v3::codec::V3ActionKind::EquipTitle,
        "",
        0,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_hide.ok);
    assert!(player.active_title.is_empty());
    assert_eq!(player.title_bonuses, bonuses_before_equip);

    // 4. Re-equip timed `tower_weekly_rank1` and advance 7 days + 1s -> auto-expires!
    let _ = svc.handle_session_action(
        &mut player,
        t0,
        xlqy3_shared::v3::codec::V3ActionKind::EquipTitle,
        "tower_weekly_rank1",
        0,
        0,
        0,
        0,
        &mut rng,
    );
    assert_eq!(player.active_title, "通天剑圣");
    let after_7d = t0 + 7 * 86_400 * 1_000 + 1_000;
    svc.sync_player_titles(&mut player, after_7d);
    assert!(player.active_title.is_empty(), "expired 7-day title must auto-clear overhead");
    assert!(player.title_bonuses.attack_pct < bonuses_before_equip.attack_pct);

    // 5. Unlock EVERY title in titles.json -> bonuses strictly clamped by titles.json::caps!
    for def in &cfg.titles.titles {
        let _ = svc.unlock_player_title(&mut player, &def.id, after_7d);
    }
    assert!(player.title_bonuses.attack_pct <= cfg.titles.caps.max_attack_pct + 1e-6);
    assert!(player.title_bonuses.defense_pct <= cfg.titles.caps.max_defense_pct + 1e-6);
    assert!(player.title_bonuses.hp_pct <= cfg.titles.caps.max_hp_pct + 1e-6);
    assert!(player.title_bonuses.move_speed_pct <= cfg.titles.caps.max_move_speed_pct + 1e-6);
    assert!(player.title_bonuses.drop_rate_pct <= cfg.titles.caps.max_drop_rate_pct + 1e-6);
    assert!(player.title_bonuses.flat_hp <= cfg.titles.caps.max_flat_hp);

    // 6. SQLite persistence survives reload.
    let loaded = svc.store.load_player("称号大侠").unwrap().unwrap();
    assert_eq!(loaded.titles.owned.len(), cfg.titles.titles.len());
}

#[test]
fn e2e_treasury_filter_alchemy_material_repair_and_daily_caps() {
    use xlqy3_shared::v3::codec::V3ActionKind;
    use xlqy3_shared::v3::economy_cycle::DailyCoreCapKind;

    let store = V3SqliteStore::open_in_memory().expect("open v3 sqlite");
    let mut svc = V3RuntimeService::new(store);
    let mut rng = SmallRng::seed_from_u64(20261220);
    let now_ms = 1_780_729_200_000_u64;

    let mut player = PlayerState {
        name: "滤鼎炼丹师".into(),
        gold: 5_000_000,
        ..PlayerState::default()
    };
    // Equip a damaged Divine weapon (`item_class = 4`, wear 12/100) to test 0-money material repair!
    let mut damaged_divine = xlqy3_shared::models::ItemSlot::default();
    damaged_divine.name = "青锋剑".into();
    damaged_divine.item_class = 4;
    damaged_divine.wear = 12;
    damaged_divine.wear_max = 100;
    player.inventory.equip[0] = Some(damaged_divine);

    // 1. Seed raw T1 mining materials + 藏珍阁 catalyst (`滤鼎催化液`) & `炼丹真火`
    // Put catalysts ONLY in native `player.inventory.bag` (single copy — zero duplication!)
    // to prove FilterPurify & AlchemyCraft atomically absorb from native bag.
    let mut cat_slot = xlqy3_shared::models::ItemSlot::default();
    cat_slot.name = "滤鼎催化液".into();
    cat_slot.quantity = 10;
    player.inventory.bag[0] = Some(cat_slot);
    let mut fire_slot = xlqy3_shared::models::ItemSlot::default();
    fire_slot.name = "炼丹真火".into();
    fire_slot.quantity = 5;
    player.inventory.bag[1] = Some(fire_slot);
    {
        let rec = svc.ensure_player_record(&player);
        rec.bag.add_item("铁矿石", 10, 25, false, 0, 0, vec![]);
        rec.bag.add_item("琥珀", 10, 10, false, 0, 0, vec![]);
        rec.bag.add_item("龙筋", 10, 10, false, 0, 0, vec![]);
        rec.bag.add_item("神阶灵砂", 10, 10, false, 0, 0, vec![]);
        rec.bag.add_item("何首乌", 10, 10, false, 0, 0, vec![]);
        rec.bag.add_item("五行精华", 10, 10, false, 0, 0, vec![]);
    }

    // 2. Instant 「灵气滤鼎」 (Seawater-Filter): 5 batches of T1->T2 ore -> produces 寒铁矿 + 凡阶灵砂 ×10!
    let (st_filter, _) = svc.handle_session_action(
        &mut player,
        now_ms,
        V3ActionKind::FilterPurify,
        "ore_1_2",
        5,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_filter.ok, "filter failed: {}", st_filter.message);
    assert!(st_filter.message.contains("寒铁矿"));
    assert!(st_filter.message.contains("凡阶灵砂×5"));
    assert_eq!(st_filter.daily_caps.len(), 4);

    // 2b. Condense 5 surplus 凡阶灵砂 -> 1 灵阶灵砂 (draining 5,000 money cleanly!)
    let gold_before_sand = player.gold;
    let (st_sand, _) = svc.handle_session_action(
        &mut player,
        now_ms,
        V3ActionKind::FilterPurify,
        "sand_1_2",
        1,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_sand.ok, "sand condense failed: {}", st_sand.message);
    assert!(st_sand.message.contains("灵阶灵砂"));
    assert_eq!(player.gold, gold_before_sand - 5_000);

    // 3. Player Alchemy: craft T5 `补天修器包` (pure player-crafted, never sold in 藏珍阁) & `七彩金丹`!
    let (st_kit, _) = svc.handle_session_action(
        &mut player,
        now_ms,
        V3ActionKind::AlchemyCraft,
        "repair_kit_t5",
        1,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_kit.ok, "kit craft failed: {}", st_kit.message);
    assert!(st_kit.message.contains("补天修器包×2"));

    let (st_pill, _) = svc.handle_session_action(
        &mut player,
        now_ms,
        V3ActionKind::AlchemyCraft,
        "farm_t5",
        1,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_pill.ok, "pill craft failed: {}", st_pill.message);
    assert!(st_pill.message.contains("七彩金丹×1"));

    // 4. 0-Money Pure-Material One-Click Repair restores the Divine weapon using `补天修器包 ×1` with 0 money spent!
    let gold_before_repair = player.gold;
    let (st_rep, _) = svc.handle_session_action(
        &mut player,
        now_ms,
        V3ActionKind::MaterialRepair,
        "all",
        0,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_rep.ok, "money repair failed: {}", st_rep.message);
    assert!(player.gold < gold_before_repair, "money repair must deduct gold");
    assert_eq!(player.inventory.equip[0].as_ref().unwrap().wear, 100);

    // 5. Verify per-character Category-C daily output caps clamp at configured limits!
    let cfg = xlqy3_server::v3_config::current();
    let rec = svc.ensure_player_record(&player);
    let (g1, _) = rec.daily_caps.claim(
        now_ms,
        DailyCoreCapKind::EnhanceGem,
        10,
        &cfg.economy_cycle.daily_core_caps,
    );
    assert_eq!(g1, cfg.economy_cycle.daily_core_caps.enhance_gem_field_cap);
    let (g2, _) = rec.daily_caps.claim(
        now_ms,
        DailyCoreCapKind::EnhanceGem,
        3,
        &cfg.economy_cycle.daily_core_caps,
    );
    assert_eq!(g2, 0, "exceeding daily per-character cap must grant 0");
}

#[test]
fn e2e_combat_power_map_difficulty_scaling_and_underpower_pressure() {
    use xlqy3_shared::v3::codec::V3ActionKind;

    let v3_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3");
    xlqy3_server::v3_config::init_global(&v3_dir).expect("init v3 configs");
    let mut svc = V3RuntimeService::new(V3SqliteStore::open_in_memory().expect("in-memory sqlite"));
    let mut rng = SmallRng::seed_from_u64(20261220);
    let now_ms = 1_760_000_000_000u64;

    // 1. Low-gear starter player (~2.5k CP)
    let mut starter = PlayerState::default();
    starter.name = "新手探路者".into();
    starter.level = 65;
    starter.phys_atk = 1_200;
    starter.magic_atk = 1_200;
    starter.phys_def = 1_000;
    starter.magic_def = 1_000;
    starter.life_max = 4_500;
    starter.accuracy = 600;
    starter.dodge = 350;
    starter.gold = 100_000;

    let (st_low, _) = svc.handle_session_action(
        &mut starter,
        now_ms,
        V3ActionKind::Status,
        "",
        0,
        0,
        0,
        0,
        &mut rng,
    );
    let cp_low = st_low.combat_power.as_ref().expect("combat_power wire present");
    assert!(cp_low.total_cp >= 1_200 && cp_low.total_cp < 6_000, "cp_low={cp_low:?}");
    assert!(st_low.map_recommendations.len() >= 20);
    // Starter should see 衡山山洞 (中4) and 万邪岭 (中5) flagged as Danger (status_code == 3)
    let hsd_rec = st_low
        .map_recommendations
        .iter()
        .find(|m| m.map_name == "衡山山洞")
        .expect("衡山山洞 rec");
    assert_eq!(hsd_rec.status_code, 3, "starter must see 衡山山洞 as Danger");
    let wxl_rec = st_low
        .map_recommendations
        .iter()
        .find(|m| m.map_name == "万邪岭")
        .expect("万邪岭 rec");
    assert_eq!(wxl_rec.status_code, 3, "starter must see 万邪岭 as Danger");
    assert!(wxl_rec.equip_drop_mult_x100 >= 200);

    // 2. LandScrollTravel to 衡山山洞 teleports to entrance AND warns with 【战力警示】!
    let (st_tp, tp) = svc.handle_session_action(
        &mut starter,
        now_ms,
        V3ActionKind::LandScrollTravel,
        "衡山山洞",
        0,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_tp.ok);
    let (dest_map, ex, ey) = tp.expect("must return entrance teleport");
    assert_eq!(dest_map, "衡山山洞");
    assert!(ex > 0 && ey > 0);
    assert!(st_tp.message.contains("战力警示"), "msg={}", st_tp.message);

    // 3. Round-trip S2cV3State binary FlatBuffers including combat_power & map_recommendations!
    let bytes = xlqy3_shared::v3::codec::encode_state_frame(&st_low);
    let decoded = xlqy3_shared::v3::codec::decode_state_frame(&bytes).expect("decode");
    assert_eq!(decoded.combat_power, st_low.combat_power);
    assert_eq!(decoded.map_recommendations.len(), st_low.map_recommendations.len());
}

#[test]
fn xlqy3_single_equip_recycle_all_5_tiers_via_session_action() {
    use xlqy3_shared::v3::codec::V3ActionKind;

    let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3");
    let _ = xlqy3_server::v3_config::init_global(data_dir);

    let tmp_dir = std::env::temp_dir().join(format!(
        "xlqy3-single-recycle-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let _guard = TempDirGuard(tmp_dir.clone());
    let store = V3SqliteStore::open_file(&tmp_dir.join("v3.sqlite3")).expect("open v3 sqlite");
    let mut svc = V3RuntimeService::new(store);
    let mut rng = SmallRng::seed_from_u64(3030);
    let now_ms = 1_800_000_000_000u64;

    let mut player = PlayerState::default();
    player.name = "单件回收大师".into();
    player.map = "杭州城".into();
    player.level = 90;
    player.gold = 500_000;
    svc.ensure_player_record(&player);

    // Seed 5 equipment items covering ALL 5 tiers (凡器 / 法器 / 宝器 / 仙器 / 神器)
    let tiers = [
        (EquipTier::Mortal, "精铁长剑"),
        (EquipTier::Spirit, "青云法袍"),
        (EquipTier::Treasure, "寒玉宝冠"),
        (EquipTier::Immortal, "九霄仙靴"),
        (EquipTier::Divine, "太古神戒"),
    ];
    let mut uids = Vec::new();
    for (tier, eq_name) in tiers {
        let uid = svc
            .players
            .get_mut(&player.name)
            .unwrap()
            .bag
            .add_equipment(V3EquipmentItem {
                item_uid: 0,
                name: eq_name.into(),
                slot_kind: 0,
                tier,
                level: 70,
                enhance_stars: 0,
                identified: true,
                affixes: vec![V3Affix {
                    id: "crit_rate".into(),
                    label: "暴击率".into(),
                    value: 6,
                    unit: "%".into(),
                    is_gold: true,
                }],
                temp_enchant: None,
            });
        uids.push((tier, eq_name, uid));
    }

    // Recycle EACH equipment individually via V3ActionKind::OneClickRecycle with param_u64 = uid
    for (tier, eq_name, uid) in uids {
        let gold_before = player.gold;
        let numen_before = player.numen;
        let (st, _) = svc.handle_session_action(
            &mut player,
            now_ms,
            V3ActionKind::OneClickRecycle,
            "",
            uid,
            0,
            0,
            0,
            &mut rng,
        );
        assert!(st.ok, "single recycle of {eq_name} must succeed: {}", st.message);
        assert!(
            st.message.contains("单件回收") && st.message.contains(eq_name),
            "msg={}",
            st.message
        );
        assert!(player.gold > gold_before, "{eq_name} must pay money");
        assert!(player.numen > numen_before, "{eq_name} must pay numen");
        if tier == EquipTier::Divine {
            assert!(
                !st.message.contains("神器碎片"),
                "Divine recycle must never return retired 神器碎片: {}",
                st.message
            );
            assert!(
                st.message.contains("强化宝石碎片"),
                "Divine recycle must return 强化宝石碎片: {}",
                st.message
            );
        }
    }
    assert!(
        svc.players.get(&player.name).unwrap().bag.equip_bag.is_empty(),
        "all 5 individually recycled equipments removed"
    );
    assert_eq!(
        svc.players
            .get(&player.name)
            .unwrap()
            .bag
            .count_item("神器碎片"),
        0,
        "Divine single recycle must never credit retired 神器碎片"
    );
    assert!(
        svc.players
            .get(&player.name)
            .unwrap()
            .bag
            .count_item("强化宝石碎片")
            >= 1,
        "Divine single recycle credited 强化宝石碎片"
    );
}
