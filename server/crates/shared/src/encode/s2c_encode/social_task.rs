//! Dialogue, task, chat, skill, team, friend, guild, and ranking S2C encoders.

use super::super::enum_maps::*;
use super::super::payload_helpers::*;
use crate::map_key::base_map_name as client_map_name;
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

fn build_dialogue_choices<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    choices: &[ModelDialogueChoice],
) -> Vec<WIPOffset<DialogueChoice<'fbb>>> {
    let mut out = Vec::with_capacity(choices.len());
    for choice in choices {
        let id = fbb.create_string(&choice.id);
        let label = fbb.create_string(&choice.label);
        let column_offsets: Vec<_> = choice
            .columns
            .iter()
            .map(|column| fbb.create_string(column))
            .collect();
        let columns = fbb.create_vector(&column_offsets);
        out.push(DialogueChoice::create(
            fbb,
            &DialogueChoiceArgs {
                id: Some(id),
                label: Some(label),
                columns: Some(columns),
                source_ordinal: choice.source_ordinal,
            },
        ));
    }
    out
}

fn build_dialogue_glyphs<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    glyphs: &[ModelDialogueGlyph],
) -> Vec<WIPOffset<DialogueGlyph<'fbb>>> {
    let mut out = Vec::with_capacity(glyphs.len());
    for glyph in glyphs {
        out.push(DialogueGlyph::create(
            fbb,
            &DialogueGlyphArgs {
                source_offset: glyph.source_offset,
                x: glyph.x,
                line: glyph.line,
                advance: glyph.advance,
                font_index: glyph.font_index,
                color_rgb: glyph.color_rgb,
            },
        ));
    }
    out
}

fn build_dialogue_pages<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    pages: &[ModelDialoguePage],
) -> Vec<WIPOffset<DialoguePage<'fbb>>> {
    let mut out = Vec::with_capacity(pages.len());
    for page in pages {
        let glyph_offsets = build_dialogue_glyphs(fbb, &page.glyphs);
        let glyphs = fbb.create_vector(&glyph_offsets);
        let plain_text = fbb.create_string(&page.plain_text);
        out.push(DialoguePage::create(
            fbb,
            &DialoguePageArgs {
                source_start: page.source_start,
                source_end: page.source_end,
                plain_text: Some(plain_text),
                glyphs: Some(glyphs),
            },
        ));
    }
    out
}

fn build_dialogue_presentation<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    presentation: &ModelDialoguePresentation,
) -> WIPOffset<DialoguePresentation<'fbb>> {
    let page_offsets = build_dialogue_pages(fbb, &presentation.pages);
    let pages = fbb.create_vector(&page_offsets);
    let speaker_text = fbb.create_string(&presentation.speaker_text);
    let resolved_portrait = fbb.create_string(&presentation.resolved_portrait);
    DialoguePresentation::create(
        fbb,
        &DialoguePresentationArgs {
            portrait_kind: GenDialoguePortraitKind(presentation.portrait_kind as u8),
            speaker_text: Some(speaker_text),
            resolved_portrait: Some(resolved_portrait),
            portrait_loaded: presentation.portrait_loaded,
            pages: Some(pages),
        },
    )
}

fn build_task_records<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    records: &[ModelTaskLifecycleRecord],
) -> Vec<WIPOffset<TaskLifecycleRecord<'fbb>>> {
    let mut out = Vec::with_capacity(records.len());
    for record in records {
        let id = fbb.create_string(&record.id);
        let title = fbb.create_string(&record.title);
        let failure_reason = fbb.create_string(&record.failure_reason);
        let task_type = fbb.create_string(&record.task_type);
        let npc_names = record
            .npc_names
            .iter()
            .map(|name| fbb.create_string(name))
            .collect::<Vec<_>>();
        let npc_names = fbb.create_vector(&npc_names);
        let requirement_text = fbb.create_string(&record.requirement_text);
        let description = fbb.create_string(&record.description);
        let reward_text = fbb.create_string(&record.reward_text);
        let activity_map = fbb.create_string(&record.activity_map);
        let hierarchy = record
            .hierarchy
            .iter()
            .map(|level| fbb.create_string(level))
            .collect::<Vec<_>>();
        let hierarchy = fbb.create_vector(&hierarchy);
        out.push(TaskLifecycleRecord::create(
            fbb,
            &TaskLifecycleRecordArgs {
                id: Some(id),
                title: Some(title),
                status: GenTaskLifecycleStatus(record.status as u8),
                step: record.step,
                cycle: record.cycle,
                completion_count: record.completion_count,
                repeatable: record.repeatable,
                failure_reason: Some(failure_reason),
                revision: record.revision,
                task_type: Some(task_type),
                npc_names: Some(npc_names),
                requirement_text: Some(requirement_text),
                description: Some(description),
                reward_text: Some(reward_text),
                activity: record.activity,
                activity_map: Some(activity_map),
                hierarchy: Some(hierarchy),
            },
        ));
    }
    out
}

fn build_task_objectives<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    objectives: &[ModelTaskObjectiveRecord],
) -> Vec<WIPOffset<TaskObjectiveRecord<'fbb>>> {
    let mut out = Vec::with_capacity(objectives.len());
    for objective in objectives {
        let id = fbb.create_string(&objective.id);
        let task_id = fbb.create_string(&objective.task_id);
        let target = fbb.create_string(&objective.target);
        out.push(TaskObjectiveRecord::create(
            fbb,
            &TaskObjectiveRecordArgs {
                id: Some(id),
                task_id: Some(task_id),
                cycle: objective.cycle,
                step: objective.step,
                kind: GenTaskObjectiveKind(objective.kind as u8),
                target: Some(target),
                required: objective.required,
                progress: objective.progress,
                complete: objective.complete,
                revision: objective.revision,
            },
        ));
    }
    out
}

fn build_task_counts<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    values: &[(String, u32)],
) -> Vec<WIPOffset<TaskCount<'fbb>>> {
    let mut out = Vec::with_capacity(values.len());
    for (key, value) in values {
        let key = fbb.create_string(key);
        out.push(TaskCount::create(
            fbb,
            &TaskCountArgs {
                key: Some(key),
                value: *value,
            },
        ));
    }
    out
}

fn build_task_values<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    values: &[(String, i32)],
) -> Vec<WIPOffset<TaskVar<'fbb>>> {
    let mut out = Vec::with_capacity(values.len());
    for (key, value) in values {
        let key = fbb.create_string(key);
        out.push(TaskVar::create(
            fbb,
            &TaskVarArgs {
                key: Some(key),
                value: *value,
            },
        ));
    }
    out
}

fn build_task_strings<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    values: &[(String, String)],
) -> Vec<WIPOffset<TaskString<'fbb>>> {
    let mut out = Vec::with_capacity(values.len());
    for (key, value) in values {
        let key = fbb.create_string(key);
        let value = fbb.create_string(value);
        out.push(TaskString::create(
            fbb,
            &TaskStringArgs {
                key: Some(key),
                value: Some(value),
            },
        ));
    }
    out
}

fn build_task_timers<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    timers: &[ModelTaskPresentationTimer],
) -> Vec<WIPOffset<TaskPresentationTimer<'fbb>>> {
    let mut out = Vec::with_capacity(timers.len());
    for timer in timers {
        let id = fbb.create_string(&timer.id);
        let task_id = fbb.create_string(&timer.task_id);
        let source_key = fbb.create_string(&timer.source_key);
        out.push(TaskPresentationTimer::create(
            fbb,
            &TaskPresentationTimerArgs {
                id: Some(id),
                task_id: Some(task_id),
                cycle: timer.cycle,
                step: timer.step,
                duration_seconds: timer.duration_seconds,
                source_key: Some(source_key),
                started_at_epoch_seconds: timer.started_at_epoch_seconds,
                deadline_epoch_seconds: timer.deadline_epoch_seconds,
                reliability_deviation: timer.reliability_deviation,
                revision: timer.revision,
            },
        ));
    }
    out
}


pub(super) fn build_s2c<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    msg: &S2cMsg,
) -> (AnyS2c, WIPOffset<UnionWIPOffset>) {
    match msg {
        S2cMsg::VisibleTaskLogDeleted { event_id, task_id } => {
            let event_id = fbb.create_string(event_id);
            let task_id = fbb.create_string(task_id);
            let inner = S2cVisibleTaskLogDeleted::create(
                fbb,
                &S2cVisibleTaskLogDeletedArgs {
                    event_id: Some(event_id),
                    task_id: Some(task_id),
                },
            );
            (AnyS2c::S2cVisibleTaskLogDeleted, inner.as_union_value())
        }
        S2cMsg::TaskPanel {
            kind,
            value,
            npc_id,
        } => {
            let value = fbb.create_string(value);
            let npc_id = fbb.create_string(npc_id);
            let inner = S2cTaskPanel::create(
                fbb,
                &S2cTaskPanelArgs {
                    kind: GenTaskPanelKind(*kind as u8),
                    value: Some(value),
                    npc_id: Some(npc_id),
                },
            );
            (AnyS2c::S2cTaskPanel, inner.as_union_value())
        }
        S2cMsg::Chat {
            channel,
            from,
            to,
            text,
        } => {
            let from_s = fbb.create_string(from);
            let to_s = fbb.create_string(to);
            let text_s = fbb.create_string(text);
            let inner = S2cChat::create(
                fbb,
                &S2cChatArgs {
                    channel: Channel(*channel),
                    from: Some(from_s),
                    to: Some(to_s),
                    text: Some(text_s),
                    item_receipt: false,
                    shown: None,
                    system_kind: SystemKind::SystemKindUnspecified,
                },
            );
            (AnyS2c::S2cChat, inner.as_union_value())
        }
        S2cMsg::ChatShown {
            channel,
            from,
            to,
            text,
            item,
        } => {
            let from_s = fbb.create_string(from);
            let to_s = fbb.create_string(to);
            let text_s = fbb.create_string(text);
            let shown = build_item_slot(fbb, item);
            let inner = S2cChat::create(
                fbb,
                &S2cChatArgs {
                    channel: Channel(*channel),
                    from: Some(from_s),
                    to: Some(to_s),
                    text: Some(text_s),
                    item_receipt: false,
                    shown: Some(shown),
                    system_kind: SystemKind::SystemKindUnspecified,
                },
            );
            (AnyS2c::S2cChat, inner.as_union_value())
        }
        S2cMsg::ItemReceived { text } => {
            let from_s = fbb.create_string("");
            let to_s = fbb.create_string("");
            let text_s = fbb.create_string(text);
            let inner = S2cChat::create(
                fbb,
                &S2cChatArgs {
                    channel: Channel(crate::chat_channel::SYSTEM),
                    from: Some(from_s),
                    to: Some(to_s),
                    text: Some(text_s),
                    item_receipt: true,
                    shown: None,
                    system_kind: SystemKind::SystemKindUnspecified,
                },
            );
            (AnyS2c::S2cChat, inner.as_union_value())
        }
        S2cMsg::SystemLine { kind, text } => {
            let from_s = fbb.create_string("");
            let to_s = fbb.create_string("");
            let text_s = fbb.create_string(text);
            let inner = S2cChat::create(
                fbb,
                &S2cChatArgs {
                    channel: Channel(crate::chat_channel::SYSTEM),
                    from: Some(from_s),
                    to: Some(to_s),
                    text: Some(text_s),
                    item_receipt: false,
                    shown: None,
                    system_kind: system_kind_to_gen(*kind),
                },
            );
            (AnyS2c::S2cChat, inner.as_union_value())
        }
        S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            npc_id,
            kind,
            speaker,
            portrait,
            text,
            choices,
            input_max_bytes,
            requires_response,
            allow_cancel,
            password_input,
            presentation,
        } => {
            let choice_offsets = build_dialogue_choices(fbb, choices);
            let choices = fbb.create_vector(&choice_offsets);
            let presentation = build_dialogue_presentation(fbb, presentation);
            let interaction_id = fbb.create_string(interaction_id);
            let node_id = fbb.create_string(node_id);
            let npc_id = fbb.create_string(npc_id);
            let speaker = fbb.create_string(speaker);
            let portrait = fbb.create_string(portrait);
            let text = fbb.create_string(text);
            let inner = S2cDialogueNode::create(
                fbb,
                &S2cDialogueNodeArgs {
                    interaction_id: Some(interaction_id),
                    node_id: Some(node_id),
                    npc_id: Some(npc_id),
                    kind: GenDialogueNodeKind(*kind as u8),
                    speaker: Some(speaker),
                    portrait: Some(portrait),
                    text: Some(text),
                    choices: Some(choices),
                    input_max_bytes: *input_max_bytes,
                    requires_response: *requires_response,
                    allow_cancel: *allow_cancel,
                    password_input: *password_input,
                    presentation: Some(presentation),
                },
            );
            (AnyS2c::S2cDialogueNode, inner.as_union_value())
        }
        S2cMsg::TaskSnapshot {
            transition_seq,
            server_time_epoch_seconds,
            records,
            objectives,
            variables,
            strings,
            source_logs,
            source_kill_counts,
            timers,
            first_inventory_counts,
        } => {
            let records = build_task_records(fbb, records);
            let records = fbb.create_vector(&records);
            let objectives = build_task_objectives(fbb, objectives);
            let objectives = fbb.create_vector(&objectives);
            let variables = build_task_values(fbb, variables);
            let variables = fbb.create_vector(&variables);
            let source_logs = build_task_values(fbb, source_logs);
            let source_logs = fbb.create_vector(&source_logs);
            let source_kill_counts = build_task_counts(fbb, source_kill_counts);
            let source_kill_counts = fbb.create_vector(&source_kill_counts);
            let strings = build_task_strings(fbb, strings);
            let strings = fbb.create_vector(&strings);
            let timers = build_task_timers(fbb, timers);
            let timers = fbb.create_vector(&timers);
            let first_inventory_counts = build_task_counts(fbb, first_inventory_counts);
            let first_inventory_counts = fbb.create_vector(&first_inventory_counts);
            let inner = S2cTaskSnapshot::create(
                fbb,
                &S2cTaskSnapshotArgs {
                    transition_seq: *transition_seq,
                    server_time_epoch_seconds: *server_time_epoch_seconds,
                    records: Some(records),
                    variables: Some(variables),
                    strings: Some(strings),
                    source_logs: Some(source_logs),
                    objectives: Some(objectives),
                    source_kill_counts: Some(source_kill_counts),
                    timers: Some(timers),
                    first_inventory_counts: Some(first_inventory_counts),
                },
            );
            (AnyS2c::S2cTaskSnapshot, inner.as_union_value())
        }
        S2cMsg::TeamUpdate {
            leader,
            members,
            exp_mode,
            item_mode,
            inspection,
        } => {
            let member_offs = build_team_members(fbb, members);
            let members_vec = fbb.create_vector(&member_offs);
            let leader_s = fbb.create_string(leader);
            let inspection = inspection
                .as_deref()
                .map(|inspection| build_team_inspection(fbb, inspection));
            let inner = S2cTeamUpdate::create(
                fbb,
                &S2cTeamUpdateArgs {
                    leader: Some(leader_s),
                    members: Some(members_vec),
                    exp_mode: *exp_mode,
                    item_mode: *item_mode,
                    inspection,
                },
            );
            (AnyS2c::S2cTeamUpdate, inner.as_union_value())
        }
        S2cMsg::TeamInvitation { leader, active } => {
            let leader = fbb.create_string(leader);
            let inner = S2cTeamInvitation::create(
                fbb,
                &S2cTeamInvitationArgs {
                    leader: Some(leader),
                    active: *active,
                },
            );
            (AnyS2c::S2cTeamInvitation, inner.as_union_value())
        }
        S2cMsg::TeamApplication { applicant, active } => {
            let applicant = fbb.create_string(applicant);
            let inner = S2cTeamApplication::create(
                fbb,
                &S2cTeamApplicationArgs {
                    applicant: Some(applicant),
                    active: *active,
                },
            );
            (AnyS2c::S2cTeamApplication, inner.as_union_value())
        }
        S2cMsg::QuestResult {
            npc_name,
            messages,
            items,
            exp,
            gold_delta,
            gold,
        } => {
            let npc_name = fbb.create_string(npc_name);
            let message_offsets: Vec<_> = messages
                .iter()
                .map(|message| fbb.create_string(message))
                .collect();
            let messages = fbb.create_vector(&message_offsets);
            let mut item_offsets = Vec::with_capacity(items.len());
            for (name, quantity) in items {
                let name = fbb.create_string(name);
                item_offsets.push(QuestItem::create(
                    fbb,
                    &QuestItemArgs {
                        name: Some(name),
                        quantity: *quantity,
                    },
                ));
            }
            let items_given = fbb.create_vector(&item_offsets);
            let inner = S2cQuestResult::create(
                fbb,
                &S2cQuestResultArgs {
                    npc_name: Some(npc_name),
                    messages: Some(messages),
                    items_given: Some(items_given),
                    exp_gained: *exp,
                    gold_delta: *gold_delta,
                    gold: *gold,
                },
            );
            (AnyS2c::S2cQuestResult, inner.as_union_value())
        }
        S2cMsg::FriendList { friends } => {
            let mut friend_offsets = Vec::with_capacity(friends.len());
            for friend in friends {
                let name = fbb.create_string(&friend.name);
                let map = fbb.create_string(client_map_name(&friend.map));
                friend_offsets.push(FriendEntry::create(
                    fbb,
                    &FriendEntryArgs {
                        name: Some(name),
                        online: friend.online,
                        map: Some(map),
                        favor: friend.favor,
                        other_favor: friend.other_favor,
                        online_client: assistant_gen::ClientKind(friend.online_client as u8),
                    },
                ));
            }
            let friends = fbb.create_vector(&friend_offsets);
            let inner = S2cFriendList::create(
                fbb,
                &S2cFriendListArgs {
                    friends: Some(friends),
                },
            );
            (AnyS2c::S2cFriendList, inner.as_union_value())
        }
        S2cMsg::FriendProfile {
            name,
            favor,
            level,
            fame,
            partner,
            profession,
            guild,
            relation,
            location,
            portrait,
            gender,
            married,
        } => {
            let name = fbb.create_string(name);
            let partner = fbb.create_string(partner);
            let profession = fbb.create_string(profession);
            let guild = fbb.create_string(guild);
            let relation = fbb.create_string(relation);
            let location = fbb.create_string(client_map_name(location));
            let inner = S2cFriendProfile::create(
                fbb,
                &S2cFriendProfileArgs {
                    name: Some(name),
                    favor: *favor,
                    level: *level,
                    fame: *fame,
                    partner: Some(partner),
                    profession: Some(profession),
                    guild: Some(guild),
                    relation: Some(relation),
                    location: Some(location),
                    portrait: *portrait,
                    gender: gender_to_gen(*gender),
                    married: *married,
                },
            );
            (AnyS2c::S2cFriendProfile, inner.as_union_value())
        }
        S2cMsg::FriendInvitation { requester, active } => {
            let requester = fbb.create_string(requester);
            let inner = S2cFriendInvitation::create(
                fbb,
                &S2cFriendInvitationArgs {
                    requester: Some(requester),
                    active: *active,
                },
            );
            (AnyS2c::S2cFriendInvitation, inner.as_union_value())
        }
        S2cMsg::FriendRelations { enemies, blocked } => {
            let enemy_offsets = enemies
                .iter()
                .map(|name| fbb.create_string(name))
                .collect::<Vec<_>>();
            let blocked_offsets = blocked
                .iter()
                .map(|name| fbb.create_string(name))
                .collect::<Vec<_>>();
            let enemies = fbb.create_vector(&enemy_offsets);
            let blocked = fbb.create_vector(&blocked_offsets);
            let inner = S2cFriendRelations::create(
                fbb,
                &S2cFriendRelationsArgs {
                    enemies: Some(enemies),
                    blocked: Some(blocked),
                },
            );
            (AnyS2c::S2cFriendRelations, inner.as_union_value())
        }
        S2cMsg::GuildInfo {
            revision,
            scope,
            name,
            master,
            level,
            exp,
            fame,
            money,
            members,
            notices,
        } => {
            let name = fbb.create_string(name);
            let master = fbb.create_string(master);
            let mut member_offsets = Vec::with_capacity(members.len());
            for member in members {
                let member_name = fbb.create_string(&member.name);
                let rank = fbb.create_string(&member.rank);
                let title = fbb.create_string(&member.title);
                member_offsets.push(GuildMemberView::create(
                    fbb,
                    &GuildMemberViewArgs {
                        name: Some(member_name),
                        rank: Some(rank),
                        title: Some(title),
                        level: member.level,
                        online: member.online,
                        contribution: member.contribution,
                        online_client: assistant_gen::ClientKind(member.online_client as u8),
                    },
                ));
            }
            let members = fbb.create_vector(&member_offsets);
            let mut notice_offsets = Vec::with_capacity(notices.len());
            for notice in notices {
                let author = fbb.create_string(&notice.author);
                let text = fbb.create_string(&notice.text);
                notice_offsets.push(assistant_gen::GuildNoticeView::create(
                    fbb,
                    &assistant_gen::GuildNoticeViewArgs {
                        id: notice.id,
                        author: Some(author),
                        text: Some(text),
                        created_at_unix_ms: notice.created_at_unix_ms,
                    },
                ));
            }
            let notices = fbb.create_vector(&notice_offsets);
            let inner = S2cGuildInfo::create(
                fbb,
                &S2cGuildInfoArgs {
                    revision: *revision,
                    scope: gen_guild_view_scope(*scope),
                    name: Some(name),
                    master: Some(master),
                    level: *level,
                    exp: *exp,
                    fame: *fame,
                    money: *money,
                    members: Some(members),
                    notices: Some(notices),
                },
            );
            (AnyS2c::S2cGuildInfo, inner.as_union_value())
        }
        S2cMsg::GuildUpdate {
            name,
            level,
            exp,
            fame,
            money,
            member_count,
        } => {
            let name = fbb.create_string(name);
            let inner = S2cGuildUpdate::create(
                fbb,
                &S2cGuildUpdateArgs {
                    name: Some(name),
                    level: *level,
                    exp: *exp,
                    fame: *fame,
                    money: *money,
                    member_count: (*member_count).try_into().unwrap_or(u32::MAX),
                },
            );
            (AnyS2c::S2cGuildUpdate, inner.as_union_value())
        }
        S2cMsg::GuildMemberDelta {
            guild_name,
            revision,
            kind,
            member,
            member_name,
        } => {
            let guild_name = fbb.create_string(guild_name);
            let member_name = fbb.create_string(member_name);
            let member = member.as_ref().map(|member| {
                let name = fbb.create_string(&member.name);
                let rank = fbb.create_string(&member.rank);
                let title = fbb.create_string(&member.title);
                GuildMemberView::create(
                    fbb,
                    &GuildMemberViewArgs {
                        name: Some(name),
                        rank: Some(rank),
                        title: Some(title),
                        level: member.level,
                        online: member.online,
                        contribution: member.contribution,
                        online_client: assistant_gen::ClientKind(member.online_client as u8),
                    },
                )
            });
            let inner = assistant_gen::S2cGuildMemberDelta::create(
                fbb,
                &assistant_gen::S2cGuildMemberDeltaArgs {
                    guild_name: Some(guild_name),
                    revision: *revision,
                    kind: gen_guild_member_delta_kind(*kind),
                    member,
                    member_name: Some(member_name),
                },
            );
            (AnyS2c::S2cGuildMemberDelta, inner.as_union_value())
        }
        S2cMsg::GuildNoticeDelta {
            guild_name,
            revision,
            kind,
            notice,
            notice_id,
        } => {
            let guild_name = fbb.create_string(guild_name);
            let notice = notice.as_ref().map(|notice| {
                let author = fbb.create_string(&notice.author);
                let text = fbb.create_string(&notice.text);
                assistant_gen::GuildNoticeView::create(
                    fbb,
                    &assistant_gen::GuildNoticeViewArgs {
                        id: notice.id,
                        author: Some(author),
                        text: Some(text),
                        created_at_unix_ms: notice.created_at_unix_ms,
                    },
                )
            });
            let inner = assistant_gen::S2cGuildNoticeDelta::create(
                fbb,
                &assistant_gen::S2cGuildNoticeDeltaArgs {
                    guild_name: Some(guild_name),
                    revision: *revision,
                    kind: gen_guild_notice_delta_kind(*kind),
                    notice,
                    notice_id: *notice_id,
                },
            );
            (AnyS2c::S2cGuildNoticeDelta, inner.as_union_value())
        }
        S2cMsg::GuildInvitation {
            request_id,
            guild_name,
            inviter,
            expires_at_unix_ms,
            guild_revision,
        } => {
            let guild_name = fbb.create_string(guild_name);
            let inviter = fbb.create_string(inviter);
            let inner = assistant_gen::S2cGuildInvitation::create(
                fbb,
                &assistant_gen::S2cGuildInvitationArgs {
                    request_id: *request_id,
                    guild_name: Some(guild_name),
                    inviter: Some(inviter),
                    expires_at_unix_ms: *expires_at_unix_ms,
                    guild_revision: *guild_revision,
                },
            );
            (AnyS2c::S2cGuildInvitation, inner.as_union_value())
        }
        S2cMsg::GuildApplication {
            request_id,
            guild_name,
            applicant,
            applicant_level,
            expires_at_unix_ms,
        } => {
            let guild_name = fbb.create_string(guild_name);
            let applicant = fbb.create_string(applicant);
            let inner = assistant_gen::S2cGuildApplication::create(
                fbb,
                &assistant_gen::S2cGuildApplicationArgs {
                    request_id: *request_id,
                    guild_name: Some(guild_name),
                    applicant: Some(applicant),
                    applicant_level: *applicant_level,
                    expires_at_unix_ms: *expires_at_unix_ms,
                },
            );
            (AnyS2c::S2cGuildApplication, inner.as_union_value())
        }
        S2cMsg::GuildCommandResult {
            client_request_id,
            operation,
            ok,
            reason,
            guild_revision,
        } => {
            let reason = fbb.create_string(reason);
            let inner = assistant_gen::S2cGuildCommandResult::create(
                fbb,
                &assistant_gen::S2cGuildCommandResultArgs {
                    client_request_id: *client_request_id,
                    operation: gen_guild_operation(*operation),
                    ok: *ok,
                    reason: Some(reason),
                    guild_revision: *guild_revision,
                },
            );
            (AnyS2c::S2cGuildCommandResult, inner.as_union_value())
        }
        S2cMsg::MarryResult {
            ok,
            partner,
            reason,
        } => {
            let partner = fbb.create_string(partner);
            let reason = fbb.create_string(reason);
            let inner = S2cMarryResult::create(
                fbb,
                &S2cMarryResultArgs {
                    ok: *ok,
                    partner: Some(partner),
                    reason: Some(reason),
                },
            );
            (AnyS2c::S2cMarryResult, inner.as_union_value())
        }
        S2cMsg::AscendResult {
            ok,
            new_class,
            reason,
        } => {
            let reason = fbb.create_string(reason);
            let inner = S2cAscendResult::create(
                fbb,
                &S2cAscendResultArgs {
                    ok: *ok,
                    new_class: GenAscensionClass(*new_class as u8),
                    reason: Some(reason),
                },
            );
            (AnyS2c::S2cAscendResult, inner.as_union_value())
        }
        S2cMsg::TopTen { category, rows } => {
            let mut row_offsets = Vec::with_capacity(rows.len());
            for row in rows {
                let item0 = fbb.create_string(&row.item0);
                let item1 = fbb.create_string(&row.item1);
                let item2 = fbb.create_string(&row.item2);
                let item3 = fbb.create_string(&row.item3);
                row_offsets.push(TopTenRow::create(
                    fbb,
                    &TopTenRowArgs {
                        item0: Some(item0),
                        item1: Some(item1),
                        item2: Some(item2),
                        item3: Some(item3),
                    },
                ));
            }
            let rows = fbb.create_vector(&row_offsets);
            let inner = S2cTopTen::create(
                fbb,
                &S2cTopTenArgs {
                    category: *category,
                    rows: Some(rows),
                },
            );
            (AnyS2c::S2cTopTen, inner.as_union_value())
        }
        _ => unreachable!("dispatched by s2c_encode::build_s2c_into"),
    }
}
