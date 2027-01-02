#![cfg(test)]

use super::*;
use std::path::PathBuf;

fn repo_v3_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3")
}

#[test]
fn a_mount_boss_that_cannot_work_is_refused() {
    let wrong: [fn(&mut MountBossDef); 7] = [
        |boss| boss.spawn_points.clear(),
        |boss| boss.life = 0,
        |boss| boss.respawn_minutes = 500,
        |boss| boss.first_minute = boss.respawn_minutes,
        |boss| boss.mount_levels.clear(),
        |boss| boss.mount_tiers.iter_mut().for_each(|chance| chance.weight = 0),
        |boss| boss.feathers = [4, 2],
    ];
    for (case, spoil) in wrong.iter().enumerate() {
        // Arrange
        let mut bosses = V3ConfigBundle::load_from_dir(&repo_v3_dir()).unwrap().world_bosses;
        let good = bosses.validate_mount_bosses();
        spoil(&mut bosses.mount_bosses[1]);

        // Act
        let refusal = bosses.validate_mount_bosses();

        // Assert
        assert_eq!(good, Ok(()));
        assert!(refusal.unwrap_err().contains("mount_boss_wuxing"), "case {case}");
    }
}

#[test]
fn loads_and_validates_all_repo_v3_configs() {
    let cfg = V3ConfigBundle::load_from_dir(&repo_v3_dir())
        .expect("data/v3/*.json must load and validate");
    assert_eq!(cfg.economy.currency.display_name, "钱");
    assert!(!cfg.economy.currency.allow_bound_currency);
    assert!(cfg.economy.currency.enable_cash_shop);
    assert!(!cfg.economy.currency.enable_offline_afk);
    assert!(cfg.economy_cycle.material_repair.money_cost_enabled);
    assert_eq!(cfg.economy.repair_costs_full_durability.divine, 150_000);
    assert!(cfg.economy.starter_pack.grant_legacy_equipment);
    assert!(cfg.economy.starter_pack.grant_legacy_mount);
    assert_eq!(cfg.economy_cycle.daily_core_caps.enhance_gem_field_cap, 8);
    assert_eq!(cfg.economy.starter_pack.money, 100_000);
    assert_eq!(cfg.economy.currency.stall_tax_bps, 0);

    // Central China forbids AFK and death immunity.
    let wudang = cfg.policy_for_map("武当山");
    assert_eq!(wudang.track, MapTrack::CentralChina);
    assert!(!wudang.allow_afk);
    assert!(!wudang.allow_death_immunity);

    // East China allows AFK and gathering.
    let xianxia = cfg.policy_for_map("仙霞岭");
    assert_eq!(xianxia.track, MapTrack::EastChina);
    assert!(xianxia.allow_afk);
    assert!(xianxia.allow_gathering);

    // Secret realm scroll charges money.
    let qixing = cfg.secret_realm_destination("七星洞二层").unwrap();
    assert_eq!(qixing.entry_fee, 20_000);

    // Expensive timed death-immunity pill replaces retired 免死金牌.
    assert!(cfg.utility_shop_item("免死金牌").is_none());
    assert!(cfg
        .economy
        .utility_shop
        .delisted_items
        .iter()
        .any(|d| d == "免死金牌"));
    let pill = cfg.utility_shop_item("免死丹").unwrap();
    assert_eq!(pill.price, 5_000_000);
    assert_eq!(pill.duration_seconds, None);
    assert_eq!(cfg.economy.death_immunity_pill.item_name, "免死丹");
    assert_eq!(cfg.economy.death_immunity_pill.price, 5_000_000);
    assert_eq!(cfg.economy.death_immunity_pill.duration_seconds, 86_400);
    assert!(!cfg.economy.death_immunity_pill.allow_reuse_while_active);

    // Title collection system (cosmetic & passive stats separated, zero paid renewal).
    assert!(!cfg.titles.allow_paid_renewal);
    assert!(cfg.titles.titles.len() >= 20);
    assert_eq!(cfg.titles.milestones.len(), 5);
    assert!((cfg.titles.caps.max_attack_pct - 12.0).abs() < f64::EPSILON);
    assert_eq!(cfg.titles.caps.max_flat_hp, 1500);
    assert!(cfg.titles.find("tower_weekly_rank1").unwrap().is_timed());
    assert!(!cfg.titles.find("starter_welcome").unwrap().is_timed());
}

/// A copy of the rules with `team` in the file for the teams.
fn rules_with_team_file(team: Option<&str>) -> Result<V3ConfigBundle, String> {
    static COPIES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let copy = COPIES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("xlqy-rules-{}-{copy}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for file in std::fs::read_dir(repo_v3_dir()).unwrap() {
        let file = file.unwrap();
        if file.file_type().unwrap().is_file() && file.file_name() != "team.json" {
            std::fs::copy(file.path(), dir.join(file.file_name())).unwrap();
        }
    }
    if let Some(team) = team {
        std::fs::write(dir.join("team.json"), team).unwrap();
    }
    let rules = V3ConfigBundle::load_from_json_dir(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    rules
}

#[test]
fn without_a_team_file_the_teams_have_the_same_rules() {
    // Arrange
    let with_the_file = V3ConfigBundle::load_from_dir(&repo_v3_dir()).unwrap().team;

    // Act
    let without = rules_with_team_file(None)
        .expect("the file may be missing")
        .team;

    // Assert
    assert_eq!(without, with_the_file);
}

#[test]
fn a_team_file_with_a_mistake_is_refused() {
    // Arrange
    let mistake = r#"{"schema_version": 1, "leader_away_secs": 60}"#;

    // Act
    let rules = rules_with_team_file(Some(mistake));

    // Assert
    let error = rules.err().expect("a refusal");
    assert!(error.starts_with("invalid team.json"), "{error}");
}

#[test]
fn world_tables_fbs_matches_json_v3_bundle_field_for_field() {
    let fbs = V3ConfigBundle::load_from_dir(&repo_v3_dir()).expect("load world_tables.fbs");
    let json = V3ConfigBundle::load_from_json_dir(&repo_v3_dir()).expect("load data/v3 json");

    assert_eq!(
        serde_json::to_value(&fbs.economy).unwrap(),
        serde_json::to_value(&json.economy).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&fbs.economy_cycle).unwrap(),
        serde_json::to_value(&json.economy_cycle).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&fbs.map_policy).unwrap(),
        serde_json::to_value(&json.map_policy).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&fbs.dynamic_rates).unwrap(),
        serde_json::to_value(&json.dynamic_rates).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&fbs.equipment_rules).unwrap(),
        serde_json::to_value(&json.equipment_rules).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&fbs.world_bosses).unwrap(),
        serde_json::to_value(&json.world_bosses).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&fbs.pets_gacha).unwrap(),
        serde_json::to_value(&json.pets_gacha).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&fbs.dungeons_dailies).unwrap(),
        serde_json::to_value(&json.dungeons_dailies).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&fbs.titles).unwrap(),
        serde_json::to_value(&json.titles).unwrap()
    );
    assert_eq!(fbs.team, json.team);
}
