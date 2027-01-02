use super::*;
use rand::rngs::SmallRng;
use rand::SeedableRng;
use xlqy3_shared::v3::config::EquipTier;
use xlqy3_shared::v3::dynamic_rates::SoftPityState;
use xlqy3_shared::v3::equipment::{EquipFilterRule, V3Affix, V3EquipmentItem};
use xlqy3_shared::v3::pets_gacha::GachaPityState;

fn fresh_player(name: &str) -> V3PlayerRecord {
    V3PlayerRecord {
        player_name: name.into(),
        bag: Default::default(),
        filter_rule: EquipFilterRule::default(),
        filter_news: Default::default(),
        soft_pity: SoftPityState::default(),
        gacha_pity: GachaPityState::default(),
        titles: PlayerTitleState::default(),
        daily_caps: DailyCoreCapTracker::default(),
    }
}

#[test]
fn full_v3_service_end_to_end_lifecycle_snapshot() {
    let mut svc = V3RuntimeService::without_storage();
    let mut rng = SmallRng::seed_from_u64(3030);
    let sat_ms = 1_780_729_200_000_u64;

    // 1. Server tick spawns Luck Tide + all World Bosses with clickable coords.
    let broadcasts = svc.tick(sat_ms, &mut rng);
    assert!(broadcasts.len() >= 6);
    assert!(broadcasts[0].contains("【灵气潮汐】"));

    // 2. Two players contest 武当魔尊: individual highest damage wins.
    svc.record_boss_damage("boss_wudang", "剑客甲", 115_000)
        .unwrap();
    svc.record_boss_damage("boss_wudang", "道长乙", 110_000)
        .unwrap();
    let BossKillOutcome::Fixed { owner, loot } = svc
        .finish_boss_kill("boss_wudang", sat_ms, &mut rng)
        .unwrap()
    else {
        panic!("expected fixed boss outcome");
    };
    assert_eq!(owner, "剑客甲");
    assert!(loot.equipment.iter().any(|e| e.tier == EquipTier::Divine));

    // 3. The player enchants for 24h and sells at 0% tax.
    let (mut seller, mut seller_money) = (fresh_player("剑客甲"), 5_000_000);
    let (mut buyer, mut buyer_money) = (fresh_player("富商丙"), 500_000_000);
    let uid = seller.bag.add_equipment(V3EquipmentItem {
        item_uid: 0,
        name: "天雷神胚剑".into(),
        slot_kind: 7,
        tier: EquipTier::Immortal,
        level: 80,
        enhance_stars: 0,
        affixes: vec![V3Affix {
            id: "lifesteal".into(),
            label: "攻击吸血".into(),
            value: 6,
            unit: "%".into(),
            is_gold: true,
        }],
        temp_enchant: None,
    });
    seller.bag.add_item("妖骨", 0, 160, false, vec![]);
    seller.bag.add_item("一级矿藏", 0, 100, false, vec![]);
    svc.enchant_equip(&mut seller, &mut seller_money, uid, "breaker", sat_ms)
        .unwrap();

    let tooltip = svc
        .buy_stall_equipment(
            (&mut buyer, &mut buyer_money),
            (&mut seller, &mut seller_money),
            uid,
            150_000_000,
            sat_ms + 3_600_000,
        )
        .unwrap();
    assert_eq!(tooltip.price_zh, "1亿5000万");
    assert_eq!(tooltip.enchant_remaining_secs, Some(82_800));
    assert_eq!(buyer_money, 350_000_000);
    assert_eq!(buyer.bag.equip_bag.len(), 1);
    assert_eq!(seller.bag.equip_bag.len(), 0);
}

fn climbed(name: &str, week_id: i64, best_floor: u8, elapsed_ms: u64) -> PlayerState {
    let mut player = PlayerState {
        name: name.into(),
        ..PlayerState::default()
    };
    player.tower.week = xlqy3_shared::tower::TowerWeekRecord {
        week_id,
        best_floor,
        elapsed_ms,
        reached_at_ms: 1,
    };
    player
}

#[test]
fn the_tower_ranking_is_the_characters_own_progress_of_that_week() {
    // Arrange
    let mut svc = V3RuntimeService::without_storage();

    // Act: 甲 improves, reports an old result again, 丙 has no floor.
    for player in [
        climbed("甲", 100, 4, 90_000),
        climbed("乙", 100, 9, 500_000),
        climbed("甲", 100, 9, 200_000),
        climbed("甲", 100, 4, 90_000),
        climbed("丙", 100, 0, 0),
        climbed("丁", 101, 30, 1),
    ] {
        svc.record_tower_progress(&player);
    }

    // Assert
    let board: Vec<_> = svc
        .tower_board(100, 10)
        .iter()
        .map(|row| {
            (
                row.player_name.as_str(),
                row.highest_floor,
                row.clear_time_ms,
            )
        })
        .collect();
    assert_eq!(board, [("甲", 9, 200_000), ("乙", 9, 500_000)]);
    assert_eq!(svc.tower_board(100, 1).len(), 1);
}

#[test]
fn the_tower_ranking_names_the_profession_and_mends_an_old_row() {
    use xlqy3_shared::models::Profession;
    // Arrange: 乙 has a row with a wrong profession, and climbs no higher.
    let mut svc = V3RuntimeService::without_storage();
    let mut players = ["甲", "乙", "丙"].map(|name| climbed(name, 100, 9, 90_000));
    let professions = [Profession::Buddhist, Profession::Scholar, Profession::Taoist];
    svc.record_tower_progress(&players[1]);
    for (player, profession) in players.iter_mut().zip(professions) {
        player.profession = profession;
    }

    // Act
    for player in &players {
        svc.record_tower_progress(player);
    }

    // Assert
    let mut rows: Vec<_> = svc
        .tower_board(100, 10)
        .iter()
        .map(|row| (row.player_name.as_str(), row.profession.as_str()))
        .collect();
    rows.sort_unstable();
    assert_eq!(rows, [("丙", "道家"), ("乙", "儒家"), ("甲", "释家")]);
}

#[test]
fn the_prize_follows_the_rank_and_ends_after_fifty() {
    // Arrange: 51 climbers, the first one the fastest.
    let mut svc = V3RuntimeService::without_storage();
    for index in 1..=51u64 {
        svc.record_tower_progress(&climbed(&format!("第{index}"), 100, 9, index * 1_000));
    }

    // Act
    let prize = |name: &str| svc.tower_prize(100, name);

    // Assert
    let first = prize("第1").unwrap();
    assert_eq!(first.rank, 1);
    assert_eq!(first.title_id.as_deref(), Some("tower_weekly_rank1"));
    let item = |name: &str, count| crate::reward_grant::RewardEntry::Item {
        name: name.into(),
        count,
    };
    assert_eq!(
        first.rewards,
        [
            crate::reward_grant::RewardEntry::Gold { amount: 1_800_000 },
            item("天兽令", 5),
            item("强化宝石", 12),
        ]
    );
    assert_eq!(
        prize("第3").unwrap().title_id.as_deref(),
        Some("tower_weekly_top3")
    );
    assert_eq!(prize("第50").unwrap().title_id, None);
    assert_eq!(prize("第51"), None);
    assert_eq!(prize("没有爬塔"), None);
}

#[test]
fn a_weekly_title_runs_from_the_end_of_its_week() {
    // Arrange
    let mut svc = V3RuntimeService::without_storage();
    let player = climbed("甲", 100, 9, 1);
    const DAY: u64 = 86_400_000;
    let won_at = 1_767_268_800_000;

    // Act
    let late = svc.grant_weekly_title(&player, "tower_weekly_rank1", won_at, won_at + 7 * DAY);
    let in_time = svc.grant_weekly_title(&player, "tower_weekly_rank1", won_at, won_at + 2 * DAY);

    // Assert
    assert_eq!(late, None);
    assert_eq!(in_time.as_deref(), Some("通天剑圣"));
}

#[test]
fn live_session_actions_kill_drop_upgrade_enchant_gacha_and_recycle() {
    let mut svc = V3RuntimeService::without_storage();
    let mut rng = SmallRng::seed_from_u64(20261218);
    let now_ms = 1_767_268_800_000; // 2026-01-01 12:00 UTC

    let mut player = PlayerState {
        name: "实测剑仙".into(),
        level: 60,
        gold: 2_000_000,
        profession: xlqy3_shared::models::Profession::Taoist,
        ..PlayerState::default()
    };
    svc.ensure_player_record(&player);

    // Relax filter so live monster kills keep dropped gear into equip_bag.
    let (st_f, _) = svc.handle_session_action(
        &mut player,
        now_ms,
        V3ActionKind::UpdateEquipFilter,
        "",
        0,
        1,
        0,
        0,
        &mut rng,
    );
    assert!(st_f.ok && st_f.filter_min_tier == 1);

    // Live monster kills in 华中 drop equipment into infinite bag.
    let mut dropped_uid = 0u64;
    for _ in 0..80 {
        svc.on_live_monster_kill_notice(&mut player, "武当山", "武当妖道", 0, now_ms, &mut rng);
        let st = svc.build_wire_state(&player, now_ms, true, String::new());
        if let Some(eq) = st.equips.first() {
            dropped_uid = eq.item_uid;
            break;
        }
    }
    assert!(
        dropped_uid > 0,
        "expected live monster kill in 武当山 to drop gear"
    );

    // Seed upgrade & 24h enchant materials + 天兽令 into live v3 player bag.
    {
        let rec = svc.players.get_mut("实测剑仙").unwrap();
        rec.bag.add_item("升级宝石", 1, 50, false, vec![]);
        rec.bag.add_item("妖骨", 1, 200, false, vec![]);
        rec.bag.add_item("一级矿藏", 1, 200, false, vec![]);
        rec.bag.add_item("天兽令", 2, 2, false, vec![]);
    }

    // TempEnchant24h via live session action attaches a 24h non-stackable enchant.
    let (st_enc, _) = svc.handle_session_action(
        &mut player,
        now_ms,
        V3ActionKind::TempEnchant24h,
        "breaker",
        dropped_uid,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_enc.ok, "TempEnchant24h failed: {}", st_enc.message);
    let whole = svc.build_wire_state(&player, now_ms, true, String::new());
    assert!(whole
        .equips
        .iter()
        .any(|e| e.item_uid == dropped_uid && e.enchant_remaining_secs > 80_000));

    // GachaPull via live session action consumes 1 天兽令 and advances pity or grants reward.
    let (st_gacha, _) = svc.handle_session_action(
        &mut player,
        now_ms,
        V3ActionKind::GachaPull,
        "",
        0,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_gacha.ok, "GachaPull failed: {}", st_gacha.message);
    assert_eq!(st_gacha.token_count, 1);
    assert_eq!(st_gacha.gacha_pull_seq, now_ms);
    assert_eq!(st_gacha.gacha_batch_results.len(), 1);
    assert!(!st_gacha.last_gacha_reward.is_empty());

    // GachaPull10 atomically refuses when fewer than 10 tokens remain without consuming any.
    let (st_ten_fail, _) = svc.handle_session_action(
        &mut player,
        now_ms,
        V3ActionKind::GachaPull10,
        "",
        0,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(!st_ten_fail.ok);
    assert_eq!(st_ten_fail.token_count, 1);
    assert_eq!(st_ten_fail.gacha_pull_seq, now_ms);

    // Grant 10 tokens and push mythic_pity to 115 -> GachaPull10 guarantees a Mythic hit!
    if let Some(rec) = svc.players.get_mut(&player.name) {
        rec.bag.add_item("天兽令", 2, 10, false, vec![]);
        rec.gacha_pity.mythic_pity = 115;
    }
    let (st_ten_ok, _) = svc.handle_session_action(
        &mut player,
        now_ms,
        V3ActionKind::GachaPull10,
        "",
        0,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_ten_ok.ok, "GachaPull10 failed: {}", st_ten_ok.message);
    assert_eq!(st_ten_ok.token_count, 1);
    assert_eq!(st_ten_ok.gacha_pull_seq, now_ms + 1);
    assert_eq!(st_ten_ok.gacha_batch_results.len(), 10);
    assert!(
        st_ten_ok.gacha_batch_results.iter().any(|o| o.tier == 2),
        "10-pull crossing 120 pity must guarantee at least one Mythic pet"
    );

    // Tighten filter to Divine-only and OneClickRecycle clears lower-tier gear for 钱 + 元神.
    let _ = svc.handle_session_action(
        &mut player,
        now_ms,
        V3ActionKind::UpdateEquipFilter,
        "",
        0,
        5,
        3,
        2,
        &mut rng,
    );
    let gold_before_recycle = player.gold;
    let (st_rec, _) = svc.handle_session_action(
        &mut player,
        now_ms,
        V3ActionKind::OneClickRecycle,
        "",
        0,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(st_rec.ok, "OneClickRecycle failed: {}", st_rec.message);
    assert!(player.gold >= gold_before_recycle);
}

#[test]
fn simultaneous_rare_world_boss_wave_spawns_all_five_maps_together() {
    let mut svc = V3RuntimeService::without_storage();
    let mut rng = SmallRng::seed_from_u64(2026);
    let t0 = 1_760_000_000_000_u64;

    // Wave 1: all 5 rare bosses spawn simultaneously across 仙霞岭/武夷山/雁荡山/巫山/桐柏山.
    let broadcasts = svc.tick(t0, &mut rng);
    assert!(broadcasts
        .iter()
        .any(|b| b.contains("5 只稀有大Boss已同时降临")));
    for (id, expected_map) in [
        ("world_boss_xianxia", "仙霞岭"),
        ("world_boss_wuyi", "武夷山"),
        ("world_boss_yandang", "雁荡山"),
        ("world_boss_wushan", "巫山"),
        ("world_boss_tongbai", "桐柏山"),
    ] {
        let b = svc.bosses.get(id).expect("rare boss spawned");
        assert!(b.alive && b.kind == BossKind::Rare && b.map_name == expected_map);
    }

    // Kill 2 bosses at staggered timestamps; neither should respawn before the shared wave.
    svc.record_boss_damage("world_boss_xianxia", "甲", 50_000)
        .unwrap();
    svc.finish_boss_kill("world_boss_xianxia", t0 + 60_000, &mut rng)
        .unwrap();
    svc.record_boss_damage("world_boss_wushan", "乙", 80_000)
        .unwrap();
    svc.finish_boss_kill("world_boss_wushan", t0 + 600_000, &mut rng)
        .unwrap();

    let _ = svc.tick(t0 + 3_600_000, &mut rng);
    assert!(!svc.bosses["world_boss_xianxia"].alive);
    assert!(!svc.bosses["world_boss_wushan"].alive);

    // Next shared wave: both respawn simultaneously in the exact same tick!
    let next_wave = svc.next_rare_wave_ms.unwrap();
    let wave2 = svc.tick(next_wave, &mut rng);
    assert!(svc.bosses["world_boss_xianxia"].alive);
    assert!(svc.bosses["world_boss_wushan"].alive);
    assert!(wave2.iter().any(|b| b.contains("仙霞岭")));
    assert!(wave2.iter().any(|b| b.contains("巫山")));
}

#[test]
fn title_bonuses_boost_effective_stats_speed_and_observer_npc_view() {
    let mut svc = V3RuntimeService::without_storage();
    let skills = crate::skills::SkillCatalogue::default();
    let t0 = 1_780_729_200_000_u64;

    let mut player = PlayerState {
        name: "图鉴剑仙".into(),
        level: 80,
        phys_atk: 1_000,
        magic_atk: 1_000,
        phys_def: 500,
        magic_def: 500,
        life_max: 10_000,
        life: 10_000,
        speed: 5,
        ..PlayerState::default()
    };
    let base = crate::effects::effective_player_stats(&player, &skills);
    assert_eq!(base.attack.physical, 1_000);
    assert_eq!(crate::effects::effective_player_speed(&player), 5);

    let cfg = v3_config::current();
    for def in &cfg.titles.titles {
        let _ = svc.unlock_player_title(&mut player, &def.id, t0);
    }
    let boosted = crate::effects::effective_player_stats(&player, &skills);
    assert!(
        boosted.attack.physical > 1_100,
        "capped +12% + flat atk boost"
    );
    assert!(
        boosted.defence.physical > 550,
        "capped +12% + flat def boost"
    );
    assert!(boosted.life_max > 11_500, "capped +12% + flat HP boost");
    assert_eq!(crate::effects::effective_player_speed(&player), 6);

    let mut rng = SmallRng::seed_from_u64(77);
    let _ = svc.handle_session_action(
        &mut player,
        t0,
        V3ActionKind::EquipTitle,
        "tower_weekly_rank1",
        0,
        0,
        0,
        0,
        &mut rng,
    );
    let view = crate::world::player_view_with(&player, &skills, None);
    assert_eq!(view.active_title, "通天剑圣");
    assert_eq!(view.active_title_tier, 4);
}

#[test]
fn v3_end_to_end_vending_transfers_enchanted_equip_and_infinite_stack_at_zero_tax() {
    let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = crate::items::ItemCatalogue::load(&data).expect("catalogue");
    let mut svc = V3RuntimeService::without_storage();
    let t0 = 1_780_729_200_000_u64;

    let mut seller = PlayerState {
        name: "摆摊剑仙".into(),
        level: 60,
        map: "杭州城".into(),
        x: 1000,
        y: 1000,
        gold: 1_000_000,
        ..PlayerState::default()
    };
    let mut buyer = PlayerState {
        name: "淘宝道友".into(),
        level: 60,
        map: "杭州城".into(),
        x: 1020,
        y: 1000,
        gold: 200_000_000,
        ..PlayerState::default()
    };

    // Seed seller's V3 infinite bag with an enchanted god-roll 神器 + tradable 升级宝石
    svc.ensure_player_record(&seller);
    let equip_uid = {
        let rec = svc.players.get_mut(&seller.name).unwrap();
        rec.bag.add_item("升级宝石", 9, 20, false, vec![]);
        rec.bag
            .add_equipment(xlqy3_shared::v3::equipment::V3EquipmentItem {
                item_uid: 99_001,
                name: "青锋剑".into(),
                slot_kind: 6,
                tier: EquipTier::Divine,
                level: 60,
                enhance_stars: 9,
                affixes: vec![
                    xlqy3_shared::v3::equipment::V3Affix {
                        id: "attack_pct".into(),
                        label: "攻击百分比".into(),
                        value: 12,
                        unit: "%".into(),
                        is_gold: true,
                    },
                    xlqy3_shared::v3::equipment::V3Affix {
                        id: "crit_rate".into(),
                        label: "暴击率".into(),
                        value: 9,
                        unit: "%".into(),
                        is_gold: true,
                    },
                ],
                temp_enchant: Some(xlqy3_shared::v3::equipment::V3TempEnchant {
                    direction_id: "breaker".into(),
                    label: "破军（攻/暴）".into(),
                    value: 16,
                    unit: "%".into(),
                    expires_at_ms: t0 + 86_400_000,
                }),
            })
    };

    // 1. Seller lists the enchanted 神器 + 升级宝石×10 from V3 Infinite Bag onto Stall
    let (st_eq, changed_eq) = svc.handle_stall_list_action(
        &mut seller,
        &catalogue,
        t0,
        V3ActionKind::ListEquipToStall,
        "",
        equip_uid,
    );
    assert!(st_eq.ok && changed_eq, "list equip: {}", st_eq.message);
    let (st_gem, changed_gem) = svc.handle_stall_list_action(
        &mut seller,
        &catalogue,
        t0,
        V3ActionKind::ListStackToStall,
        "升级宝石",
        10,
    );
    assert!(st_gem.ok && changed_gem, "list gem: {}", st_gem.message);
    assert!(seller.inventory.sale[0].is_some());
    assert!(seller.inventory.sale[1].is_some());
    let listed_eq = seller.inventory.sale[0].as_ref().unwrap();
    assert_eq!(listed_eq.item_uid, equip_uid);
    assert_eq!(listed_eq.innate_affixes.len(), 2);
    assert!(listed_eq.innate_affixes[0]
        .line()
        .contains("★ 天生：攻击百分比 +12%"));
    assert!(listed_eq.v3_enchant_label.contains("破军"));
    assert_eq!(listed_eq.v3_enchant_remaining_secs, 86_400);

    // 2. Price both items & open stall
    crate::vending::set_price(&mut seller, 0, 150_000_000, &catalogue).unwrap();
    crate::vending::set_price(&mut seller, 1, 50_000, &catalogue).unwrap();
    crate::vending::set_advertisement(&mut seller, "极品神兵零税甩卖").unwrap();
    crate::vending::start(
        &mut seller,
        crate::vending::StartProximity::default(),
        20_000,
    )
    .unwrap();

    // 3. One hour later, buyer views stall and sees live ticking 23h enchant countdown
    let t1 = t0 + 3_600_000;
    let mut visible = crate::vending::listings(&seller, &catalogue, 20_000).unwrap();
    for l in &mut visible {
        V3RuntimeService::refresh_slot_v3_timers(&mut l.item, t1);
    }
    assert_eq!(visible.len(), 2);
    assert_eq!(visible[0].item.v3_enchant_remaining_secs, 82_800);

    // 4. Buyer buys the enchanted 神器 at 1.5亿钱 (0% tax) -> transfers into buyer's V3 equip_bag
    let outcome = crate::vending::purchase(
        &mut buyer,
        &mut seller,
        0,
        1,
        150_000_000,
        &catalogue,
        20_000,
    )
    .unwrap();
    assert_eq!(outcome.purchased_item_uid, equip_uid);
    assert!(svc.transfer_stalled_equip(&mut buyer, &seller, outcome.purchased_item_uid));
    assert_eq!(seller.gold, 151_000_000, "0% tax full credit to seller");
    assert_eq!(buyer.gold, 50_000_000);
    assert!(
        buyer
            .inventory
            .bag
            .iter()
            .flatten()
            .all(|s| s.item_uid != equip_uid),
        "proxy native slot removed from buyer bag"
    );
    let buyer_rec = svc.players.get(&buyer.name).unwrap();
    assert_eq!(buyer_rec.bag.equip_bag.len(), 1);
    let transferred = &buyer_rec.bag.equip_bag[0];
    assert_eq!(transferred.tier, EquipTier::Divine);
    assert_eq!(transferred.affixes.len(), 2);
    assert_eq!(
        transferred
            .temp_enchant
            .as_ref()
            .unwrap()
            .remaining_seconds(t1),
        82_800,
        "24h enchant ticks continuously across stall trade"
    );

    // 5. Buyer buys 5× 升级宝石 at 5万/个 (0% tax)
    let gem_out =
        crate::vending::purchase(&mut buyer, &mut seller, 1, 5, 50_000, &catalogue, 20_000)
            .unwrap();
    assert_eq!(gem_out.total_price, 250_000);
    assert_eq!(seller.gold, 151_250_000);
}

#[test]
fn real_world_map_spawns_scale_strictly_by_tier_and_preserve_friendly_npcs() {
    let data_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    crate::v3_config::init_global(data_dir.join("v3")).expect("v3 config");
    let templates: std::collections::HashMap<
        String,
        std::sync::Arc<xlqy3_shared::models::NpcTemplate>,
    > = crate::world::load_npc_templates(&data_dir)
        .expect("npc templates")
        .into_iter()
        .map(|(k, v)| (k, std::sync::Arc::new(v)))
        .collect();
    let catalogue =
        crate::world::SourceMapNpcCatalogue::load(&data_dir).expect("map npc catalogue");
    let passability = crate::passability::PassabilityMap::load(&data_dir);
    let mut rng = rand::rngs::SmallRng::seed_from_u64(42);

    let chain = [
        "桐柏山",
        "巫山",
        "武当山",
        "衡山山洞",
        "桐柏山秘道二层",
        "万邪岭",
    ];
    let mut prev_avg_hp = 0_i64;
    let mut prev_avg_atk = 0_i64;

    for map_name in chain {
        let mut instances = catalogue
            .instantiate_map(map_name, &templates, &passability, false, &mut rng)
            .unwrap_or_else(|e| panic!("instantiate {map_name}: {e}"));
        let before_friendlies: Vec<(String, i32)> = instances
            .iter()
            .filter(|n| n.entity_kind != xlqy3_shared::models::EntityKind::Enemy)
            .map(|n| (n.id.clone(), n.template.life_max))
            .collect();

        crate::world::World::apply_v3_map_difficulty_scaling(map_name, &mut instances);

        // Friendly NPCs / TaskObjects remain completely untouched.
        for (fid, old_hp) in &before_friendlies {
            let after = instances.iter().find(|n| &n.id == fid).unwrap();
            assert_eq!(
                after.template.life_max, *old_hp,
                "friendly {fid} altered on {map_name}"
            );
        }

        let normal_mobs: Vec<_> = instances
            .iter()
            .filter(|n| {
                n.entity_kind == xlqy3_shared::models::EntityKind::Enemy
                    && n.template.source_class == 0
                    && n.template.life_max > 10
            })
            .collect();
        assert!(
            !normal_mobs.is_empty(),
            "{map_name} should have hostile normal mobs"
        );
        let avg_hp = normal_mobs
            .iter()
            .map(|n| i64::from(n.template.life_max))
            .sum::<i64>()
            / (normal_mobs.len() as i64);
        let avg_atk = normal_mobs
            .iter()
            .map(|n| i64::from(n.template.phys_atk.max(n.template.magic_atk)))
            .sum::<i64>()
            / (normal_mobs.len() as i64);

        // 桐柏山秘道二层 is in the same 中4 tier as 衡山山洞, so its monsters may
        // average a little less; every other step strictly rises.
        if map_name == "桐柏山秘道二层" {
            let policy = v3_config::current().policy_for_map(map_name);
            assert!(
                avg_hp * 100 >= i64::from(policy.normal_monster_hp) * 90,
                "桐柏山秘道二层 avg_hp={avg_hp}"
            );
            assert!(
                avg_atk * 100 >= i64::from(policy.normal_monster_atk) * 90,
                "桐柏山秘道二层 avg_atk={avg_atk}"
            );
        } else {
            assert!(
                avg_hp > prev_avg_hp,
                "{map_name} avg_hp={avg_hp} must strictly exceed previous tier {prev_avg_hp}"
            );
            assert!(
                avg_atk > prev_avg_atk,
                "{map_name} avg_atk={avg_atk} must strictly exceed previous tier {prev_avg_atk}"
            );
            prev_avg_hp = avg_hp;
            prev_avg_atk = avg_atk;
        }
    }

    // Verify live underpower pressure hook on starter player in 万邪岭 vs 杭州城
    let mut starter = PlayerState::default();
    starter.name = "战力校验".into();
    starter.level = 70;
    starter.map = "万邪岭".into();
    let effective = crate::effects::EffectivePlayerStats {
        attack: xlqy3_shared::formulas::DamageChannels {
            physical: 1_500,
            magical: 1_500,
            ..Default::default()
        },
        defence: xlqy3_shared::formulas::DamageChannels {
            physical: 1_200,
            magical: 1_200,
            ..Default::default()
        },
        accuracy: 600,
        dodge: 350,
        life_max: 6_000,
        thew_max: 1_000,
        mana_max: 1_000,
        dander_max: 100,
        critical_bonus: 0,
        attack_element: xlqy3_shared::wu_xing::WuXing::None,
        defend_element: xlqy3_shared::wu_xing::WuXing::None,
    };
    let (out_abyss, in_abyss) = crate::v3_service::map_underpower_multipliers(&starter, effective);
    let pressure = &v3_config::current().map_policy.underpower_pressure;
    assert!(
        (pressure.min_outgoing_damage_mult..0.8).contains(&out_abyss),
        "starter outgoing in 万邪岭 must be weakened: {out_abyss}"
    );
    assert!(
        in_abyss > 1.3 && in_abyss <= pressure.max_incoming_damage_mult,
        "starter incoming in 万邪岭 must rise: {in_abyss}"
    );

    starter.map = "杭州城".into();
    assert_eq!(
        crate::v3_service::map_underpower_multipliers(&starter, effective),
        (1.0, 1.0)
    );
}

#[test]
fn p0_batch1_exploits_blocked_tower_boss_gem_single_copy_and_stalled_proxy_guard() {
    let mut svc = V3RuntimeService::without_storage();
    let mut rng = rand::rngs::StdRng::seed_from_u64(42);
    let now_ms = 1_760_000_000_000_u64;

    // P0-1: Direct TowerChallenge action never mints gold/shards/ranking.
    let mut hero = PlayerState {
        name: "反刷测试".into(),
        gold: 100_000,
        ..PlayerState::default()
    };
    let (st, _) = svc.handle_session_action(
        &mut hero,
        now_ms,
        V3ActionKind::TowerChallenge,
        "",
        0,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(!st.ok, "direct TowerChallenge must be refused");
    assert_eq!(
        hero.gold, 100_000,
        "direct TowerChallenge must not grant gold"
    );
    assert!(
        st.tower_ranks.is_empty(),
        "direct TowerChallenge must not forge rank"
    );
    assert_eq!(
        svc.ensure_player_record(&hero).bag.count_item("神器碎片"),
        0
    );

    // Authoritative clear grants floor 1 reward ONCE (强化宝石×1, never 神器碎片); re-clearing grants 0 extra.
    let msg1 = svc.record_authoritative_tower_floor_clear(&mut hero, 1, true, now_ms);
    assert!(msg1.contains("首通"));
    assert_eq!(hero.gold, 118_000, "15,000 and 3,000 a floor");
    assert_eq!(
        svc.ensure_player_record(&hero).bag.count_item("神器碎片"),
        0
    );
    assert_eq!(
        svc.ensure_player_record(&hero).bag.count_item("强化宝石"),
        1
    );
    let msg2 = svc.record_authoritative_tower_floor_clear(&mut hero, 1, false, now_ms + 1_000);
    assert!(!msg2.contains("首通"));
    assert_eq!(
        hero.gold, 118_000,
        "re-clearing same floor must not mint extra gold"
    );
    assert_eq!(
        svc.ensure_player_record(&hero).bag.count_item("神器碎片"),
        0
    );
    assert_eq!(
        svc.ensure_player_record(&hero).bag.count_item("强化宝石"),
        1
    );

    // Floor 10 also gives what the settings list for it.
    svc.record_authoritative_tower_floor_clear(&mut hero, 10, true, now_ms + 2_000);
    assert_eq!(hero.gold, 163_000);
    let bag = &svc.ensure_player_record(&hero).bag;
    assert_eq!(
        ["强化宝石", "精致升级宝石", "天兽令"].map(|item| bag.count_item(item)),
        [1 + 1 + 3, 10, 1]
    );

    // P0-2: Native bag catalyst is atomically absorbed (zero duplication).
    let mut cat = xlqy3_shared::models::ItemSlot::default();
    cat.name = "滤鼎催化液".into();
    cat.quantity = 3;
    hero.inventory.bag[0] = Some(cat);
    let moved = {
        let rec = svc.ensure_player_record(&hero);
        V3RuntimeService::absorb_legacy_bag_item(&mut hero, rec, "滤鼎催化液")
    };
    assert_eq!(moved, 3);
    assert!(
        hero.inventory.bag[0].is_none(),
        "native bag slot must be emptied when moved"
    );
    assert_eq!(
        svc.ensure_player_record(&hero).bag.count_item("滤鼎催化液"),
        3
    );

    // P0-4: Fixed & Rare World Bosses award 强化宝石, NEVER retired 免死金牌.
    let _ = svc.tick(now_ms, &mut rng);
    let fixed_id = svc
        .bosses
        .values()
        .find(|b| b.kind == BossKind::Fixed && b.alive)
        .map(|b| b.boss_id.clone())
        .expect("alive fixed boss");
    let (owner, notice) = svc
        .settle_live_world_boss_kill(
            &fixed_id,
            "镇山妖王",
            &[("屠龙勇者".into(), 999_999)],
            &|_| None,
            now_ms + 5_000,
            &mut rng,
        )
        .expect("fixed boss kill");
    assert_eq!(owner, "屠龙勇者");
    assert!(
        !notice.contains("免死金牌"),
        "boss drop must never mention 免死金牌: {notice}"
    );
    let winner_rec = svc.players.get("屠龙勇者").unwrap();
    assert_eq!(winner_rec.bag.count_item("免死金牌"), 0);
    assert!(
        winner_rec.bag.count_item("强化宝石") > 0,
        "fixed boss must grant 强化宝石"
    );

    // P0-5: Legacy 2.0 recycler refuses any V3 equip proxy (`item_uid != 0`).
    let mut proxy = xlqy3_shared::models::ItemSlot::default();
    proxy.name = "青锋剑".into();
    proxy.kind = 1;
    proxy.item_class = 4;
    proxy.item_uid = 10_001;
    assert!(!crate::equipment_progression::recycle::is_recyclable(
        &proxy, 20261220
    ));
}

#[test]
fn p0_batch2_teleport_guards_uid_collision_immunity_and_atomic_vending_v3_commit() {
    let mut svc = V3RuntimeService::without_storage();
    let mut rng = rand::rngs::StdRng::seed_from_u64(99);
    let now_ms = 1_760_000_000_000_u64;

    // P0-10: Dead or vending players cannot use SecretRealmTravel / LandScrollTravel, 0 fee spent.
    let mut dead_hero = PlayerState {
        name: "倒地侠客".into(),
        gold: 5_000_000,
        dead: true,
        life: 0,
        ..PlayerState::default()
    };
    let (st_dead, tp_dead) = svc.handle_session_action(
        &mut dead_hero,
        now_ms,
        V3ActionKind::SecretRealmTravel,
        "ling_shou_gu",
        0,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(!st_dead.ok && tp_dead.is_none());
    assert_eq!(
        dead_hero.gold, 5_000_000,
        "dead player must not be charged scroll fee"
    );

    let mut vendor = PlayerState {
        name: "摆摊商贩".into(),
        gold: 5_000_000,
        life: 1_000,
        on_sale: true,
        ..PlayerState::default()
    };
    let (st_sale, tp_sale) = svc.handle_session_action(
        &mut vendor,
        now_ms,
        V3ActionKind::LandScrollTravel,
        "仙霞岭",
        0,
        0,
        0,
        0,
        &mut rng,
    );
    assert!(!st_sale.ok && tp_sale.is_none());

    // P0-11: `V3InfiniteBag::add_equipment` never overwrites or collides with `stalled_equips`.
    let mut bag = V3InfiniteBag::default();
    let eq1 = V3EquipmentItem {
        item_uid: 10_001,
        name: "原版神器甲".into(),
        slot_kind: 2,
        tier: EquipTier::Divine,
        level: 70,
        affixes: vec![],
        enhance_stars: 0,
        temp_enchant: None,
    };
    bag.stalled_equips.insert(10_001, eq1);
    let eq2 = V3EquipmentItem {
        item_uid: 10_001, // simulated restart collision!
        name: "新掉神器剑".into(),
        slot_kind: 0,
        tier: EquipTier::Divine,
        level: 70,
        affixes: vec![],
        enhance_stars: 0,
        temp_enchant: None,
    };
    let assigned = bag.add_equipment(eq2);
    assert!(
        assigned > 10_001,
        "colliding UID must be reassigned past stalled_equips max: {assigned}"
    );
    assert!(bag.stalled_equips.contains_key(&10_001));

    // P0-7: `plan_stalled_equip_sale` strips the buyer proxy before the sale & allocates fresh buyer UID.
    let mut seller = PlayerState {
        name: "原子卖家".into(),
        gold: 1_000_000,
        ..PlayerState::default()
    };
    let mut buyer = PlayerState {
        name: "原子买家".into(),
        gold: 2_000_000,
        ..PlayerState::default()
    };
    {
        let srec = svc.ensure_player_record(&seller);
        srec.bag.stalled_equips.insert(
            42,
            V3EquipmentItem {
                item_uid: 42,
                name: "神兵利器".into(),
                slot_kind: 0,
                tier: EquipTier::Divine,
                level: 70,
                affixes: vec![],
                enhance_stars: 5,
                temp_enchant: None,
            },
        );
        let brec = svc.ensure_player_record(&buyer);
        brec.bag.stalled_equips.insert(
            42,
            V3EquipmentItem {
                item_uid: 42,
                name: "买家自有摊位神器".into(),
                slot_kind: 1,
                tier: EquipTier::Divine,
                level: 70,
                affixes: vec![],
                enhance_stars: 3,
                temp_enchant: None,
            },
        );
    }
    let mut proxy_slot = xlqy3_shared::models::ItemSlot::default();
    proxy_slot.name = "神兵利器".into();
    proxy_slot.item_uid = 42;
    buyer.inventory.bag[0] = Some(proxy_slot);
    let (buyer_v3, seller_v3) = svc
        .plan_stalled_equip_sale(&mut buyer, &seller, 42)
        .expect("planned atomic sale");
    assert!(
        buyer.inventory.bag[0].is_none(),
        "proxy must be stripped BEFORE sqlite commit"
    );
    assert!(!seller_v3.bag.stalled_equips.contains_key(&42));
    assert!(
        buyer_v3.bag.stalled_equips.contains_key(&42),
        "buyer's own stalled equip must stay intact"
    );
    assert_eq!(buyer_v3.bag.equip_bag.len(), 1);
    assert_ne!(
        buyer_v3.bag.equip_bag[0].item_uid, 42,
        "buyer must get fresh non-colliding UID"
    );
    let _ = &mut seller;
}

#[test]
fn money_repair_deducts_tiered_gold_and_composable_filter_persists_over_wire() {
    let mut svc = V3RuntimeService::without_storage();
    let mut rng = SmallRng::seed_from_u64(303);
    let now_ms = 1_780_466_400_000_u64;
    let mut player = PlayerState {
        name: "修理测试号".into(),
        gold: 200_000,
        ..PlayerState::default()
    };
    // Equip a half-damaged Spirit (法器) weapon (full=6000 -> half=3000) and a half-damaged Divine (神器) armor (full=150000 -> half=75000)
    player.inventory.equip[7] = Some(xlqy3_shared::models::ItemSlot {
        name: "幽冥剑".into(),
        kind: 6,
        item_class: 1,
        wear: 50,
        wear_max: 100,
        quantity: 1,
        ..Default::default()
    });
    player.inventory.bag[0] = Some(xlqy3_shared::models::ItemSlot {
        name: "神甲".into(),
        kind: 3,
        item_class: 4,
        wear: 50,
        wear_max: 100,
        quantity: 1,
        ..Default::default()
    });

    let (st, _) = svc.handle_session_action(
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
    assert!(st.ok, "money repair failed: {}", st.message);
    assert!(st.message.contains("已修理 2 件装备"), "msg={}", st.message);
    assert_eq!(player.gold, 200_000 - 3_000 - 75_000);
    assert_eq!(player.inventory.equip[7].as_ref().unwrap().wear, 100);
    assert_eq!(player.inventory.bag[0].as_ref().unwrap().wear, 100);

    // Save composable multi-dimensional equipment filter and verify S2cV3State mirrors all fields!
    let custom_filter = V3EquipFilterWire {
        auto_recycle: true,
        match_mode: 1,
        tier_mask: xlqy3_shared::v3::equipment::TIER_MASK_EXPLICIT | 0b0001_1000,
        slot_mask: 0b0000_0001,
        min_level: 60,
        affix_mask: 0b0011_0000,
        affix_match_all: true,
        affix_require_gold: true,
        protect_enchanted: true,
        protect_enhanced: false,
    };
    let (st_f, _) = svc.handle_session_action_with_filter(
        &mut player,
        now_ms,
        V3ActionKind::UpdateEquipFilter,
        "",
        0,
        3,
        2,
        1,
        custom_filter,
        &mut rng,
    );
    assert!(st_f.ok);
    assert!(!st_f.message.contains("寻道大千"));
    assert_eq!(st_f.filter, custom_filter);
}

#[test]
fn secret_realm_wuxing_checks_ascension_before_charging_and_lands_in_open_space() {
    use xlqy3_shared::models::AscClass::{Fifth, Fourth, Third};

    let mut svc = V3RuntimeService::without_storage();
    let mut rng = SmallRng::seed_from_u64(42);
    let mut player = PlayerState {
        name: "秘境侠客".into(),
        life: 100,
        ..Default::default()
    };
    let map = "五行山山洞三";
    let id = "wuxing_3f";
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let pass = crate::passability::PassabilityMap::load(&data);
    assert!(pass.contains_map(map));
    assert!(v3_config::current().policy_for_map(map).allow_afk);
    for (class, gold, target, visible, success) in [
        (Third, 30_000, id, false, false),
        (Third, 30_000, map, false, false),
        (Fourth, 19_999, id, true, false),
        (Fourth, 20_000, id, true, true),
        (Fifth, 20_001, map, true, true),
    ] {
        player.asc_class = class;
        player.gold = gold;
        let summary = svc.build_wire_summary(&player, 1, true, String::new());
        let options = &summary.realm_options;
        assert_eq!(options.len(), if visible { 7 } else { 6 });
        assert_eq!(options[5].id, "sky_tower");
        if visible {
            assert_eq!(options[6].id, id);
            assert_eq!(options[6].entry_fee, 20_000);
        }
        let (result, travel) = svc.handle_session_action(
            &mut player, 1, V3ActionKind::SecretRealmTravel, target, 0, 0, 0, 0, &mut rng,
        );
        assert_eq!(result.ok, success);
        assert_eq!(travel.is_some(), success);
        assert_eq!(player.gold, if success { gold - 20_000 } else { gold });
        if let Some((dest, x, y)) = travel {
            assert_eq!(dest, map);
            assert!(pass.is_open_point(map, x, y, false, 16));
        }
    }
}

#[test]
fn guide_land_scroll_uses_the_listed_entrance_without_bypassing_realm_access() {
    let mut service = V3RuntimeService::without_storage();
    let mut rng = SmallRng::seed_from_u64(17);
    let mut hero = PlayerState {
        name: "guide-test".into(),
        life: 100,
        gold: 50000,
        ..Default::default()
    };
    let mut travel = |action, map: &str| {
        service.handle_session_action(
            &mut hero, 1_780_729_200_000, action, map, 0, 0, 0, 0, &mut rng,
        )
    };
    let (state, _) = travel(V3ActionKind::Status, "");
    let east = state
        .map_recommendations
        .iter()
        .find(|m| m.map_name == "五行山东")
        .expect("the east entrance is in the guide");
    assert_eq!(east.track_code, 1);
    assert!(east.land_scroll_selectable);
    let (reply, target) = travel(V3ActionKind::LandScrollTravel, &east.map_name);
    assert!(reply.ok);
    assert_eq!(target, Some((east.map_name.clone(), east.entrance_x, east.entrance_y)));
    for map in ["五行山山洞三", "太湖湖底"] {
        let (reply, target) = travel(V3ActionKind::LandScrollTravel, map);
        assert!(!reply.ok && target.is_none());
    }
    assert_eq!(hero.gold, 50000);
}
