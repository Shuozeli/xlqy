mod control;

use super::*;
pub(in crate::session) use control::handle_team_control;

pub(in crate::session) async fn handle_team_invite(
    target: String,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<()> {
    // A world job (stage 3a, `session::world_job`).
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
            let target = target.trim().to_string();
            let (success, target_sender, reason) = {
                let w = &mut *job_world;
                let blocked_by_target = w.online.get(&target).is_some_and(|target_player| {
                    target_player
                        .blocked
                        .iter()
                        .any(|blocked| blocked == &player.name)
                });
                // Source InviteJoinTeam (GameServer GameMain.cpp:10428-10467):
                // the inviter must already lead a non-full team, and the
                // target is looked up on the inviter's own map. No team is
                // created implicitly; SeeTeam.cpp refuses with 请先创建队伍
                // before it ever sends the command.
                let own_party = w.parties.find_by_member(&player.name);
                let target_on_map = w
                    .online
                    .get(&target)
                    .is_some_and(|target_player| target_player.map == player.map);
                let mut reason = if target.is_empty() {
                    Some(xlqy3_shared::tr!("队伍目标不能为空").to_string())
                } else if target == player.name {
                    Some(xlqy3_shared::tr!("不能邀请自己加入队伍").to_string())
                } else if let Some(pk_reason) = pk_guards::party_join_refusal(w, player, &target) {
                    Some(pk_reason)
                } else if own_party.is_none() {
                    Some(xlqy3_shared::tr!("你还没有创建队伍").to_string())
                } else if own_party.is_some_and(|party| party.leader() != &player.name) {
                    Some(xlqy3_shared::tr!("你不是队长").to_string())
                } else if own_party.is_some_and(crate::party::XlqyPartyExt::is_full) {
                    Some(w.parties.full_text(&player.name))
                } else if !target_on_map {
                    Some(xlqy3_shared::tr!("目标玩家不在同一地图").to_string())
                } else if w.parties.find_by_member(&target).is_some() {
                    Some(xlqy3_shared::tr!("对方已经组队了").to_string())
                } else if !blocked_by_target
                    && w.pending_party_invites.is_full(&target, &player.name)
                {
                    Some(crate::world::open_requests::too_many())
                } else {
                    None
                };
                if reason.is_none()
                    && !team_request::allow(player, &target, w.simulation_clock.now())
                {
                    reason = Some(xlqy3_shared::tr!("短时间内不能重复邀请组队").to_string());
                }
                if reason.is_none() && !blocked_by_target {
                    w.open_request(RequestKind::TeamInvitation, &target, &player.name);
                }
                let target_sender = (!blocked_by_target)
                    .then(|| w.mailboxes.messages.address(&target))
                    .flatten();
                (reason.is_none(), target_sender, reason)
            };
            if success {
                if let Some(target_sender) = target_sender {
                    let _ = target_sender.send(S2cMsg::TeamInvitation {
                        leader: player.name.clone(),
                        active: true,
                    });
                }
                send!(
                    writer,
                    xlqy3_shared::chat_channel::social_line(xlqy3_shared::tr!(
                        "已向{}发送组队邀请",
                        target
                    ))
                );
            } else {
                send!(
                    writer,
                    xlqy3_shared::chat_channel::refusal(
                        reason.unwrap_or_else(|| xlqy3_shared::tr!("无法发送组队邀请").into())
                    )
                );
            }
            Ok(())
        })
    })
    .await
}

pub(in crate::session) async fn handle_team_accept(
    leader: String,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    // A world job (stage 3a, `session::world_job`).
    let mut job_out = Out::new();
    let result = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
            let writer = &mut job_out;
            match assistant_team::accept_in(player, job_world, &leader) {
                Ok(messages) => {
                    let messages = reconcile_private_session_messages_with_visibility_in(
                        player, job_world, visibility, messages,
                    );
                    write_s2c_messages(writer, &messages)?;
                }
                Err(refusal) => {
                    if let Some(reason) = refusal.reason {
                        send!(writer, xlqy3_shared::chat_channel::refusal(reason));
                    }
                    // Close the MessageTip whatever the refusal was.
                    send!(
                        writer,
                        S2cMsg::TeamInvitation {
                            leader: leader.trim().to_string(),
                            active: false,
                        }
                    );
                }
            }
            Ok(())
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

pub(in crate::session) async fn handle_team_leave(
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    // A world job (stage 3a, `session::world_job`).
    let mut job_out = Out::new();
    let result = world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
            let writer = &mut job_out;
            let result = world_job::run_in(job_world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| {
                    social_notices::leave_team_with_notices(&mut *w, &player.name)
                })
            });
            player.party_leader.clear();
            let (remaining_msg, member_names) = match result {
                Some((msg, member_names, _)) => (msg, member_names),
                None => (crate::party::dissolved_msg(), vec![]),
            };
            let w = &mut *job_world;
            w.online.insert(player.name.clone(), player.clone());
            let leader = match &remaining_msg {
                S2cMsg::TeamUpdate { leader, .. } => leader.as_str(),
                _ => "",
            };
            sync_party_online_projection(&mut *w, &member_names, leader);
            publish_private_team_update(&w, &member_names, &player.name, &remaining_msg);
            let dissolved = crate::party::dissolved_msg();
            visibility.observe_private_event(&dissolved);
            writer.push(Outgoing::Message(dissolved));
            Ok(())
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

pub(in crate::session) async fn handle_team_kick(
    target: String,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    // A world job (stage 3a, `session::world_job`).
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
            let target = target.trim().to_string();
            // Team.cpp DeleteMember: without a team the button is silent; a
            // non-leader reads 你不是队长 (client-side in the original).
            let (in_team, is_leader) = {
                let w = &mut *job_world;
                (
                    w.parties.find_by_member(&player.name).is_some(),
                    w.parties.find_by_leader(&player.name).is_some(),
                )
            };
            if in_team && !is_leader {
                send!(
                    writer,
                    xlqy3_shared::chat_channel::refusal(xlqy3_shared::tr!("你不是队长"))
                );
            } else if is_leader && target != player.name {
                let result = world_job::run_in(job_world, player, |w, job_player| {
                    world_job::with_player(w, job_player, |w, player| {
                        // KickTeamMember (GameMain.cpp:10734): the whole team,
                        // the kicked member included, reads the line first.
                        let roster = w
                            .parties
                            .find_by_leader(&player.name)
                            .filter(|party| party.slot(&target).is_some())
                            .map(crate::party::XlqyPartyExt::member_names);
                        if let Some(roster) = &roster {
                            social_notices::publish_team_notice(
                                &w,
                                roster,
                                xlqy3_shared::tr!("{}被踢出了队伍", target),
                            );
                        }
                        w.parties.kick(&player.name, &target)
                    })
                });
                if let Some((msg, member_names, _)) = result {
                    let w = &mut *job_world;
                    if let Some(target_player) = w.online.get_mut(&target) {
                        target_player.party_leader.clear();
                    }
                    let leader = match &msg {
                        S2cMsg::TeamUpdate { leader, .. } => leader.as_str(),
                        _ => "",
                    };
                    sync_party_online_projection(&mut *w, &member_names, leader);
                    publish_private_team_update(&w, &member_names, &player.name, &msg);
                    w.mailboxes
                        .messages
                        .post(&target, crate::party::dissolved_msg());
                    visibility.observe_private_event(&msg);
                    writer.push(Outgoing::Message(msg));
                }
            }
            Ok(())
        })
    })
    .await
}
