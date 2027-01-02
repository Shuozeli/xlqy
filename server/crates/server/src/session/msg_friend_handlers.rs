use super::*;
use xlqy3_shared::models::C2sMsg;

#[allow(unused_variables, clippy::too_many_arguments)]
pub(super) async fn handle(msg: C2sMsg, ctx: &mut MsgCtx<'_>) -> Result<()> {
    let origin = ctx.origin;
    let now_ms = ctx.now_ms;
    let simulation_clock = &ctx.simulation_clock;
    let player = &mut *ctx.player;
    let world = ctx.world;
    let writer = &mut *ctx.writer;
    let map_rx = &mut *ctx.map_rx;
    let visibility = &mut *ctx.visibility;
    let publications = &mut *ctx.publications;
    let teleport_publications = &mut *ctx.teleport_publications;
    let session_teleport_publications = &mut *ctx.session_teleport_publications;
    let floor_pickup_publications = &mut *ctx.floor_pickup_publications;
    let player_state_publications = &mut *ctx.player_state_publications;
    let task_dialogue_publications = &mut *ctx.task_dialogue_publications;
    let task_world_publications = &mut *ctx.task_world_publications;
    let deleted_character_counts = ctx.deleted_character_counts;
    let active_character_names = ctx.active_character_names;
    let task_database_actions = &mut *ctx.task_database_actions;

    match msg {
        C2sMsg::TeamInvite { target } => {
            Box::pin(team_handlers::handle_team_invite(
                target, player, world, writer,
            ))
            .await?;
        }
        C2sMsg::TeamAccept { leader } => {
            Box::pin(team_handlers::handle_team_accept(
                leader, player, world, writer, visibility,
            ))
            .await?;
        }
        C2sMsg::TeamLeave => {
            Box::pin(team_handlers::handle_team_leave(
                player, world, writer, visibility,
            ))
            .await?;
        }
        C2sMsg::TeamKick { target } => {
            Box::pin(team_handlers::handle_team_kick(
                target, player, world, writer, visibility,
            ))
            .await?;
        }
        C2sMsg::TeamControl { kind, target, mode } => {
            Box::pin(team_handlers::handle_team_control(
                kind, target, mode, player, world, writer, visibility,
            ))
            .await?;
        }
        C2sMsg::FriendAdd { name } => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let name = name.trim().to_string();
                    let (target_sender, reason, auto_friend_list) = {
                        let w = &mut *job_world;
                        let blocked_by_target = w.online.get(&name).is_some_and(|target_player| {
                            target_player
                                .blocked
                                .iter()
                                .any(|blocked| blocked == &player.name)
                        });
                        // `KmFriend::AddFriendPassive` (Friend.cpp:236-240): a target
                        // that already lists the requester answers 加为好友 itself.
                        let target_lists_requester = w.online.get(&name).is_some_and(|target| {
                            target.friends.iter().any(|friend| friend == &player.name)
                        });
                        let mut auto_friend_list = None;
                        let reason = if name.is_empty() {
                            Some(xlqy3_shared::tr!("好友名称不能为空").to_string())
                        } else if name == player.name {
                            Some(xlqy3_shared::tr!("不能添加自己为好友").to_string())
                        } else if player.friends.iter().any(|friend| friend == &name) {
                            Some(xlqy3_shared::tr!("对方已经在好友列表中").to_string())
                        } else if !w.mailboxes.messages.is_open(&name) {
                            Some(xlqy3_shared::tr!("目标玩家不在线").to_string())
                        } else if let Some(reason) = w.online.get(&name).and_then(|target| {
                            crate::social::friend_request_capacity_error(player, target)
                        }) {
                            Some(reason.to_string())
                        } else if !blocked_by_target && target_lists_requester {
                            set_ordinary_friend(player, &name, true);
                            w.online.insert(player.name.clone(), player.clone());
                            auto_friend_list = Some(friend_list_message(&w, player));
                            Some(xlqy3_shared::tr!("{}成为了你的好友", name))
                        } else if !blocked_by_target
                            && !w.open_request(RequestKind::Friend, &name, &player.name)
                        {
                            Some(crate::world::open_requests::too_many())
                        } else {
                            None
                        };
                        let target_sender = if reason.is_none() && !blocked_by_target {
                            w.mailboxes.messages.address(&name)
                        } else {
                            None
                        };
                        (target_sender, reason, auto_friend_list)
                    };
                    if let Some(sender) = target_sender {
                        let _ = sender.send(S2cMsg::FriendInvitation {
                            requester: player.name.clone(),
                            active: true,
                        });
                    }
                    if let Some(list) = auto_friend_list {
                        send!(writer, list);
                    }
                    send!(
                        writer,
                        S2cMsg::Chat {
                            channel: xlqy3_shared::chat_channel::SYSTEM,
                            from: String::new(),
                            to: String::new(),
                            text: reason
                                .unwrap_or_else(|| xlqy3_shared::tr!("已向{}发送好友请求", name)),
                        }
                    );
                    Ok(())
                })
            })
            .await;
            result?;
        }
        C2sMsg::FriendDecision { requester, accept } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    let requester = requester.trim().to_string();
                    let (requester_sender, own_list, requester_list, accepted) = {
                        let w = &mut *job_world;
                        let valid = w.pending_friend_invites.close(&player.name, &requester);
                        w.show_next_request(RequestKind::Friend, &player.name);
                        if !valid {
                            (None, None, None, false)
                        } else {
                            let sender = w.mailboxes.messages.address(&requester);
                            if !accept {
                                (sender, None, None, false)
                            } else {
                                if !player.friends.iter().any(|name| name == &requester)
                                    && player.friends.len() < 100
                                {
                                    set_ordinary_friend(player, &requester, true);
                                }
                                let player_name = player.name.clone();
                                if let Some(remote) = w.online.get_mut(&requester) {
                                    if !remote.friends.iter().any(|name| name == &player_name)
                                        && remote.friends.len() < 100
                                    {
                                        set_ordinary_friend(remote, &player_name, true);
                                    }
                                }
                                w.online.insert(player.name.clone(), player.clone());
                                let own = friend_list_message(&w, player);
                                let remote = w
                                    .online
                                    .get(&requester)
                                    .map(|remote| friend_list_message(&w, remote));
                                (sender, Some(own), remote, true)
                            }
                        }
                    };
                    send!(
                        writer,
                        S2cMsg::FriendInvitation {
                            requester: requester.clone(),
                            active: false,
                        }
                    );
                    if let Some(sender) = requester_sender {
                        if let Some(list) = requester_list {
                            let _ = sender.send(list);
                        }
                        let _ = sender.send(xlqy3_shared::chat_channel::social_line(if accepted {
                            xlqy3_shared::tr!("{}成为了你的好友", player.name)
                        } else {
                            xlqy3_shared::tr!("对方拒绝加你为好友").to_string()
                        }));
                    }
                    if let Some(list) = own_list {
                        writer.push(Outgoing::Message(list));
                    } else if !accepted && requester.is_empty() {
                        send!(
                            writer,
                            S2cMsg::Chat {
                                channel: xlqy3_shared::chat_channel::SYSTEM,
                                from: String::new(),
                                to: String::new(),
                                text: xlqy3_shared::tr!("没有匹配的有效好友请求").into(),
                            }
                        );
                    }
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::FriendRemove { name } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    let name = name.trim().to_string();
                    let removed = player.friends.iter().any(|friend| friend == &name);
                    set_ordinary_friend(player, &name, false);
                    let w = &mut *job_world;
                    w.online.insert(player.name.clone(), player.clone());
                    let friend_list = friend_list_message(&w, player);
                    send!(writer, friend_list);
                    if !removed {
                        send!(
                            writer,
                            S2cMsg::Chat {
                                channel: xlqy3_shared::chat_channel::SYSTEM,
                                from: String::new(),
                                to: String::new(),
                                text: xlqy3_shared::tr!("好友不在列表中").into(),
                            }
                        );
                    }
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::FriendRelationSet {
            name,
            kind,
            present,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    let name = name.trim().to_string();
                    let invalid = name.is_empty() || name == player.name;
                    let conflicts_with_friend =
                        matches!(kind, xlqy3_shared::models::FriendRelationKind::Enemy)
                            && player.friends.iter().any(|friend| friend == &name);
                    if invalid || conflicts_with_friend {
                        let text = if conflicts_with_friend {
                            xlqy3_shared::tr!("好友不能加为仇人")
                        } else {
                            xlqy3_shared::tr!("关系名称无效")
                        };
                        send!(
                            writer,
                            S2cMsg::Chat {
                                channel: xlqy3_shared::chat_channel::SYSTEM,
                                from: String::new(),
                                to: String::new(),
                                text: text.into(),
                            }
                        );
                    } else {
                        let list = match kind {
                            xlqy3_shared::models::FriendRelationKind::Enemy => &mut player.enemies,
                            xlqy3_shared::models::FriendRelationKind::Blocked => {
                                &mut player.blocked
                            }
                        };
                        if present {
                            if !list.iter().any(|entry| entry == &name) && list.len() < 100 {
                                list.push(name.clone());
                            }
                        } else {
                            list.retain(|entry| entry != &name);
                        }
                        let w = &mut *job_world;
                        w.online.insert(player.name.clone(), player.clone());
                        if player.blocked.contains(&name) {
                            w.end_requests_from(&player.name, &name);
                        }
                        send!(writer, friend_relations_message(player));
                    }
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::FriendInspect { name } => {
            let name = name.trim().to_string();
            let favor = player
                .task_state
                .source_values
                .get("好友列表")
                .and_then(|values| values.get(&name))
                .copied()
                .unwrap_or(0);
            let relation = friend_profile_relation(player, &name);
            let profile = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| {
                    player
                        .friends
                        .iter()
                        .any(|friend| friend == &name)
                        .then(|| {
                            w.mailboxes
                                .messages
                                .is_open(&name)
                                .then(|| w.online.get(&name))
                                .flatten()
                        })
                        .flatten()
                        .map(|target| S2cMsg::FriendProfile {
                            name: target.name.clone(),
                            favor,
                            level: i32::from(target.level),
                            fame: target.fame,
                            partner: target.partner.clone(),
                            profession: target.profession.display_name().to_string(),
                            guild: target.guild_name.clone(),
                            relation,
                            location: target.map.clone(),
                            portrait: i32::from(target.portrait),
                            gender: target.gender,
                            married: target.married,
                        })
                })
            })
            .await;
            if let Some(profile) = profile {
                writer.push(Outgoing::Message(profile));
            } else {
                send!(
                    writer,
                    S2cMsg::Chat {
                        channel: xlqy3_shared::chat_channel::SYSTEM,
                        from: String::new(),
                        to: String::new(),
                        text: xlqy3_shared::tr!("该好友当前不在线").into(),
                    }
                );
            }
        }
        C2sMsg::QuestionCommand { .. } => {
            // The 知识问答 / 知识竞赛 quiz was removed (2026-11-19). The schema
            // keeps C2sQuestionCommand (append-only), so a stray frame from an
            // old client is answered with a polite refusal and nothing else.
            send!(
                writer,
                S2cMsg::Chat {
                    channel: xlqy3_shared::chat_channel::SYSTEM,
                    from: String::new(),
                    to: String::new(),
                    text: crate::task_ir::QUIZ_REMOVED_NOTICE.into(),
                }
            );
        }
        C2sMsg::ScreenFadeComplete {
            interaction_id,
            fade_id,
        } => {
            Box::pin(dialogue_handlers::handle_screen_fade_complete(
                interaction_id,
                fade_id,
                player,
                world,
                writer,
                visibility,
                teleport_publications,
                session_teleport_publications,
                player_state_publications,
                task_dialogue_publications,
                task_world_publications,
                deleted_character_counts,
                active_character_names,
                task_database_actions,
            ))
            .await?;
        }
        C2sMsg::DialogueResponse {
            interaction_id,
            node_id,
            kind,
            choice_id,
            input_value,
        } => {
            Box::pin(dialogue_handlers::handle_dialogue_response(
                interaction_id,
                node_id,
                kind,
                choice_id,
                input_value,
                player,
                world,
                writer,
                visibility,
                teleport_publications,
                session_teleport_publications,
                player_state_publications,
                task_dialogue_publications,
                task_world_publications,
                deleted_character_counts,
                active_character_names,
                task_database_actions,
            ))
            .await?;
        }
        C2sMsg::TaskCommand {
            task_id,
            kind,
            expected_revision,
        } => {
            Box::pin(dialogue_handlers::handle_task_command(
                task_id,
                kind,
                expected_revision,
                player,
                world,
                writer,
                visibility,
                teleport_publications,
                session_teleport_publications,
                player_state_publications,
                task_dialogue_publications,
                task_world_publications,
                deleted_character_counts,
                active_character_names,
                task_database_actions,
            ))
            .await?;
        }
        C2sMsg::QuestAction { .. } => {
            Box::pin(dialogue_handlers::handle_quest_action(
                player, world, writer,
            ))
            .await?;
        }
        C2sMsg::ResourceAction {
            npc_id,
            interaction,
        } => {
            Box::pin(dialogue_handlers::handle_resource_action(
                npc_id,
                interaction,
                player,
                world,
                writer,
            ))
            .await?;
        }
        C2sMsg::TalkToNpc { npc_id } => {
            Box::pin(dialogue_handlers::handle_talk_to_npc(
                npc_id,
                player,
                world,
                writer,
                visibility,
                teleport_publications,
                session_teleport_publications,
                player_state_publications,
                task_dialogue_publications,
                task_world_publications,
                deleted_character_counts,
                active_character_names,
            ))
            .await?;
        }
        // ── Tier 3: Marriage ──────────────────────────────────────────────
        // The selected client has no marry/divorce packet; every relationship
        // transition is a trusted task host (MakePartner/MakeMarry/FreeMarry).
        // These legacy demo commands would bypass the source script gates.
        C2sMsg::Marry { .. } | C2sMsg::MarryAccept { .. } | C2sMsg::Divorce => {
            send!(
                writer,
                S2cMsg::MarryResult {
                    ok: false,
                    partner: String::new(),
                    reason: crate::marriage::LEGACY_COMMAND_REJECTION.into()
                }
            );
        }

        // ── Tier 3: Ascension ─────────────────────────────────────────────
        C2sMsg::Ascend { .. } => {
            // The selected Windows client has no authoritative "ascend now"
            // request. ClassType/ClassUpgrade are trusted server task hosts;
            // accepting this legacy demo command would bypass their item,
            // quest, level, path, and transaction gates.
            send!(
                writer,
                S2cMsg::AscendResult {
                    ok: false,
                    new_class: player.asc_class,
                    reason: xlqy3_shared::tr!("飞升必须通过服务器任务脚本完成").into()
                }
            );
        }

        // ── 福利 (rewards core) ──────────────────────────────────────────
        // HUD 活动 shortcut: the 活动大使 menu without walking to the NPC.
        C2sMsg::WelfareRequest {
            action: xlqy3_shared::welfare::WelfareAction::OpenAmbassador,
            key,
            ..
        } => {
            let settled = instance::refresh_tower_progress(player, world).await?;
            write_s2c_messages(writer, &settled)?;
            let mut outcome = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    crate::rewards::session::open_remote_in(player, job_world, &key)
                })
            })
            .await;
            let tower = outcome.tower.take();
            {
                let mut job_out = Out::new();
                let result = world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |job_world, player| {
                        let writer = &mut job_out;
                        write_welfare_outcome_in(player, job_world, writer, outcome)
                    })
                })
                .await;
                writer.append(&mut job_out);
                result
            }?;
            if let Some(action) = tower {
                instance::ambassador_tower_action(player, world, writer, action).await?;
            }
        }
        C2sMsg::WelfareRequest { action, tier, key } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    let outcome = crate::rewards::session::welfare_request_in(
                        player, job_world, action, tier, &key,
                    );
                    write_welfare_outcome_in(player, job_world, writer, outcome)?;
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::AfkRequest { request } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    afk_requests::request_in(player, job_world, writer, request)?;
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::MailboxRequest { action, mail_id } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    let outcome = crate::mailbox::request_in(player, job_world, action, mail_id);
                    write_welfare_outcome_in(player, job_world, writer, outcome)?;
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::V3Action {
            action,
            param_str,
            param_u64,
            min_tier,
            min_affixes,
            min_gold_affixes,
            filter,
        } => {
            v3::handle_v3_action(
                player,
                world,
                writer,
                teleport_publications,
                session_teleport_publications,
                action,
                param_str,
                param_u64,
                min_tier,
                min_affixes,
                min_gold_affixes,
                filter,
            )
            .await?;
        }

        C2sMsg::Quit => {
            let name = player.name.clone();
            world_job::on_world(world, move |world| world.quitting.insert(name)).await;
            return Err(engine_net::disconnect::ClientQuit.into());
        }
        _ => unreachable!("message routed to wrong handler module"),
    }
    Ok(())
}
