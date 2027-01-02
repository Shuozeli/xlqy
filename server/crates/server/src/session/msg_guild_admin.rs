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
        C2sMsg::GuildPublishNotice {
            client_request_id,
            expected_revision,
            text,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut replies = Vec::new();
            let result = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| -> Result<()> {
                    let current_revision = w.guild_revision();
                    let result = guild_revision_error(expected_revision, current_revision)
                        .map_or_else(|| w.guilds.publish_notice(player, &text, now_ms), Err);
                    match result {
                        Ok(_) => {
                            let guild_name = player.guild_name.clone();
                            w.snapshot_guilds_nonblocking();
                            w.publish_guild_info(&guild_name);
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::PublishNotice,
                                true,
                                "",
                                w.guild_revision(),
                            ));
                        }
                        Err(reason) => replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::PublishNotice,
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
        C2sMsg::GuildDeleteNotice {
            client_request_id,
            expected_revision,
            notice_id,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut replies = Vec::new();
            let result = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| -> Result<()> {
                    let current_revision = w.guild_revision();
                    let result = guild_revision_error(expected_revision, current_revision)
                        .map_or_else(|| w.guilds.delete_notice(player, notice_id), Err);
                    match result {
                        Ok(()) => {
                            let guild_name = player.guild_name.clone();
                            w.snapshot_guilds_nonblocking();
                            w.publish_guild_info(&guild_name);
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::DeleteNotice,
                                true,
                                "",
                                w.guild_revision(),
                            ));
                        }
                        Err(reason) => replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::DeleteNotice,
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
        C2sMsg::GuildAssignRank {
            client_request_id,
            expected_revision,
            target,
            rank,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut replies = Vec::new();
            let result = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| -> Result<()> {
                    let current_revision = w.guild_revision();
                    let result = guild_revision_error(expected_revision, current_revision)
                        .map_or_else(|| w.guilds.assign_rank(player, &target, &rank), Err);
                    match result {
                        Ok(()) => {
                            let guild_name = player.guild_name.clone();
                            let retained_title = w
                                .online
                                .get(&target)
                                .map(|member| member.guild_title.clone())
                                .unwrap_or_default();
                            // AssignGroupPlace (GameMain.cpp:9763).
                            social_notices::publish_guild_notice(
                                &w,
                                &guild_name,
                                xlqy3_shared::tr!("{}的帮派职位任命为『{}』", target, rank),
                            );
                            queue_guild_projection(
                                &mut *w,
                                &target,
                                guild_name.clone(),
                                rank,
                                retained_title,
                            );
                            w.snapshot_guilds_nonblocking();
                            w.publish_guild_info(&guild_name);
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::AssignRank,
                                true,
                                "",
                                w.guild_revision(),
                            ));
                        }
                        Err(reason) => replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::AssignRank,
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
        C2sMsg::GuildAssignTitle {
            client_request_id,
            expected_revision,
            target,
            title,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut replies = Vec::new();
            let result = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| -> Result<()> {
                    let current_revision = w.guild_revision();
                    let result = guild_revision_error(expected_revision, current_revision)
                        .map_or_else(|| w.guilds.assign_title(player, &target, &title), Err);
                    match result {
                        Ok(()) => {
                            let guild_name = player.guild_name.clone();
                            // `GameMain.cpp:10072` keeps `Spc->m_Title` equal to the member
                            // row's 称号, and `SetSpcTitle` repaints the actor label. The
                            // 职位 is untouched by a 称号 edit.
                            let retained_place = w
                                .online
                                .get(&target)
                                .map(|member| member.guild_place.clone())
                                .unwrap_or_default();
                            // AssignGroupTitle (GameMain.cpp:9795).
                            social_notices::publish_guild_notice(
                                &w,
                                &guild_name,
                                xlqy3_shared::tr!("{}的帮派称号改为『{}』", target, title),
                            );
                            queue_guild_projection(
                                &mut *w,
                                &target,
                                guild_name.clone(),
                                retained_place,
                                title.clone(),
                            );
                            w.snapshot_guilds_nonblocking();
                            w.publish_guild_info(&guild_name);
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::AssignTitle,
                                true,
                                "",
                                w.guild_revision(),
                            ));
                        }
                        Err(reason) => replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::AssignTitle,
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
        C2sMsg::GuildTransferMaster {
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
                            xlqy3_shared::models::GuildOperation::TransferMaster,
                            false,
                            reason,
                            current_revision,
                        ));
                        return Ok(());
                    }
                    // Source TransferMaster: master and self checks precede the
                    // same-map lookup.
                    if let Err(reason) = w.guilds.check_transfer_actor(player, &target, &reason) {
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::TransferMaster,
                            false,
                            reason,
                            current_revision,
                        ));
                        return Ok(());
                    }
                    let Some(mut target_state) = w.online.get(&target).cloned() else {
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::TransferMaster,
                            false,
                            xlqy3_shared::tr!("你要传位的人不在身边"),
                            current_revision,
                        ));
                        return Ok(());
                    };
                    if target_state.map != player.map {
                        replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::TransferMaster,
                            false,
                            xlqy3_shared::tr!("你要传位的人不在身边"),
                            current_revision,
                        ));
                        return Ok(());
                    }
                    match w.guilds.transfer_master(player, &mut target_state, &reason) {
                        Ok(()) => {
                            let guild_name = player.guild_name.clone();
                            let retained_title = w
                                .online
                                .get(&target)
                                .map(|member| member.guild_title.clone())
                                .unwrap_or_default();
                            queue_guild_projection(
                                &mut *w,
                                &target,
                                guild_name.clone(),
                                "帮主".into(),
                                retained_title,
                            );
                            if let Some(online) = w.online.get_mut(&player.name) {
                                online.guild_place = xlqy3_shared::tr!("帮众").into();
                            }
                            // TransferMaster (GameMain.cpp:9934).
                            social_notices::publish_guild_notice(
                                &w,
                                &guild_name,
                                xlqy3_shared::tr!(
                                    "{}因为{}把{}的帮主之位传给{}",
                                    player.name,
                                    reason,
                                    guild_name,
                                    target
                                ),
                            );
                            w.snapshot_guilds_nonblocking();
                            w.publish_guild_info(&guild_name);
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::TransferMaster,
                                true,
                                "",
                                w.guild_revision(),
                            ));
                        }
                        Err(reason) => replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::TransferMaster,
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
        C2sMsg::GuildDissolve {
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
                            xlqy3_shared::models::GuildOperation::Dissolve,
                            false,
                            reason,
                            current_revision,
                        ));
                        return Ok(());
                    }
                    let dissolved_guild = player.guild_name.clone();
                    match w.guilds.dissolve(player, &reason) {
                        Ok(members) => {
                            // DismissGroup (GameMain.cpp:9951) SendMsgToWorld.
                            pvp::celebrate_to_world(
                                &mut *w,
                                xlqy3_shared::tr!(
                                    "帮主{}因为{}把{}解散了",
                                    player.name,
                                    reason,
                                    dissolved_guild
                                ),
                            );
                            for member_name in members {
                                if member_name == player.name {
                                    continue;
                                }
                                queue_guild_projection(
                                    &mut *w,
                                    &member_name,
                                    String::new(),
                                    String::new(),
                                    String::new(),
                                );
                                w.mailboxes.messages.post(&member_name, empty_guild_info());
                            }
                            player.guild_name.clear();
                            player.guild_place.clear();
                            if let Some(online) = w.online.get_mut(&player.name) {
                                online.guild_name.clear();
                                online.guild_place.clear();
                            }
                            w.snapshot_guilds_nonblocking();
                            replies.push(empty_guild_info());
                            replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Dissolve,
                                true,
                                "",
                                w.guild_revision(),
                            ));
                        }
                        Err(reason) => replies.push(guild_command_result(
                            client_request_id,
                            xlqy3_shared::models::GuildOperation::Dissolve,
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
