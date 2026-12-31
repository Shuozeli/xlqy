#![cfg(all(unix, feature = "test-world-harness"))]

//! `server admin …` against the production binary: one character online, one
//! not, and a restart between a change and its undo.

mod support;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};
use support::{ProductionServer, TestWorldCredentials};
use xlqy3_shared::models::{PlayerState, S2cMsg};

const WORLD: &str = include_str!("../../test-world/tests/fixtures/social-two-nearby.world.json");
/// 社交乙 wears it and has three 馒头; 社交甲 has neither.
const WEAPON: &str = "金鳞刀";
const FOOD: &str = "馒头";
const WEAPON_SLOT: usize = 7;

/// A private folder for the socket.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Result<Self> {
        let id = &uuid::Uuid::new_v4().simple().to_string()[..12];
        let folder = std::env::temp_dir().join(format!("xlqy-adm-{id}"));
        std::fs::create_dir(&folder)?;
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700))?;
        Ok(Self(folder))
    }

    fn socket(&self) -> PathBuf {
        self.0.join("admin.sock")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Run the real command line. What it prints, and whether it worked.
async fn admin(socket: &Path, words: &[&str]) -> Result<(bool, String)> {
    let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_server"))
        .arg("admin")
        .args(words)
        .env("XLQY_ADMIN_SOCKET", socket)
        .output()
        .await?;
    let text = [output.stdout, output.stderr].concat();
    let text = String::from_utf8(text)?;
    println!("$ server admin {}\n{text}", words.join(" "));
    Ok((output.status.success(), text))
}

async fn works(socket: &Path, words: &[&str]) -> Result<String> {
    let (worked, text) = admin(socket, words).await?;
    ensure!(worked, "{words:?}: {text}");
    Ok(text)
}

fn stored(server: &ProductionServer, name: &str) -> Result<PlayerState> {
    let file = server.storage_url.strip_prefix("sqlite://");
    let connection = rusqlite::Connection::open(file.context("storage url")?)?;
    let sql = "SELECT json_extract(data, '$.player') FROM characters WHERE name = ?1";
    let json: String = connection.query_row(sql, [name], |row| row.get(0))?;
    Ok(serde_json::from_str(&json)?)
}

#[tokio::test]
async fn five_commands_with_players_online_offline_and_a_restart() -> Result<()> {
    // Arrange
    let folder = Folder::new()?;
    let socket = folder.socket();
    // This file has one test, and its server is started after this.
    std::env::set_var("XLQY_E2E_ADMIN_SOCKET", &socket);
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("dev")).await?;
    let (offline_account, _, offline) = server.login_identity("social-a")?;
    let (online_account, _, online) = server.login_identity("social-b")?;
    let mut client = server.login("social-b").await?;
    let weapon = stored(&server, &online)?.inventory.equip[WEAPON_SLOT].clone();
    ensure!(
        weapon.as_ref().is_some_and(|w| w.name == WEAPON),
        "{weapon:?}"
    );

    // Act: look, take the weapon, give food to both.
    let found = works(&socket, &["find", WEAPON]).await?;
    let shown =
        works(&socket, &["show", &online]).await? + &works(&socket, &["show", &offline]).await?;
    let previewed = works(&socket, &["remove", WEAPON, "--all"]).await?;
    let still_there = works(&socket, &["find", WEAPON]).await?;
    let removed = works(
        &socket,
        &["remove", WEAPON, "--all", "--apply", "--reason", "测试删除"],
    )
    .await?;
    client
        .receive_until(|message| {
            matches!(message, S2cMsg::Inventory { inv, .. } if inv.equip[WEAPON_SLOT].is_none())
        })
        .await?;
    works(
        &socket,
        &[
            "give",
            FOOD,
            "--count",
            "2",
            "--all",
            "--apply",
            "--reason",
            "测试发放",
        ],
    )
    .await?;
    let with_food = works(&socket, &["find", FOOD]).await?;

    // Act: restart with nobody online, take both back.
    drop(client);
    let server = server.restart().await?;
    let without = stored(&server, &online)?.inventory.equip[WEAPON_SLOT].clone();
    let mut client = server.login("social-b").await?;
    let undone = works(&socket, &["undo", "1", "--apply", "--reason", "测试撤销"]).await?;
    client
        .receive_until(|message| {
            matches!(message, S2cMsg::Inventory { inv, .. } if inv.equip[WEAPON_SLOT].is_some())
        })
        .await?;
    works(&socket, &["undo", "2", "--apply", "--reason", "测试撤销"]).await?;
    let again = works(&socket, &["undo", "1", "--apply", "--reason", "再来"]).await?;
    let food_left = works(&socket, &["find", FOOD]).await?;
    let history = works(&socket, &["history"]).await?;
    let (misspelt_worked, misspelt) = admin(&socket, &["find", "金鳞刀刀"]).await?;
    drop(client);
    let storage_url = server.storage_url.clone();
    let backups = Path::new(storage_url.strip_prefix("sqlite://").context("url")?)
        .with_file_name("admin-backups");
    let made = std::fs::read_dir(&backups)?.count();
    let server = server.restart().await?;
    let back = stored(&server, &online)?.inventory.equip[WEAPON_SLOT].clone();

    // Assert
    assert!(
        found.contains(&format!("{online}（在线）1：身上装备")),
        "{found}"
    );
    for text in [&found, &shown, &removed, &history] {
        assert!(
            !text.contains(&offline_account) && !text.contains(&online_account),
            "{text}"
        );
    }
    assert!(previewed.contains("还没有改"), "{previewed}");
    assert_eq!(found.lines().next(), still_there.lines().next());
    assert!(removed.contains("第 1 号改动"), "{removed}");
    assert!(
        with_food.contains("共 7 个，在 2 个角色身上"),
        "{with_food}"
    );
    assert_eq!(without, None);
    assert!(undone.contains("第 3 号改动"), "{undone}");
    assert!(!undone.contains("undo 3"), "{undone}");
    assert!(again.contains("已经全部撤销过"), "{again}");
    assert!(
        food_left.contains("共 3 个，在 1 个角色身上"),
        "{food_left}"
    );
    assert_eq!(
        history
            .lines()
            .filter(|line| line.starts_with("第 "))
            .count(),
        4
    );
    assert!(!misspelt_worked && misspelt.contains(WEAPON), "{misspelt}");
    assert_eq!(made, 4);
    assert_eq!(back, weapon, "the weapon came back changed");
    server.shutdown().await?;
    let (worked, _) = admin(&socket, &["history"]).await?;
    assert!(!worked);
    Ok(())
}
