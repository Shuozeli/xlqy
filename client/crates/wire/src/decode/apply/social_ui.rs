use super::{hydrate_item_definition_ids, hydrate_userdata_definition_ids};
use super::super::open_requests;
use super::super::s2c_kind::S2cKind;
use xlqy_core::open_requests::update_open_requests;
use xlqy_core::world::*;

pub(super) fn try_apply(world: &mut WorldSnapshot, event: &S2cKind) -> Option<bool> {
    if !matches!(
        event,
        S2cKind::DialogueNode(..)
        | S2cKind::Chat(..)
        | S2cKind::TaskSnapshot(..)
        | S2cKind::TeamUpdate { .. }
        | S2cKind::TeamInvitation { .. }
        | S2cKind::TeamApplication { .. }
        | S2cKind::FriendList(..)
        | S2cKind::FriendProfile(..)
        | S2cKind::FriendInvitation { .. }
        | S2cKind::FriendRelations { .. }
        | S2cKind::GuildInfo(..)
        | S2cKind::GuildUpdate { .. }
        | S2cKind::GuildMemberDelta { .. }
        | S2cKind::GuildNoticeDelta { .. }
        | S2cKind::GuildInvitation(..)
        | S2cKind::GuildApplication(..)
        | S2cKind::GuildCommandResult(..)
        | S2cKind::Heartbeat { .. }
        | S2cKind::MapPkMode { .. }
        | S2cKind::PkUpdate { .. }
        | S2cKind::SkillList { .. }
    ) {
        return None;
    }
    Some(apply(world, event))
}

fn apply(world: &mut WorldSnapshot, event: &S2cKind) -> bool {
    match event {
        S2cKind::DialogueNode(convo) => {
            world.convo = convo.clone();
            true
        }
        S2cKind::Chat(line) => {
            if !line.from.is_empty() && world.blocked.iter().any(|entry| entry.name == line.from) {
                return false;
            }
            world.equipment_workshop.observe_system_line(&line.text);
            let mut line = line.clone();
            if let Some(item) = line.shown.as_mut().map(std::sync::Arc::make_mut) {
                hydrate_item_definition_ids(std::slice::from_mut(item), &world.item_defs);
            }
            crate::social_lines::push_line(world, line);
            true
        }
        S2cKind::TaskSnapshot(snapshot) => {
            world.quests.clone_from(&snapshot.quests);
            world.task_variables.clone_from(&snapshot.variables);
            world.task_completion_counts = Some(snapshot.completion_counts.clone());
            let taken = world
                .quests
                .iter()
                .map(|quest| quest.title.as_str())
                .collect::<std::collections::HashSet<_>>();
            for row in &mut world.task_query {
                row.taken = taken.contains(row.task.as_str());
            }
            true
        }
        S2cKind::TeamUpdate { team, userdata } => {
            world.team = team.clone();
            world.team.is_leader =
                !world.team.leader.is_empty() && world.team.leader == world.char.name;
            if !team.members.is_empty() {
                world.pending_team_invitations.clear();
            }
            if !world.team.is_leader {
                world.pending_team_applications.clear();
            }
            if let Some(userdata) = userdata {
                world.userdata = userdata.clone();
                hydrate_userdata_definition_ids(&mut world.userdata, &world.item_defs);
            }
            true
        }
        S2cKind::TeamInvitation { leader, active } => {
            let request = TeamInvitation {
                leader: leader.clone(),
            };
            update_open_requests(&mut world.pending_team_invitations, request, *active);
            true
        }
        S2cKind::TeamApplication { applicant, active } => {
            let blocked = world.blocked.iter().any(|entry| entry.name == *applicant);
            let request = TeamApplication {
                applicant: applicant.clone(),
            };
            let open = *active && !blocked;
            update_open_requests(&mut world.pending_team_applications, request, open);
            true
        }
        S2cKind::FriendList(friends) => {
            let unread = world
                .friends
                .iter()
                .map(|friend| (friend.name.as_str(), friend.unread))
                .collect::<std::collections::HashMap<_, _>>();
            world.friends = friends
                .iter()
                .cloned()
                .map(|mut friend| {
                    friend.unread = unread.get(friend.name.as_str()).copied().unwrap_or(false);
                    friend
                })
                .collect();
            true
        }
        S2cKind::FriendProfile(profile) => {
            world.userdata = profile.clone();
            hydrate_userdata_definition_ids(&mut world.userdata, &world.item_defs);
            true
        }
        S2cKind::FriendInvitation { requester, active } => {
            let request = FriendInvitation {
                requester: requester.clone(),
            };
            update_open_requests(&mut world.pending_friend_invitations, request, *active);
            true
        }
        S2cKind::FriendRelations { enemies, blocked } => {
            world.enemies = enemies.clone();
            world.blocked = blocked.clone();
            true
        }
        S2cKind::GuildInfo(guild) => {
            if guild.scope == GuildViewScope::Other {
                world.inspected_guild = Some(guild.clone());
            } else {
                let local_title = guild
                    .members
                    .iter()
                    .find(|member| member.name == world.char.name)
                    .map(|member| member.title.clone())
                    .unwrap_or_default();
                let pending_invitations = std::mem::take(&mut world.guild.pending_invitations);
                let pending_applications = std::mem::take(&mut world.guild.pending_applications);
                let last_command_result = world.guild.last_command_result.take();
                world.guild = guild.clone();
                world.guild.pending_invitations = pending_invitations;
                world.guild.pending_applications = pending_applications;
                world.guild.last_command_result = last_command_result;
                world.char.guild_name.clone_from(&world.guild.name);
                world.char.guild_title = local_title;
            }
            true
        }
        S2cKind::GuildUpdate {
            name,
            level,
            exp,
            fame,
            money,
            member_count,
        } => {
            if world.char.guild_name != *name {
                world.char.guild_title.clear();
            }
            world.guild.name.clone_from(name);
            world.char.guild_name.clone_from(name);
            world.guild.level = *level;
            world.guild.exp = *exp;
            world.guild.fame = *fame;
            world.guild.money = *money;
            world.guild.member_count = *member_count;
            true
        }
        S2cKind::GuildMemberDelta {
            guild_name,
            revision,
            kind,
            member,
            member_name,
        } => {
            if world.guild.name != *guild_name || *revision <= world.guild.revision {
                return false;
            }
            match kind {
                GuildMemberDeltaKind::Upsert => {
                    let Some(member) = member else {
                        return false;
                    };
                    if member.name == world.char.name {
                        world.char.guild_name.clone_from(guild_name);
                        world.char.guild_title.clone_from(&member.title);
                    }
                    if let Some(existing) = world
                        .guild
                        .members
                        .iter_mut()
                        .find(|existing| existing.name == member.name)
                    {
                        *existing = member.clone();
                    } else {
                        world.guild.members.push(member.clone());
                    }
                }
                GuildMemberDeltaKind::Remove => {
                    if *member_name == world.char.name {
                        world.char.guild_name.clear();
                        world.char.guild_title.clear();
                    }
                    world
                        .guild
                        .members
                        .retain(|member| member.name != *member_name);
                }
            }
            world.guild.revision = *revision;
            world.guild.member_count = world.guild.members.len() as i64;
            true
        }
        S2cKind::GuildNoticeDelta {
            guild_name,
            revision,
            kind,
            notice,
            notice_id,
        } => {
            if world.guild.name != *guild_name || *revision <= world.guild.revision {
                return false;
            }
            match kind {
                GuildNoticeDeltaKind::Upsert => {
                    let Some(notice) = notice else {
                        return false;
                    };
                    if let Some(existing) = world
                        .guild
                        .notices
                        .iter_mut()
                        .find(|existing| existing.id == notice.id)
                    {
                        *existing = notice.clone();
                    } else {
                        world.guild.notices.push(notice.clone());
                    }
                }
                GuildNoticeDeltaKind::Remove => {
                    world.guild.notices.retain(|notice| notice.id != *notice_id);
                }
            }
            world.guild.revision = *revision;
            true
        }
        S2cKind::GuildInvitation(invitation) => {
            open_requests::guild_invitation(&mut world.guild, invitation)
        }
        S2cKind::GuildApplication(application) => {
            open_requests::guild_application(&mut world.guild, application)
        }
        S2cKind::GuildCommandResult(result) => {
            open_requests::guild_result(&mut world.guild, result)
        }
        S2cKind::Heartbeat { server_time_ms, .. } => {
            world.guild.expire_capabilities_at(*server_time_ms)
        }
        S2cKind::MapPkMode { map_id, pk_mode } => {
            if *map_id != world.char.map || world.map_pk_mode == *pk_mode {
                return false;
            }
            world.map_pk_mode = *pk_mode;
            true
        }
        S2cKind::PkUpdate { pk, honor, fame, feud_lock_remaining_ms, is_red } => {
            world.char.pk_mode = (*pk).clamp(0, 2) as u8;
            world.char.honor = i64::from(*honor);
            world.char.fame = i64::from(*fame);
            world.char.feud_lock_remaining_ms = *feud_lock_remaining_ms;
            world.char.is_red = *is_red || i64::from(*honor) >= xlqy_core::pk_mode::CLIENT_RED_NAME_VALUE;
            true
        }
        S2cKind::SkillList {
            skills,
            quick_skill_ids,
        } => {
            world.skills = skills.clone();
            world.quick_skill_ids = quick_skill_ids.clone();
            true
        }
        _ => false,
    }
}
