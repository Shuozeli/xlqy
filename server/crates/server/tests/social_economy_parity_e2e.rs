//! Production WebSocket E2E coverage for the parity work committed after the
//! 0.2.0 deploy (35d9c13e7):
//!
//! - ad0cf8a99: world/map chat admission, friend limit 60, pet equip level
//!   and pet-merchant services, shop gear without 五行, second-chapter and
//!   八仙 quest chains.
//! - aaeb6983f: free guild creation (direct and through 智者), original guild
//!   permissions and messages, no sensitive-word filtering, retired auction
//!   union slots that fail closed.
//!
//! Every test runs the real `server` binary on a declarative test world in an
//! isolated Redis namespace and drives it with binary FlatBuffers WebSocket
//! clients. Run with:
//!
//! ```sh
//! XLQY_REDIS_URL=redis://127.0.0.1:6391/0 cargo test --release -p xlqy3-server \
//!   --features test-world-harness --test social_economy_parity_e2e -- --ignored
//! ```
#![cfg(feature = "test-world-harness")]

mod support;

use anyhow::{anyhow, Context, Result};
use futures_util::{SinkExt, StreamExt};
use redis::Commands;
use std::time::Duration;
use support::{ProductionClient, ProductionServer, TestWorldCredentials};
use tokio_tungstenite::tungstenite::Message;
use xlqy3_shared::chat_channel::{MAP, SYSTEM, WORLD};
use xlqy3_shared::encode::{decode_s2c, encode_c2s, is_world_snapshot_frame};
use xlqy3_shared::models::{
    ActionKind, ActionResultKind, C2sMsg, DialogueNodeKind, DialogueResponseKind, GuildDecision,
    GuildOperation, Inventory, ItemSlot, S2cMsg, VendingCommand,
};

const PASSWORD: &str = "parity-e2e-password";
const HANGZHOU: &str = "杭州城";
const START: (u16, u16) = (8142, 7777);
/// `talk\杭州城\智者.txt` after the free-creation rewrite
/// (`task_ir/free_guild_creation.rs` SAGE_FREE_TEXT).
const SAGE_FREE_TEXT: &str = "成立帮派目前非常简单，只要起一个响亮的帮派名称即可。";
const SAGE: &str = "entity/npc-spawn/华东/杭州城/334";
const SAGE_POSITION: (u16, u16) = (15535, 5461);
const PET_MERCHANT: &str = "entity/npc-spawn/华东/杭州城/323";
const PET_MERCHANT_POSITION: (u16, u16) = (11372, 10614);
const BLACKSMITH: &str = "entity/npc-spawn/华东/杭州城/001";
const BLACKSMITH_POSITION: (u16, u16) = (6587, 8428);
const DUANSHUILIU: &str = "entity/npc-spawn/华东/杭州城/309";
const DUANSHUILIU_POSITION: (u16, u16) = (9642, 7838);
const HUANGLEIZI: &str = "entity/npc-spawn/华中/江陵府/203";
const HUANGLEIZI_POSITION: (u16, u16) = (9540, 14033);
/// A word from the deleted `data/social/abuse.txt` (line 403 before
/// aaeb6983f); the original server refused any line containing it.
const FORMER_ABUSE_LINE: &str = "操练兵马收徒弟";
const FORMER_ABUSE_AD: &str = "操练兵马";

// ── Declarative worlds ──────────────────────────────────────────────────────

fn character(
    id: &str,
    name: &str,
    level: u8,
    gold: u64,
    at: (&str, u16, u16),
) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "name": name,
        "archetype": "fresh-character",
        "profession": "buddhist",
        "gender": "male",
        "level": level,
        "currencies": { "gold": gold },
        "location": { "map": at.0, "x": at.1, "y": at.2 }
    })
}

/// Next to `position`, inside the source 200x100 talk rectangle.
fn beside(position: (u16, u16)) -> (&'static str, u16, u16) {
    (HANGZHOU, position.0, position.1 + 40)
}

/// Inside the talk rectangle at an explicit walkable offset, for NPCs whose
/// tile just below is blocked.
fn near(position: (u16, u16), dx: i16, dy: i16) -> (&'static str, u16, u16) {
    (
        HANGZHOU,
        position.0.saturating_add_signed(dx),
        position.1.saturating_add_signed(dy),
    )
}

fn hangzhou_start() -> (&'static str, u16, u16) {
    (HANGZHOU, START.0, START.1)
}

/// One account per character; the account id is the character id plus
/// `-account`.
fn world(id: &str, characters: Vec<serde_json::Value>, guilds: serde_json::Value) -> String {
    let accounts: Vec<_> = characters
        .into_iter()
        .map(|character| {
            serde_json::json!({
                "id": account_of(character["id"].as_str().unwrap()),
                "password": { "kind": "test-default" },
                "characters": [character]
            })
        })
        .collect();
    serde_json::json!({
        "format": "xlqy-test-world",
        "id": id,
        "random_seed": 20261117,
        "clock": { "kind": "controlled", "unix_ms": 1_795_000_000_000_u64 },
        "accounts": accounts,
        "guilds": guilds
    })
    .to_string()
}

fn account_of(handle: &str) -> String {
    format!("{handle}-account")
}

async fn spawn(world: &str) -> Result<ProductionServer> {
    ProductionServer::spawn_with_world(world, TestWorldCredentials::new(PASSWORD)).await
}

// ── Durable fixture access (Arrange-only mutation, evidence-only reads) ────

fn redis_key(server: &ProductionServer, handle: &str, name: &str) -> (String, String) {
    let (redis_url, prefix) = server
        .storage_url
        .split_once('#')
        .expect("isolated storage URL has a namespace");
    (
        redis_url.to_string(),
        format!("{prefix}:char:{}:{name}", account_of(handle)),
    )
}

fn player_record(server: &ProductionServer, handle: &str, name: &str) -> Result<serde_json::Value> {
    let (redis_url, key) = redis_key(server, handle, name);
    let mut connection = redis::Client::open(redis_url)?.get_connection()?;
    let data: String = connection
        .hget(&key, "data")
        .with_context(|| format!("load durable player {key}"))?;
    Ok(serde_json::from_str(&data)?)
}

/// Arrange-only: edit one offline durable player before its first login,
/// exactly as `ProductionServer::set_player_gold` does for gold.
fn patch_player(
    server: &ProductionServer,
    handle: &str,
    name: &str,
    patch: impl FnOnce(&mut serde_json::Value) -> Result<()>,
) -> Result<()> {
    let mut envelope = player_record(server, handle, name)?;
    patch(
        envelope
            .get_mut("player")
            .ok_or_else(|| anyhow!("durable record has no player"))?,
    )?;
    let (redis_url, key) = redis_key(server, handle, name);
    let mut connection = redis::Client::open(redis_url)?.get_connection()?;
    let _: usize = connection.hset(key, "data", envelope.to_string())?;
    Ok(())
}

/// Wait for the nonblocking snapshot to mirror one durable player value.
async fn wait_for_player_value(
    server: &ProductionServer,
    handle: &str,
    name: &str,
    pointer: &str,
    expected: serde_json::Value,
) -> Result<()> {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let observed = player_record(server, handle, name)?
            .pointer(&format!("/player{pointer}"))
            .cloned();
        if observed.as_ref() == Some(&expected) {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(anyhow!(
                "durable {name}{pointer} did not become {expected}; last value {observed:?}"
            ));
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// Wait for the mirrored guild registry to hold one member's rank and title.
async fn wait_for_guild_member(
    server: &ProductionServer,
    guild: &str,
    member: &str,
    rank: &str,
    title: &str,
) -> Result<()> {
    let (redis_url, prefix) = server
        .storage_url
        .split_once('#')
        .expect("isolated storage URL has a namespace");
    let mut connection = redis::Client::open(redis_url)?.get_connection()?;
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let data: Option<String> = connection.hget(format!("{prefix}:guild_registry"), "data")?;
        let observed = data
            .as_deref()
            .map(serde_json::from_str::<serde_json::Value>)
            .transpose()?
            .and_then(|envelope| {
                envelope
                    .pointer(&format!("/registry/guilds/{guild}/members/{member}"))
                    .cloned()
            });
        if observed
            .as_ref()
            .is_some_and(|entry| entry["rank"] == rank && entry["title"] == title)
        {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(anyhow!(
                "durable guild member {member} did not become {rank}/{title}: {observed:?}"
            ));
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

// ── Wire helpers ────────────────────────────────────────────────────────────

async fn expect_inventory(client: &mut ProductionClient) -> Result<(Inventory, u64)> {
    match client
        .receive_until(|message| matches!(message, S2cMsg::Inventory { .. }))
        .await?
    {
        S2cMsg::Inventory { inv, gold, .. } => Ok((inv, gold)),
        _ => unreachable!(),
    }
}

async fn expect_system_text(client: &mut ProductionClient, expected: &str) -> Result<()> {
    client
        .receive_until(|message| {
            matches!(message, S2cMsg::Chat { channel, text, .. }
                if *channel == SYSTEM && text == expected)
        })
        .await
        .with_context(|| format!("system text {expected:?} was not delivered"))?;
    Ok(())
}

async fn expect_chat(
    client: &mut ProductionClient,
    expected_channel: u8,
    speaker: &str,
    expected: &str,
) -> Result<()> {
    client
        .receive_until(|message| {
            matches!(message, S2cMsg::Chat { channel, from, text, .. }
                if *channel == expected_channel && from == speaker && text == expected)
        })
        .await
        .with_context(|| format!("{speaker}'s line {expected:?} was not delivered"))?;
    Ok(())
}

/// Assert that no line from `speaker` arrives within a short window.
async fn expect_no_chat_from(client: &mut ProductionClient, speaker: &str) -> Result<()> {
    let delivered = client
        .receive_until_with_timeout(
            Duration::from_millis(800),
            |message| matches!(message, S2cMsg::Chat { from, .. } if from == speaker),
        )
        .await;
    anyhow::ensure!(delivered.is_err(), "unexpected line: {delivered:?}");
    Ok(())
}

fn chat(channel: u8, text: &str) -> C2sMsg {
    C2sMsg::Chat {
        channel,
        text: text.into(),
        to: String::new(),
    }
}

/// Send one guild command and return `(ok, reason, revision)` of its result.
async fn guild_command(
    client: &mut ProductionClient,
    request_id: u64,
    operation: GuildOperation,
    command: C2sMsg,
) -> Result<(bool, String, u64)> {
    client.send(command).await?;
    match client
        .receive_until(|message| {
            matches!(message, S2cMsg::GuildCommandResult { client_request_id, operation: observed, .. }
                if *client_request_id == request_id && *observed == operation)
        })
        .await
        .with_context(|| format!("guild request {request_id} {operation:?} had no result"))?
    {
        S2cMsg::GuildCommandResult {
            ok,
            reason,
            guild_revision,
            ..
        } => Ok((ok, reason, guild_revision)),
        _ => unreachable!(),
    }
}

async fn guild_rejection(
    client: &mut ProductionClient,
    request_id: u64,
    operation: GuildOperation,
    command: C2sMsg,
) -> Result<String> {
    let (ok, reason, _) = guild_command(client, request_id, operation, command).await?;
    anyhow::ensure!(!ok, "guild request {request_id} {operation:?} was accepted");
    Ok(reason)
}

async fn guild_accepted(
    client: &mut ProductionClient,
    request_id: u64,
    operation: GuildOperation,
    command: C2sMsg,
) -> Result<u64> {
    let (ok, reason, revision) = guild_command(client, request_id, operation, command).await?;
    anyhow::ensure!(
        ok,
        "guild request {request_id} {operation:?} failed: {reason}"
    );
    Ok(revision)
}

/// Inspect the caller's own guild and return its typed projection.
async fn inspect_own_guild(client: &mut ProductionClient, request_id: u64) -> Result<S2cMsg> {
    client
        .send(C2sMsg::GuildInspect {
            client_request_id: request_id,
            target: String::new(),
        })
        .await?;
    let (_, observed) = receive_collecting(client, Duration::from_secs(5), |message| {
        matches!(message, S2cMsg::GuildCommandResult { client_request_id, .. }
            if *client_request_id == request_id)
    })
    .await?;
    // GuildInfo follows (or precedes) the paired result on the same socket.
    if let Some(info) = observed
        .into_iter()
        .rev()
        .find(|message| matches!(message, S2cMsg::GuildInfo { .. }))
    {
        return Ok(info);
    }
    client
        .receive_until(|message| matches!(message, S2cMsg::GuildInfo { .. }))
        .await
}

fn guild_member<'a>(
    info: &'a S2cMsg,
    name: &str,
) -> Option<&'a xlqy3_shared::models::GuildMemberView> {
    match info {
        S2cMsg::GuildInfo { members, .. } => members.iter().find(|member| member.name == name),
        _ => None,
    }
}

/// `receive_until`, but also return every message observed on the way
/// (including the matching one, last).
async fn receive_collecting(
    client: &mut ProductionClient,
    timeout: Duration,
    mut predicate: impl FnMut(&S2cMsg) -> bool,
) -> Result<(S2cMsg, Vec<S2cMsg>)> {
    let mut observed = Vec::new();
    let matched = client
        .receive_until_with_timeout(timeout, |message| {
            observed.push(message.clone());
            predicate(message)
        })
        .await?;
    Ok((matched, observed))
}

/// Every message that arrives within `window`.
async fn drain(client: &mut ProductionClient, window: Duration) -> Vec<S2cMsg> {
    let mut observed = Vec::new();
    let _ = client
        .receive_until_with_timeout(window, |message| {
            observed.push(message.clone());
            false
        })
        .await;
    observed
}

/// Everything one NPC conversation showed and published.
#[derive(Default)]
struct DialogueRun {
    texts: Vec<String>,
    observed: Vec<S2cMsg>,
}

impl DialogueRun {
    fn system_texts(&self) -> Vec<&str> {
        self.observed
            .iter()
            .filter_map(|message| match message {
                S2cMsg::Chat { channel, text, .. } if *channel == SYSTEM => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    fn last_inventory(&self) -> Option<(&Inventory, u64)> {
        self.observed
            .iter()
            .rev()
            .find_map(|message| match message {
                S2cMsg::Inventory { inv, gold, .. } => Some((inv, *gold)),
                _ => None,
            })
    }
}

/// Talk to one NPC and walk the source dialogue over the real socket:
/// lines are continued, screen fades completed, each choice prompt answered
/// with the next label in `answers`, and input prompts given `input`. The
/// conversation is over when the server sends nothing more for a second
/// (five after a screen fade).
async fn talk(
    client: &mut ProductionClient,
    npc_id: &str,
    answers: &[&str],
    input: &str,
) -> Result<DialogueRun> {
    client
        .send(C2sMsg::TalkToNpc {
            npc_id: npc_id.into(),
        })
        .await?;
    let mut run = DialogueRun::default();
    let mut answer = 0usize;
    // A completed fade resumes only after its real-time minimum deadline
    // (`acknowledge_screen_fade_inner`), so allow it longer than a line.
    let mut silence = Duration::from_secs(1);
    for _ in 0..200 {
        let mut observed = Vec::new();
        let step = client
            .receive_until_with_timeout(silence, |message| {
                observed.push(message.clone());
                matches!(
                    message,
                    S2cMsg::DialogueNode {
                        requires_response: true,
                        ..
                    } | S2cMsg::ScreenFade {
                        requires_completion: true,
                        ..
                    }
                )
            })
            .await;
        for message in &observed {
            if std::env::var_os("XLQY_E2E_DIALOGUE_TRACE").is_some() {
                eprintln!("[{npc_id}] {message:?}");
            }
            if let S2cMsg::DialogueNode { text, .. } = message {
                run.texts.push(text.clone());
            }
        }
        run.observed.extend(observed);
        // Silence for a second means the conversation is over; whatever it
        // published on the way out is kept in `run.observed`.
        let Ok(step) = step else {
            return Ok(run);
        };
        silence = if matches!(step, S2cMsg::ScreenFade { .. }) {
            Duration::from_secs(5)
        } else {
            Duration::from_secs(1)
        };
        let response = match step {
            S2cMsg::ScreenFade {
                interaction_id,
                fade_id,
                ..
            } => C2sMsg::ScreenFadeComplete {
                interaction_id,
                fade_id,
            },
            S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                kind,
                choices,
                text,
                ..
            } => {
                let (kind, choice_id, input_value) = match kind {
                    DialogueNodeKind::Input => {
                        (DialogueResponseKind::SubmitInput, String::new(), input)
                    }
                    _ if !choices.is_empty() => {
                        let wanted = answers.get(answer).with_context(|| {
                            format!("no scripted answer for {text:?} offering {choices:?}")
                        })?;
                        answer += 1;
                        let choice = choices
                            .iter()
                            .find(|choice| choice.label.contains(wanted))
                            .with_context(|| format!("{text:?} does not offer {wanted:?}"))?;
                        (DialogueResponseKind::Choose, choice.id.clone(), "")
                    }
                    _ => (DialogueResponseKind::Continue, String::new(), ""),
                };
                C2sMsg::DialogueResponse {
                    interaction_id,
                    node_id,
                    kind,
                    choice_id,
                    input_value: input_value.into(),
                }
            }
            _ => unreachable!(),
        };
        client.send(response).await?;
    }
    Err(anyhow!("conversation with {npc_id} did not end"))
}

fn bag_count(inventory: &Inventory, name: &str) -> u32 {
    inventory
        .bag
        .iter()
        .flatten()
        .filter(|item| item.name == name)
        .map(|item| u32::from(item.quantity))
        .sum()
}

fn bag_item<'a>(inventory: &'a Inventory, name: &str) -> Option<&'a ItemSlot> {
    inventory
        .bag
        .iter()
        .flatten()
        .find(|item| item.name == name)
}

fn bag_slot(inventory: &Inventory, name: &str) -> Result<u8> {
    let slot = inventory
        .bag
        .iter()
        .position(|item| item.as_ref().is_some_and(|item| item.name == name))
        .with_context(|| format!("{name} is not in the bag"))?;
    Ok(u8::try_from(slot)?)
}

// ── 1. Guilds ───────────────────────────────────────────────────────────────

fn guild_fixture_world(id: &str) -> String {
    let source: serde_json::Value = serde_json::from_str(include_str!(
        "../../test-world/tests/fixtures/guild-four-authorities.world.json"
    ))
    .expect("guild fixture");
    let mut characters: Vec<_> = source["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|account| account["characters"][0].clone())
        .collect();
    // A fifth player on another map proves the same-map invitation rule.
    characters.push(character(
        "remote",
        "远方侠客",
        30,
        1_000,
        ("仙霞岭", 22112, 4240),
    ));
    world(id, characters, source["guilds"].clone())
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn guild_direct_create_is_free_for_a_level_one_player_and_announced() -> Result<()> {
    // Arrange: a level-1 founder with no gold, fame or 奉天令牌.
    let server = spawn(&world(
        "parity/guild-direct-create",
        vec![
            character("founder", "新人甲", 1, 0, hangzhou_start()),
            character("observer", "旁观乙", 30, 0, hangzhou_start()),
        ],
        serde_json::json!([]),
    ))
    .await?;
    let mut founder = server.login("founder").await?;
    let mut observer = server.login("observer").await?;

    // Act
    let (ok, reason, _) = guild_command(
        &mut founder,
        1,
        GuildOperation::Create,
        C2sMsg::GuildCreate {
            client_request_id: 1,
            expected_revision: 0,
            name: "青云会".into(),
        },
    )
    .await?;

    // Assert
    anyhow::ensure!(ok, "free creation refused: {reason}");
    expect_system_text(&mut observer, "恭喜帮派『青云会』成立了，帮主：新人甲").await?;
    let info = inspect_own_guild(&mut founder, 2).await?;
    anyhow::ensure!(
        guild_member(&info, "新人甲").is_some_and(|member| member.rank == "帮主"),
        "founder is not 帮主: {info:?}"
    );
    wait_for_player_value(&server, "founder", "新人甲", "/guild_name", "青云会".into()).await?;
    let record = player_record(&server, "founder", "新人甲")?;
    assert_eq!(record["player"]["gold"], 0);
    assert_eq!(record["player"]["fame"], 0);
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn guild_create_rejects_an_existing_name_with_the_original_message() -> Result<()> {
    // Arrange
    let server = spawn(&guild_fixture_world("parity/guild-duplicate-name")).await?;
    let mut outsider = server.login("outsider").await?;

    // Act
    let reason = guild_rejection(
        &mut outsider,
        1,
        GuildOperation::Create,
        C2sMsg::GuildCreate {
            client_request_id: 1,
            expected_revision: 0,
            name: "测试帮派".into(),
        },
    )
    .await?;

    // Assert
    assert_eq!(reason, "帮派名称已经存在");
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn guild_create_rejects_a_founder_already_in_a_guild() -> Result<()> {
    // Arrange
    let server = spawn(&guild_fixture_world("parity/guild-already-member")).await?;
    let mut member = server.login("member").await?;

    // Act
    let reason = guild_rejection(
        &mut member,
        1,
        GuildOperation::Create,
        C2sMsg::GuildCreate {
            client_request_id: 1,
            expected_revision: 0,
            name: "另起炉灶".into(),
        },
    )
    .await?;

    // Assert
    assert_eq!(reason, "你已经在帮派里了");
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn guild_sage_dialogue_founds_a_guild_for_free() -> Result<()> {
    // Arrange: level 1, 0 gold, 0 fame, no 奉天令牌, standing at 智者.
    let server = spawn(&world(
        "parity/guild-sage",
        vec![
            character("founder", "智者门生", 1, 0, beside(SAGE_POSITION)),
            character("observer", "旁观乙", 30, 0, hangzhou_start()),
        ],
        serde_json::json!([]),
    ))
    .await?;
    let mut founder = server.login("founder").await?;
    let mut observer = server.login("observer").await?;

    // Act
    let run = talk(&mut founder, SAGE, &["我想建立帮派", "接受"], "问道阁").await?;

    // Assert
    anyhow::ensure!(
        run.texts.iter().any(|text| text == SAGE_FREE_TEXT),
        "智者 did not show the free-creation text: {:?}",
        run.texts
    );
    expect_system_text(&mut observer, "恭喜帮派『问道阁』成立了，帮主：智者门生").await?;
    wait_for_player_value(
        &server,
        "founder",
        "智者门生",
        "/guild_name",
        "问道阁".into(),
    )
    .await?;
    let info = inspect_own_guild(&mut founder, 1).await?;
    anyhow::ensure!(
        guild_member(&info, "智者门生").is_some_and(|member| member.rank == "帮主"),
        "NPC founder is not 帮主: {info:?}"
    );
    let record = player_record(&server, "founder", "智者门生")?;
    assert_eq!(record["player"]["gold"], 0);
    assert_eq!(record["player"]["level"], 1);
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn guild_invitation_follows_the_original_map_and_rank_rules() -> Result<()> {
    // Arrange
    let server = spawn(&guild_fixture_world("parity/guild-invite")).await?;
    let mut master = server.login("master").await?;
    let mut member = server.login("member").await?;
    let mut outsider = server.login("outsider").await?;
    let _remote = server.login("remote").await?;
    let invite = |id, target: &str| C2sMsg::GuildInvite {
        client_request_id: id,
        expected_revision: 0,
        target: target.into(),
    };

    // Act
    let cross_map = guild_rejection(
        &mut master,
        1,
        GuildOperation::Invite,
        invite(1, "远方侠客"),
    )
    .await?;
    let by_member = guild_rejection(
        &mut member,
        2,
        GuildOperation::Invite,
        invite(2, "测试外人"),
    )
    .await?;
    guild_accepted(
        &mut master,
        3,
        GuildOperation::Invite,
        invite(3, "测试外人"),
    )
    .await?;
    outsider
        .receive_until(|message| matches!(message, S2cMsg::GuildInvitation { request_id: 3, .. }))
        .await?;
    guild_accepted(
        &mut outsider,
        4,
        GuildOperation::DecideInvitation,
        C2sMsg::GuildInvitationDecision {
            client_request_id: 4,
            expected_revision: 0,
            guild_name: "测试帮派".into(),
            decision: GuildDecision::Accept,
        },
    )
    .await?;

    // Assert
    assert_eq!(cross_map, "对方不在当前地图");
    assert_eq!(by_member, "你没有收人的权限");
    let info = inspect_own_guild(&mut outsider, 5).await?;
    anyhow::ensure!(
        guild_member(&info, "测试外人").is_some_and(|member| member.rank == "帮众"),
        "invited player did not join as 帮众: {info:?}"
    );
    // AgreeJoinGroup charges the treasury 100 (fixture treasury 1000).
    anyhow::ensure!(
        matches!(info, S2cMsg::GuildInfo { money: 900, .. }),
        "joining did not cost the treasury 100: {info:?}"
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn guild_ranks_titles_and_kicks_follow_the_original_rules_and_survive_restart() -> Result<()>
{
    // Arrange
    let server = spawn(&guild_fixture_world("parity/guild-ranks")).await?;
    let mut master = server.login("master").await?;
    let mut officer = server.login("officer").await?;
    let mut member = server.login("member").await?;
    let rank = |id, target: &str, rank: &str| C2sMsg::GuildAssignRank {
        client_request_id: id,
        expected_revision: 0,
        target: target.into(),
        rank: rank.into(),
    };
    let title = |id, target: &str, title: &str| C2sMsg::GuildAssignTitle {
        client_request_id: id,
        expected_revision: 0,
        target: target.into(),
        title: title.into(),
    };
    let kick = |id, target: &str, reason: &str| C2sMsg::GuildKick {
        client_request_id: id,
        expected_revision: 0,
        target: target.into(),
        reason: reason.into(),
    };

    // Act: rank (帮主 only, 4-8 bytes), title (帮主-ranked), kick (帮主-ranked,
    // reason first, never a 帮主).
    let short_rank = guild_rejection(
        &mut master,
        1,
        GuildOperation::AssignRank,
        rank(1, "测试帮众", "长"),
    )
    .await?;
    let deputy_rank = guild_rejection(
        &mut officer,
        2,
        GuildOperation::AssignRank,
        rank(2, "测试帮众", "长老"),
    )
    .await?;
    guild_accepted(
        &mut master,
        3,
        GuildOperation::AssignRank,
        rank(3, "测试帮众", "长老"),
    )
    .await?;
    let elder_title = guild_rejection(
        &mut member,
        4,
        GuildOperation::AssignTitle,
        title(4, "测试副手", "军师"),
    )
    .await?;
    guild_accepted(
        &mut officer,
        5,
        GuildOperation::AssignTitle,
        title(5, "测试帮众", "护法"),
    )
    .await?;
    let short_reason = guild_rejection(
        &mut officer,
        6,
        GuildOperation::Kick,
        kick(6, "测试帮众", "太短"),
    )
    .await?;
    let kick_master = guild_rejection(
        &mut officer,
        7,
        GuildOperation::Kick,
        kick(7, "测试掌门", "以下犯上理由"),
    )
    .await?;
    let elder_kick = guild_rejection(
        &mut member,
        8,
        GuildOperation::Kick,
        kick(8, "测试副手", "以下犯上理由"),
    )
    .await?;
    // The guild registry is mirrored by a nonblocking worker and restart()
    // kills the process, so wait for the durable copy first.
    wait_for_guild_member(&server, "测试帮派", "测试帮众", "长老", "护法").await?;
    drop((master, officer, member));
    let server = server.restart().await?;
    let mut recovered = server.login("member").await?;
    let info = inspect_own_guild(&mut recovered, 9).await?;

    // Assert
    assert_eq!(short_rank, "职位名称太短");
    assert_eq!(deputy_rank, "没有任命职位的权限");
    assert_eq!(elder_title, "你没有修改称号的权限");
    assert_eq!(short_reason, "理由太短");
    assert_eq!(kick_master, "不能开除帮主");
    assert_eq!(elder_kick, "你没有开除帮众的权限");
    let elder = guild_member(&info, "测试帮众").context("member lost after restart")?;
    assert_eq!(
        (elder.rank.as_str(), elder.title.as_str()),
        ("长老", "护法")
    );
    anyhow::ensure!(
        guild_member(&info, "测试副手").is_some_and(|member| member.rank == "副帮主"),
        "deputy changed: {info:?}"
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn guild_leave_transfer_and_dissolve_follow_the_original_rules() -> Result<()> {
    // Arrange
    let server = spawn(&guild_fixture_world("parity/guild-leave-transfer")).await?;
    let mut master = server.login("master").await?;
    let mut officer = server.login("officer").await?;
    let mut member = server.login("member").await?;
    let leave = |id, reason: &str| C2sMsg::GuildLeave {
        client_request_id: id,
        expected_revision: 0,
        reason: reason.into(),
    };
    let transfer = |id, target: &str| C2sMsg::GuildTransferMaster {
        client_request_id: id,
        expected_revision: 0,
        target: target.into(),
        reason: String::new(),
    };
    let dissolve = |id| C2sMsg::GuildDissolve {
        client_request_id: id,
        expected_revision: 0,
        reason: String::new(),
    };

    // Act
    let short_leave =
        guild_rejection(&mut member, 1, GuildOperation::Leave, leave(1, "走")).await?;
    let master_leave = guild_rejection(
        &mut master,
        2,
        GuildOperation::Leave,
        leave(2, "帮主想走了"),
    )
    .await?;
    guild_accepted(
        &mut member,
        3,
        GuildOperation::Leave,
        leave(3, "另谋高就了"),
    )
    .await?;
    let deputy_transfer = guild_rejection(
        &mut officer,
        4,
        GuildOperation::TransferMaster,
        transfer(4, "测试掌门"),
    )
    .await?;
    let self_transfer = guild_rejection(
        &mut master,
        5,
        GuildOperation::TransferMaster,
        transfer(5, "测试掌门"),
    )
    .await?;
    guild_accepted(
        &mut master,
        6,
        GuildOperation::TransferMaster,
        transfer(6, "测试副手"),
    )
    .await?;
    let former_master_dissolve =
        guild_rejection(&mut master, 7, GuildOperation::Dissolve, dissolve(7)).await?;
    guild_accepted(&mut officer, 8, GuildOperation::Dissolve, dissolve(8)).await?;

    // Assert
    assert_eq!(short_leave, "理由太短");
    assert_eq!(master_leave, "帮主不能离开帮派");
    assert_eq!(deputy_transfer, "只有帮主才能传位");
    assert_eq!(self_transfer, "不能传位给自己");
    assert_eq!(former_master_dissolve, "只有帮主才能解散帮派");
    // LeaveGroup charges the leaver 100 (fixture gold 1000).
    wait_for_player_value(&server, "member", "测试帮众", "/gold", 900.into()).await?;
    wait_for_player_value(&server, "member", "测试帮众", "/guild_name", "".into()).await?;
    server.wait_for_guild_absent("测试帮派").await?;
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn guild_notices_are_master_only_with_original_length_messages_and_donations_count(
) -> Result<()> {
    // Arrange
    let server = spawn(&guild_fixture_world("parity/guild-notices")).await?;
    let mut master = server.login("master").await?;
    let mut officer = server.login("officer").await?;
    let mut member = server.login("member").await?;
    let notice = |id, text: &str| C2sMsg::GuildPublishNotice {
        client_request_id: id,
        expected_revision: 0,
        text: text.into(),
    };
    let long_notice = "本帮今晚戌时于杭州城北门集合一同前往仙霞岭讨伐妖魔";

    // Act
    let deputy = guild_rejection(
        &mut officer,
        1,
        GuildOperation::PublishNotice,
        notice(1, "副帮主的公告"),
    )
    .await?;
    let short = guild_rejection(
        &mut master,
        2,
        GuildOperation::PublishNotice,
        notice(2, "短公告"),
    )
    .await?;
    let long = guild_rejection(
        &mut master,
        3,
        GuildOperation::PublishNotice,
        notice(3, long_notice),
    )
    .await?;
    guild_accepted(
        &mut master,
        4,
        GuildOperation::PublishNotice,
        notice(4, "今晚集合讨伐妖魔"),
    )
    .await?;
    guild_accepted(
        &mut member,
        5,
        GuildOperation::Donate,
        C2sMsg::GuildDonate {
            client_request_id: 5,
            expected_revision: 0,
            gold: 300,
        },
    )
    .await?;
    let info = inspect_own_guild(&mut master, 6).await?;

    // Assert
    assert_eq!(deputy, "只有帮主才能发公告");
    assert_eq!(short, "帮派公告内容太短");
    assert_eq!(long, "帮派公告内容太长");
    let S2cMsg::GuildInfo { notices, money, .. } = &info else {
        unreachable!()
    };
    anyhow::ensure!(
        notices
            .iter()
            .any(|notice| notice.text == "今晚集合讨伐妖魔"),
        "published notice missing: {notices:?}"
    );
    assert_eq!(*money, 1_300);
    wait_for_player_value(&server, "member", "测试帮众", "/gold", 700.into()).await?;
    server.shutdown().await
}

// ── 2. Chat and stall advertisements ────────────────────────────────────────

async fn spawn_chat(
    id: &str,
    speaker: serde_json::Value,
) -> Result<(ProductionServer, ProductionClient, ProductionClient)> {
    let server = spawn(&world(
        id,
        vec![
            speaker,
            character("listener", "听众乙", 30, 0, hangzhou_start()),
        ],
        serde_json::json!([]),
    ))
    .await?;
    let speaker = server.login("speaker").await?;
    let listener = server.login("listener").await?;
    Ok((server, speaker, listener))
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn world_chat_charges_100_gold_and_reaches_other_players() -> Result<()> {
    // Arrange
    let (server, mut speaker, mut listener) = spawn_chat(
        "parity/world-chat-fee",
        character("speaker", "喊话甲", 20, 1_000, hangzhou_start()),
    )
    .await?;

    // Act
    speaker.send(chat(WORLD, "收购宝石")).await?;

    // Assert
    speaker
        .receive_until(|message| matches!(message, S2cMsg::GoldUpdate { gold: 900, .. }))
        .await
        .context("world line did not charge 100 gold")?;
    expect_chat(&mut listener, WORLD, "喊话甲", "收购宝石").await?;
    wait_for_player_value(&server, "speaker", "喊话甲", "/gold", 900.into()).await?;
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn world_chat_is_free_with_a_carried_chat_token() -> Result<()> {
    // Arrange: no gold at all, one 公聊令牌 in the bag.
    let mut speaker = character("speaker", "喊话甲", 20, 0, hangzhou_start());
    speaker["bag"] = serde_json::json!([{ "slot": 0, "item": "公聊令牌", "quantity": 1 }]);
    let (server, mut speaker, mut listener) =
        spawn_chat("parity/world-chat-token", speaker).await?;

    // Act
    speaker.send(chat(WORLD, "令牌喊话")).await?;

    // Assert
    expect_chat(&mut listener, WORLD, "喊话甲", "令牌喊话").await?;
    let record = player_record(&server, "speaker", "喊话甲")?;
    assert_eq!(record["player"]["gold"], 0);
    let token_kept = record["player"]["inventory"]["bag"]
        .as_array()
        .context("bag")?
        .iter()
        .any(|item| item["name"] == "公聊令牌" && item["quantity"] == 1);
    assert!(token_kept, "公聊令牌 must never be consumed");
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn repeated_world_line_within_a_minute_is_refused_without_a_second_charge() -> Result<()> {
    // Arrange
    let (server, mut speaker, mut listener) = spawn_chat(
        "parity/world-chat-repeat",
        character("speaker", "喊话甲", 20, 1_000, hangzhou_start()),
    )
    .await?;
    speaker.send(chat(WORLD, "收购宝石")).await?;
    expect_chat(&mut listener, WORLD, "喊话甲", "收购宝石").await?;

    // Act
    speaker.send(chat(WORLD, "收购宝石")).await?;

    // Assert
    expect_system_text(&mut speaker, "世界频道禁止在1分钟内重复发言").await?;
    expect_no_chat_from(&mut listener, "喊话甲").await?;
    wait_for_player_value(&server, "speaker", "喊话甲", "/gold", 900.into()).await?;
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn map_chat_below_level_ten_is_refused() -> Result<()> {
    // Arrange
    let (server, mut speaker, mut listener) = spawn_chat(
        "parity/map-chat-level",
        character("speaker", "喊话甲", 9, 1_000, hangzhou_start()),
    )
    .await?;

    // Act
    speaker.send(chat(MAP, "新人报到")).await?;

    // Assert
    expect_system_text(&mut speaker, "10级以下不能使用区域频道").await?;
    expect_no_chat_from(&mut listener, "喊话甲").await?;
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn world_chat_below_level_twenty_is_refused_without_a_charge() -> Result<()> {
    // Arrange
    let (server, mut speaker, mut listener) = spawn_chat(
        "parity/world-chat-level",
        character("speaker", "喊话甲", 19, 1_000, hangzhou_start()),
    )
    .await?;

    // Act
    speaker.send(chat(WORLD, "新人报到")).await?;

    // Assert
    expect_system_text(&mut speaker, "20级以下不能使用公聊频道").await?;
    expect_no_chat_from(&mut listener, "喊话甲").await?;
    let record = player_record(&server, "speaker", "喊话甲")?;
    assert_eq!(record["player"]["gold"], 1_000);
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn map_chat_with_a_former_abuse_word_is_delivered_unchanged() -> Result<()> {
    // Arrange
    let (server, mut speaker, mut listener) = spawn_chat(
        "parity/chat-no-filter",
        character("speaker", "喊话甲", 30, 1_000, hangzhou_start()),
    )
    .await?;

    // Act
    speaker.send(chat(MAP, FORMER_ABUSE_LINE)).await?;

    // Assert
    expect_chat(&mut listener, MAP, "喊话甲", FORMER_ABUSE_LINE).await?;
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn stall_advertisement_with_a_former_abuse_word_is_accepted() -> Result<()> {
    // Arrange
    let server = spawn(&world(
        "parity/stall-ad-no-filter",
        vec![character("seller", "摊主甲", 30, 1_000, hangzhou_start())],
        serde_json::json!([]),
    ))
    .await?;
    let mut seller = server.login("seller").await?;

    // Act
    seller
        .send(C2sMsg::VendingCommand {
            command: VendingCommand::SetAdvertisement,
            target_id: String::new(),
            slot: 0,
            unit_price: 0,
            advertisement: FORMER_ABUSE_AD.into(),
        })
        .await?;

    // Assert
    match seller
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::VendingResult {
                    command: VendingCommand::SetAdvertisement,
                    ..
                }
            )
        })
        .await?
    {
        S2cMsg::VendingResult { ok, reason, .. } => {
            anyhow::ensure!(ok, "advertisement refused: {reason}")
        }
        _ => unreachable!(),
    }
    wait_for_player_value(
        &server,
        "seller",
        "摊主甲",
        "/sale_ad",
        FORMER_ABUSE_AD.into(),
    )
    .await?;
    server.shutdown().await
}

// ── 3. Retired auction slots ────────────────────────────────────────────────

fn retired_auction_frame() -> Vec<u8> {
    use xlqy3_shared::proto::wrapper::xlqy3::proto as gen;
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let inner =
        gen::C2sRetiredAuctionList::create(&mut builder, &gen::C2sRetiredAuctionListArgs {});
    let wrapper = gen::C2sWrapper::create(
        &mut builder,
        &gen::C2sWrapperArgs {
            msg_type: gen::AnyC2s::C2sRetiredAuctionList,
            msg: Some(inner.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    builder.finished_data().to_vec()
}

type RawSocket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Read the hand-driven socket's size-prefixed frames until `EnterMap`.
async fn wait_for_enter_map(socket: &mut RawSocket) -> Result<()> {
    let mut pending = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match socket.next().await {
                Some(Ok(Message::Binary(bytes))) => pending.extend_from_slice(&bytes),
                Some(Ok(Message::Text(_))) => return Err(anyhow!("server emitted a text frame")),
                Some(Ok(_)) => continue,
                other => return Err(anyhow!("socket ended before EnterMap: {other:?}")),
            }
            while pending.len() >= 4 {
                let size = u32::from_le_bytes(pending[..4].try_into()?) as usize + 4;
                if pending.len() < size {
                    break;
                }
                let frame: Vec<u8> = pending.drain(..size).collect();
                if !is_world_snapshot_frame(&frame)
                    && matches!(decode_s2c(&frame), Ok(S2cMsg::EnterMap { .. }))
                {
                    return Ok(());
                }
            }
        }
    })
    .await
    .context("timed out waiting for EnterMap")?
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn retired_auction_frame_closes_only_the_sending_connection() -> Result<()> {
    // Arrange: one hand-driven socket (to send a frame the typed encoder can
    // no longer produce) and one ordinary client on the same map.
    let server = spawn(&world(
        "parity/retired-auction",
        vec![
            character("bidder", "竞拍甲", 30, 1_000, hangzhou_start()),
            character("listener", "听众乙", 30, 1_000, hangzhou_start()),
        ],
        serde_json::json!([]),
    ))
    .await?;
    let mut listener = server.login("listener").await?;
    let (mut socket, _) =
        tokio_tungstenite::connect_async(format!("ws://{}/ws", server.ws_plain_addr)).await?;
    for command in [
        C2sMsg::Login {
            account: account_of("bidder"),
            password: PASSWORD.into(),
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: xlqy3_shared::models::ClientKind::Unspecified,
            locale: Default::default(),
        },
        C2sMsg::SelectChar {
            name: "竞拍甲".into(),
        },
    ] {
        socket
            .send(Message::Binary(encode_c2s(&command).into()))
            .await?;
    }
    wait_for_enter_map(&mut socket).await?;

    // Act
    socket
        .send(Message::Binary(retired_auction_frame().into()))
        .await?;

    // Assert: the sender's session ends (decode failure is fail-closed)...
    let closed = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match socket.next().await {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return,
                Some(Ok(Message::Text(_))) => panic!("server emitted a text frame"),
                Some(Ok(_)) => {}
            }
        }
    })
    .await;
    anyhow::ensure!(
        closed.is_ok(),
        "retired auction frame did not close the session"
    );
    // ...while everyone else keeps playing, and the account can log back in.
    listener.send(chat(MAP, "拍卖行没了")).await?;
    expect_chat(&mut listener, MAP, "听众乙", "拍卖行没了").await?;
    let mut bidder = server.login("bidder").await?;
    bidder.send(chat(MAP, "我又回来了")).await?;
    expect_chat(&mut listener, MAP, "竞拍甲", "我又回来了").await?;
    server.shutdown().await
}

// ── 4. Pets ─────────────────────────────────────────────────────────────────

/// Owner level 50 with three carried pets from the 杭州城 pet shop.
/// `patch` then gives them instance state, as a captured or raised pet has.
async fn spawn_pet_owner(
    id: &str,
    patch: impl FnOnce(&mut serde_json::Value) -> Result<()>,
) -> Result<(ProductionServer, ProductionClient, Inventory, u64)> {
    let mut owner = character("owner", "宠主甲", 50, 10_000, beside(PET_MERCHANT_POSITION));
    owner["bag"] = serde_json::json!([
        { "slot": 0, "item": "蜗牛", "quantity": 1 },
        { "slot": 1, "item": "鸡", "quantity": 1 },
        { "slot": 2, "item": "鸭", "quantity": 1 }
    ]);
    let server = spawn(&world(id, vec![owner], serde_json::json!([]))).await?;
    patch_player(&server, "owner", "宠主甲", patch)?;
    let mut client = server.login("owner").await?;
    let (inventory, gold) = expect_inventory(&mut client).await?;
    Ok((server, client, inventory, gold))
}

fn set_pet(
    player: &mut serde_json::Value,
    name: &str,
    level: u8,
    faith: i32,
    life: i32,
) -> Result<()> {
    let pet = player["inventory"]["bag"]
        .as_array_mut()
        .context("durable bag")?
        .iter_mut()
        .find(|item| item["name"] == name)
        .with_context(|| format!("{name} not in durable bag"))?;
    pet["pet_level"] = level.into();
    pet["pet_faith"] = faith.into();
    pet["pet_life"] = life.into();
    Ok(())
}

async fn equip_result(
    client: &mut ProductionClient,
    bag_slot: u8,
) -> Result<(ActionResultKind, String)> {
    client.send(C2sMsg::Equip { bag_slot }).await?;
    match client
        .receive_until(|message| {
            matches!(
                message,
                S2cMsg::ActionResult {
                    kind: ActionKind::Equip,
                    ..
                }
            )
        })
        .await?
    {
        S2cMsg::ActionResult { result, reason, .. } => Ok((result, reason)),
        _ => unreachable!(),
    }
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn pet_above_the_owner_level_cannot_be_equipped() -> Result<()> {
    // Arrange: level 60 pet with 150 faith (no discount) for a level-50 owner.
    let (server, mut owner, inventory, _) = spawn_pet_owner("parity/pet-equip-high", |player| {
        set_pet(player, "蜗牛", 60, 150, 10)
    })
    .await?;

    // Act
    let (result, reason) = equip_result(&mut owner, bag_slot(&inventory, "蜗牛")?).await?;

    // Assert
    assert_eq!(result, ActionResultKind::Rejected);
    assert_eq!(reason, "level-requirement");
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn pet_whose_faith_discount_brings_it_to_the_owner_level_can_be_equipped() -> Result<()> {
    // Arrange: level 60, faith 160 → item level 60 - (160 - 150) = 50.
    let (server, mut owner, inventory, _) = spawn_pet_owner("parity/pet-equip-faith", |player| {
        set_pet(player, "鸡", 60, 160, 10)
    })
    .await?;

    // Act
    let (result, reason) = equip_result(&mut owner, bag_slot(&inventory, "鸡")?).await?;

    // Assert
    assert_eq!((result, reason.as_str()), (ActionResultKind::Accepted, ""));
    let (equipped, _) = expect_inventory(&mut owner).await?;
    anyhow::ensure!(
        equipped.equip[9]
            .as_ref()
            .is_some_and(|pet| pet.name == "鸡" && pet.pet_level == 60),
        "pet slot after equip: {:?}",
        equipped.equip[9]
    );
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn pet_merchant_revive_restores_a_dead_bag_pet_for_the_original_cost() -> Result<()> {
    // Arrange: a dead level-30 shop pet (quality 0, class 0).
    let (server, mut owner, _, gold) = spawn_pet_owner("parity/pet-revive", |player| {
        set_pet(player, "鸭", 30, 100, 0)
    })
    .await?;

    // Act
    let run = talk(&mut owner, PET_MERCHANT, &["我要复活宠物"], "").await?;

    // Assert: RelivePet charges level * (1 + quality + class * 5) = 30.
    anyhow::ensure!(
        run.system_texts().contains(&"宠物已经复活"),
        "no revival message: {:?}",
        run.system_texts()
    );
    let (inventory, gold_after) = run.last_inventory().context("no inventory update")?;
    assert_eq!(gold - gold_after, 30);
    let pet = bag_item(inventory, "鸭").context("revived pet left the bag")?;
    anyhow::ensure!(pet.pet_life > 0, "pet still dead: {pet:?}");
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn pet_merchant_tame_raises_bag_pet_faith_for_the_original_cost() -> Result<()> {
    // Arrange: one carried pet at 60 faith; the other two are already at 100.
    let (server, mut owner, _, gold) = spawn_pet_owner("parity/pet-tame", |player| {
        set_pet(player, "蜗牛", 20, 100, 10)?;
        set_pet(player, "鸡", 20, 100, 10)?;
        set_pet(player, "鸭", 20, 60, 10)
    })
    .await?;

    // Act
    let run = talk(&mut owner, PET_MERCHANT, &["我要驯化宠物"], "").await?;

    // Assert: TamePet charges (faith - 50) * 100 above 50 faith.
    let (inventory, gold_after) = run.last_inventory().context("no inventory update")?;
    assert_eq!(gold - gold_after, 1_000);
    assert_eq!(bag_item(inventory, "鸭").map(|pet| pet.pet_faith), Some(61));
    assert_eq!(
        bag_item(inventory, "蜗牛").map(|pet| pet.pet_faith),
        Some(100)
    );
    server.shutdown().await
}

/// Owner with an equipped 1-life pet, set against one source monster by the
/// debug-only pet-combat fixture (the AFK combat matrix uses the same typed
/// command). Every hit after that runs through ordinary NPC AI and combat.
/// Returns the equipped pet after its death.
async fn equipped_pet_after_death(id: &str, carry_faith_scroll: bool) -> Result<ItemSlot> {
    let mut owner = character("owner", "宠主乙", 90, 10_000, hangzhou_start());
    owner["equipment"] = serde_json::json!([{
        "slot": "pet", "item": "鸡", "pet_name": "护主鸡",
        "pet_level": 10, "pet_faith": 80, "pet_full_life": true
    }]);
    owner["pools"] = serde_json::json!({ "pet_life": 1 });
    if carry_faith_scroll {
        owner["bag"] = serde_json::json!([{ "slot": 0, "item": "宠物忠诚卷轴", "quantity": 1 }]);
    }
    let server = spawn(&world(id, vec![owner], serde_json::json!([]))).await?;
    server.pause_clock().await?;
    let mut client = server.login("owner").await?;
    client
        .send(C2sMsg::DebugActorBars {
            template_id: "npc-template/npc-list/守护兽".into(),
            pet_combat: true,
            lethal_preview: false,
            engage_existing_actor: false,
            expected_actor_id: String::new(),
            expected_actor_x: 0,
            expected_actor_y: 0,
        })
        .await?;
    for _ in 0..300 {
        server.advance_clock(100).await?;
        if let Ok(S2cMsg::Inventory { inv, .. }) = client
            .receive_until_with_timeout(Duration::from_millis(20), |message| {
                matches!(message, S2cMsg::Inventory { inv, .. }
                    if inv.equip[9].as_ref().is_some_and(|pet| pet.pet_life == 0))
            })
            .await
        {
            server.shutdown().await?;
            return inv.equip[9].clone().context("pet slot emptied");
        }
    }
    server.shutdown().await?;
    Err(anyhow!("the equipped pet never died"))
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn pet_death_costs_one_faith() -> Result<()> {
    // Arrange / Act
    let pet = equipped_pet_after_death("parity/pet-death-faith", false).await?;

    // Assert: PetBeAttackByNpc AddPetFaith(-1).
    assert_eq!(pet.pet_faith, 79);
    Ok(())
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn pet_death_keeps_faith_while_a_loyalty_scroll_is_carried() -> Result<()> {
    // Arrange / Act
    let pet = equipped_pet_after_death("parity/pet-death-scroll", true).await?;

    // Assert: FindCarryItem("宠物忠诚卷轴") waives the loss.
    assert_eq!(pet.pet_faith, 80);
    Ok(())
}

// ── 5. Economy ──────────────────────────────────────────────────────────────

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn npc_shop_weapon_purchase_has_no_wu_xing() -> Result<()> {
    // Arrange
    let server = spawn(&world(
        "parity/shop-wu-xing",
        vec![character(
            "buyer",
            "买刀甲",
            30,
            100_000,
            near(BLACKSMITH_POSITION, 60, 20),
        )],
        serde_json::json!([]),
    ))
    .await?;
    let mut buyer = server.login("buyer").await?;
    let run = talk(&mut buyer, BLACKSMITH, &[], "").await?;
    let (shop_id, npc_id) = run
        .observed
        .iter()
        .find_map(|message| match message {
            S2cMsg::TaskPanel { value, npc_id, .. } if !value.is_empty() => {
                Some((value.clone(), npc_id.clone()))
            }
            _ => None,
        })
        .context("铁铺掌柜 did not open his shop")?;

    // Act
    buyer
        .send(C2sMsg::BuyItem {
            shop_id,
            npc_id,
            item_name: "金鳞刀".into(),
            quantity: 1,
        })
        .await?;

    // Assert
    match buyer
        .receive_until(|message| matches!(message, S2cMsg::ShopResult { .. }))
        .await?
    {
        S2cMsg::ShopResult { ok, reason, .. } => anyhow::ensure!(ok, "purchase refused: {reason}"),
        _ => unreachable!(),
    }
    let (inventory, _) = expect_inventory(&mut buyer).await?;
    let blade = bag_item(&inventory, "金鳞刀").context("bought blade missing")?;
    assert_eq!(blade.wu_xing, xlqy3_shared::wu_xing::WuXing::None);
    server.shutdown().await
}

// ── 6. Friends ──────────────────────────────────────────────────────────────

fn with_friends(mut seed: serde_json::Value, count: usize) -> serde_json::Value {
    seed["friends"] = (1..=count)
        .map(|index| serde_json::json!({ "name": format!("离线好友{index:02}") }))
        .collect();
    seed
}

async fn friend_request(requester_friends: usize, target_friends: usize) -> Result<(String, bool)> {
    let server = spawn(&world(
        &format!("parity/friends-{requester_friends}-{target_friends}"),
        vec![
            with_friends(
                character("requester", "求友甲", 30, 0, hangzhou_start()),
                requester_friends,
            ),
            with_friends(
                character("target", "交友乙", 30, 0, hangzhou_start()),
                target_friends,
            ),
        ],
        serde_json::json!([]),
    ))
    .await?;
    let mut requester = server.login("requester").await?;
    let mut target = server.login("target").await?;

    requester
        .send(C2sMsg::FriendAdd {
            name: "交友乙".into(),
        })
        .await?;

    let reply = match requester
        .receive_until(
            |message| matches!(message, S2cMsg::Chat { channel, .. } if *channel == SYSTEM),
        )
        .await?
    {
        S2cMsg::Chat { text, .. } => text,
        _ => unreachable!(),
    };
    let invited = target
        .receive_until_with_timeout(Duration::from_millis(800), |message| {
            matches!(message, S2cMsg::FriendInvitation { active: true, .. })
        })
        .await
        .is_ok();
    server.shutdown().await?;
    Ok((reply, invited))
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn friend_request_to_a_player_with_60_friends_is_refused() -> Result<()> {
    // Arrange / Act
    let (reply, invited) = friend_request(0, 60).await?;

    // Assert
    assert_eq!(reply, "对方的好友人数已满");
    assert!(!invited);
    Ok(())
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn friend_request_from_a_player_with_60_friends_is_refused() -> Result<()> {
    // Arrange / Act
    let (reply, invited) = friend_request(60, 0).await?;

    // Assert
    assert_eq!(reply, "你的好友人数已满");
    assert!(!invited);
    Ok(())
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn friend_request_between_players_with_59_friends_is_delivered() -> Result<()> {
    // Arrange / Act
    let (reply, invited) = friend_request(59, 59).await?;

    // Assert
    assert_eq!(reply, "已向交友乙发送好友请求");
    assert!(invited);
    Ok(())
}

/// Life player A regains over ten controlled seconds standing next to its
/// online partner B. `flower_couple` gives both the same 花名 and marks them
/// married; otherwise they are unmarried partners with different 花名, which
/// earns no `SpcOnTimer` 花名夫妻 bonus.
async fn partner_life_gain(id: &str, flower_couple: bool) -> Result<i32> {
    let server = spawn(&world(
        id,
        vec![
            character("husband", "花名夫君", 60, 0, hangzhou_start()),
            character("wife", "花名娘子", 60, 0, hangzhou_start()),
        ],
        serde_json::json!([]),
    ))
    .await?;
    // Arrange-only: the test-world declaration has no relationship fields;
    // in play they come from the 月老 MakePartner/MakeMarry task hosts.
    for (handle, name, partner, flower) in [
        ("husband", "花名夫君", "花名娘子", "牡丹"),
        (
            "wife",
            "花名娘子",
            "花名夫君",
            if flower_couple { "牡丹" } else { "芍药" },
        ),
    ] {
        patch_player(&server, handle, name, |player| {
            player["partner"] = partner.into();
            player["flower"] = flower.into();
            player["married"] = flower_couple.into();
            player["life"] = 100.into();
            Ok(())
        })?;
    }
    server.pause_clock().await?;
    let _wife = server.login("wife").await?;
    let mut husband = server.login("husband").await?;
    let life_of = |message: &S2cMsg| match message {
        S2cMsg::StateUpdate { life, .. } => Some(*life),
        _ => None,
    };
    let mut before = None;
    for message in drain(&mut husband, Duration::from_millis(500)).await {
        before = life_of(&message).or(before);
    }
    let before = before.context("no StateUpdate after login")?;
    let mut after = before;
    for _ in 0..10 {
        server.advance_clock(1_000).await?;
        for message in drain(&mut husband, Duration::from_millis(150)).await {
            after = life_of(&message).unwrap_or(after);
        }
    }
    for message in drain(&mut husband, Duration::from_millis(500)).await {
        after = life_of(&message).unwrap_or(after);
    }
    server.shutdown().await?;
    Ok(after - before)
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn married_flower_couple_regains_ten_extra_life_per_second() -> Result<()> {
    // Arrange / Act
    let control = partner_life_gain("parity/flower-control", false).await?;
    let couple = partner_life_gain("parity/flower-couple", true).await?;

    // Assert: +5 for the same 花名 and +5 for being married, every second;
    // nothing else regenerates life without recovery reserves.
    assert_eq!(control, 0);
    assert_eq!(couple, 10 * 10);
    Ok(())
}

// ── 7. Quests over the wire ─────────────────────────────────────────────────

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn second_chapter_thunder_pestle_chain_runs_over_websocket() -> Result<()> {
    // Arrange: 【错落江湖－仙】 霹雳黄雷 — 尽释前嫌 closed (黄雷子.txt:27),
    // immortal path, and the 雷电杵 the 魔猴崽 drop would give.
    let mut hero = character(
        "hero",
        "雷杵仙侠",
        65,
        1_000,
        ("江陵府", HUANGLEIZI_POSITION.0, HUANGLEIZI_POSITION.1 + 40),
    );
    hero["ascension"] = 1.into();
    hero["ascension_path"] = "immortal".into();
    hero["tasks"] = serde_json::json!({ "variables": { "尽释前嫌": 4 } });
    hero["bag"] = serde_json::json!([{ "slot": 0, "item": "雷电杵", "quantity": 1 }]);
    let server = spawn(&world(
        "parity/quest-thunder-pestle",
        vec![hero],
        serde_json::json!([]),
    ))
    .await?;
    let mut client = server.login("hero").await?;
    let first = talk(&mut client, HUANGLEIZI, &[], "").await?;
    anyhow::ensure!(
        first.texts.iter().any(|text| text.contains("魔猴崽")),
        "黄雷子.txt:33-46 not shown: {:?}",
        first.texts
    );
    wait_for_player_value(&server, "hero", "雷杵仙侠", "/task_vars/霹雳黄雷", 1.into()).await?;

    // Act: 黄雷子.txt:50-67 with the pestle in hand.
    let second = talk(&mut client, HUANGLEIZI, &[], "").await?;

    // Assert
    anyhow::ensure!(
        second.texts.iter().any(|text| text.contains("兰溪子")),
        "黄雷子.txt:56-66 not shown: {:?}",
        second.texts
    );
    wait_for_player_value(&server, "hero", "雷杵仙侠", "/task_vars/霹雳黄雷", 2.into()).await?;
    let (inventory, _) = second.last_inventory().context("no inventory update")?;
    assert_eq!(bag_count(inventory, "雷电杵"), 0);
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn baxian_hanzhongli_spirit_runs_over_websocket() -> Result<()> {
    // Arrange: 钟离后人 reached 3; every 断水流 material and the 火剑 carried.
    let mut hero = character(
        "hero",
        "八仙寻访",
        45,
        1_000,
        near(DUANSHUILIU_POSITION, 0, -40),
    );
    hero["tasks"] = serde_json::json!({ "variables": { "八仙元神": 1, "钟离后人": 3 } });
    hero["bag"] = serde_json::json!([
        { "slot": 0, "item": "云锦", "quantity": 10 },
        { "slot": 1, "item": "杜木", "quantity": 10 },
        { "slot": 2, "item": "秦墨", "quantity": 10 },
        { "slot": 3, "item": "红烛", "quantity": 10 },
        { "slot": 4, "item": "火剑", "quantity": 1 }
    ]);
    let server = spawn(&world(
        "parity/quest-hanzhongli",
        vec![hero],
        serde_json::json!([]),
    ))
    .await?;
    let mut client = server.login("hero").await?;
    let asked = talk(&mut client, DUANSHUILIU, &[], "").await?;
    anyhow::ensure!(
        asked
            .texts
            .iter()
            .any(|text| text.contains("云锦、杜木、秦墨、红烛")),
        "断水流.txt:14-20 not shown: {:?}",
        asked.texts
    );
    wait_for_player_value(&server, "hero", "八仙寻访", "/task_vars/钟离后人", 4.into()).await?;
    talk(&mut client, DUANSHUILIU, &[], "").await?;
    wait_for_player_value(&server, "hero", "八仙寻访", "/task_vars/钟离后人", 5.into()).await?;

    // Act: 断水流.txt:53-62 trades the 火剑 for the spirit.
    let reward = talk(&mut client, DUANSHUILIU, &[], "").await?;

    // Assert
    wait_for_player_value(&server, "hero", "八仙寻访", "/task_vars/钟离后人", 6.into()).await?;
    let (inventory, _) = reward.last_inventory().context("no inventory update")?;
    assert_eq!(bag_count(inventory, "火剑"), 0);
    assert_eq!(bag_count(inventory, "汉钟离元神"), 1);
    for material in ["云锦", "杜木", "秦墨", "红烛"] {
        assert_eq!(bag_count(inventory, material), 0, "{material} not consumed");
    }
    server.shutdown().await
}

// ── Monster combat rules (GameMain.cpp:4405-4602, KmNpc.cpp:976-1010) ──────

/// 江陵府 `妖道` (npc-spawn/华中/江陵府/087): a fixed `ACT_INIT` monster
/// without 免疫眩晕, standing alone at (3047, 9281).
const JIANGLING: &str = "江陵府";
const TAOIST_MONSTER: &str = "entity/npc-spawn/华中/江陵府/087";
/// Source ellipse distance 100 to the monster; inside the 128×64 swing range.
const BESIDE_TAOIST_MONSTER: (u16, u16) = (3147, 9281);
/// 儒家/电系/008 闪雷之劫: an attack skill with 眩晕 3 at level 1.
const STUN_SKILL: &str = "儒家/电系/008";

fn stun_scholar_world(id: &str) -> String {
    let scholar = serde_json::json!({
        "id": "stunner",
        "name": "眩晕儒者",
        "archetype": "fresh-character",
        "profession": "scholar",
        "gender": "male",
        "level": 40,
        "attributes": { "body": 400, "soul": 120, "fight_points": 10 },
        "currencies": { "gold": 0 },
        "location": { "map": JIANGLING, "x": BESIDE_TAOIST_MONSTER.0, "y": BESIDE_TAOIST_MONSTER.1 },
        "skills": [{ "skill": STUN_SKILL, "level": 1 }],
        "quick_skills": [{ "slot": 0, "skill": STUN_SKILL }]
    });
    world(id, vec![scholar], serde_json::json!([]))
}

/// The monster's own swing or spell start toward the player.
fn monster_action(message: &S2cMsg, player: &str) -> Option<(u16, u16)> {
    match message {
        S2cMsg::ActionResult {
            result: ActionResultKind::Accepted,
            actor_id,
            target_id,
            actor_x,
            actor_y,
            ..
        } if actor_id == TAOIST_MONSTER && target_id == &format!("entity/player/{player}") => {
            Some((*actor_x, *actor_y))
        }
        _ => None,
    }
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn a_near_aggressive_monster_engages_within_one_second() -> Result<()> {
    // Arrange: the ten-second FindNpcAttackSpc scan (GameMain.cpp:12179-12183)
    // first fires ten online seconds after login.
    let server = spawn(&stun_scholar_world("parity/monster-one-second-aggro")).await?;

    // Act
    let mut client = server.login("stunner").await?;

    // Assert: KmNpc::ProcessAI's one-second aggro at source distance <= 200
    // (blade2/src/KmNpc.cpp:976-1010) makes the monster act long before that.
    client
        .receive_until_with_timeout(Duration::from_secs(6), |message| {
            monster_action(message, "眩晕儒者").is_some()
        })
        .await
        .context("monster did not aggro within the one-second client rule")?;
    server.shutdown().await
}

#[tokio::test]
#[ignore = "requires isolated Redis production server"]
async fn a_stun_skill_freezes_the_struck_monster_for_its_faint_duration() -> Result<()> {
    // Arrange: the monster has already engaged the scholar.
    let server = spawn(&stun_scholar_world("parity/monster-stun-skill")).await?;
    let mut client = server.login("stunner").await?;
    let engaged = client
        .receive_until_with_timeout(Duration::from_secs(12), |message| {
            monster_action(message, "眩晕儒者").is_some()
        })
        .await?;
    let (monster_x, monster_y) = monster_action(&engaged, "眩晕儒者").expect("engaged");

    // Act: cast the stun at the monster and wait for the settled impact.
    client
        .send(C2sMsg::UseSkill {
            skill_id: STUN_SKILL.into(),
            skill_name: String::new(),
            target_type: 1,
            target_id: TAOIST_MONSTER.into(),
            target_x: monster_x,
            target_y: monster_y,
            client_action_id: 7_001,
        })
        .await?;
    client
        .receive_until_with_timeout(Duration::from_secs(8), |message| {
            matches!(message, S2cMsg::ActionResult {
                kind: ActionKind::Skill,
                result: ActionResultKind::Hit | ActionResultKind::Miss,
                actor_id,
                target_id,
                ..
            } if actor_id == "entity/player/眩晕儒者" && target_id == TAOIST_MONSTER)
        })
        .await
        .context("stun skill never struck the monster")?;

    // Assert: NpcBeAttackBySpc clears the old stun before SetNpcStateEffect
    // applies 眩晕 3 (GameMain.cpp:4560-4564, 4460-4462); KmNpc::DoAttack and
    // DoMagic refuse while stunned (KmNpc.cpp:331, 376). The monster then
    // resumes once the countdown expires.
    let frozen = client
        .receive_until_with_timeout(Duration::from_millis(1_800), |message| {
            monster_action(message, "眩晕儒者").is_some()
        })
        .await;
    anyhow::ensure!(
        frozen.is_err(),
        "stunned monster still attacked: {frozen:?}"
    );
    client
        .receive_until_with_timeout(Duration::from_secs(8), |message| {
            monster_action(message, "眩晕儒者").is_some()
        })
        .await
        .context("monster never recovered from the stun")?;
    server.shutdown().await
}
