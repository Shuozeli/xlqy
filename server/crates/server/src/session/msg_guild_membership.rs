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
        // ── Tier 3: Guild ──────────────────────────────────────────────────
        C2sMsg::GuildInspect {
            client_request_id,
            target,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut replies = Vec::new();
            let result = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| -> Result<()> {
                    // `SeeGroup` (GameMain.cpp:9507-9531) finds the target in the
                    // viewer's own map only.
                    let guild_name = if target.is_empty() || target == player.name {
                        player.guild_name.clone()
                    } else {
                        w.online
                            .get(&target)
                            .filter(|target| target.map == player.map)
                            .map(|target| target.guild_name.clone())
                            .unwrap_or_default()
                    };
                    if let Some(mut message) = w.guild_info_message(&guild_name) {
                        if target.is_empty() || target == player.name {
                            replies.push(message);
                        } else {
                            if let S2cMsg::GuildInfo { scope, members, .. } = &mut message {
                                *scope = xlqy3_shared::models::GuildViewScope::Other;
                                for member in members {
                                    member.contribution = 0;
                                }
                            }
                            replies.push(message);
                        }
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::Inspect,
                            true,
                            "",
                            w.guild_revision(),
                        ));
                    } else {
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::Inspect,
                            false,
                            xlqy3_shared::tr!("找不到帮派"),
                            w.guild_revision(),
                        ));
                    }
                    Ok(())
                })
            })
            .await;
            for reply in replies {
                send!(writer, reply);
            }
            result?;
        }
        C2sMsg::GuildCreate {
            client_request_id,
            expected_revision,
            name,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut replies = Vec::new();
            let result = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| -> Result<()> {
                    let current_revision = w.guild_revision();
                    if let Some(reason) = guild_revision_error(expected_revision, current_revision)
                    {
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::Create,
                            false,
                            reason,
                            current_revision,
                        ));
                        return Ok(());
                    }
                    let created = w.guilds.create_free(&name, player);
                    match created {
                        Ok(_) => {
                            queue_guild_projection(
                                &mut *w,
                                &player.name,
                                player.guild_name.clone(),
                                player.guild_place.clone(),
                                player.guild_title.clone(),
                            );
                            w.snapshot_guilds_nonblocking();
                            w.publish_guild_info_except(&name, &player.name);
                            let message = w
                                .guild_info_message(&name)
                                .expect("new guild must have a typed projection");
                            // CreateGroup (GameMain.cpp:8733) SendMsgToWorld.
                            let announcement = xlqy3_shared::tr!(
                                "恭喜帮派『{name}』成立了，帮主：{}",
                                player.name
                            );
                            for map in w.maps.values() {
                                map.broadcast(xlqy3_shared::chat_channel::celebration(
                                    announcement.clone(),
                                ));
                            }
                            replies.push(inventory_update(player));
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Create,
                                true,
                                "",
                                w.guild_revision(),
                            ));
                            replies.push(message);
                        }
                        Err(reason) => {
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Create,
                                false,
                                reason,
                                w.guild_revision(),
                            ));
                        }
                    }
                    Ok(())
                })
            })
            .await;
            for reply in replies {
                send!(writer, reply);
            }
            result?;
        }
        C2sMsg::GuildInvitationDecision {
            client_request_id,
            expected_revision,
            guild_name,
            decision,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut replies = Vec::new();
            let result = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| -> Result<()> {
                    let now_unix_ms = w.simulation_clock.unix_time_ms();
                    let current_revision = w.guild_revision();
                    if let Some(reason) = guild_revision_error(expected_revision, current_revision)
                    {
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::DecideInvitation,
                            false,
                            reason,
                            current_revision,
                        ));
                        return Ok(());
                    }
                    if decision == xlqy3_shared::models::GuildDecision::Reject {
                        let result = w.guilds.reject_invite(&guild_name, player, now_unix_ms);
                        if let Ok(inviter) = &result {
                            // DisagreeJoinGroup (GameMain.cpp:9722-9731): the inviter,
                            // looked up on the refuser's map, is told.
                            notify_same_map_player(
                                &w,
                                inviter,
                                &player.map,
                                xlqy3_shared::tr!("对方拒绝加入你的帮派"),
                            );
                        }
                        let (ok, reason) = match result {
                            Ok(_) => (true, String::new()),
                            Err(reason) => (false, reason),
                        };
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::DecideInvitation,
                            ok,
                            reason,
                            w.guild_revision(),
                        ));
                        return Ok(());
                    }
                    // `AgreeJoinGroup` (GameMain.cpp:9686-9693) needs the inviter on
                    // the invitee's map and joins the inviter's current guild.
                    let inviter_absent = w
                        .guilds
                        .pending_inviter(&guild_name, &player.name)
                        .is_some_and(|inviter| {
                            !w.online.get(inviter).is_some_and(|inviter| {
                                inviter.map == player.map && inviter.guild_name == guild_name
                            })
                        });
                    if inviter_absent {
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::DecideInvitation,
                            false,
                            xlqy3_shared::tr!("对方不在当前地图"),
                            current_revision,
                        ));
                        return Ok(());
                    }
                    match w.guilds.accept_invite(&guild_name, player, now_unix_ms) {
                        Ok(inviter) => {
                            queue_guild_projection(
                                &mut *w,
                                &player.name,
                                player.guild_name.clone(),
                                player.guild_place.clone(),
                                player.guild_title.clone(),
                            );
                            w.snapshot_guilds_nonblocking();
                            w.publish_guild_info_except(&guild_name, &player.name);
                            let message = w
                                .guild_info_message(&guild_name)
                                .expect("joined guild must have a typed projection");
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::DecideInvitation,
                                true,
                                "",
                                w.guild_revision(),
                            ));
                            replies.push(message);
                            // GameMain.cpp SendGroupMsg: CH_GROUP from "帮派消息",
                            // delivered to the guild's members only.
                            let notice = xlqy3_shared::chat_channel::guild_notice(
                                &guild_name,
                                xlqy3_shared::tr!("恭喜{}加入了『{}』", player.name, guild_name),
                            );
                            if let Some(guild) = w.guilds.find_by_member(&player.name) {
                                for member in guild
                                    .member_order
                                    .iter()
                                    .filter(|name| **name != player.name)
                                {
                                    w.mailboxes.messages.post(member, notice.clone());
                                }
                            }
                            replies.push(notice);
                            let _ = inviter;
                        }
                        Err(reason) => {
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::DecideInvitation,
                                false,
                                reason,
                                w.guild_revision(),
                            ));
                        }
                    }
                    Ok(())
                })
            })
            .await;
            for reply in replies {
                send!(writer, reply);
            }
            result?;
        }
        C2sMsg::GuildLeave {
            client_request_id,
            expected_revision,
            reason,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut replies = Vec::new();
            let result = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| -> Result<()> {
                    let current_revision = w.guild_revision();
                    if let Some(reason) = guild_revision_error(expected_revision, current_revision)
                    {
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::Leave,
                            false,
                            reason,
                            current_revision,
                        ));
                        return Ok(());
                    }
                    let guild_name = player.guild_name.clone();
                    match w.guilds.leave(player, &reason) {
                        Ok(_) => {
                            // LeaveGroup (GameMain.cpp:9837): the remaining members.
                            social_notices::publish_guild_notice(
                                &w,
                                &guild_name,
                                xlqy3_shared::tr!(
                                    "{}因为{}离开了『{}』",
                                    player.name,
                                    reason,
                                    guild_name
                                ),
                            );
                            w.snapshot_guilds_nonblocking();
                            w.publish_guild_info(&guild_name);
                            replies.push(empty_guild_info());
                            replies.push(S2cMsg::GoldUpdate {
                                gold: player.gold,
                                store_gold: player.store_gold,
                            });
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Leave,
                                true,
                                "",
                                w.guild_revision(),
                            ));
                        }
                        Err(reason) => {
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Leave,
                                false,
                                reason,
                                w.guild_revision(),
                            ));
                        }
                    }
                    Ok(())
                })
            })
            .await;
            for reply in replies {
                send!(writer, reply);
            }
            result?;
        }
        C2sMsg::GuildKick {
            client_request_id,
            expected_revision,
            target,
            reason,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut replies = Vec::new();
            let result = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| -> Result<()> {
                    let current_revision = w.guild_revision();
                    if let Some(reason) = guild_revision_error(expected_revision, current_revision)
                    {
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::Kick,
                            false,
                            reason,
                            current_revision,
                        ));
                        return Ok(());
                    }
                    let guild_name = player.guild_name.clone();
                    match w.guilds.kick(player, &target, &reason) {
                        Ok(_) => {
                            // KickMember (GameMain.cpp:9880): the remaining members.
                            social_notices::publish_guild_notice(
                                &w,
                                &guild_name,
                                xlqy3_shared::tr!(
                                    "{}因为{}被『{}』开除了",
                                    target,
                                    reason,
                                    guild_name
                                ),
                            );
                            queue_guild_projection(
                                &mut *w,
                                &target,
                                String::new(),
                                String::new(),
                                String::new(),
                            );
                            w.mailboxes.messages.post(&target, empty_guild_info());
                            w.snapshot_guilds_nonblocking();
                            w.publish_guild_info(&guild_name);
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Kick,
                                true,
                                "",
                                w.guild_revision(),
                            ));
                        }
                        Err(reason) => {
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Kick,
                                false,
                                reason,
                                w.guild_revision(),
                            ));
                        }
                    }
                    Ok(())
                })
            })
            .await;
            for reply in replies {
                send!(writer, reply);
            }
            result?;
        }
        C2sMsg::GuildDonate {
            client_request_id,
            expected_revision,
            gold,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut replies = Vec::new();
            let result = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| -> Result<()> {
                    let current_revision = w.guild_revision();
                    if let Some(reason) = guild_revision_error(expected_revision, current_revision)
                    {
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::Donate,
                            false,
                            reason,
                            current_revision,
                        ));
                        return Ok(());
                    }
                    let donated = if w.data.pk_rules.is_red(player) {
                        Err(xlqy3_shared::tr!("红名期间禁止捐献帮费").to_string())
                    } else if w.trading.unlocked(player) {
                        w.guilds.donate(player, gold)
                    } else {
                        Err(w.trading.explain(player))
                    };
                    match donated {
                        Ok(_) => {
                            let guild_name = player.guild_name.clone();
                            w.snapshot_guilds_nonblocking();
                            w.publish_guild_info_except(&guild_name, &player.name);
                            if let Some(message) = w.guild_info_message(&guild_name) {
                                replies.push(message);
                            }
                            replies.push(S2cMsg::GoldUpdate {
                                gold: player.gold,
                                store_gold: player.store_gold,
                            });
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Donate,
                                true,
                                "",
                                w.guild_revision(),
                            ));
                        }
                        Err(reason) => {
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Donate,
                                false,
                                reason,
                                w.guild_revision(),
                            ));
                        }
                    }
                    Ok(())
                })
            })
            .await;
            for reply in replies {
                send!(writer, reply);
            }
            result?;
        }
        C2sMsg::GuildInvite {
            client_request_id,
            expected_revision,
            target,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut replies = Vec::new();
            let result = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| -> Result<()> {
                    let now_unix_ms = w.simulation_clock.unix_time_ms();
                    let expires_at_unix_ms =
                        now_unix_ms.saturating_add(crate::guild::GUILD_CAPABILITY_TTL_MS);
                    let current_revision = w.guild_revision();
                    if let Some(reason) = guild_revision_error(expected_revision, current_revision)
                    {
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::Invite,
                            false,
                            reason,
                            current_revision,
                        ));
                        return Ok(());
                    }
                    let target_state = w.online.get(&target).cloned();
                    let Some(target_state) = target_state else {
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::Invite,
                            false,
                            xlqy3_shared::tr!("找不到该角色"),
                            w.guild_revision(),
                        ));
                        return Ok(());
                    };
                    // Source InviteJoinGroup finds the target on the inviter's map.
                    if target_state.map != player.map {
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::Invite,
                            false,
                            xlqy3_shared::tr!("对方不在当前地图"),
                            w.guild_revision(),
                        ));
                        return Ok(());
                    }
                    match w.guilds.invite(player, &target_state, expires_at_unix_ms) {
                        Ok(guild_name) => {
                            w.mailboxes.messages.post(
                                &target,
                                S2cMsg::GuildInvitation {
                                    request_id: client_request_id,
                                    guild_name,
                                    inviter: player.name.clone(),
                                    expires_at_unix_ms,
                                    guild_revision: w.guild_revision(),
                                },
                            );
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Invite,
                                true,
                                "",
                                w.guild_revision(),
                            ));
                        }
                        Err(reason) => replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::Invite,
                            false,
                            reason,
                            w.guild_revision(),
                        )),
                    }
                    Ok(())
                })
            })
            .await;
            for reply in replies {
                send!(writer, reply);
            }
            result?;
        }
        C2sMsg::GuildApply {
            client_request_id,
            expected_revision,
            officer,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut replies = Vec::new();
            let result = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| -> Result<()> {
                    let now_unix_ms = w.simulation_clock.unix_time_ms();
                    let expires_at_unix_ms =
                        now_unix_ms.saturating_add(crate::guild::GUILD_CAPABILITY_TTL_MS);
                    let current_revision = w.guild_revision();
                    let result = if let Some(reason) =
                        guild_revision_error(expected_revision, current_revision)
                    {
                        Err(reason)
                    } else {
                        let target = w
                            .online
                            .get(&officer)
                            .cloned()
                            .ok_or_else(|| xlqy3_shared::tr!("找不到该角色").to_string());
                        match target {
                            Ok(target) if target.map != player.map => {
                                Err("对方不在当前地图".into())
                            }
                            Ok(target) => w.guilds.apply(player, &target, expires_at_unix_ms),
                            Err(reason) => Err(reason),
                        }
                    };
                    match result {
                        Ok(guild_name) => {
                            w.mailboxes.messages.post(
                                &officer,
                                S2cMsg::GuildApplication {
                                    request_id: client_request_id,
                                    guild_name,
                                    applicant: player.name.clone(),
                                    applicant_level: player.level,
                                    expires_at_unix_ms,
                                },
                            );
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Apply,
                                true,
                                "",
                                w.guild_revision(),
                            ));
                        }
                        Err(reason) => replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::Apply,
                            false,
                            reason,
                            w.guild_revision(),
                        )),
                    }
                    Ok(())
                })
            })
            .await;
            for reply in replies {
                send!(writer, reply);
            }
            result?;
        }
        C2sMsg::GuildApplicationDecision {
            client_request_id,
            expected_revision,
            applicant,
            decision,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut replies = Vec::new();
            let result = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| -> Result<()> {
                    let now_unix_ms = w.simulation_clock.unix_time_ms();
                    let current_revision = w.guild_revision();
                    if let Some(reason) = guild_revision_error(expected_revision, current_revision)
                    {
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::DecideApplication,
                            false,
                            reason,
                            current_revision,
                        ));
                        return Ok(());
                    }
                    if decision == xlqy3_shared::models::GuildDecision::Reject {
                        let result = w.guilds.reject_application(player, &applicant, now_unix_ms);
                        if result.is_ok() {
                            // RefuseJoinGroup (GameMain.cpp:9639-9648): the applicant,
                            // looked up on the officer's map, is told.
                            notify_same_map_player(
                                &w,
                                &applicant,
                                &player.map,
                                xlqy3_shared::tr!("对方拒绝你加入他的帮派"),
                            );
                        }
                        let (ok, reason) = match result {
                            Ok(_) => (true, String::new()),
                            Err(reason) => (false, reason),
                        };
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::DecideApplication,
                            ok,
                            reason,
                            w.guild_revision(),
                        ));
                        return Ok(());
                    }
                    let Some(mut applicant_state) = w.online.get(&applicant).cloned() else {
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::DecideApplication,
                            false,
                            xlqy3_shared::tr!("申请人不在线"),
                            w.guild_revision(),
                        ));
                        return Ok(());
                    };
                    match w
                        .guilds
                        .accept_application(player, &mut applicant_state, now_unix_ms)
                    {
                        Ok(guild_name) => {
                            queue_guild_projection(
                                &mut *w,
                                &applicant,
                                guild_name.clone(),
                                applicant_state.guild_place,
                                applicant_state.guild_title,
                            );
                            // AcceptJoinGroup (GameMain.cpp:9635).
                            social_notices::publish_guild_notice(
                                &w,
                                &guild_name,
                                xlqy3_shared::tr!("恭喜{}加入了『{}』", applicant, guild_name),
                            );
                            w.snapshot_guilds_nonblocking();
                            w.publish_guild_info(&guild_name);
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::DecideApplication,
                                true,
                                "",
                                w.guild_revision(),
                            ));
                        }
                        Err(reason) => replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::DecideApplication,
                            false,
                            reason,
                            w.guild_revision(),
                        )),
                    }
                    Ok(())
                })
            })
            .await;
            for reply in replies {
                send!(writer, reply);
            }
            result?;
        }
        _ => unreachable!("message routed to wrong handler module"),
    }
    Ok(())
}
