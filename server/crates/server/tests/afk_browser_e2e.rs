#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
use support::{ProductionServer, TestWorldCredentials};
use tokio::process::Command;
use xlqy3_shared::models::S2cMsg;

/// The Docker headless Chromium from `tools/e2e/headless-chrome.sh start`,
/// unless `XLQY_CDP_URL` names another loopback DevTools endpoint.
fn cdp_url() -> String {
    std::env::var("XLQY_CDP_URL").unwrap_or_else(|_| "http://127.0.0.1:9223".into())
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_three_ascension_trial_afk_browser_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/afk-three-ascension.world.json");
    let mut world: serde_json::Value = serde_json::from_str(WORLD)?;
    let trial = &mut world["accounts"][0]["characters"][0];
    trial["gender"] = serde_json::json!("female");
    // Begin on a source-map standable coordinate outside the 400x300 magic
    // cast rectangle of every Shen Quan spawn. The nearest one is at
    // (6432, 7344), so pursuit is covered before the first real skill release.
    // The character stays at level 90 because the source equipment below
    // legitimately requires it.
    trial["location"]["x"] = serde_json::json!(5_536);
    trial["location"]["y"] = serde_json::json!(7_312);
    trial["equipment"] = serde_json::json!([
        {"slot":"head","item":"玉蓝珊冠","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
        {"slot":"accessory","item":"凤凰项链","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
        {"slot":"ring-left","item":"缘启钻戒","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
        {"slot":"ring-right","item":"缘启钻戒","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
        {"slot":"wrist","item":"思雨手镯","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
        {"slot":"body","item":"玄仙道衣","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
        {"slot":"feet","item":"冰缕靴","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9},
        {"slot":"weapon","item":"炎蛇食妖剑","enchant":5,"bound":true,"quality":4,"item_class":4,"appearance_flags":8388607,"wu_xing":1,"gem_count":9}
    ]);
    // 3.0 scales this map to level 96 monsters and recommends 14,000 to 30,000
    // power (data/v3/map_policy.json).
    // The world's 1,200 attribute points give 17,790: enough to live, not to
    // get the smoke's kill in two simulated minutes. These give 24,706, in the
    // upper half of the recommended range.
    trial["attributes"] = serde_json::json!({
        "strength": 10_000, "celerity": 10_000, "body": 20_000, "soul": 10_000, "fight_points": 100
    });
    let world_source = serde_json::to_string(&world)?;
    let password = "dev";
    let server =
        ProductionServer::spawn_with_world(&world_source, TestWorldCredentials::new(password))
            .await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("afk-e2e/browser-e2e.mjs");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for AFK browser E2E")?;
    let output_dir = support::browser_env::output_dir("afk-e2e", "artifacts/afk-e2e/latest");
    let pnpm = std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into());

    // Act
    let process = Command::new(pnpm)
        .current_dir(&browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(script)
        .env("XLQY_REVIEW_URL", review_url)
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_BROWSER_OUTPUT", output_dir)
        .env("XLQY_ACCOUNT", "afk-trial-account")
        .env("XLQY_PASSWORD", password)
        .env("XLQY_CHARACTER", "试炼挂机甲")
        .env("XLQY_CDP_URL", cdp_url())
        .output()
        .await?;
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "AFK browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr)
        ));
    }

    // Assert
    let server = server.restart().await?;
    let mut client = server.login("afk-trial-player").await?;
    let snapshot = client
        .receive_until(|message| matches!(message, S2cMsg::AssistantSnapshot { .. }))
        .await?;
    let S2cMsg::AssistantSnapshot {
        config_revision,
        validated_config,
        ..
    } = snapshot
    else {
        unreachable!()
    };
    anyhow::ensure!(
        config_revision == 1,
        "assistant configuration was not persisted"
    );
    let combat = validated_config
        .activities
        .iter()
        .find(|activity| activity.kind == xlqy3_shared::models::StoredAssistantActivityKind::Combat)
        .context("persisted assistant configuration has no combat activity")?;
    anyhow::ensure!(
        combat.enabled && combat.filter.include_exact_names == ["神犬"],
        "persisted combat filter changed: {combat:?}"
    );
    // Since b76947121 an attack slot names a source F1-F10 m_QuickSkill cell,
    // not a skill id (fe0486c13 moved the browser half): the fixture puts
    // 道家/符术/001 in quick-bar cell 0, so the saved slot is cell 0, 3 s.
    anyhow::ensure!(
        validated_config
            .attack_skills
            .first()
            .is_some_and(|skill| skill.quick_slot == Some(0)
                && skill.skill_id.is_empty()
                && skill.min_interval_ms == 3_000),
        "persisted attack skill changed: {:?}",
        validated_config.attack_skills
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_three_ascension_full_combat_matrix_browser_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/afk-three-ascension.world.json");
    let mut world: serde_json::Value = serde_json::from_str(WORLD)?;
    for (index, account) in world["accounts"]
        .as_array_mut()
        .context("AFK world accounts are missing")?
        .iter_mut()
        .enumerate()
    {
        let character = &mut account["characters"][0];
        character["equipment"] = serde_json::json!([{
            "slot":"pet", "item":"雪刃虎", "enchant":5, "bound":true,
            "quality":4, "item_class":4, "appearance_flags":8388607,
            "wu_xing":1, "gem_count":9, "pet_name":format!("矩阵雪刃虎{}", index + 1),
            "pet_level":90, "pet_experience":0, "pet_faith":220, "pet_full_life":true
        }]);
    }
    let world_source = serde_json::to_string(&world)?;
    let password = "dev";
    let server =
        ProductionServer::spawn_with_world(&world_source, TestWorldCredentials::new(password))
            .await?;
    server.pause_clock().await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("afk-e2e/combat-matrix-browser-e2e.mjs");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for the combat matrix browser E2E")?;
    let output_dir =
        support::browser_env::output_dir("afk-combat-matrix", "artifacts/afk-combat-matrix/latest");
    let pnpm = std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into());

    // Act
    let process = Command::new(pnpm)
        .current_dir(&browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(script)
        .env("XLQY_REVIEW_URL", review_url)
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_BROWSER_OUTPUT", &output_dir)
        .env("XLQY_PASSWORD", password)
        .env("XLQY_CDP_URL", cdp_url())
        .output()
        .await?;

    // Assert
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "AFK combat matrix browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ));
    }
    let report: serde_json::Value = serde_json::from_slice(&std::fs::read(
        PathBuf::from(&output_dir).join("report.json"),
    )?)?;
    anyhow::ensure!(report["ok"] == true, "combat matrix report did not pass");
    anyhow::ensure!(report["summary"]["maps"] == 3, "map coverage changed");
    anyhow::ensure!(
        report["summary"]["monsters"] == 20,
        "monster coverage changed"
    );
    anyhow::ensure!(report["summary"]["skills"] == 63, "skill coverage changed");
    let initial_pet_life = report["pet"]["initialLife"]
        .as_i64()
        .context("initial durable pet life is missing")?;
    let final_pet_life = report["pet"]["finalLife"]
        .as_i64()
        .context("final durable pet life is missing")?;
    anyhow::ensure!(
        final_pet_life < initial_pet_life,
        "pet durable life did not decrease"
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP and Pwright"]
async fn production_afk_reward_kill_and_pickup_browser_e2e() -> Result<()> {
    // Arrange
    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/afk-three-ascension.world.json");
    let mut world: serde_json::Value = serde_json::from_str(WORLD)?;
    // Begin at 2026-08-22 13:30:00 PDT for 七星洞 and 骷髅战将. The
    // browser advances this controlled clock to 20:30 before the ordinary
    // 花雨洞 monsters, proving both distinct source activity windows.
    world["clock"]["unix_ms"] = serde_json::json!(1_787_430_600_000_u64);
    for account in world["accounts"]
        .as_array_mut()
        .context("AFK reward world accounts are missing")?
    {
        let character = &mut account["characters"][0];
        // The monsters remain their exact source templates; these generous
        // test-character attributes remove accuracy and zero-damage flakes.
        character["attributes"]["strength"] = serde_json::json!(10_000);
        character["attributes"]["celerity"] = serde_json::json!(10_000);
        character["attributes"]["body"] = serde_json::json!(100_000);
    }
    let world_source = serde_json::to_string(&world)?;
    let password = "dev";
    let server =
        ProductionServer::spawn_with_world(&world_source, TestWorldCredentials::new(password))
            .await?;
    server.pause_clock().await?;
    let browser_test_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../client/test")
        .canonicalize()?;
    let script = browser_test_dir.join("afk-e2e/reward-browser-e2e.mjs");
    let review_url = std::env::var("XLQY_REVIEW_URL")
        .context("XLQY_REVIEW_URL is required for the reward browser E2E")?;
    let output_dir =
        support::browser_env::output_dir("afk-rewards", "artifacts/afk-rewards/latest");
    let pnpm = std::env::var("XLQY_PNPM").unwrap_or_else(|_| "pnpm".into());

    // Act
    let process = Command::new(pnpm)
        .current_dir(&browser_test_dir)
        .arg("exec")
        .arg("node")
        .arg(script)
        .env("XLQY_REVIEW_URL", review_url)
        .env(
            "XLQY_SCENARIO_WS_URL",
            format!("ws://{}/ws", server.ws_plain_addr),
        )
        .env(
            "XLQY_SCENARIO_SERVER_HTTP_BASE",
            format!("http://{}", server.ws_plain_addr),
        )
        .env("XLQY_BROWSER_OUTPUT", &output_dir)
        .env("XLQY_PASSWORD", password)
        .env("XLQY_CDP_URL", cdp_url())
        .output()
        .await?;

    // Assert
    if !process.status.success() {
        server.shutdown().await?;
        return Err(anyhow!(
            "AFK reward browser E2E failed with {}\nstdout:\n{}\nstderr:\n{}",
            process.status,
            String::from_utf8_lossy(&process.stdout),
            String::from_utf8_lossy(&process.stderr),
        ));
    }
    let report: serde_json::Value = serde_json::from_slice(&std::fs::read(
        PathBuf::from(&output_dir).join("report.json"),
    )?)?;
    anyhow::ensure!(report["ok"] == true, "reward report did not pass");
    anyhow::ensure!(report["summary"]["cases"] == 14, "reward coverage changed");
    anyhow::ensure!(
        report["summary"]["magicSoulCases"] == 9,
        "magic-soul coverage changed"
    );
    anyhow::ensure!(
        report["summary"]["trialTiers"] == 4,
        "trial-tier coverage changed"
    );
    anyhow::ensure!(
        report["summary"]["ancientBeast"] == 1,
        "ancient-beast coverage changed"
    );

    // Restart the production server, then prove direct and picked-up rewards
    // were durable rather than browser-only render state.
    let server = server.restart().await?;
    for (handle, expected_items) in [
        ("afk-qixing-player", &["魔魄"][..]),
        ("afk-huayu-player", &["魔魄"][..]),
        (
            "afk-trial-player",
            &["试炼石", "土宝箱钥匙", "天书残卷"][..],
        ),
    ] {
        let mut client = server.login(handle).await?;
        let message = client
            .receive_until(|message| matches!(message, S2cMsg::Inventory { .. }))
            .await?;
        let S2cMsg::Inventory { inv, .. } = message else {
            unreachable!()
        };
        for expected in expected_items {
            anyhow::ensure!(
                inv.bag
                    .iter()
                    .flatten()
                    .any(|slot| slot.name == *expected && slot.quantity > 0),
                "{handle} did not persist {expected} after server restart"
            );
        }
    }
    server.shutdown().await
}
