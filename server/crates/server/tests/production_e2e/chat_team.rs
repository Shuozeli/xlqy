//! World chat → team over the production FlatBuffers WebSocket: the commands
//! the Bevy client's chat sender menu (组队 / 申请) and team list HUD menu
//! (移交 / 踢出 / 离开) send, addressed by the name read from a chat line.

use super::support::{ProductionClient, ProductionServer, TestWorldCredentials};
use anyhow::{anyhow, ensure, Result};
use xlqy3_shared::chat_channel;
use xlqy3_shared::models::{C2sMsg, Gender, Profession, S2cMsg, TeamControlKind, TeamMember};

const WORLD: &str = include_str!("../../../test-world/tests/fixtures/chat-team-three.world.json");
const LEADER: &str = "世聊甲";
const SPEAKER: &str = "世聊乙";
const APPLICANT: &str = "世聊丙";

/// Waits for a world-channel line and returns its sender, as the chat log
/// would show it.
async fn world_speaker(client: &mut ProductionClient, text: &str) -> Result<String> {
    match client
        .receive_until(|message| {
            matches!(message, S2cMsg::Chat { channel, text: line, .. }
                if *channel == chat_channel::WORLD && line == text)
        })
        .await?
    {
        S2cMsg::Chat { from, .. } => Ok(from),
        other => Err(anyhow!("unexpected chat frame {other:?}")),
    }
}

async fn roster(
    client: &mut ProductionClient,
    leader: &str,
    names: &[&str],
) -> Result<Vec<TeamMember>> {
    let message = client
        .receive_until(|message| {
            matches!(message, S2cMsg::TeamUpdate { leader: current, members, .. }
                if current == leader
                    && members.len() == names.len()
                    && names.iter().all(|name| members.iter().any(|member| member.name == *name)))
        })
        .await?;
    match message {
        S2cMsg::TeamUpdate { members, .. } => Ok(members),
        other => Err(anyhow!("unexpected team frame {other:?}")),
    }
}

fn control(kind: TeamControlKind, target: &str) -> C2sMsg {
    C2sMsg::TeamControl {
        kind,
        target: target.into(),
        mode: 0,
    }
}

#[tokio::test]
async fn production_world_chat_speaker_invite_apply_and_team_hud_commands() -> Result<()> {
    // Arrange: three players on one map; 乙 speaks in world chat with a
    // removed-emote code that must arrive verbatim.
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("chat-team-password"))
            .await?;
    let mut leader = server.login("chat-team-a").await?;
    let mut speaker = server.login("chat-team-b").await?;
    let mut applicant = server.login("chat-team-c").await?;
    let text = "组队来人#1E";
    speaker
        .send(C2sMsg::Chat {
            channel: chat_channel::WORLD,
            text: text.into(),
            to: String::new(),
            show: String::new(),
        })
        .await?;
    let speaker_name = world_speaker(&mut leader, text).await?;
    ensure!(
        speaker_name == SPEAKER,
        "world chat sender was {speaker_name}"
    );

    // Act: the leader creates a team (InviteJoinTeam needs one), invites
    // the speaker, and the speaker accepts.
    leader.send(control(TeamControlKind::Create, "")).await?;
    leader
        .send(C2sMsg::TeamInvite {
            target: speaker_name.clone(),
        })
        .await?;
    speaker
        .receive_until(|message| {
            matches!(message, S2cMsg::TeamInvitation { leader, active: true } if leader == LEADER)
        })
        .await?;
    speaker
        .send(C2sMsg::TeamAccept {
            leader: LEADER.into(),
        })
        .await?;

    // Assert: both rosters carry the source team-list head inputs.
    let mut pair = Vec::new();
    for client in [&mut leader, &mut speaker] {
        pair = roster(client, LEADER, &[LEADER, SPEAKER]).await?;
    }
    let head = |name: &str| {
        pair.iter()
            .find(|member| member.name == name)
            .map(|member| (member.profession, member.gender))
    };
    ensure!(
        head(LEADER) == Some((Profession::Scholar, Gender::Female)),
        "{pair:?}"
    );
    ensure!(
        head(SPEAKER) == Some((Profession::Taoist, Gender::Male)),
        "{pair:?}"
    );

    // Act: 丙 reads the leader's world line and uses chat menu 申请.
    leader
        .send(C2sMsg::Chat {
            channel: chat_channel::WORLD,
            text: "还差一人".into(),
            to: String::new(),
            show: String::new(),
        })
        .await?;
    let leader_name = world_speaker(&mut applicant, "还差一人").await?;
    applicant
        .send(control(TeamControlKind::Apply, &leader_name))
        .await?;
    leader
        .receive_until(|message| {
            matches!(message, S2cMsg::TeamApplication { applicant, active: true } if applicant == APPLICANT)
        })
        .await?;
    leader
        .send(control(TeamControlKind::AcceptApplication, APPLICANT))
        .await?;

    // Assert
    for client in [&mut leader, &mut speaker, &mut applicant] {
        roster(client, LEADER, &[LEADER, SPEAKER, APPLICANT]).await?;
    }

    // Act + Assert: team list HUD menu 移交 → the speaker leads.
    leader
        .send(control(TeamControlKind::TransferLeader, SPEAKER))
        .await?;
    for client in [&mut leader, &mut speaker, &mut applicant] {
        roster(client, SPEAKER, &[LEADER, SPEAKER, APPLICANT]).await?;
    }

    // Act + Assert: the new leader's 踢出 removes 丙 from both remaining rows.
    speaker
        .send(C2sMsg::TeamKick {
            target: APPLICANT.into(),
        })
        .await?;
    for client in [&mut leader, &mut speaker] {
        roster(client, SPEAKER, &[LEADER, SPEAKER]).await?;
    }

    // Act + Assert: 离开 leaves the speaker alone or dissolves the team.
    leader.send(C2sMsg::TeamLeave).await?;
    speaker
        .receive_until(|message| {
            matches!(message, S2cMsg::TeamUpdate { members, .. }
                if !members.iter().any(|member| member.name == LEADER))
        })
        .await?;

    for client in [leader, speaker, applicant] {
        let mut client = client;
        client.send(C2sMsg::Quit).await?;
    }
    server.shutdown().await
}
