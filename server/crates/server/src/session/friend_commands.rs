use super::*;

pub(crate) async fn friend_list_snapshot(world: &SharedWorld, player: &PlayerState) -> S2cMsg {
    world_job::on_world(world, |job_world| {
        friend_list_snapshot_in(&mut *job_world, player)
    })
    .await
}

/// [`friend_list_snapshot`] on the world itself (inside a world job).
pub(crate) fn friend_list_snapshot_in(
    world: &mut crate::world::World,
    player: &PlayerState,
) -> S2cMsg {
    friend_list_message(&world, player)
}

pub(crate) fn friend_relations_snapshot(player: &PlayerState) -> S2cMsg {
    friend_relations_message(player)
}


/// Prepare one side of the original ordinary-friend relationship inside the
/// remote character's owning session.  The mutation remains private until the
/// initiating owner atomically commits both durable player rows.
pub(super) fn set_ordinary_friend(player: &mut PlayerState, name: &str, present: bool) {
    if present {
        if !player.friends.iter().any(|friend| friend == name) {
            player.friends.push(name.to_owned());
        }
        // The selected server creates `TaskState["好友列表"][name]` together
        // with the relation. It is the durable, per-character favor source.
        player
            .task_state
            .source_values
            .entry("好友列表".to_owned())
            .or_default()
            .entry(name.to_owned())
            .or_insert(0);
    } else {
        player.friends.retain(|friend| friend != name);
        let remove_section = player
            .task_state
            .source_values
            .get_mut("好友列表")
            .is_some_and(|values| {
                values.remove(name);
                values.is_empty()
            });
        if remove_section {
            player.task_state.source_values.remove("好友列表");
        }
    }
}


pub(super) async fn commit_friend_mutation(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    target_name: &str,
    present: bool,
) -> Result<bool> {
    let (has_owner, expected_account) = world_job::on_world(world, |world| {
        (
            world.mailboxes.remote_recall.address(target_name).is_some(),
            world
                .process_player_account(target_name)
                .map(str::to_string),
        )
    })
    .await;
    let (true, Some(expected_account)) = (has_owner, expected_account) else {
        if present {
            return Ok(false);
        }
        world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |_, player| {
                set_ordinary_friend(player, target_name, false)
            })
        })
        .await;
        let mut world = world.lease().await;
        world.online.insert(player.name.clone(), player.clone());
        world.snapshot_player_nonblocking(account, revision, player);
        world.answer_after_saves(std::slice::from_ref(&player.name));
        return Ok(true);
    };

    world_job::run(world, player, |world, name| -> Result<bool> {
        let reachable = world.online.contains_key(target_name)
            && world.mailboxes.remote_recall.address(target_name).is_some()
            && world.process_player_account(target_name) == Some(expected_account.as_str())
            && world.storage_revisions.contains_key(target_name);
        anyhow::ensure!(reachable, "friend owner proposal channel closed");
        let mut target = world.online[target_name].clone();
        let mut actor = world.online[name].clone();
        let has_no_room = |player: &PlayerState, friend: &str| {
            present
                && !player.friends.iter().any(|known| known == friend)
                && player.friends.len() >= 100
        };
        anyhow::ensure!(!has_no_room(&target, name), "friend list is full");
        if has_no_room(&actor, target_name) {
            return Ok(false);
        }
        set_ordinary_friend(&mut target, name, present);
        set_ordinary_friend(&mut actor, target_name, present);
        let mut rows = vec![world.rows_to_save(account, revision, &actor)];
        world.online.insert(name.to_owned(), actor);
        world.online.insert(target_name.to_owned(), target);
        rows.extend(world.changed_rows(target_name));
        world.save_together(rows);
        let list = friend_list_message(world, &world.online[target_name]);
        if let S2cMsg::FriendList { friends } = list {
            world.mailboxes.friend_list.post(
                target_name,
                crate::world::FriendListSessionEvent { friends },
            );
        }
        Ok(true)
    })
    .await
}

pub(super) async fn handle_authoritative_friend_command(
    command: C2sMsg,
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<()> {
    match command {
        C2sMsg::FriendDecision { requester, accept } => {
            let requester = requester.trim().to_string();
            let (requester_sender, valid) = {
                // A world job (stage 3a-5, `session::world_job`).
                let job_result = world_job::on_world(world, |job_world| {
                    let world = &mut *job_world;
                    let valid = world.pending_friend_invites.close(&player.name, &requester);
                    world.show_next_request(RequestKind::Friend, &player.name);
                    {
                        (
                            valid
                                .then(|| world.mailboxes.messages.address(&requester))
                                .flatten(),
                            valid,
                        )
                    }
                })
                .await;
                job_result
            };
            let accepted = valid
                && accept
                && commit_friend_mutation(account, revision, player, world, &requester, true)
                    .await?;
            send!(
                writer,
                S2cMsg::FriendInvitation {
                    requester: requester.clone(),
                    active: false,
                }
            );
            if let Some(sender) = requester_sender {
                let _ = sender.send(xlqy3_shared::chat_channel::social_line(if accepted {
                    xlqy3_shared::tr!("{}成为了你的好友", player.name)
                } else {
                    xlqy3_shared::tr!("对方拒绝加你为好友").to_string()
                }));
            }
            if accepted {
                let list = world_job::run(world, player, |world, job_player| {
                    world_job::with_player(world, job_player, |world, player| {
                        friend_list_message(&world, player)
                    })
                })
                .await;
                send!(writer, list);
                // OnAddFriendOk: the acceptor logs NewFriend locally.
                send!(
                    writer,
                    xlqy3_shared::chat_channel::social_line(xlqy3_shared::tr!(
                        "{}成为了你的好友",
                        requester
                    ))
                );
            } else if !valid || requester.is_empty() {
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
        }
        C2sMsg::FriendRemove { name } => {
            let name = name.trim().to_string();
            let removed = player.friends.iter().any(|friend| friend == &name);
            if removed {
                commit_friend_mutation(account, revision, player, world, &name, false).await?;
            }
            let list = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    if removed {
                        // DelSpcFriend (GameMain.cpp:10307-10316) pushes 删除好友
                        // to the online friend, whose client logs DelFriend.
                        world.mailboxes.messages.post(
                            &name,
                            xlqy3_shared::chat_channel::social_line(xlqy3_shared::tr!(
                                "{}已不是你的好友",
                                player.name
                            )),
                        );
                    }
                    friend_list_message(&world, player)
                })
            })
            .await;
            send!(writer, list);
            if removed {
                send!(
                    writer,
                    xlqy3_shared::chat_channel::social_line(xlqy3_shared::tr!(
                        "{}已不是你的好友",
                        name
                    ))
                );
            }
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
        }
        _ => anyhow::bail!("non-friend command reached authoritative friend handler"),
    }
    Ok(())
}

