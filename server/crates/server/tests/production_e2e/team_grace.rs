//! Members who go offline, over the production server: they stay in the team
//! for as long as they like, and a leader who stays away for a minute loses
//! the lead.

use super::support::{ProductionClient, ProductionServer, TestWorldCredentials};
use anyhow::{anyhow, ensure, Result};
use std::time::Duration;
use xlqy3_shared::models::{C2sMsg, ClientKind, S2cMsg, TeamControlKind};

pub(super) const WORLD: &str =
    include_str!("../../../test-world/tests/fixtures/chat-team-three.world.json");
pub(super) const LEADER: &str = "世聊甲";
pub(super) const MEMBER: &str = "世聊乙";

/// The roster of the next team update `predicate` accepts, and whether a
/// leave notice (离开了队伍) arrived before it.
pub(super) async fn next_roster(
    client: &mut ProductionClient,
    mut predicate: impl FnMut(&str, &[(String, ClientKind)]) -> bool,
) -> Result<(String, Vec<(String, ClientKind)>, bool)> {
    let mut leave_notice = false;
    let message = client
        .receive_until_with_timeout(Duration::from_secs(10), |message| match message {
            S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } => {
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

pub(super) fn offline(roster: &[(String, ClientKind)], name: &str) -> bool {
    roster
        .iter()
        .any(|(member, kind)| member == name && *kind == ClientKind::Unspecified)
}

pub(super) fn online(roster: &[(String, ClientKind)], name: &str) -> bool {
    roster
        .iter()
        .any(|(member, kind)| member == name && *kind != ClientKind::Unspecified)
}

/// 甲 leads 乙; both rosters are settled.
pub(super) async fn team(
    server: &ProductionServer,
) -> Result<(ProductionClient, ProductionClient)> {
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
async fn a_member_who_left_the_game_is_offline_until_the_leader_kicks() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("chat-team-password"))
            .await?;
    let (mut leader, mut member) = team(&server).await?;
    member.send(C2sMsg::Quit).await?;
    next_roster(&mut leader, |_, roster| offline(roster, MEMBER)).await?;

    // Act: an hour later the leader changes a rule, and then kicks.
    server.pause_clock().await?;
    server.advance_clock(3_600_000).await?;
    let share = TeamControlKind::SetExpMode;
    leader.send(control(share, "", 1)).await?;
    let (_, hour_later, notice) = next_roster(&mut leader, |_, _| true).await?;
    leader
        .send(C2sMsg::TeamKick {
            target: MEMBER.into(),
        })
        .await?;
    let (mut told, mut alone) = (false, false);
    leader
        .receive_until(|m| {
            told |= says(m, "被踢出了队伍");
            alone |= matches!(m, S2cMsg::TeamUpdate { members, .. } if members.len() == 1);
            told && alone
        })
        .await?;
    let mut member = server.login("chat-team-b").await?;
    member.send(control(TeamControlKind::Create, "", 0)).await?;
    let (own_team, _, _) = next_roster(&mut member, |_, roster| roster.len() == 1).await?;

    // Assert
    ensure!(offline(&hour_later, MEMBER) && !notice, "{hour_later:?}");
    ensure!(own_team == MEMBER, "{own_team}");
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_leader_who_is_back_within_a_minute_led_all_the_time() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("chat-team-password"))
            .await?;
    let (leader, mut member) = team(&server).await?;
    drop(leader);
    let (while_away, _, _) = next_roster(&mut member, |_, roster| offline(roster, LEADER)).await?;

    // Act
    let mut leader = server.login("chat-team-a").await?;
    let told =
        leader.receive_until(|m| says(m, "你还在队伍里，队长是世聊甲，现在2人在线，0人离线"));
    told.await?;
    let (lead, roster, notice) =
        next_roster(&mut member, |_, roster| online(roster, LEADER)).await?;

    // Assert
    ensure!(while_away == LEADER, "{while_away}");
    ensure!(lead == LEADER && roster.len() == 2, "{lead} {roster:?}");
    ensure!(!notice, "no leave notice for a returning leader");
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_leader_who_stays_away_finds_somebody_else_leading() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("chat-team-password"))
            .await?;
    let (leader, mut member) = team(&server).await?;
    drop(leader);
    next_roster(&mut member, |_, roster| offline(roster, LEADER)).await?;
    member
        .send(control(TeamControlKind::TransferLeader, LEADER, 0))
        .await?;
    member.receive_until(|m| says(m, "你不是队长")).await?;

    // Act
    time_passes(&server, 61_000).await?;
    let (new_lead, _, _) = next_roster(&mut member, |lead, _| lead == MEMBER).await?;
    member
        .receive_until(|m| says(m, "队长世聊甲不在线，队长转给了世聊乙"))
        .await?;
    member
        .send(control(TeamControlKind::TransferLeader, LEADER, 0))
        .await?;
    member
        .receive_until(|m| says(m, "对方不在线，不能当队长"))
        .await?;
    server.resume_clock().await?;
    let mut leader = server.login("chat-team-a").await?;
    let (lead_at_return, _, _) = next_roster(&mut leader, |_, roster| roster.len() == 2).await?;
    member
        .send(control(TeamControlKind::TransferLeader, LEADER, 0))
        .await?;
    let given_back = next_roster(&mut leader, |lead, _| lead == LEADER).await;

    // Assert
    ensure!(
        new_lead == MEMBER && lead_at_return == MEMBER,
        "{lead_at_return}"
    );
    given_back?;
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_deleted_character_is_out_of_the_team() -> Result<()> {
    // Arrange
    let server =
        ProductionServer::spawn_with_world(WORLD, TestWorldCredentials::new("chat-team-password"))
            .await?;
    let (mut leader, mut member) = team(&server).await?;
    member.send(C2sMsg::Quit).await?;
    next_roster(&mut leader, |_, roster| offline(roster, MEMBER)).await?;

    // Act
    let (account, password, name) = server.login_identity("chat-team-b")?;
    let mut lobby = server.connect().await?;
    lobby
        .send(C2sMsg::Login {
            account,
            password,
            version: xlqy3_shared::LOGIN_VERSION,
            client_kind: ClientKind::Unspecified,
            locale: Default::default(),
        })
        .await?;
    lobby
        .receive_until(|m| matches!(m, S2cMsg::LoginOk { .. }))
        .await?;
    lobby.send(C2sMsg::DeleteChar { name }).await?;
    let deleted = lobby
        .receive_until(|m| matches!(m, S2cMsg::DeleteCharResult { .. }))
        .await?;
    let (_, roster, notice) = next_roster(&mut leader, |_, roster| roster.len() == 1).await?;

    // Assert
    ensure!(
        matches!(deleted, S2cMsg::DeleteCharResult { ok: true, .. }),
        "{deleted:?}"
    );
    ensure!(notice && roster[0].0 == LEADER, "{roster:?}");
    server.shutdown().await
}

/// More than `milliseconds` pass, seen by the world in several turns: a time
/// that counts from one turn is over in a later one.
pub(super) async fn time_passes(server: &ProductionServer, milliseconds: u64) -> Result<()> {
    server.pause_clock().await?;
    for _ in 0..3 {
        server.advance_clock(milliseconds).await?;
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    Ok(())
}

fn control(kind: TeamControlKind, target: &str, mode: u8) -> C2sMsg {
    C2sMsg::TeamControl {
        kind,
        target: target.into(),
        mode,
    }
}

fn says(message: &S2cMsg, part: &str) -> bool {
    matches!(message, S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text.contains(part))
}
