use super::*;

#[allow(clippy::too_many_arguments)]
pub(in crate::session) async fn handle_team_control(
    kind: TeamControlKind,
    target: String,
    mode: u8,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    match kind {
        TeamControlKind::Create => {
            if crate::social::is_feud_locked(player) {
                send!(
                    writer,
                    xlqy3_shared::chat_channel::refusal(xlqy3_shared::tr!("仇杀锁定期间禁止组队"))
                );
                return Ok(());
            }
            let team_msg = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| {
                    let life_max =
                        crate::effects::effective_player_stats(player, &w.data.skills).life_max;
                    let message = w.parties.create_with_life_max(player, life_max);
                    if message.is_some() {
                        sync_party_online_projection(
                            &mut *w,
                            std::slice::from_ref(&player.name),
                            &player.name,
                        );
                        w.online.insert(player.name.clone(), player.clone());
                    }
                    message
                })
            })
            .await;
            if let Some(team_msg) = team_msg {
                visibility.observe_private_event(&team_msg);
                writer.push(Outgoing::Message(team_msg));
            } else {
                // CreateTeam (GameMain.cpp:10354, Team.cpp:312-316).
                send!(
                    writer,
                    xlqy3_shared::chat_channel::refusal(xlqy3_shared::tr!("你已经组队了"))
                );
            }
        }
        TeamControlKind::RejectInvite => {
            let target = target.trim();
            let inviter_sender = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| {
                    let invited = w.pending_party_invites.close(&player.name, target);
                    w.show_next_request(RequestKind::TeamInvitation, &player.name);
                    if !invited {
                        None
                    } else {
                        let same_map = w
                            .online
                            .get(target)
                            .is_some_and(|inviter| inviter.map == player.map);
                        same_map
                            .then(|| w.mailboxes.messages.address(target))
                            .flatten()
                    }
                })
            })
            .await;
            if let Some(sender) = inviter_sender {
                let _ = sender.send(xlqy3_shared::chat_channel::social_line(xlqy3_shared::tr!(
                    "对方拒绝了你的组队邀请"
                )));
            }
            writer.push(Outgoing::Message(S2cMsg::TeamInvitation {
                leader: target.to_string(),
                active: false,
            }));
        }
        TeamControlKind::Apply => {
            let leader = target.trim().to_string();
            let (leader_sender, reason) = {
                // A world job (stage 3a, `session::world_job`).
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |job_world, player| {
                        let w = &mut *job_world;
                        let blocked_by_leader = w
                            .online
                            .get(&leader)
                            .is_some_and(|leader| leader.blocked.contains(&player.name));
                        let mut reason = if leader.is_empty() {
                            Some(xlqy3_shared::tr!("队伍目标不能为空").to_string())
                        } else if leader == player.name {
                            Some(xlqy3_shared::tr!("不能申请加入自己的队伍").to_string())
                        } else if let Some(pk_reason) =
                            pk_guards::party_join_refusal(w, player, &leader)
                        {
                            Some(pk_reason)
                        } else if w.parties.find_by_member(&player.name).is_some() {
                            Some(xlqy3_shared::tr!("你已经组队了").to_string())
                        } else if !w
                            .online
                            .get(&leader)
                            .is_some_and(|leader_player| leader_player.map == player.map)
                        {
                            Some(xlqy3_shared::tr!("目标玩家不在同一地图").to_string())
                        } else if w.parties.find_by_member(&leader).is_none() {
                            Some(xlqy3_shared::tr!("对方没有组队").to_string())
                        } else if w.parties.find_by_leader(&leader).is_none() {
                            Some(xlqy3_shared::tr!("对方不是队长").to_string())
                        } else if w
                            .parties
                            .find_by_leader(&leader)
                            .is_some_and(crate::party::XlqyPartyExt::is_full)
                        {
                            Some(w.parties.full_text(&leader))
                        } else if !blocked_by_leader
                            && w.pending_party_applications.is_full(&leader, &player.name)
                        {
                            Some(crate::world::open_requests::too_many())
                        } else {
                            None
                        };
                        if reason.is_none()
                            && !team_request::allow(player, &leader, w.simulation_clock.now())
                        {
                            reason = Some(xlqy3_shared::tr!("短时间内不能重复申请组队").to_string());
                        }
                        // Somebody on the leader's black list is told nothing.
                        let open = reason.is_none()
                            && !blocked_by_leader
                            && w.open_request(
                                RequestKind::TeamApplication,
                                &leader,
                                &player.name,
                            );
                        let sender = open
                            .then(|| w.mailboxes.messages.address(&leader))
                            .flatten();
                        (sender, reason)
                    })
                })
                .await
            };
            if let Some(sender) = leader_sender {
                let _ = sender.send(S2cMsg::TeamApplication {
                    applicant: player.name.clone(),
                    active: true,
                });
            } else if let Some(reason) = reason {
                writer.push(Outgoing::Message(xlqy3_shared::chat_channel::refusal(
                    reason,
                )));
            }
        }
        TeamControlKind::AcceptApplication => {
            let applicant = target.trim().to_string();
            match world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    assistant_team::accept_application_in(player, job_world, &applicant)
                })
            })
            .await
            {
                Ok(messages) => {
                    let messages = world_job::run(world, player, |job_world, job_player| {
                        world_job::with_player(job_world, job_player, |job_world, player| {
                            reconcile_private_session_messages_with_visibility_in(
                                player, job_world, visibility, messages,
                            )
                        })
                    })
                    .await;
                    write_s2c_messages(writer, &messages)?;
                }
                Err(refusal) => {
                    writer.push(Outgoing::Message(S2cMsg::TeamApplication {
                        applicant,
                        active: false,
                    }));
                    if let Some(reason) = refusal.reason {
                        send!(writer, xlqy3_shared::chat_channel::refusal(reason));
                    }
                }
            }
        }
        TeamControlKind::RejectApplication => {
            let applicant = target.trim().to_string();
            let applicant_sender = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| {
                    let pending = w.pending_party_applications.close(&player.name, &applicant);
                    w.show_next_request(RequestKind::TeamApplication, &player.name);
                    if pending {
                        w.mailboxes.messages.address(&applicant)
                    } else {
                        None
                    }
                })
            })
            .await;
            if let Some(sender) = applicant_sender {
                let _ = sender.send(xlqy3_shared::chat_channel::social_line(xlqy3_shared::tr!(
                    "对方拒绝了你的组队申请"
                )));
            }
            writer.push(Outgoing::Message(S2cMsg::TeamApplication {
                applicant,
                active: false,
            }));
        }
        TeamControlKind::TransferLeader => {
            let target = target.trim().to_string();
            let (result, refusal) = world_job::on_world(world, |job_world| {
                let w = &mut *job_world;
                let not_leader = non_leader_team_member(&w, &player.name);
                if not_leader {
                    (None, Some(xlqy3_shared::tr!("你不是队长")))
                } else if !w.online.contains_key(&target) {
                    let away = w.parties.is_offline_teammate(&player.name, &target);
                    let text = xlqy3_shared::tr!("对方不在线，不能当队长");
                    (None, away.then_some(text))
                } else {
                    let result = w.parties.transfer_leader(&player.name, &target);
                    if let Some((team_msg, members)) = &result {
                        sync_party_online_projection(&mut *w, members, &target);
                        publish_private_team_update(&w, members, &player.name, team_msg);
                        // TransferTeamHeader (GameMain.cpp:10752-10770).
                        social_notices::publish_team_notice(
                            &w,
                            members,
                            xlqy3_shared::tr!("{}把队长移交给了{}", player.name, target),
                        );
                    }
                    (result, None)
                }
            })
            .await;
            if let Some(text) = refusal {
                send!(writer, xlqy3_shared::chat_channel::refusal(text));
            }
            if let Some((team_msg, _)) = result {
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        player.party_leader = target;
                    })
                })
                .await;
                writer.push(Outgoing::Message(team_msg));
            }
        }
        TeamControlKind::SetExpMode => {
            let mode = match mode {
                0 => Some(PartyExpMode::Exclusive),
                1 => Some(PartyExpMode::Shared),
                _ => None,
            };
            let (result, not_leader) = if let Some(mode) = mode {
                world_job::on_world(world, |job_world| {
                    let w = &mut *job_world;
                    let not_leader = non_leader_team_member(&w, &player.name);
                    let result = w.parties.set_exp_mode(&player.name, mode);
                    if let Some((team_msg, members)) = &result {
                        publish_private_team_update(&w, members, &player.name, team_msg);
                    }
                    (result, not_leader)
                })
                .await
            } else {
                (None, false)
            };
            if not_leader {
                send!(
                    writer,
                    xlqy3_shared::chat_channel::refusal(xlqy3_shared::tr!("你不是队长"))
                );
            }
            if let Some((team_msg, _)) = result {
                writer.push(Outgoing::Message(team_msg));
            }
        }
        TeamControlKind::SetItemMode => {
            let mode = match mode {
                0 => Some(PartyItemMode::Personal),
                1 => Some(PartyItemMode::Free),
                2 => Some(PartyItemMode::RoundRobin),
                _ => None,
            };
            let (result, not_leader) = if let Some(mode) = mode {
                world_job::on_world(world, |job_world| {
                    let w = &mut *job_world;
                    let not_leader = non_leader_team_member(&w, &player.name);
                    let result = w.parties.set_item_mode(&player.name, mode);
                    if let Some((team_msg, members)) = &result {
                        publish_private_team_update(&w, members, &player.name, team_msg);
                    }
                    (result, not_leader)
                })
                .await
            } else {
                (None, false)
            };
            if not_leader {
                send!(
                    writer,
                    xlqy3_shared::chat_channel::refusal(xlqy3_shared::tr!("你不是队长"))
                );
            }
            if let Some((team_msg, _)) = result {
                writer.push(Outgoing::Message(team_msg));
            }
        }
        TeamControlKind::InspectAttributes
        | TeamControlKind::InspectEquipment
        | TeamControlKind::InspectCoordinates => {
            let target = target.trim();
            let response = {
                let w = world.lease().await;
                (|| {
                    if target.is_empty() || target == player.name {
                        return None;
                    }
                    // Source SeeState/SeeEquip (GameServer GameMain.cpp:
                    // 9483-9505) show any player on the viewer's map; only
                    // 查看座标 is a teammate-only view.
                    let party = w.parties.find_by_member(&player.name);
                    if kind == TeamControlKind::InspectCoordinates
                        && !party
                            .is_some_and(|party| crate::party::XlqyPartyExt::contains(party, target))
                    {
                        return None;
                    }
                    let target_player = w.online.get(target)?;
                    if target_player.map != player.map {
                        return None;
                    }
                    let inspection_kind = match kind {
                        TeamControlKind::InspectAttributes => TeamInspectionKind::Attributes,
                        TeamControlKind::InspectEquipment => TeamInspectionKind::Equipment,
                        TeamControlKind::InspectCoordinates => TeamInspectionKind::Coordinates,
                        _ => unreachable!(),
                    };
                    let stats =
                        crate::effects::effective_player_stats(target_player, &w.data.skills);
                    let inspection =
                        source_team_inspection(player, target_player, inspection_kind, stats);
                    // The inspection rides on the viewer's own (possibly
                    // empty) team state so the roster is never altered.
                    let mut message = party.map_or_else(
                        crate::party::dissolved_msg,
                        crate::party::XlqyPartyExt::team_update_msg,
                    );
                    if let S2cMsg::TeamUpdate {
                        inspection: response,
                        ..
                    } = &mut message
                    {
                        *response = Some(Box::new(inspection));
                    }
                    Some(message)
                })()
            };
            if let Some(response) = response {
                writer.push(Outgoing::Message(response));
            }
        }
        TeamControlKind::Unspecified => {}
    }
    Ok(())
}
