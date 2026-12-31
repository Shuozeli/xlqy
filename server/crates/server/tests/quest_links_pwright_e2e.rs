#![cfg(feature = "test-world-harness")]

mod support;

use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use support::{browser_env, ProductionServer, TestWorldCredentials};
use tokio::process::Command;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// Plays `plan` against `world` in the browser; the script judges every click.
async fn click_through(suite: &str, world: &str, plan: &str) -> Result<()> {
    let out = browser_env::output_dir(suite, &format!("artifacts/pwright/{suite}"));
    std::fs::create_dir_all(&out)?;
    // The browser script runs in another directory.
    let out = std::fs::canonicalize(out)?.display().to_string();
    let plan_file = format!("{out}/plan.json");
    std::fs::write(&plan_file, plan)?;
    // The phone's suite 31 plays the same pair (`XLQY_QUEST_LINKS_DIR`).
    std::fs::write(format!("{out}/world.json"), world)?;
    let server = ProductionServer::spawn_with_world(world, TestWorldCredentials::new("dev")).await?;
    let host = browser_env::require("XLQY_E2E_PUBLIC_HOST")?;
    let backend = format!("http://{host}:{}", server.ws_plain_addr.port());
    let process = Command::new("uv")
        .current_dir(repo().join("client/test"))
        .args(["run", "python", "quest-links-pwright.py"])
        .args(["--base-url", &browser_env::require("XLQY_REVIEW_URL")?])
        .args(["--backend-url", &backend])
        .args(["--ws-url", &format!("{}/ws", backend.replacen("http", "ws", 1))])
        .args(["--asset-base", &browser_env::static_asset_base(&backend)])
        .args(["--plan", &plan_file])
        .args(["--work-dir", &format!("{out}/work"), "--out", &out])
        .output()
        .await?;
    let shutdown = server.shutdown().await;
    eprintln!("{}", String::from_utf8_lossy(&process.stdout));
    ensure!(process.status.success(), "{}", String::from_utf8_lossy(&process.stderr));
    shutdown
}

/// 序言 is accepted and its 韩闯 clicked; a person on another map; a person
/// with a namesake, from either city.
#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP, Pwright and a serve-lib asset origin"]
async fn production_quest_links_pwright_e2e() -> Result<()> {
    click_through(
        "quest-links",
        include_str!("../../test-world/tests/fixtures/quest-links.world.json"),
        include_str!("../../../../client/test/quest-links-plan.json"),
    )
    .await
}

/// Every step of every main quest: the first link of its text is clicked and
/// walked to the end. `XLQY_QUEST_LINKS_PART=2/4` plays the second quarter.
#[tokio::test]
#[ignore = "requires headless E2E Chrome CDP, Pwright and a serve-lib asset origin; takes an hour"]
async fn production_main_quest_links_pwright_e2e() -> Result<()> {
    // Arrange
    let (part, parts) = match std::env::var("XLQY_QUEST_LINKS_PART") {
        Ok(text) => {
            let (part, parts) = text.split_once('/').context("XLQY_QUEST_LINKS_PART: want 1/4")?;
            (part.parse::<usize>()?, parts.parse::<usize>()?)
        }
        Err(_) => (1, 1),
    };
    let (world, plan) = main_quest_steps(part, parts)?;

    // Act and assert
    click_through(&format!("main-quest-links-{part}"), &world, &plan).await
}

/// One character for every few steps, so that its quests fit into the window.
const QUESTS_PER_CHARACTER: usize = 6;

fn main_quest_steps(part: usize, parts: usize) -> Result<(String, String)> {
    let read = |name: &str| -> Result<Value> {
        Ok(serde_json::from_slice(&std::fs::read(repo().join("data/tasks").join(name))?)?)
    };
    let (presentation, objectives) =
        (read("task_presentation.json")?, read("task_objectives.json")?);
    let rows = |value: &Value| value.as_array().cloned().unwrap_or_default();
    // (step index, chapter): characters whose quests are at the same step.
    let mut groups: std::collections::BTreeMap<(bool, i64), Vec<Value>> = Default::default();
    for task in rows(&objectives["tasks"]) {
        let parents: Vec<Value> = rows(&presentation["tasks"])
            .into_iter()
            .find(|row| row["id"] == task["id"])
            .map(|row| rows(&row["hierarchy"]).into_iter().map(|row| row["value"].clone()).collect())
            .unwrap_or_default();
        if !parents.contains(&json!("主线任务")) {
            continue;
        }
        let second = parents.contains(&json!("第二章"));
        let title = task["id"].as_str().context("a task id")?.trim();
        for step in rows(&task["steps"]) {
            let index = step["index"].as_i64().context("a step index")?;
            groups.entry((second, index)).or_default().push(json!({
                "title": title,
                "step": index,
                "expect": ["reached", "ferry", "told", "no link"],
            }));
        }
    }
    let characters: Vec<(bool, Vec<Value>)> = groups
        .iter()
        .flat_map(|((second, _), quests)| {
            quests.chunks(QUESTS_PER_CHARACTER).map(|quests| (*second, quests.to_vec()))
        })
        .enumerate()
        .filter(|(number, _)| number % parts == part - 1)
        .map(|(_, character)| character)
        .collect();
    let mut accounts = Vec::new();
    let mut plan = Vec::new();
    for (number, (second, quests)) in characters.into_iter().enumerate() {
        let (account, name) = (format!("quest-links-{number}"), format!("点名{number}号"));
        let location = if second {
            json!({"map": "江陵府", "x": 18983, "y": 15718})
        } else {
            json!({"map": "杭州城", "x": 8142, "y": 7777})
        };
        let active: Vec<Value> = quests
            .iter()
            .map(|quest| json!({"id": quest["title"], "title": quest["title"], "step": quest["step"]}))
            .collect();
        accounts.push(json!({
            "id": account,
            "password": {"kind": "test-default"},
            "characters": [{
                "id": format!("quest-links-player-{number}"),
                "name": name,
                "archetype": "fresh-character",
                "profession": "taoist",
                "gender": "female",
                "level": 90,
                "ascension": 3,
                "attributes": {
                    "strength": 100, "celerity": 100, "body": 1_000_000, "soul": 100,
                    "base_points": 0, "fight_points": 0, "life_skill_points": 0
                },
                "location": location,
                "tasks": {"active": active},
            }],
        }));
        plan.push(json!({"account": account, "name": name, "quests": quests}));
    }
    let world = json!({
        "format": "xlqy-test-world",
        "id": "tasks/main-quest-links",
        "random_seed": 261228,
        "clock": {"kind": "system"},
        "accounts": accounts,
        "guilds": [],
    });
    Ok((world.to_string(), json!({"characters": plan}).to_string()))
}
