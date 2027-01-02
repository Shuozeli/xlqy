use super::super::enum_maps::*;
use super::super::guild_kinds::*;
use super::super::motion_kinds::*;
use super::super::s2c_kind::S2cKind;
use super::super::snapshot_entity::lobby_character;
use super::super::snapshot_social::*;
use super::super::task_log::quests_from_task_snapshot;
use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::world::*;

pub(super) fn decode(w: p::S2cWrapper<'_>, message_kind: u8) -> S2cKind {
    match w.msg_type() {
        p::AnyS2c::S2cLoginOk => {
            let Some(login) = w.msg_as_s2c_login_ok() else {
                return S2cKind::Invalid("missing login result".into());
            };
            let chars = login
                .chars()
                .map(|values| values.iter().map(lobby_character).collect())
                .unwrap_or_else(|| Ok(Vec::new()));
            match chars {
                Ok(chars) => S2cKind::LoginOk(chars),
                Err(error) => S2cKind::Invalid(error),
            }
        }
        p::AnyS2c::S2cKick => S2cKind::Kick(
            w.msg_as_s2c_kick()
                .and_then(|kick| kick.reason())
                .unwrap_or("")
                .to_string(),
        ),
        p::AnyS2c::S2cLoginFail => S2cKind::LoginFail(
            w.msg_as_s2c_login_fail()
                .and_then(|o| o.reason())
                .unwrap_or("")
                .to_string(),
        ),
        p::AnyS2c::S2cCreateCharResult => {
            let Some(result) = w.msg_as_s2c_create_char_result() else {
                return S2cKind::Invalid("missing character creation result".into());
            };
            let character = match result.character().map(lobby_character).transpose() {
                Ok(character) => character,
                Err(error) => return S2cKind::Invalid(error),
            };
            if result.ok() && character.is_none() {
                return S2cKind::Invalid(
                    "successful character creation result omitted character".into(),
                );
            }
            S2cKind::CreateCharResult {
                ok: result.ok(),
                reason: result.reason().unwrap_or("").to_string(),
                character,
            }
        }
        p::AnyS2c::S2cDeleteCharResult => crate::lobby_link::delete_char_result(&w),
        p::AnyS2c::S2cSelectCharFail => S2cKind::SelectCharFail(
            w.msg_as_s2c_select_char_fail()
                .and_then(|o| o.reason())
                .unwrap_or("")
                .to_string(),
        ),
        p::AnyS2c::S2cDialogueNode => match w.msg_as_s2c_dialogue_node() {
            Some(node) => S2cKind::DialogueNode(dialogue_convo_from_node(node)),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cChat => match w.msg_as_s2c_chat() {
            Some(message) => S2cKind::Chat(crate::social_lines::from_wire(message)),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cTaskSnapshot => match w.msg_as_s2c_task_snapshot() {
            Some(snapshot) => S2cKind::TaskSnapshot(TaskSnapshotProjection {
                quests: quests_from_task_snapshot(snapshot),
                variables: task_variables_from_task_snapshot(snapshot),
                completion_counts: crate::assistant_tasks::completion_counts(snapshot),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cTaskPanel => match w.msg_as_s2c_task_panel() {
            Some(panel) => match task_panel_kind(panel.kind()) {
                Some(kind) => S2cKind::TaskPanel {
                    kind,
                    value: s(panel.value()),
                    npc_id: s(panel.npc_id()),
                },
                None => S2cKind::Invalid(format!("unknown task panel kind {}", panel.kind().0)),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cTopTen => crate::ranking::decode(w.msg_as_s2c_top_ten()),
        p::AnyS2c::S2cTeamUpdate => match w.msg_as_s2c_team_update() {
            Some(update) => {
                let team = team_from_update(update);
                let userdata = update.inspection().map(userdata_from_team_inspection);
                S2cKind::TeamUpdate { team, userdata }
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cTeamInvitation => match w.msg_as_s2c_team_invitation() {
            Some(invitation) => S2cKind::TeamInvitation {
                leader: s(invitation.leader()),
                active: invitation.active(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cTeamApplication => match w.msg_as_s2c_team_application() {
            Some(application) => S2cKind::TeamApplication {
                applicant: s(application.applicant()),
                active: application.active(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cFriendList => match w.msg_as_s2c_friend_list() {
            Some(list) => S2cKind::FriendList(
                list.friends()
                    .map(|friends| friends.iter().map(friend_from_live).collect())
                    .unwrap_or_default(),
            ),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cFriendProfile => match w.msg_as_s2c_friend_profile() {
            Some(profile) => S2cKind::FriendProfile(UserData {
                name: s(profile.name()),
                favor: i64::from(profile.favor()),
                level: i64::from(profile.level()),
                fame: i64::from(profile.fame()),
                partner: s(profile.partner()),
                prof: s(profile.profession()),
                guild: s(profile.guild()),
                relation: s(profile.relation()),
                location: s(profile.location()),
                portrait: i64::from(profile.portrait()),
                gender: gender(profile.gender().0),
                married: profile.married(),
                ..Default::default()
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cFriendInvitation => match w.msg_as_s2c_friend_invitation() {
            Some(invitation) => S2cKind::FriendInvitation {
                requester: s(invitation.requester()),
                active: invitation.active(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cFriendRelations => match w.msg_as_s2c_friend_relations() {
            Some(relations) => S2cKind::FriendRelations {
                enemies: relations
                    .enemies()
                    .map(|values| {
                        values
                            .iter()
                            .map(|name| FriendRow {
                                name: name.to_string(),
                                ..Default::default()
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                blocked: relations
                    .blocked()
                    .map(|values| {
                        values
                            .iter()
                            .map(|name| FriendRow {
                                name: name.to_string(),
                                ..Default::default()
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cGuildInfo => match w.msg_as_s2c_guild_info() {
            Some(info) => {
                let members: Vec<GuildMember> = info
                    .members()
                    .map(|members| {
                        members
                            .iter()
                            .map(|member| GuildMember {
                                name: s(member.name()),
                                rank: s(member.rank()),
                                title: s(member.title()),
                                level: i64::from(member.level()),
                                online: member.online(),
                                contribution: member.contribution(),
                                online_client: xlqy_core::OnlineClient::from_wire(
                                    member.online_client().0,
                                ),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let notices = info
                    .notices()
                    .map(|notices| {
                        notices
                            .iter()
                            .map(|notice| GuildNotice {
                                id: notice.id(),
                                author: s(notice.author()),
                                text: s(notice.text()),
                                created_at_unix_ms: notice.created_at_unix_ms(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let Some(scope) = guild_view_scope(info.scope()) else {
                    return S2cKind::Invalid(format!(
                        "unknown guild view scope {}",
                        info.scope().0
                    ));
                };
                S2cKind::GuildInfo(GuildSnap {
                    revision: info.revision(),
                    scope,
                    name: s(info.name()),
                    master: s(info.master()),
                    level: i64::from(info.level()),
                    exp: info.exp(),
                    fame: i64::from(info.fame()),
                    money: info.money(),
                    member_count: members.len() as i64,
                    members,
                    notices,
                    pending_invitations: Vec::new(),
                    pending_applications: Vec::new(),
                    last_command_result: None,
                })
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cGuildMemberDelta => match w.msg_as_s2c_guild_member_delta() {
            Some(delta) => {
                let Some(kind) = guild_member_delta_kind(delta.kind()) else {
                    return S2cKind::Invalid(format!(
                        "unknown guild member delta kind {}",
                        delta.kind().0
                    ));
                };
                let member = delta.member().map(|member| GuildMember {
                    name: s(member.name()),
                    rank: s(member.rank()),
                    title: s(member.title()),
                    level: i64::from(member.level()),
                    online: member.online(),
                    contribution: member.contribution(),
                    online_client: xlqy_core::OnlineClient::from_wire(member.online_client().0),
                });
                S2cKind::GuildMemberDelta {
                    guild_name: s(delta.guild_name()),
                    revision: delta.revision(),
                    kind,
                    member,
                    member_name: s(delta.member_name()),
                }
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cGuildNoticeDelta => match w.msg_as_s2c_guild_notice_delta() {
            Some(delta) => {
                let Some(kind) = guild_notice_delta_kind(delta.kind()) else {
                    return S2cKind::Invalid(format!(
                        "unknown guild notice delta kind {}",
                        delta.kind().0
                    ));
                };
                let notice = delta.notice().map(|notice| GuildNotice {
                    id: notice.id(),
                    author: s(notice.author()),
                    text: s(notice.text()),
                    created_at_unix_ms: notice.created_at_unix_ms(),
                });
                S2cKind::GuildNoticeDelta {
                    guild_name: s(delta.guild_name()),
                    revision: delta.revision(),
                    kind,
                    notice,
                    notice_id: delta.notice_id(),
                }
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cGuildInvitation => match w.msg_as_s2c_guild_invitation() {
            Some(invitation) => S2cKind::GuildInvitation(GuildInvitation {
                request_id: invitation.request_id(),
                guild_name: s(invitation.guild_name()),
                inviter: s(invitation.inviter()),
                expires_at_unix_ms: invitation.expires_at_unix_ms(),
                guild_revision: invitation.guild_revision(),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cGuildApplication => match w.msg_as_s2c_guild_application() {
            Some(application) => S2cKind::GuildApplication(GuildApplication {
                request_id: application.request_id(),
                guild_name: s(application.guild_name()),
                applicant: s(application.applicant()),
                applicant_level: i64::from(application.applicant_level()),
                expires_at_unix_ms: application.expires_at_unix_ms(),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cGuildCommandResult => match w.msg_as_s2c_guild_command_result() {
            Some(result) => {
                let Some(operation) = guild_operation(result.operation()) else {
                    return S2cKind::Invalid(format!(
                        "unknown guild operation {}",
                        result.operation().0
                    ));
                };
                S2cKind::GuildCommandResult(GuildCommandResult {
                    client_request_id: result.client_request_id(),
                    operation,
                    ok: result.ok(),
                    reason: s(result.reason()),
                    guild_revision: result.guild_revision(),
                })
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cGuildUpdate => match w.msg_as_s2c_guild_update() {
            Some(update) => S2cKind::GuildUpdate {
                name: s(update.name()),
                level: i64::from(update.level()),
                exp: update.exp(),
                fame: i64::from(update.fame()),
                money: update.money(),
                member_count: i64::from(update.member_count()),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cMapPkMode => match w.msg_as_s2c_map_pk_mode() {
            Some(change) => S2cKind::MapPkMode {
                map_id: s(change.map_id()),
                pk_mode: change.pk_mode(),
            },
            None => S2cKind::Invalid("missing map PK mode".into()),
        },
        p::AnyS2c::S2cResourceError => match w.msg_as_s2c_resource_error() {
            Some(error) => {
                let map = error.map().unwrap_or("");
                match resource_error_kind(error.kind()) {
                    Some(kind)
                        if error.request_id() != 0 && !map.is_empty() && map.len() <= 128 =>
                    {
                        S2cKind::ResourceError {
                            request_id: error.request_id(),
                            map: map.to_owned(),
                            kind,
                        }
                    }
                    _ => S2cKind::Invalid("invalid resource error correlation".into()),
                }
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cPkUpdate => match w.msg_as_s2c_pk_update() {
            Some(u) => S2cKind::PkUpdate { pk: u.pk(), honor: u.honor(), fame: u.fame(), feud_lock_remaining_ms: u.feud_lock_remaining_ms(), is_red: u.is_red() },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cScreenFade => match w.msg_as_s2c_screen_fade() {
            Some(fade) => S2cKind::ScreenFade(ScreenFade {
                interaction_id: s(fade.interaction_id()),
                fade_id: s(fade.fade_id()),
                sequence: s(fade.sequence()),
                from_level: fade.from_level(),
                target_level: fade.target_level(),
                step_ms: fade.step_ms(),
                first_step_immediate: fade.first_step_immediate(),
                requires_completion: fade.requires_completion(),
            }),
            None => S2cKind::Other(message_kind),
        },
        _ => S2cKind::Other(message_kind),
    }
}
