//! Team grace over the production server (2026-11-23): a member whose
//! connection drops keeps the team slot for 60 s. A reconnect inside it
//! rejoins silently (leadership included); after it the normal leave runs.

use super::support::{ProductionClient, ProductionServer, TestWorldCredentials};
use anyhow::{anyhow, ensure, Result};
use std::time::Duration;
use xlqy3_shared::models::{C2sMsg, ClientKind, S2cMsg, TeamControlKind};

const WORLD: &str = include_str!("../../../test-world/tests/fixtures/chat-team-three.world.json");
const LEADER: &str = "世聊甲";
const MEMBER: &str = "世聊乙";

/// The roster of the next team update `predicate` accepts, and whether a
/// leave notice (离开了队伍) arrived before it.
async fn next_roster(
    client: &mut ProductionClient,
    mut predicate: impl FnMut(&str, &[(String, ClientKind)]) -> bool,
) -> Result<(String, Vec<(String, ClientKind)>, bool)> {
    let mut leave_notice = false;
    let message = client
        .receive_until_with_timeout(Duration::from_secs(10), |message| match message {
            S2cMsg::Chat { text, .. } => {
                leave_notice |= text.contains("离开了队伍");
                false
            }
            S2cMsg::TeamUpdate {
                leader, members, ..
            } => {
                let roster: Vec<_> = members
                    .iter()
                    .map(|m| (m.name.clone(), m.online_client))
                    .collect();
                predicate(leader, &roster)
            }
            _ => false,
        })
        .await?;
    match message {
        S2cMsg::TeamUpdate {
            leader, members, ..
        } => Ok((
            leader,
            members
                .iter()
                .map(|m| (m.name.clone(), m.online_client))
                .collect(),
            leave_notice,
        )),
        other => Err(anyhow!("unexpected frame {other:?}")),
    }
}

fn offline(roster: &[(String, ClientKind)], name: &str) -> bool {
    roster
        .iter()
        .any(|(member, kind)| member == name && *kind == ClientKind::Unspecified)
}

fn online(roster: &[(String, ClientKind)], name: &str) -> bool {
    roster
        .iter()
        .any(|(member, kind)| member == name && *kind != ClientKind::Unspecified)
}

/// 甲 leads 乙; both rosters are settled.
async fn team(server: &ProductionServer) -> Result<(ProductionClient, ProductionClient)> {
    let mut leader = server.login("chat-team-a").await?;
    let mut member = server.login("chat-team-b").await?;
    leader
        .send(C2sMsg::TeamControl {
            kind: TeamControlKind::Create,
            target: String::new(),
            mode: 0,
        })
        .await?;
    leader
        .send(C2sMsg::TeamInvite {
            target: MEMBER.into(),
        })
        .await?;
    member
        .receive_until(|m| matches!(m, S2cMsg::TeamInvitation { active: true, .. }))
        .await?;
    member
        .send(C2sMsg::TeamAccept {
            leader: LEADER.into(),
        })
        .await?;
    for client in [&mut leader, &mut member] {
        next_roster(client, |_, roster| roster.len() == 2).await?;
    }
    Ok((leader, member))
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_member_who_reconnects_within_a_minute_keeps_the_team_silently() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("chat-team-password"))
            .await?;
    let (mut leader, member) = team(&server).await?;
    drop(member);
    let (_, dropped, notice_on_drop) =
        next_roster(&mut leader, |_, roster| offline(roster, MEMBER)).await?;

    // Act
    let _member = server.login("chat-team-b").await?;
    let (lead, back, notice_on_return) =
        next_roster(&mut leader, |_, roster| online(roster, MEMBER)).await?;

    // Assert
    ensure!(
        dropped.len() == 2,
        "the slot is kept while offline: {dropped:?}"
    );
    ensure!(lead == LEADER && back.len() == 2, "{lead} {back:?}");
    ensure!(!notice_on_drop && !notice_on_return, "no 离开了队伍 notice");
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn after_a_minute_offline_the_member_leaves_with_the_normal_notice() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("chat-team-password"))
            .await?;
    let (mut leader, member) = team(&server).await?;
    drop(member);
    next_roster(&mut leader, |_, roster| offline(roster, MEMBER)).await?;

    // Act: the simulation clock runs past the 60 s grace.
    server.pause_clock().await?;
    server.advance_clock(61_000).await?;
    let (lead, roster, notice) = next_roster(&mut leader, |_, roster| roster.len() == 1).await?;

    // Assert
    ensure!(lead == LEADER && roster[0].0 == LEADER, "{lead} {roster:?}");
    ensure!(notice, "the normal 离开了队伍 notice ran");
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_dropped_leader_hands_over_and_takes_the_lead_back_on_return() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("chat-team-password"))
            .await?;
    let (leader, mut member) = team(&server).await?;
    drop(leader);
    let (interim, _, _) = next_roster(&mut member, |_, roster| offline(roster, LEADER)).await?;

    // Act
    let _leader = server.login("chat-team-a").await?;
    let (lead, roster, notice) =
        next_roster(&mut member, |_, roster| online(roster, LEADER)).await?;

    // Assert
    ensure!(
        interim == MEMBER,
        "the member led while the leader was away: {interim}"
    );
    ensure!(lead == LEADER && roster.len() == 2, "{lead} {roster:?}");
    ensure!(!notice, "no leave notice for a returning leader");
    server.shutdown().await
}
