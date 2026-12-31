//! Two sessions who become master and apprentice, and end it with 出师, over
//! the production WebSocket. 天一居士 asks both; whatever he does, nobody else
//! in the game may wait for it.

use super::hero::Hero;
use super::support::{ProductionServer, TestWorldCredentials};
use anyhow::{ensure, Context, Result};
use std::time::{Duration, Instant};
use xlqy3_shared::models::{C2sMsg, S2cMsg, TeamControlKind};

const YES: &str = "1.是的我愿意";

const NEW_NAME: &str = "新名徒弟";
const RENAME: &str = "易名丹";
const PASSWORD: &str = "pairs-password";
const MAP: &str = "杭州城";
const HE: &str = "情缘男";
const SHE: &str = "情缘女";
const BYSTANDER: &str = "路过的人";
const HERMIT: &str = "天一居士";
/// Nobody waits longer than this for an answer, on a busy machine too.
const PATIENCE: Duration = Duration::from_secs(4);

fn account(name: &str) -> &'static str {
    match name {
        HE => "pairs-he",
        SHE => "pairs-she",
        _ => "pairs-bystander",
    }
}

fn character(name: &str, gender: &str, level: u8, x: u16) -> serde_json::Value {
    serde_json::json!({
        "id": account(name),
        "password": { "kind": "test-default" },
        "characters": [{
            "id": name,
            "name": name,
            "archetype": "fresh-character",
            "profession": "taoist",
            "gender": gender,
            "level": level,
            "location": { "map": MAP, "x": x, "y": 2_176 },
            "bag": [{ "slot": 0, "item": RENAME, "quantity": 1 }]
        }]
    })
}

struct Three {
    server: ProductionServer,
    he: Hero,
    she: Hero,
    bystander: Hero,
}

/// A world with the three next to 天一居士. `change` is made to his save and
/// to hers before anybody logs in.
async fn start(
    id: &str,
    her_level: u8,
    change: impl Fn(&str, &mut serde_json::Value),
) -> Result<ProductionServer> {
    let world = serde_json::json!({
        "format": "xlqy-test-world",
        "id": id,
        "random_seed": 261230,
        "clock": { "kind": "controlled", "unix_ms": 1_798_000_000_000_u64 },
        "accounts": [
            character(HE, "male", 60, 27_341),
            character(SHE, "female", her_level, 27_213),
            character(BYSTANDER, "male", 60, 27_277),
        ],
        "guilds": []
    });
    let server =
        ProductionServer::spawn_with_world(&world.to_string(), TestWorldCredentials::new(PASSWORD))
            .await?;
    server
        .debug_dialogue_showcase(MAP, MAP, HERMIT, 27_277, 2_208)
        .await?;
    for name in [HE, SHE] {
        let mut save = stored(&server, name)?;
        change(name, &mut save["player"]);
        server.replace_stored_player_envelope(account(name), name, &save)?;
    }
    Ok(server)
}

/// He is her master.
fn bound(name: &str, player: &mut serde_json::Value) {
    let (tie, other) = match name {
        HE => ("prentice", SHE),
        _ => ("master", HE),
    };
    player[tie] = other.into();
}

/// All three log in, and he and she are one team.
async fn three(server: ProductionServer) -> Result<Three> {
    let mut he = Hero::login(&server, HE).await?;
    let mut she = Hero::login(&server, SHE).await?;
    let bystander = Hero::login(&server, BYSTANDER).await?;
    let create = C2sMsg::TeamControl {
        kind: TeamControlKind::Create,
        target: String::new(),
        mode: 0,
    };
    he.client.send(create).await?;
    he.client
        .send(C2sMsg::TeamInvite { target: SHE.into() })
        .await?;
    she.next(20, |message| {
        matches!(message, S2cMsg::TeamInvitation { active: true, .. })
    })
    .await
    .context("the invitation")?;
    she.client
        .send(C2sMsg::TeamAccept { leader: HE.into() })
        .await?;
    for hero in [&mut he, &mut she] {
        hero.next(
            5,
            |message| matches!(message, S2cMsg::TeamUpdate { members, .. } if members.len() == 2),
        )
        .await
        .context("the team of two")?;
    }
    Ok(Three {
        server,
        he,
        she,
        bystander,
    })
}

/// While he talks to `npc` with `answers`, the bystander talks to him
/// too, again and again, and never waits long.
async fn talk_beside_a_bystander(
    he: &mut Hero,
    bystander: &mut Hero,
    npc: &str,
    answers: &[&str],
) -> Result<String> {
    let talk = he.talk_choosing(npc, answers);
    tokio::pin!(talk);
    let mut said = None;
    let mut rounds_after = 0;
    while rounds_after < 5 {
        let asked = Instant::now();
        let answered = bystander.talk_choosing(npc, &answers[..1]);
        tokio::pin!(answered);
        loop {
            tokio::select! {
                lines = &mut talk, if said.is_none() => said = Some(lines?),
                lines = &mut answered => {
                    lines?;
                    break;
                }
            }
        }
        let waited = asked.elapsed();
        ensure!(waited < PATIENCE, "a bystander waited {waited:?}");
        rounds_after += u32::from(said.is_some());
    }
    Ok(said.unwrap_or_default())
}

fn stored(server: &ProductionServer, name: &str) -> Result<serde_json::Value> {
    (server.stored_player_envelope(account(name), name)?)
        .with_context(|| format!("{name} is not stored"))
}

/// Waits until his save and hers are what `wanted` looks for.
async fn saved(
    server: &ProductionServer,
    wanted: impl Fn(&serde_json::Value, &serde_json::Value) -> bool,
) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let (his, hers) = (stored(server, HE)?, stored(server, SHE)?);
        let (his, hers) = (&his["player"], &hers["player"]);
        if wanted(his, hers) {
            return Ok(());
        }
        let of = |player: &serde_json::Value| {
            ["master", "prentice", "exp", "gold", "fame", "numen"]
                .map(|field| format!("{field} {}", player[field]))
        };
        ensure!(
            Instant::now() < deadline,
            "never saved: he has {:?}, she has {:?}",
            of(his),
            of(hers)
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// She says yes to `choice`, then he does; returns what 天一居士 told her and
/// him.
async fn both_say_yes(three: &mut Three, choice: &str) -> Result<[String; 2]> {
    let Three {
        he, she, bystander, ..
    } = three;
    let hers = talk_beside_a_bystander(she, bystander, HERMIT, &[choice, YES]).await?;
    let his = talk_beside_a_bystander(he, bystander, HERMIT, &[choice, YES]).await?;
    Ok([hers, his])
}

#[tokio::test]
async fn both_agree_to_be_master_and_apprentice_and_nobody_waits() -> Result<()> {
    // Arrange: she is young enough to be an apprentice.
    let mut three = three(start("pairs/master", 15, |_, _| {}).await?).await?;

    // Act
    let [hers, his] = both_say_yes(&mut three, "1.").await?;

    // Assert
    ensure!(
        hers.contains(&format!("拜『{HE}』为师")),
        "she heard {hers}"
    );
    ensure!(his.contains(&format!("收『{SHE}』为徒")), "he heard {his}");
    saved(&three.server, |his, hers| {
        his["prentice"] == SHE && hers["master"] == HE
    })
    .await?;
    three.server.shutdown().await
}

#[tokio::test]
async fn a_master_who_was_away_finds_the_apprentice_under_the_new_name() -> Result<()> {
    // Arrange: he is not in the game.
    let server = start("pairs/rename", 15, bound).await?;
    let mut she = Hero::login(&server, SHE).await?;
    she.settle("her bag", |she| she.count(RENAME) == 1).await?;

    // Act
    she.use_item_choosing(RENAME, &["确认", NEW_NAME]).await?;
    let renamed = |message: &S2cMsg| matches!(message, S2cMsg::PlayerRenamed { .. });
    she.next(8, renamed).await?;
    let mut he = Hero::login(&server, HE).await?;

    // Assert
    let told = format!("『{SHE}』改名叫『{NEW_NAME}』了");
    he.settle("the new name", |he| {
        he.notices.iter().any(|line| line.contains(&told))
    })
    .await?;
    let tie = |name: &str, field: &str| -> Result<serde_json::Value> {
        let account = if name == HE {
            account(HE)
        } else {
            account(SHE)
        };
        let stored = server.stored_player_envelope(account, name)?;
        Ok(stored.with_context(|| format!("{name} is not stored"))?["player"][field].clone())
    };
    ensure!(
        tie(HE, "prentice")? == NEW_NAME,
        "he is bound to the old name"
    );
    ensure!(tie(NEW_NAME, "master")? == HE, "she has lost her master");
    server.shutdown().await
}

#[tokio::test]
async fn an_apprentice_goes_and_both_are_paid_within_their_limits() -> Result<()> {
    // Arrange: he is at his level cap, and she had her reward once.
    for had_it in [false, true] {
        let server = start(&format!("pairs/release-{had_it}"), 30, |name, player| {
            bound(name, player);
            if name == SHE && had_it {
                player["task_state"]["source_values"]["MasterRewards"] =
                    serde_json::json!({ "Apprentice": 1 });
            }
        })
        .await?;
        let mut three = three(server).await?;
        let before = [HE, SHE].map(|name| stored(&three.server, name));
        let [his_before, her_before] = before;
        let (his_before, her_before) = (his_before?, her_before?);

        // Act
        let [hers, _] = both_say_yes(&mut three, "2.").await?;

        // Assert
        ensure!(hers.contains("这次没有奖励") == had_it, "she heard {hers}");
        let more = |now: &serde_json::Value, before: &serde_json::Value, field: &str| {
            now[field].as_i64().unwrap_or_default()
                - before["player"][field].as_i64().unwrap_or_default()
        };
        let paid = i64::from(!had_it);
        saved(&three.server, |his, hers| {
            his["prentice"] == ""
                && hers["master"] == ""
                && [("exp", 0), ("gold", 1_000), ("fame", 1), ("numen", 0)]
                    .iter()
                    .all(|(field, worth)| more(his, &his_before, field) == *worth)
                && [("exp", 100_000), ("gold", 1_000), ("fame", 1), ("numen", 0)]
                    .iter()
                    .all(|(field, worth)| more(hers, &her_before, field) == *worth * paid)
        })
        .await?;
        three.server.shutdown().await?;
    }
    Ok(())
}
