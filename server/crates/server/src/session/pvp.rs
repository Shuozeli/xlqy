//! Session halves of a player kill (切磋 / 仇杀, docs/design/pvp-duel-vendetta.md).
//!
//! The victim's session settles the death (`session::advance_pvp_hit`) and
//! publishes the source notices. The killer's criminal score belongs to the
//! killer's own row, so it arrives here as a private `PvpKillCredit`, the
//! analogue of `AddSpcHonor(Mpc, 1)` (GameServer GameMain.cpp:6433-6458).

use super::{
    cancel_pending_skill_cast, player_action_result, state_update_with, write_s2c_messages,
    SessionTeleportPublication, TeleportPublication,
};
use crate::session::Out;
use crate::world::{PvpKillCredit, SessionVisibility, SharedWorld, World};
use anyhow::Result;
use xlqy3_shared::chat_channel;
use xlqy3_shared::models::{ActionKind, ActionResultKind, PlayerState, S2cMsg};

/// Source `SendMsgToWorld` (urgent world alert): one system line on every loaded map.
pub(crate) fn announce_to_world(world: &mut World, text: String) {
    world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::announcement(text)]);
}

/// Player-triggered celebration broadcast (`SystemLineKind::Celebration`).
pub(crate) fn celebrate_to_world(world: &mut World, text: String) {
    world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::celebration(text)]);
}

/// Source kill notices of the hostile death branch (GameMain.cpp:5061-5083):
/// the victim's online friends (`SendFriendMsg`), the victim's team
/// (`SendTeamMsg`, every member) and guild (`SendGroupMsg`, every member).
/// The victim's own `你被『X』杀死了` line is returned by the caller.
pub(crate) fn publish_kill_notices(world: &World, victim: &PlayerState, killer: &str) {
    let send = |name: &str, message: &S2cMsg| {
        world.mailboxes.messages.post(name, message.clone());
    };
    let friend_notice = chat_channel::social_line(xlqy3_shared::tr!(
        "你的好友『{}』被『{}』杀死了",
        victim.name,
        killer
    ));
    for friend in &victim.friends {
        send(friend, &friend_notice);
    }
    if let Some(party) = world.parties.find_by_member(&victim.name) {
        let team_notice = S2cMsg::Chat {
            channel: chat_channel::TEAM,
            from: chat_channel::TEAM_NOTICE_SENDER.into(),
            to: String::new(),
            text: xlqy3_shared::tr!("你的队友『{}』被『{}』杀死了", victim.name, killer).into(),
        };
        for member in party.members() {
            send(&member.id, &team_notice);
        }
    }
    if !victim.guild_name.is_empty() {
        if let Some(guild) = world.guilds.guilds.get(&victim.guild_name) {
            let guild_notice = chat_channel::guild_notice(
                &guild.name,
                xlqy3_shared::tr!("本门『{}』被『{}』杀死了", victim.name, killer),
            );
            for member in &guild.member_order {
                send(member, &guild_notice);
            }
        }
    }
}

/// Apply the killer's `AddSpcHonor(Mpc, 1)`: broadcast the new score
/// (`NM_SPC_HONOR`), announce 通缉 above 20, and at the configured
/// `自动流放数值` exile the killer for `honor / 4` hours, moving a live killer
/// to the `[流放]` point (`SendSpcToPrison` → `SpcGotoReturnMap`).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn deliver_kill_credit(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
    credit: PvpKillCredit,
) -> Result<()> {
    let mut job_out = Out::new();
    let result = crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            let writer = &mut job_out;
            deliver_kill_credit_in(
                account, revision, player, job_world, writer, map_rx, visibility, credit,
            )
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

/// [`deliver_kill_credit`] on the world itself (inside a world job).
pub(crate) fn deliver_kill_credit_in(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
    visibility: &mut SessionVisibility,
    credit: PvpKillCredit,
) -> Result<()> {
    if credit.killer != player.name || credit.honor == 0 {
        return Ok(());
    }
    let before = player.clone();
    let (rules, map_pk_mode, prison_map) = {
        let w = &mut *world;
        (
            w.data.pk_rules,
            w.maps.get(&player.map).map_or(1, |map| map.pk_mode),
            w.data
                .source_portals
                .resolve_script_map(crate::social::PRISON_MAP)
                .map(str::to_string),
        )
    };
    let change = crate::social::add_honor(player, credit.honor, &rules);
    let mut world_texts = Vec::new();
    let mut moved = false;
    if let Some(hours) = change.prison_hours {
        crate::social::apply_prison(player, hours);
        if !player.dead {
            if let Some(map_id) = prison_map {
                // `SpcGotoReturnMap` saves the fight map on a mode-1 map.
                if map_pk_mode == 1 {
                    player.fight_map = player.map.clone();
                    player.fight_x = player.x;
                    player.fight_y = player.y;
                }
                cancel_pending_skill_cast(player);
                crate::session::stand_after_enter_map(player);
                crate::movement::reset_run(player);
                crate::session::clear_basic_attack(player);
                player.pending_resource_action = None;
                player.pending_item_use = None;
                player.map = map_id;
                player.x = crate::social::PRISON_X;
                player.y = crate::social::PRISON_Y;
                moved = true;
            }
        }
        world_texts.push(
            xlqy3_shared::tr!("『{}』因杀人过多被系统流放{}小时", player.name, hours).to_string(),
        );
    }

    let mut messages = Vec::new();
    let mut session_publication = None;
    let mut world_publication = None;
    if moved {
        messages.extend(crate::world::task_dialogues::end_for_travel(world, player));
        let (view, npcs, items, pk_mode, destination_rx, portals) = {
            let w = &mut *world;
            w.ensure_map_populated(&player.map);
            w.snapshot_player_nonblocking(account, revision, player);
            let map = w
                .maps
                .get(&player.map)
                .ok_or_else(|| anyhow::anyhow!("prison map is not loaded"))?;
            (
                w.client_view(&player.map, player.x, player.y),
                w.visible_entities_at(&player.map, player.x, player.y, &player.name),
                w.visible_floor_items_at(&player.map, player.x, player.y),
                map.pk_mode,
                Some(map.subscribe()),
                w.data.source_portals.portal_markers(&player.map),
            )
        };
        let action = player_action_result(
            player,
            ActionKind::Teleport,
            ActionResultKind::Accepted,
            "prison",
            "",
            player.x,
            player.y,
            "",
            0,
            &player.map,
            "",
        );
        let enter_map = S2cMsg::EnterMap {
            map_id: player.map.clone(),
            x: player.x,
            y: player.y,
            direction: Some(player.move_direction),
            npcs: npcs.clone(),
            items: items.clone(),
            pk_mode,
            portals,
        };
        let motion_plans = super::npc_motion::plans_in(world, &player.map, &enter_map);
        messages.push(action.clone());
        messages.push(enter_map);
        messages.extend(motion_plans);
        session_publication = Some(SessionTeleportPublication {
            map_rx: destination_rx,
            visibility: SessionVisibility::new_with_items(
                &player.name,
                &player.map,
                view,
                &npcs,
                &items,
            ),
        });
        world_publication = Some(TeleportPublication {
            old_map: before.map.clone(),
            old_player: before.clone(),
            player: player.clone(),
            action,
        });
    } else {
        let w = &mut *world;
        w.snapshot_player_nonblocking(account, revision, player);
        if w.online.contains_key(&player.name) {
            w.online.insert(player.name.clone(), player.clone());
        }
    }
    messages.push(rules.pk_update_msg(player));
    messages.push(state_update_with(player, &world.data));
    let write_result = write_s2c_messages(writer, &messages);
    if let Some(publication) = session_publication {
        publication.publish(map_rx, visibility);
    }
    if let Some(publication) = world_publication {
        publication.publish_in(world);
    }
    {
        let w = &mut *world;
        if let Some(map) = w.maps.get(&player.map) {
            map.broadcast(S2cMsg::NpcChanged {
                npc: crate::world::player_view(player, &w.data),
            });
        }
        for text in world_texts {
            announce_to_world(&mut *w, text);
        }
    }
    write_result
}
