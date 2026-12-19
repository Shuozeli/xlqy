//! Deterministic XLQY 3.0 rules & config golden snapshot test.
//!
//! Verifies all external `data/v3/*.json` rules, dynamic calendar periods,
//! 3-track map policies, Boss ownership, weekly Tower settlement, and `u64`
//! single-currency 「钱」 formatting against `tests/snapshots/v3_rules_contract.snap`.

use std::path::PathBuf;

use xlqy3_shared::v3::config::{EquipTier, V3ConfigBundle};
use xlqy3_shared::v3::currency::format_money_zh;
use xlqy3_shared::v3::dungeons_ranking::{settle_weekly_tower_ranking, TowerRankingEntry};
use xlqy3_shared::v3::dynamic_rates::resolve_calendar_period;
use xlqy3_shared::v3::world_boss::{
    format_boss_spawn_announcement, parse_coord_links, resolve_coord_click, BossDamageLedger,
};

#[test]
fn v3_rules_and_config_golden_snapshot() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3");
    let cfg = V3ConfigBundle::load_from_dir(&dir).expect("load data/v3");

    let mut lines = Vec::new();
    lines.push(format!(
        "currency: name={} max={} bound={} stall_tax_bps={} cash_shop={} offline_afk={}",
        cfg.economy.currency.display_name,
        cfg.economy.currency.max_balance,
        cfg.economy.currency.allow_bound_currency,
        cfg.economy.currency.stall_tax_bps,
        cfg.economy.currency.enable_cash_shop,
        cfg.economy.currency.enable_offline_afk,
    ));
    lines.push(format!(
        "starter: money={} scrolls={:?} legacy_equip={} legacy_mount={}",
        format_money_zh(cfg.economy.starter_pack.money),
        cfg.economy.starter_pack.permanent_scrolls,
        cfg.economy.starter_pack.grant_legacy_equipment,
        cfg.economy.starter_pack.grant_legacy_mount,
    ));
    for map in ["杭州城", "仙霞岭", "武当山", "七星洞二层"] {
        let p = cfg.policy_for_map(map);
        lines.push(format!(
            "map[{map}]: track={:?} afk={} immunity={} entrance={:?}",
            p.track, p.allow_afk, p.allow_death_immunity, p.entrance
        ));
    }
    let pill = cfg.utility_shop_item("免死丹").unwrap();
    let pill_rule = &cfg.economy.death_immunity_pill;
    lines.push(format!(
        "shop[免死丹]: price={} buff_s={} reuse_while_active={}",
        format_money_zh(pill.price),
        pill_rule.duration_seconds,
        pill_rule.allow_reuse_while_active,
    ));
    lines.push(format!(
        "repairs: mortal={} spirit={} treasure={} immortal={} divine={}",
        cfg.repair_cost_for_tier(EquipTier::Mortal),
        cfg.repair_cost_for_tier(EquipTier::Spirit),
        cfg.repair_cost_for_tier(EquipTier::Treasure),
        cfg.repair_cost_for_tier(EquipTier::Immortal),
        cfg.repair_cost_for_tier(EquipTier::Divine),
    ));

    let hol = resolve_calendar_period(1_790_827_200_000, &cfg.dynamic_rates);
    let wknd = resolve_calendar_period(1_780_729_200_000, &cfg.dynamic_rates);
    let wd = resolve_calendar_period(1_780_466_400_000, &cfg.dynamic_rates);
    lines.push(format!(
        "periods: weekday={}({:.2}x) weekend={}({:.2}x) holiday={}({:.2}x)",
        wd.label, wd.gold_affix_mult, wknd.label, wknd.gold_affix_mult, hol.label, hol.gold_affix_mult
    ));

    let msg = format_boss_spawn_announcement("武当魔尊", "武当山", [1280, 960], false);
    let link = &parse_coord_links(&msg)[0];
    let mut ledger = BossDamageLedger::default();
    ledger.record_damage("甲", 115_000);
    ledger.record_damage("乙", 110_000);
    lines.push(format!(
        "boss: owner={:?} same_map_click={:?}",
        ledger.owner(),
        resolve_coord_click("武当山", link)
    ));

    let mails = settle_weekly_tower_ranking(
        vec![
            TowerRankingEntry { player_name: "甲".into(), profession: "释".into(), highest_floor: 30, clear_time_ms: 82_000 },
            TowerRankingEntry { player_name: "乙".into(), profession: "道".into(), highest_floor: 30, clear_time_ms: 95_000 },
        ],
        &cfg.dungeons_dailies,
    );
    lines.push(format!(
        "tower_rank1: recipient={} tokens={} shards={} gems={} money={} title={:?}",
        mails[0].recipient,
        mails[0].beast_tokens,
        mails[0].divine_shards,
        mails[0].enhance_gems,
        format_money_zh(mails[0].money),
        mails[0].title,
    ));

    let actual = lines.join("\n") + "\n";
    let expected = include_str!("snapshots/v3_rules_contract.snap");
    assert_eq!(actual, expected, "v3 rules snapshot drifted");
}
