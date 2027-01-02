#![cfg(all(unix, feature = "test-world-harness"))]

//! The admin tool with thousands of characters, against the production
//! binary: how long it holds the game thread. Run by hand:
//!
//! ```text
//! cargo test --release -p xlqy3-server --features xlqy3-server/test-world-harness \
//!     --test admin_tool_load_e2e -- --ignored --nocapture
//! ```
//!
//! `XLQY_ADMIN_OFFLINE` characters are stored and `XLQY_ADMIN_ONLINE` play.

mod support;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{ensure, Context, Result};
use rusqlite::{params, Connection};
use support::{ProductionClient, ProductionServer, TestWorldCredentials};
use xlqy3_server::v3_service::V3RuntimeService;
use xlqy3_shared::models::{C2sMsg, PlayerState, S2cMsg};
use xlqy3_shared::v3::config::EquipTier;
use xlqy3_shared::v3::equipment::{V3Affix, V3EquipmentItem};

const WORLD: &str = include_str!("../../test-world/tests/fixtures/social-two-nearby.world.json");
const FOOD: &str = "馒头";
/// Stacks in the bag of every character, so a save is as large as a real one.
const STACKS: u64 = 120;
/// Pieces in the 3.0 bag of every character.
const PIECES: u64 = 200;

fn number(name: &str, default: usize) -> usize {
    let value = std::env::var(name).ok();
    value
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

/// A 3.0 record with a full bag, as it is stored.
fn full_record() -> Result<String> {
    let mut service = V3RuntimeService::without_storage();
    let mut record = service
        .ensure_player_record(&PlayerState::default())
        .clone();
    let affix = V3Affix {
        id: "attack_pct".into(),
        label: "攻击".into(),
        value: 12,
        unit: "%".into(),
        is_gold: true,
    };
    record.bag.next_uid = 10_000;
    record.bag.equip_bag = (1..=PIECES)
        .map(|item_uid| V3EquipmentItem {
            item_uid,
            name: "金鳞刀".into(),
            slot_kind: 0,
            tier: EquipTier::Immortal,
            level: 90,
            enhance_stars: 4,
            affixes: vec![affix.clone(); 5],
            temp_enchant: None,
        })
        .collect();
    Ok(serde_json::to_string(&record)?)
}

/// Store `count` copies of `name`, each with an account of its own.
fn copy_character(
    server: &ProductionServer,
    account: &str,
    name: &str,
    count: usize,
) -> Result<()> {
    let file = server.storage_url.strip_prefix("sqlite://");
    let mut connection = Connection::open(file.context("storage url")?)?;
    let tx = connection.transaction()?;
    let json: String = tx.query_row(
        "SELECT data FROM characters WHERE name = ?1",
        [name],
        |row| row.get(0),
    )?;
    let mut data: serde_json::Value = serde_json::from_str(&json)?;
    let record = full_record()?;
    let mut inventory: xlqy3_shared::models::Inventory =
        serde_json::from_value(data["player"]["inventory"].take())?;
    let stack = inventory.bag[3].clone().context("stack")?;
    for (slot, id) in inventory
        .bag
        .iter_mut()
        .zip(1_000..)
        .take(usize::try_from(STACKS)?)
    {
        let mut item = stack.clone();
        item.source_instance_id = id;
        *slot = Some(item);
    }
    data["player"]["inventory"] = serde_json::to_value(inventory)?;
    tx.execute_batch("CREATE TEMP TABLE copy AS SELECT * FROM accounts WHERE 0")?;
    tx.execute(
        "INSERT INTO copy SELECT * FROM accounts WHERE account = ?1",
        [account],
    )?;
    for n in 0..count {
        let (account, name) = (format!("load-{n}"), format!("人海{n}"));
        data["player"]["name"] = name.clone().into();
        tx.execute("UPDATE copy SET account = ?1", [&account])?;
        tx.execute("INSERT INTO accounts SELECT * FROM copy", [])?;
        tx.execute(
            "INSERT INTO characters (account, name, data, revision, v3)
             VALUES (?1, ?2, ?3, 1, ?4)",
            params![account, name, serde_json::to_string(&data)?, record],
        )?;
        tx.execute(
            "INSERT INTO active_names (folded_name, account, name) VALUES (?2, ?1, ?2)",
            params![account, name],
        )?;
    }
    tx.commit()?;
    Ok(())
}

async fn play(server: &ProductionServer, n: usize, password: &str) -> Result<ProductionClient> {
    let mut client = server.connect().await?;
    client
        .send(C2sMsg::Login {
            account: format!("load-{n}"),
            password: password.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        })
        .await?;
    let reply = client.receive().await?;
    ensure!(matches!(reply, S2cMsg::LoginOk { .. }), "{reply:?}");
    let name = format!("人海{n}");
    client.send(C2sMsg::SelectChar { name }).await?;
    client
        .receive_until(|message| matches!(message, S2cMsg::EnterMap { .. }))
        .await?;
    Ok(client)
}

async fn admin(socket: &Path, words: &[&str]) -> Result<String> {
    let started = Instant::now();
    let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_server"))
        .arg("admin")
        .args(words)
        .env("XLQY_ADMIN_SOCKET", socket)
        .output()
        .await?;
    let text = String::from_utf8([output.stdout, output.stderr].concat())?;
    ensure!(output.status.success(), "{words:?}: {text}");
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.starts_with("  "))
        .collect();
    println!(
        "{:?} for {words:?}\n{}\n",
        started.elapsed(),
        lines.join("\n")
    );
    Ok(text)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measurement of a minute"]
async fn thousands_of_characters() -> Result<()> {
    // Arrange
    let (offline, online) = (
        number("XLQY_ADMIN_OFFLINE", 5_000),
        number("XLQY_ADMIN_ONLINE", 60),
    );
    let folder = std::env::temp_dir().join(format!("xlqy-adl-{}", std::process::id()));
    std::fs::create_dir(&folder)?;
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700))?;
    let socket = folder.join("admin.sock");
    std::env::set_var("XLQY_E2E_ADMIN_SOCKET", &socket);
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let (account, password, name) = server.login_identity("social-b")?;
    copy_character(&server, &account, &name, offline + online)?;
    let server = std::sync::Arc::new(server);
    let mut players = Vec::new();
    for n in 0..online {
        let mut client = play(&server, n, &password).await?;
        // It reads what comes and answers for itself until the end.
        players.push(tokio::spawn(async move {
            for nonce in 1.. {
                client
                    .receive_raw_frames_for(Duration::from_secs(3))
                    .await?;
                client.send(C2sMsg::Ping { nonce }).await?;
            }
            anyhow::Ok(())
        }));
    }
    let everybody = offline + online + 2;
    let words = |words: &'static str| words.split(' ').collect::<Vec<_>>();

    // Act
    let found = admin(&socket, &words("find 馒头")).await?;
    admin(&socket, &words("remove 馒头 --all")).await?;
    let given = admin(
        &socket,
        &words("give 土地符 --count 2 --all --apply --reason load"),
    )
    .await?;
    let removed = admin(&socket, &words("remove 馒头 --all --apply --reason load")).await?;
    let undone = admin(&socket, &words("undo 2 --apply --reason load")).await?;
    let again = admin(&socket, &words("find 馒头")).await?;
    let pieces = admin(&socket, &words("remove 金鳞刀 --all --apply --reason load")).await?;
    let pieces_back = admin(&socket, &words("undo 4 --apply --reason load")).await?;

    // Assert
    assert_eq!(found.lines().next(), again.lines().next());
    assert!(given.contains(&format!("改了 {everybody} 个角色")));
    assert!(removed.contains(&format!("全服已经没有“{FOOD}”")));
    assert!(undone.contains("第 3 号改动"));
    // Each wears one, too.
    let total = (PIECES as usize + 1) * (offline + online) + 1;
    assert!(pieces.contains(&format!("共 {total} 个")), "{pieces:.300}");
    assert!(pieces_back.contains(&format!("共 {total} 个")));
    for answer in [&given, &removed, &undone, &pieces, &pieces_back] {
        assert_eq!(answer.matches("（在线）").count(), online);
    }
    for player in players {
        player.abort();
    }
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}
