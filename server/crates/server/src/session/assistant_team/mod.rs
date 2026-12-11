use crate::assistant::{Phase, Runtime};
use xlqy3_shared::models::{PlayerState, S2cMsg, ASSISTANT_CONFIG_SCHEMA_VERSION};

fn source_routes_to_assistant(player: &PlayerState, runtime: Option<&Runtime>) -> bool {
    player.assistant_profile.schema_version == ASSISTANT_CONFIG_SCHEMA_VERSION
        && runtime.is_some_and(|runtime| runtime.phase != Phase::Idle)
}

fn enabled(player: &PlayerState, runtime: Option<&Runtime>) -> bool {
    source_routes_to_assistant(player, runtime) && player.assistant_profile.config.auto_team
}

/// Why an invitation acceptance was refused. `reason` is the source
/// `SendMsgToSpc` text, if the original sends one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AcceptRefusal {
    pub reason: Option<String>,
}

impl AcceptRefusal {
    fn text(reason: &str) -> Self {
        Self {
            reason: Some(reason.to_string()),
        }
    }
}

/// Source `AcceptJoinTeam` (GameServer GameMain.cpp:10470-10506): the
/// inviter's team is re-checked at accept time. The inviter may have left,
/// handed over leadership or filled the team since inviting, and accepting
/// must then refuse instead of creating a party the inviter is not in.
fn accept_refusal(
    world: &crate::world::World,
    player: &PlayerState,
    leader: &str,
) -> Option<AcceptRefusal> {
    if world.parties.find_by_member(&player.name).is_some() {
        return Some(AcceptRefusal::text(xlqy3_shared::tr!("你已经组队了")));
    }
    let invited = world
        .pending_party_invites
        .get(&player.name)
        .is_some_and(|inviter| inviter == leader);
    if !invited {
        return Some(AcceptRefusal::text(xlqy3_shared::tr!(
            "没有匹配的有效组队邀请"
        )));
    }
    // The source looks the inviter up on the accepter's map and returns
    // silently when absent.
    if !world
        .online
        .get(leader)
        .is_some_and(|inviter| inviter.location.map == player.location.map)
    {
        return Some(AcceptRefusal { reason: None });
    }
    let Some(party) = world.parties.find_by_member(leader) else {
        return Some(AcceptRefusal::text(xlqy3_shared::tr!("对方没有组队")));
    };
    if party.leader != leader {
        return Some(AcceptRefusal::text(xlqy3_shared::tr!("对方不是队长")));
    }
    if party.is_full() {
        return Some(AcceptRefusal::text(xlqy3_shared::tr!("队伍人数已满")));
    }
    None
}

#[cfg(test)]
pub(super) async fn accept(
    player: &mut PlayerState,
    world: &crate::world::SharedWorld,
    leader: &str,
) -> Result<Vec<S2cMsg>, AcceptRefusal> {
    crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            accept_in(player, job_world, leader)
        })
    })
    .await
}

/// [`accept`] on the world itself (inside a world job).
pub(super) fn accept_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    leader: &str,
) -> Result<Vec<S2cMsg>, AcceptRefusal> {
    let leader = leader.trim().to_string();
    let result = {
        match accept_refusal(&world, player, &leader) {
            Some(refusal) => {
                // The source has no pending state: every answer closes the
                // MessageTip, so a refused invitation is consumed.
                if world
                    .pending_party_invites
                    .get(&player.name)
                    .is_some_and(|inviter| inviter == &leader)
                {
                    world.pending_party_invites.remove(&player.name);
                }
                Err(refusal)
            }
            None => {
                world.pending_party_invites.remove(&player.name);
                let life_max =
                    crate::effects::effective_player_stats(player, &world.data.skills).life_max;
                world
                    .parties
                    .accept_invite_with_life_max(&leader, player, life_max)
                    .ok_or(AcceptRefusal::text(xlqy3_shared::tr!("队伍人数已满")))
            }
        }
    };
    let (team_message, member_names) = result?;
    player.conn.party_leader.clone_from(&leader);
    super::sync_party_online_projection(&mut *world, &member_names, &leader);
    world.online.insert(player.name.clone(), player.clone());
    super::publish_private_team_update(&world, &member_names, &player.name, &team_message);
    // AcceptJoinTeam: `%s加入了队伍` to the whole team, the joiner included.
    super::social_notices::publish_team_notice(
        &world,
        &member_names,
        xlqy3_shared::tr!("{}加入了队伍", player.name),
    );
    let introductions = world.introduce_distant_same_map_teammates(player);
    let mut messages = vec![
        S2cMsg::TeamInvitation {
            leader,
            active: false,
        },
        team_message,
    ];
    messages.extend(introductions);
    Ok(messages)
}

/// Source `AgreeJoinTeam` (GameServer GameMain.cpp:10550-10582) refusals,
/// checked in source order. An applicant missing from the leader's map is
/// a silent return.
fn application_refusal(
    world: &crate::world::World,
    leader: &PlayerState,
    applicant: Option<&PlayerState>,
) -> Option<AcceptRefusal> {
    let Some(party) = world.parties.find_by_member(&leader.name) else {
        return Some(AcceptRefusal::text(xlqy3_shared::tr!("你还没有组队")));
    };
    if party.leader != leader.name {
        return Some(AcceptRefusal::text(xlqy3_shared::tr!("你不是队长")));
    }
    if party.is_full() {
        return Some(AcceptRefusal::text(xlqy3_shared::tr!("队伍人数已满")));
    }
    let Some(applicant) =
        applicant.filter(|applicant| applicant.location.map == leader.location.map)
    else {
        return Some(AcceptRefusal { reason: None });
    };
    if world.parties.find_by_member(&applicant.name).is_some() {
        return Some(AcceptRefusal::text(xlqy3_shared::tr!("对方已经组队了")));
    }
    None
}

#[cfg(test)]
pub(super) async fn accept_application(
    player: &mut PlayerState,
    world: &crate::world::SharedWorld,
    applicant: &str,
) -> Result<Vec<S2cMsg>, AcceptRefusal> {
    crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            accept_application_in(player, job_world, applicant)
        })
    })
    .await
}

/// [`accept_application`] on the world itself (inside a world job).
pub(super) fn accept_application_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    applicant: &str,
) -> Result<Vec<S2cMsg>, AcceptRefusal> {
    let applicant = applicant.trim().to_string();
    let leader = player.name.clone();
    let result = {
        let pending = world
            .pending_party_applications
            .get(&leader)
            .is_some_and(|pending| pending == &applicant);
        let applicant_player = world.online.get(&applicant).cloned();
        let refusal = if pending {
            application_refusal(&world, player, applicant_player.as_ref())
        } else {
            Some(AcceptRefusal::text(xlqy3_shared::tr!(
                "没有匹配的有效组队申请"
            )))
        };
        if let Some(refusal) = refusal {
            Err(refusal)
        } else {
            world.pending_party_applications.remove(&leader);
            let applicant_player = applicant_player.expect("same-map applicant exists");
            let life_max =
                crate::effects::effective_player_stats(&applicant_player, &world.data.skills)
                    .life_max;
            let result =
                world
                    .parties
                    .accept_invite_with_life_max(&leader, &applicant_player, life_max);
            if result.is_none() {
                world
                    .pending_party_applications
                    .insert(leader.clone(), applicant.clone());
            }
            result.ok_or(AcceptRefusal::text(xlqy3_shared::tr!("队伍人数已满")))
        }
    };
    let (team_message, member_names) = result?;
    super::sync_party_online_projection(&mut *world, &member_names, &leader);
    super::publish_private_team_update(&world, &member_names, &player.name, &team_message);
    // AgreeJoinTeam: `%s加入了队伍` to the whole team, the joiner included.
    super::social_notices::publish_team_notice(
        &world,
        &member_names,
        xlqy3_shared::tr!("{}加入了队伍", applicant),
    );
    if let Some(joiner) = world.online.get(&applicant) {
        let introductions = world.introduce_distant_same_map_teammates(joiner);
        if let Some(sender) = world.mailboxes.messages.address(&applicant) {
            for introduction in introductions {
                let _ = sender.send(introduction);
            }
        }
    }
    Ok(vec![
        S2cMsg::TeamApplication {
            applicant,
            active: false,
        },
        team_message,
    ])
}

pub(super) fn auto_accept_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    message: &S2cMsg,
) -> Option<Vec<S2cMsg>> {
    let (routed_to_assistant, should_accept) = {
        let runtime = world.assistant_runtimes.get(&player.name);
        (
            source_routes_to_assistant(player, runtime),
            enabled(player, runtime),
        )
    };
    if !routed_to_assistant {
        return None;
    }
    match message {
        S2cMsg::TeamInvitation {
            leader,
            active: true,
        } => Some(if should_accept {
            accept_in(player, world, leader).unwrap_or_default()
        } else {
            Vec::new()
        }),
        S2cMsg::TeamApplication {
            applicant,
            active: true,
        } => Some(if should_accept {
            accept_application_in(player, world, applicant).unwrap_or_default()
        } else {
            Vec::new()
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::World;
    use std::collections::HashMap;
    use tokio::sync::mpsc;

    #[test]
    fn source_auto_team_requires_current_config_and_a_running_assistant() {
        // Arrange
        let mut player = PlayerState::default();
        player.assistant_profile.config.auto_team = true;
        let mut runtime = Runtime::default();

        // Act / Assert
        assert!(!enabled(&player, Some(&runtime)));
        runtime.phase = Phase::Searching;
        assert!(enabled(&player, Some(&runtime)));
        player.assistant_profile.config.auto_team = false;
        assert!(!enabled(&player, Some(&runtime)));
        player.assistant_profile.config.auto_team = true;
        player.assistant_profile.schema_version = ASSISTANT_CONFIG_SCHEMA_VERSION - 1;
        assert!(!enabled(&player, Some(&runtime)));
    }

    #[tokio::test]
    async fn running_source_assistant_swallows_team_prompts_when_auto_team_is_disabled() {
        // Arrange: GameMain.cpp routes both commands to AutoJoinTeam whenever
        // IsRunning is true. The unchecked handler does nothing; it does not
        // fall back to the ordinary invitation/application prompt.
        let mut player = PlayerState {
            name: "助手运行者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "测试".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        player.assistant_profile.config.auto_team = false;
        let mut world = World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            crate::passability::PassabilityMap::new(),
            crate::mounts::MountCatalogue::default(),
        );
        let mut runtime = Runtime::default();
        runtime.phase = Phase::Searching;
        world
            .assistant_runtimes
            .insert(player.name.clone(), runtime);
        let world = crate::world::share(world);

        // Act
        let invitation = super::super::prepare_private_session_messages(
            &mut player,
            &world,
            S2cMsg::TeamInvitation {
                leader: "队长".into(),
                active: true,
            },
        )
        .await;
        let application = super::super::prepare_private_session_messages(
            &mut player,
            &world,
            S2cMsg::TeamApplication {
                applicant: "申请者".into(),
                active: true,
            },
        )
        .await;

        // Assert
        assert!(invitation.is_empty());
        assert!(application.is_empty());
    }

    #[tokio::test]
    async fn running_enabled_source_assistant_does_not_restore_a_rejected_team_prompt() {
        // Arrange: the source client has already routed the command away from
        // its ordinary team dialog. A stale or rejected server capability must
        // not make that local dialog appear after the fact.
        let mut player = PlayerState {
            name: "自动组队者".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "测试".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        player.assistant_profile.config.auto_team = true;
        let mut world = World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            crate::passability::PassabilityMap::new(),
            crate::mounts::MountCatalogue::default(),
        );
        let mut runtime = Runtime::default();
        runtime.phase = Phase::Searching;
        world
            .assistant_runtimes
            .insert(player.name.clone(), runtime);
        let world = crate::world::share(world);

        // Act: neither message has a matching pending capability.
        let invitation = super::super::prepare_private_session_messages(
            &mut player,
            &world,
            S2cMsg::TeamInvitation {
                leader: "不存在的队长".into(),
                active: true,
            },
        )
        .await;
        let application = super::super::prepare_private_session_messages(
            &mut player,
            &world,
            S2cMsg::TeamApplication {
                applicant: "不存在的申请者".into(),
                active: true,
            },
        )
        .await;

        // Assert
        assert!(invitation.is_empty());
        assert!(application.is_empty());
    }

    #[tokio::test]
    async fn active_invitation_is_accepted_and_projected_for_both_members() {
        // Arrange
        let leader = PlayerState {
            name: "队长".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "自动组队测试".into(),
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 100,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 100,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut player = PlayerState {
            name: "助手队员".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: leader.location.map.clone(),
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 100,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 100,
                ..Default::default()
            },
            ..Default::default()
        };
        player.assistant_profile.config.auto_team = true;
        let mut passability = crate::passability::PassabilityMap::new();
        passability.insert_test_map(&leader.location.map, 8, 8, vec![0; 64]);
        let mut world = World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            passability,
            crate::mounts::MountCatalogue::default(),
        );
        world.online.insert(leader.name.clone(), leader.clone());
        world.online.insert(player.name.clone(), player.clone());
        world.parties.create(&leader).unwrap();
        world
            .pending_party_invites
            .insert(player.name.clone(), leader.name.clone());
        let mut runtime = Runtime::default();
        runtime.phase = Phase::Searching;
        world
            .assistant_runtimes
            .insert(player.name.clone(), runtime);
        let world = crate::world::share(world);
        let invitation = S2cMsg::TeamInvitation {
            leader: leader.name.clone(),
            active: true,
        };

        // Act
        let messages =
            super::super::prepare_private_session_messages(&mut player, &world, invitation).await;

        // Assert
        assert_eq!(player.conn.party_leader, leader.name);
        assert!(matches!(
            messages.as_slice(),
            [
                S2cMsg::TeamInvitation { active: false, .. },
                S2cMsg::TeamUpdate { .. }
            ]
        ));
        let world = world.lease().await;
        assert!(!world.pending_party_invites.contains_key(&player.name));
        let party = world.parties.find_by_leader(&leader.name).unwrap();
        assert_eq!(
            party.member_names(),
            vec![leader.name.clone(), player.name.clone()]
        );
        assert_eq!(world.online[&player.name].conn.party_leader, leader.name);
    }

    #[tokio::test]
    async fn joining_a_team_introduces_distant_same_map_players_after_the_team_update() {
        // Arrange: an existing teammate moved to another map after joining;
        // the distant nonmember shares the new member's map but is not in the
        // party. Source SendSpcToTeam introduces only same-map team actors.
        let leader = PlayerState {
            name: "远处队长".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "组队地图".into(),
                x: 32,
                y: 16,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 100,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 100,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut joiner = PlayerState {
            name: "远处新队员".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: leader.location.map.clone(),
                x: 5_000,
                y: 16,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 100,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 100,
                ..Default::default()
            },
            ..Default::default()
        };
        let other_map_teammate = PlayerState {
            name: "异图旧队员".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "别图".into(),
                x: 5_000,
                y: 16,
                ..Default::default()
            },
            ..Default::default()
        };
        let nonmember = PlayerState {
            name: "远处非队员".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: leader.location.map.clone(),
                x: 5_000,
                y: 16,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut world = World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            crate::passability::PassabilityMap::new(),
            crate::mounts::MountCatalogue::default(),
        );
        world.online.insert(leader.name.clone(), leader.clone());
        world.online.insert(joiner.name.clone(), joiner.clone());
        world
            .online
            .insert(other_map_teammate.name.clone(), other_map_teammate.clone());
        world
            .online
            .insert(nonmember.name.clone(), nonmember.clone());
        world.parties.create(&leader).expect("create team");
        world
            .parties
            .accept_invite(&leader.name, &other_map_teammate)
            .expect("existing cross-map teammate");
        world
            .pending_party_invites
            .insert(joiner.name.clone(), leader.name.clone());
        let (leader_sender, mut leader_receiver) = mpsc::unbounded_channel();
        world
            .mailboxes
            .messages
            .attach(leader.name.clone(), leader_sender);
        let (other_map_sender, mut other_map_receiver) = mpsc::unbounded_channel();
        world
            .mailboxes
            .messages
            .attach(other_map_teammate.name.clone(), other_map_sender);
        let (nonmember_sender, mut nonmember_receiver) = mpsc::unbounded_channel();
        world
            .mailboxes
            .messages
            .attach(nonmember.name.clone(), nonmember_sender);
        let world = crate::world::share(world);

        // Act: source team invitation is accepted while the players remain
        // outside each other's ordinary nearby-entity rectangle.
        let joining_messages = accept(&mut joiner, &world, &leader.name)
            .await
            .expect("valid source invitation");

        // Assert: source SendTeamInfo/SendTeamMember precede reciprocal
        // SendSpcToTeam; introduction must still precede any later DoRun.
        // Neither an unrelated player nor a cross-map member is introduced.
        assert!(matches!(
            joining_messages.as_slice(),
            [S2cMsg::TeamInvitation { active: false, .. },
             S2cMsg::TeamUpdate { .. },
             S2cMsg::NpcSpawned { npc }]
                if npc.id == "entity/player/远处队长"
        ));
        assert!(matches!(
            leader_receiver.try_recv(),
            Ok(S2cMsg::TeamUpdate { .. })
        ));
        // AcceptJoinTeam sends `%s加入了队伍` before SendSpcToTeam.
        assert!(matches!(
            leader_receiver.try_recv(),
            Ok(S2cMsg::Chat { text, .. }) if text.ends_with("加入了队伍")
        ));
        assert!(matches!(
            leader_receiver.try_recv(),
            Ok(S2cMsg::NpcSpawned { npc })
                if npc.id == "entity/player/远处新队员"
        ));
        assert!(matches!(
            other_map_receiver.try_recv(),
            Ok(S2cMsg::TeamUpdate { .. })
        ));
        assert!(matches!(
            other_map_receiver.try_recv(),
            Ok(S2cMsg::Chat { text, .. }) if text.ends_with("加入了队伍")
        ));
        assert!(other_map_receiver.try_recv().is_err());
        assert!(nonmember_receiver.try_recv().is_err());
    }

    #[tokio::test]
    async fn map_entry_and_departure_reach_only_distant_teammates_on_each_respective_map() {
        // Arrange: source SendSpcLeaveMap uses the old map, while
        // SendSpcToTeam after entry uses the new map. Both supplement nearby
        // map broadcasts without admitting unrelated/cross-map observers.
        let actor = PlayerState {
            name: "跨图队长".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "旧地图".into(),
                x: 100,
                y: 100,
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 100,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 100,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let mut world = World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            crate::passability::PassabilityMap::new(),
            crate::mounts::MountCatalogue::default(),
        );
        for map in ["旧地图", "新地图"] {
            world
                .maps
                .insert(map.into(), crate::world::MapInstance::new(map.into()));
        }
        world.online.insert(actor.name.clone(), actor.clone());
        world.parties.create(&actor).expect("source party");
        let mut receivers = Vec::new();
        for (name, map, teammate) in [
            ("旧图远队友", "旧地图", true),
            ("新图远队友", "新地图", true),
            ("旧图远非队友", "旧地图", false),
        ] {
            let peer = PlayerState {
                name: name.into(),
                location: xlqy3_shared::models::PlayerLocation {
                    map: map.into(),
                    x: 5_000,
                    y: 100,
                    ..Default::default()
                },
                ..PlayerState::default()
            };
            if teammate {
                world
                    .parties
                    .accept_invite(&actor.name, &peer)
                    .expect("existing teammate");
            }
            world.online.insert(name.into(), peer);
            let (sender, receiver) = mpsc::unbounded_channel();
            world.mailboxes.messages.attach(name.into(), sender);
            receivers.push(receiver);
        }
        let (mut old_peer, mut new_peer, mut nonteam) = (
            receivers.remove(0),
            receivers.remove(0),
            receivers.remove(0),
        );
        let mut moved = actor.clone();
        moved.location.map = "新地图".into();
        moved.location.x = 200;
        let shared = crate::world::share(world);

        // Act
        super::super::TeleportPublication {
            old_map: actor.location.map.clone(),
            old_player: actor.clone(),
            player: moved,
            action: S2cMsg::NpcDespawned {
                id: crate::world::player_entity_id(&actor.name),
            },
        }
        .publish(&shared)
        .await;

        // Assert
        assert!(
            matches!(old_peer.try_recv(), Ok(S2cMsg::NpcDespawned { id })
            if id == "entity/player/跨图队长")
        );
        assert!(std::iter::from_fn(|| old_peer.try_recv().ok())
            .all(|message| matches!(message, S2cMsg::TeamUpdate { .. })));
        assert!(matches!(new_peer.try_recv(), Ok(S2cMsg::NpcSpawned { npc })
            if npc.id == "entity/player/跨图队长"));
        assert!(std::iter::from_fn(|| new_peer.try_recv().ok())
            .all(|message| matches!(message, S2cMsg::TeamUpdate { .. })));
        assert!(nonteam.try_recv().is_err());
    }

    #[tokio::test]
    async fn active_application_is_accepted_by_a_running_leader_assistant() {
        // Arrange
        let mut leader = PlayerState {
            name: "助手队长".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: "自动组队申请测试".into(),
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 100,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 100,
                ..Default::default()
            },
            ..Default::default()
        };
        leader.assistant_profile.config.auto_team = true;
        let applicant = PlayerState {
            name: "申请队员".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: leader.location.map.clone(),
                ..Default::default()
            },
            pools: xlqy3_shared::models::PlayerPools {
                life: 100,
                ..Default::default()
            },
            derived: xlqy3_shared::models::DerivedStats {
                life_max: 100,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut passability = crate::passability::PassabilityMap::new();
        passability.insert_test_map(&leader.location.map, 8, 8, vec![0; 64]);
        let mut world = World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            passability,
            crate::mounts::MountCatalogue::default(),
        );
        world.online.insert(leader.name.clone(), leader.clone());
        world
            .online
            .insert(applicant.name.clone(), applicant.clone());
        world.parties.create(&leader).unwrap();
        world
            .pending_party_applications
            .insert(leader.name.clone(), applicant.name.clone());
        let mut runtime = Runtime::default();
        runtime.phase = Phase::Searching;
        world
            .assistant_runtimes
            .insert(leader.name.clone(), runtime);
        let world = crate::world::share(world);
        let application = S2cMsg::TeamApplication {
            applicant: applicant.name.clone(),
            active: true,
        };

        // Act
        let messages =
            super::super::prepare_private_session_messages(&mut leader, &world, application).await;

        // Assert
        assert!(matches!(
            messages.as_slice(),
            [
                S2cMsg::TeamApplication { active: false, .. },
                S2cMsg::TeamUpdate { .. }
            ]
        ));
        let world = world.lease().await;
        assert!(!world.pending_party_applications.contains_key(&leader.name));
        let party = world.parties.find_by_leader(&leader.name).unwrap();
        assert_eq!(
            party.member_names(),
            vec![leader.name.clone(), applicant.name.clone()]
        );
        assert_eq!(world.online[&applicant.name].conn.party_leader, leader.name);
    }
}
