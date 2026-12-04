//! session.rs — per-player async task: login → char-select → game loop.
//!
//! Uses FlatBuffers wire framing (C2sWrapper/S2cWrapper unions) via
//! xlqy3_shared::codec + encode. No xlqy2 code.

mod assistant_auto_open;
mod assistant_cast;
mod assistant_companions;
mod assistant_control;
mod assistant_efficiency;
pub(crate) mod assistant_exchange;
mod assistant_maintenance;
mod assistant_medicine;
mod assistant_meditation;
mod assistant_motion;
mod assistant_pickup;
mod assistant_protection;
pub(crate) mod afk_requests;
pub(crate) mod assistant_statistics;
mod assistant_team;
mod companion_control;
pub(crate) mod control_timers;
mod equipment_enhance;
mod equipment_inlay;
mod equipment_recycle;
mod equipment_refine;
mod equipment_upgrade;
/// Private dungeon instances and 通天塔 (`enter_tower`, `leave_tower`,
/// `refresh_tower_progress`, `tower_top_ten`) for NPC dialogue hosts.
pub(crate) mod instance;
mod jump;
pub(crate) mod loop_hooks;
pub(crate) mod operations;
pub(crate) mod outgoing;
pub(crate) mod pvp;
mod skill_release;
mod social_notices;
pub(crate) mod source_receipt_context;
pub(crate) mod speed_announcement;
pub(crate) mod takeover;
mod team_request;
pub(crate) mod trials;
pub(crate) use assistant_cast::is_ready as assistant_cast_is_ready;
#[cfg(test)]
mod assistant_pickup_tests;
#[cfg(test)]
mod assistant_resource_tests;
#[cfg(test)]
mod assistant_scenarios;
#[cfg(test)]
mod assistant_tick_tests;
#[cfg(test)]
mod cash_shop_item_gold_tests;
#[cfg(test)]
mod catch_tests;
#[cfg(test)]
mod disconnect_release_tests;
#[cfg(test)]
mod forced_attack_tests;
#[cfg(test)]
mod repeat_attack_tests;
#[cfg(test)]
mod character_name_tests;
#[cfg(test)]
mod character_delete_tests;
#[cfg(test)]
mod harmless_skill_target_tests;
#[cfg(test)]
mod point_blank_skill_tests;
#[cfg(test)]
mod pvp_duel_vendetta_tests;
#[cfg(test)]
mod team_invite_tests;
#[cfg(test)]
mod social_notice_tests;
#[cfg(test)]
mod friend_favor_tests;
#[cfg(test)]
mod chat_command_tests;
#[cfg(test)]
mod checkpoint_tests;
#[cfg(test)]
mod combat_rule_tests;
#[cfg(test)]
mod death_dialogue_tests;
#[cfg(test)]
mod trust_manage_tests;
mod debug_fixture;
#[cfg(test)]
mod item_binding_tests;
mod item_preparation;
mod level_effect;
pub(crate) mod lifecycle;
#[cfg(test)]
mod main_story_driver_tests;
pub(crate) mod new_character;
pub(crate) mod npc_motion;
#[cfg(test)]
mod channel_order_tests;
#[cfg(test)]
mod gathering_drop_spread_tests;
#[cfg(test)]
mod parity_fix_tests;
#[cfg(test)]
mod player_log_death_tests;
#[cfg(test)]
mod player_log_tests;
mod projection;
pub(crate) mod world_job;
#[cfg(test)]
mod run_speed_tests;
#[cfg(test)]
mod social_parity_tests;
pub(crate) mod spawn_effect;
mod status_strip;
#[cfg(test)]
mod storage_request_tests;
#[cfg(test)]
mod tower_e2e_tests;
mod treasure;
#[cfg(test)]
mod trials_e2e_tests;
#[cfg(test)]
mod vending_words_tests;
#[cfg(test)]
mod welfare_tests;
#[cfg(test)]
mod ambassador_remote_tests;

pub(crate) use lifecycle::{
    player_for_disconnect_save, prepare_connected_disconnect_save, prepare_player_for_session,
};
use lifecycle::{relocate_blocked_player, source_return_destination};
pub(crate) use projection::attr_update;
pub use projection::state_update;
use projection::{
    attr_update_with, friend_list_message, friend_relations_message, inventory_update,
    mount_appearance, source_team_inspection, state_update_with,
};

pub(crate) async fn friend_list_snapshot(world: &SharedWorld, player: &PlayerState) -> S2cMsg {
    let world = world.lock().await;
    friend_list_message(&world, player)
}

pub(crate) fn friend_relations_snapshot(player: &PlayerState) -> S2cMsg {
    friend_relations_message(player)
}

use crate::{
    combat::{
        process_attack, process_pvp_basic_attack, process_summon_target_attack,
        resolve_npc_player_hit,
    },
    db, movement,
    party::{PartyExpMode, PartyItemMode},
    passability,
    world::{EntityIntent, EntityTargetError, NpcAttackKind, SessionVisibility, SharedWorld},
};
use anyhow::{Context, Result};
use engine_clock::SimulationClock;
pub(crate) use outgoing::{Out, Outgoing};
use rand::{Rng, SeedableRng};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use xlqy3_shared::{
    encode::{decode_s2c, is_world_snapshot_frame},
    models::{
        ActionKind, ActionResultKind, C2sMsg, CraftOperation, CraftPhase, EntityInteraction,
        EntityKind, EntityState, ItemCommand, ItemContainer, ItemService, NpcTargetKind,
        PendingCraft, PendingResourceAction, PendingSkillCast, PendingSkillImpact,
        PendingSkillImpactBudget, PlayerState, Profession, S2cMsg,
        ShopCurrency, ShopKind, SkillEntry, SkillPresentationKind, TeamControlKind,
        TeamInspectionKind, VendingCommand,
    },
};

/// The task snapshot with the world's data, read under a short lock that is
/// released before the snapshot is built.
async fn task_snapshot(player: &PlayerState, world: &SharedWorld) -> S2cMsg {
    let data = std::sync::Arc::clone(&world.lock().await.data);
    crate::task_state::snapshot(player, &data)
}

/// Keep at most one task snapshot in a command's transactional response.
///
/// Some command handlers emit a snapshot themselves, while the authenticated
/// wrapper may discover additional objective progress after the handler
/// returns. Replacing any earlier snapshot with the final state prevents a
/// stale/duplicate frame from escaping after the durable save commits, while
/// preserving all non-task response ordering.
fn coalesce_buffered_task_snapshot(
    response: &mut Out,
    player: &PlayerState,
    data: &crate::world::GameData,
    task_state_changed: bool,
) -> Result<()> {
    let mut coalesced = Out::new();
    let mut contained_snapshot = false;
    for outgoing in response.take() {
        coalesce_outgoing(outgoing, &mut coalesced, &mut contained_snapshot)?;
    }
    if contained_snapshot || task_state_changed {
        coalesced.push(Outgoing::Message(crate::task_state::snapshot(player, data)));
    }
    *response = coalesced;
    Ok(())
}

/// Move `outgoing` into `coalesced` without its task snapshots. Batches are
/// flattened: the whole buffered response leaves as one batch anyway.
fn coalesce_outgoing(
    outgoing: Outgoing,
    coalesced: &mut Out,
    contained_snapshot: &mut bool,
) -> Result<()> {
    match outgoing {
        Outgoing::Message(S2cMsg::TaskSnapshot { .. }) => *contained_snapshot = true,
        Outgoing::Message(message) => coalesced.push(Outgoing::Message(message)),
        Outgoing::Batch(parts) => {
            for part in parts {
                coalesce_outgoing(part, coalesced, contained_snapshot)?;
            }
        }
        Outgoing::Encoded(bytes) => {
            let mut cursor = 0usize;
            while cursor < bytes.len() {
                anyhow::ensure!(
                    bytes.len() - cursor >= 4,
                    "buffered response ended inside a FlatBuffers size prefix"
                );
                let body_len = u32::from_le_bytes(
                    bytes[cursor..cursor + 4]
                        .try_into()
                        .expect("four-byte length slice"),
                ) as usize;
                let end = cursor
                    .checked_add(4)
                    .and_then(|value| value.checked_add(body_len))
                    .ok_or_else(|| anyhow::anyhow!("buffered response frame length overflow"))?;
                anyhow::ensure!(
                    end <= bytes.len(),
                    "buffered response ended inside a FlatBuffers frame"
                );
                let frame = &bytes[cursor..end];
                // World snapshots/catalogues/heartbeats are deliberately
                // outside the legacy `S2cMsg` model. They still share this
                // buffered response, so preserve them without asking the
                // task-snapshot coalescer to decode a message family it does
                // not own.
                if is_world_snapshot_frame(frame)
                    || !matches!(decode_s2c(frame)?, S2cMsg::TaskSnapshot { .. })
                {
                    coalesced.push(Outgoing::Encoded(frame.to_vec()));
                } else {
                    *contained_snapshot = true;
                }
                cursor = end;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn task_snapshot_coalescer_preserves_fbs_only_frames() {
    let player = PlayerState::default();
    let heartbeat = crate::snapshot::encode_heartbeat(7, 11);
    let mut response = Out::new();
    response.push(Outgoing::Encoded(heartbeat.clone()));

    coalesce_buffered_task_snapshot(
        &mut response,
        &player,
        &crate::world::test_game_data(),
        false,
    )
    .expect("heartbeat is outside the legacy S2cMsg family");

    let mut batch = Out::new();
    outgoing::push_batch(&mut batch, &mut response);
    let frame = engine_session::Encode::encode(batch.take().remove(0));
    assert_eq!(frame, heartbeat);
}

#[cfg(test)]
#[test]
fn task_snapshot_coalescer_appends_the_final_changed_state_once() {
    let mut player = PlayerState::default();
    crate::task_state::activate_from_source(
        &mut player,
        "【启缘篇】消灭害虫",
        "【启缘篇】消灭害虫",
        0,
        false,
    )
    .expect("activate source task");
    let chat = S2cMsg::Chat {
        channel: xlqy3_shared::chat_channel::SYSTEM,
        from: String::new(),
        to: String::new(),
        text: "kill committed".into(),
    };
    let mut response = Out::new();
    response.push(Outgoing::Message(crate::task_state::snapshot(
        &player,
        &crate::world::test_game_data(),
    )));
    response.push(Outgoing::Encoded(xlqy3_shared::encode::encode_s2c(&chat)));

    coalesce_buffered_task_snapshot(
        &mut response,
        &player,
        &crate::world::test_game_data(),
        true,
    )
    .expect("append changed task snapshot");

    let decoded = outgoing::game_messages(&response);
    assert_eq!(decoded.len(), 2);
    assert!(matches!(decoded[0], S2cMsg::Chat { .. }));
    assert!(matches!(decoded[1], S2cMsg::TaskSnapshot { .. }));
}

/// The source client activates every 40 ms. With the default attack interval
/// zero, `NextFrame` advances every second activation (80 ms), submits the hit
/// at frame 7 of 10, completes at frame 10, then waits 15 activations.
pub(crate) const BASIC_ATTACK_WIND_UP: Duration = Duration::from_millis(560);
pub(crate) const BASIC_ATTACK_ANIMATION: Duration = Duration::from_millis(800);
pub(crate) const BASIC_ATTACK_RECOVERY: Duration = Duration::from_millis(600);
const BASIC_ATTACK_IDLE: u8 = 0;
const BASIC_ATTACK_WINDING_UP: u8 = 1;
const BASIC_ATTACK_RECOVERING: u8 = 2;

pub(crate) fn clear_basic_attack(player: &mut PlayerState) {
    player.basic_attack_target.clear();
    player.basic_attack_phase = BASIC_ATTACK_IDLE;
    player.basic_attack_action = 0;
    player.basic_attack_cycle_started = None;
    player.basic_attack_action_until = None;
    player.basic_attack_deadline = None;
    player.basic_attack_forced = false;
}

fn interrupt_basic_attack_for_skill(player: &mut PlayerState) {
    clear_basic_attack(player);
}

#[cfg(test)]
#[test]
fn accepted_active_skill_interrupts_the_basic_attack_cycle() {
    // Arrange
    let mut player = PlayerState {
        basic_attack_target: "entity/enemy/1".into(),
        basic_attack_phase: BASIC_ATTACK_WINDING_UP,
        basic_attack_action: 13,
        basic_attack_cycle_started: Some(Instant::now()),
        basic_attack_action_until: Some(Instant::now()),
        basic_attack_deadline: Some(Instant::now()),
        ..PlayerState::default()
    };

    // Act
    interrupt_basic_attack_for_skill(&mut player);

    // Assert
    assert!(player.basic_attack_target.is_empty());
    assert_eq!(player.basic_attack_phase, BASIC_ATTACK_IDLE);
    assert_eq!(player.basic_attack_action, 0);
    assert!(player.basic_attack_cycle_started.is_none());
    assert!(player.basic_attack_action_until.is_none());
    assert!(player.basic_attack_deadline.is_none());
}

fn cancel_pending_skill_cast(player: &mut PlayerState) -> bool {
    // Explicit Stand/death/relocation also end the actor tail, not its released effects.
    player.skill_release_tail = None;
    player.pending_skill_cast.take().is_some()
}

fn interrupt_pending_resource_action(player: &mut PlayerState, reason: &str) -> Option<S2cMsg> {
    let pending = player.pending_resource_action.take()?;
    Some(correlate_skill_action(
        rejected_player_action(
            player,
            ActionKind::Interact,
            &pending.npc_id,
            if pending.treasure { xlqy3_shared::tr!("打开宝箱") } else { "" },
            reason,
        ),
        &pending.skill_id,
        0,
    ))
}

#[cfg(test)]
#[test]
fn movement_interrupts_and_retires_a_pending_peeling_action() {
    // Arrange
    let mut player = PlayerState {
        name: "采集者".into(),
        map: "花雨洞".into(),
        pending_resource_action: Some(PendingResourceAction {
            interaction: EntityInteraction::Item,
            npc_id: "entity/corpse/1".into(),
            skill_id: "生活/剥取".into(),
            ..PendingResourceAction::default()
        }),
        ..PlayerState::default()
    };

    // Act
    let message = interrupt_pending_resource_action(&mut player, "interrupted-by-movement")
        .expect("pending peeling cancellation");

    // Assert
    assert!(player.pending_resource_action.is_none());
    assert!(matches!(
        message,
        S2cMsg::ActionResult {
            kind: ActionKind::Interact,
            result: ActionResultKind::Rejected,
            target_id,
            skill_id,
            reason,
            ..
        } if target_id == "entity/corpse/1"
            && skill_id == "生活/剥取"
            && reason == "interrupted-by-movement"
    ));
}

fn clear_npc_target_references(player: &mut PlayerState, removed: impl Fn(&str) -> bool) -> bool {
    let mut changed = false;
    if removed(&player.basic_attack_target) {
        clear_basic_attack(player);
        changed = true;
    }
    // KmGame::DeleteSpcObj (GameMain.cpp:4146) clears `m_Spc.m_Object`.
    if removed(&player.combat_object) {
        player.combat_object.clear();
        changed = true;
    }
    if player
        .pending_skill_cast
        .as_ref()
        .is_some_and(|cast| removed(&cast.target_id))
    {
        changed |= cancel_pending_skill_cast(player);
    }
    let previous_impacts = player.pending_skill_impacts.len();
    player
        .pending_skill_impacts
        .retain(|impact| !removed(&impact.target_id));
    changed |= player.pending_skill_impacts.len() != previous_impacts;

    let retained_tokens = player
        .pending_skill_impacts
        .iter()
        .map(|impact| impact.cast_token)
        .collect::<HashSet<_>>();
    let previous_budgets = player.pending_skill_impact_budgets.len();
    player
        .pending_skill_impact_budgets
        .retain(|budget| retained_tokens.contains(&budget.cast_token));
    changed |= player.pending_skill_impact_budgets.len() != previous_budgets;
    changed
}

pub(crate) fn clear_removed_npc_targets(
    player: &mut PlayerState,
    removed: &HashSet<String>,
) -> bool {
    clear_npc_target_references(player, |target| removed.contains(target))
}

fn basic_attack_ability(action: u8) -> &'static str {
    if action == 14 {
        xlqy3_shared::tr!("攻02")
    } else if action == SOURCE_NPC_ATTACK_ACTION {
        xlqy3_shared::tr!("攻击")
    } else {
        xlqy3_shared::tr!("攻01")
    }
}

fn entity_target_reason(error: EntityTargetError) -> &'static str {
    match error {
        EntityTargetError::UnknownMap | EntityTargetError::UnknownOrCrossMapEntity => {
            "invalid-target"
        }
        EntityTargetError::WrongKind | EntityTargetError::WrongInteraction => "not-hostile",
        EntityTargetError::InvalidState => "invalid-state",
        EntityTargetError::OutOfRange => "out-of-range",
        EntityTargetError::BlockedPath => "blocked-path",
    }
}

fn empty_guild_info() -> S2cMsg {
    S2cMsg::GuildInfo {
        revision: 0,
        scope: xlqy3_shared::models::GuildViewScope::Own,
        name: String::new(),
        master: String::new(),
        level: 0,
        exp: 0,
        fame: 0,
        money: 0,
        members: Vec::new(),
        notices: Vec::new(),
    }
}

fn guild_command_result(
    client_request_id: u64,
    operation: xlqy3_shared::models::GuildOperation,
    ok: bool,
    reason: impl Into<String>,
    guild_revision: u64,
) -> S2cMsg {
    S2cMsg::GuildCommandResult {
        client_request_id,
        operation,
        ok,
        reason: reason.into(),
        guild_revision,
    }
}

fn guild_revision_error(expected_revision: u64, current_revision: u64) -> Option<String> {
    (expected_revision != 0 && expected_revision != current_revision).then(|| {
        xlqy3_shared::tr!(fmt "帮派状态已更新：期望版本 {expected_revision}，当前版本 {current_revision}")
    })
}

/// `SetSpcTitle` (`GameMain.cpp:10203`) sends the label to everyone on the map,
/// not just its owner. `KmMpc::DrawMenpai` reads it off the nearby-actor record,
/// so a guild rename or 称号 edit has to repaint that record for observers.
fn republish_guild_label(world: &mut crate::world::World, target_name: &str) {
    let Some(target) = world.online.get(target_name).cloned() else {
        return;
    };
    let view = crate::world::player_view(&target, &world.data);
    if let Some(map) = world.maps.get(&target.map) {
        map.broadcast(xlqy3_shared::models::S2cMsg::NpcChanged { npc: view });
    }
}

fn queue_guild_projection(
    world: &mut crate::world::World,
    target_name: &str,
    guild_name: String,
    guild_place: String,
    guild_title: String,
) {
    if let Some(target) = world.online.get_mut(target_name) {
        target.guild_name.clone_from(&guild_name);
        target.guild_place.clone_from(&guild_place);
        target.guild_title.clone_from(&guild_title);
    }
    // `SetSpcTitle` repaints the actor label for everyone nearby, so a changed
    // label must reach the map and not only the owning session.
    republish_guild_label(world, target_name);
    world.mailboxes.remote_recall.post(
        target_name,
        crate::world::RemoteRecallSessionEvent::GuildProjection(
            crate::world::GuildProjectionSessionEvent {
                guild_name,
                guild_place,
                guild_title,
            },
        ),
    );
}

pub(crate) fn visible_appearance_poses(
    online: &HashMap<String, PlayerState>,
    visible: &[xlqy3_shared::models::NpcView],
) -> Vec<S2cMsg> {
    let visible_ids = visible
        .iter()
        .map(|npc| npc.id.as_str())
        .collect::<HashSet<_>>();
    let mut poses = online
        .values()
        .filter(|candidate| candidate.appearance_action != 0)
        .filter_map(|candidate| {
            let id = crate::world::player_entity_id(&candidate.name);
            visible_ids
                .contains(id.as_str())
                .then(|| S2cMsg::PlayerStand {
                    id,
                    x: candidate.x,
                    y: candidate.y,
                    direction: candidate.move_direction,
                    appearance_action: candidate.appearance_action,
                    contact_name: String::new(),
                })
        })
        .collect::<Vec<_>>();
    poses.sort_by(|left, right| match (left, right) {
        (S2cMsg::PlayerStand { id: left, .. }, S2cMsg::PlayerStand { id: right, .. }) => {
            left.cmp(right)
        }
        _ => std::cmp::Ordering::Equal,
    });
    poses
}

pub(crate) async fn register_online_player(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
) -> Result<String> {
    anyhow::ensure!(!account.trim().is_empty(), "online session has no account");
    anyhow::ensure!(
        !player.name.trim().is_empty(),
        "online session has no character"
    );
    let mut world = world.lock().await;
    if world.character_sessions.contains_key(&player.name)
        || world.managed_characters.contains_key(&player.name)
    {
        anyhow::bail!("角色已经在线");
    }
    if world
        .character_sessions
        .values()
        .any(|active| active.account == account)
        || world
            .managed_characters
            .values()
            .any(|managed| managed.account == account)
    {
        anyhow::bail!("您要登录的帐号已经在线");
    }
    let token = uuid::Uuid::new_v4().to_string();
    world.character_sessions.insert(
        player.name.clone(),
        crate::world::ActiveCharacterSession {
            account: account.to_string(),
            token: token.clone(),
            screen_fade: crate::task_ir::SourceScreenFadeState::default(),
            dialogue_selection: 0,
            takeover: Default::default(),
            locale: Default::default(),
        },
    );
    world.mailboxes.open_all(&player.name);
    let mut client_variables = player
        .task_vars
        .iter()
        .map(|(name, value)| (name.clone(), i64::from(*value)))
        .collect::<HashMap<_, _>>();
    for (name, value) in &player.task_state.source_kill_counts {
        client_variables.insert(name.clone(), i64::from(*value));
    }
    world
        .client_script_variables
        .insert(player.name.clone(), client_variables);
    world.online.insert(player.name.clone(), player.clone());
    world.assistant_runtimes.insert(
        player.name.clone(),
        lifecycle::restored_assistant_runtime(player),
    );
    if let Some(map) = world.maps.get(&player.map) {
        map.broadcast(S2cMsg::NpcSpawned {
            npc: crate::world::player_view(player, &world.data),
        });
    }
    world.publish_distant_team_actor_event(
        player,
        &S2cMsg::NpcSpawned {
            npc: crate::world::player_view(player, &world.data),
        },
    );
    world.set_guild_member_presence(player, true);
    world.publish_friend_status(&player.name);
    social_notices::publish_partner_presence(&world, player, true);
    world.register_npc_detection_player(&player.name, player.online_time_secs);
    world.sync_owned_pet(player);
    resume_team_slot(&mut world, player);
    Ok(token)
}

/// Team grace (2026-11-23): a member back within `TEAM_GRACE` of a dropped
/// connection rejoins in place, with the leadership they held and the
/// team's distribution modes, and nobody reads a leave notice.
fn resume_team_slot(world: &mut crate::world::World, player: &PlayerState) {
    let life_max = crate::effects::effective_player_stats(player, &world.data.skills).life_max;
    let Some((team_update, members)) = world.parties.resume(player, life_max) else {
        return;
    };
    let leader = match &team_update {
        S2cMsg::TeamUpdate { leader, .. } => leader.clone(),
        _ => String::new(),
    };
    sync_party_online_projection(world, &members, &leader);
    if let Some(online) = world.online.get_mut(&player.name) {
        online.party_leader = if leader == player.name {
            String::new()
        } else {
            leader.clone()
        };
    }
    publish_private_team_update(world, &members, "", &team_update);
    tracing::info!(character = %player.name, "rejoined the team after a reconnect");
}

/// End the team grace periods that ran out: the member leaves with the
/// leave notice (a leader's handover was announced at the drop); a team
/// nobody is present in dissolves silently.
pub(crate) fn expire_team_grace(world: &mut crate::world::World) {
    let now = world.simulation_clock.now();
    for expired in world.parties.expire_absent(now) {
        social_notices::announce_expired_absence(world, &expired);
        if let Some((team_update, members)) = &expired.team {
            let leader = match team_update {
                S2cMsg::TeamUpdate { leader, .. } => leader.clone(),
                _ => String::new(),
            };
            sync_party_online_projection(world, members, &leader);
            publish_private_team_update(world, members, "", team_update);
        }
    }
}

pub(crate) async fn take_npc_hit_receiver(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::UnboundedReceiver<crate::world::NpcAggroHit>> {
    let mut world = world.lock().await;
    let owns_session = world
        .character_sessions
        .get(&player.name)
        .is_some_and(|active| active.account == account && active.token == token);
    anyhow::ensure!(owns_session, "NPC hit receiver session owner mismatch");
    world
        .mailboxes
        .npc_hits
        .take_receiver(&player.name)
        .ok_or_else(|| anyhow::anyhow!("NPC hit receiver already taken"))
}

pub(crate) async fn take_combat_reward_receiver(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::UnboundedReceiver<crate::world::CombatSessionEvent>> {
    let mut world = world.lock().await;
    let owns_session = world
        .character_sessions
        .get(&player.name)
        .is_some_and(|active| active.account == account && active.token == token);
    anyhow::ensure!(
        owns_session,
        "combat reward receiver session owner mismatch"
    );
    world
        .mailboxes
        .combat
        .take_receiver(&player.name)
        .ok_or_else(|| anyhow::anyhow!("combat reward receiver already taken"))
}

pub(crate) async fn take_vending_receiver(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::UnboundedReceiver<crate::world::VendingSessionEvent>> {
    let mut world = world.lock().await;
    let owns_session = world
        .character_sessions
        .get(&player.name)
        .is_some_and(|active| active.account == account && active.token == token);
    anyhow::ensure!(owns_session, "vending receiver session owner mismatch");
    world
        .mailboxes
        .vending
        .take_receiver(&player.name)
        .ok_or_else(|| anyhow::anyhow!("vending receiver already taken"))
}

pub(crate) async fn take_gold_update_receiver(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::UnboundedReceiver<crate::world::GoldUpdateSessionEvent>> {
    let mut world = world.lock().await;
    let owns_session = world
        .character_sessions
        .get(&player.name)
        .is_some_and(|active| active.account == account && active.token == token);
    anyhow::ensure!(owns_session, "gold update receiver session owner mismatch");
    world
        .mailboxes
        .gold_updates
        .take_receiver(&player.name)
        .ok_or_else(|| anyhow::anyhow!("gold update receiver already taken"))
}

pub(crate) async fn take_remote_recall_receiver(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::UnboundedReceiver<crate::world::RemoteRecallSessionEvent>> {
    let mut world = world.lock().await;
    let owns_session = world
        .character_sessions
        .get(&player.name)
        .is_some_and(|active| active.account == account && active.token == token);
    anyhow::ensure!(
        owns_session,
        "remote recall receiver session owner mismatch"
    );
    world
        .mailboxes
        .remote_recall
        .take_receiver(&player.name)
        .ok_or_else(|| anyhow::anyhow!("remote recall receiver already taken"))
}

pub(crate) async fn take_friend_list_receiver(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::UnboundedReceiver<crate::world::FriendListSessionEvent>> {
    let mut world = world.lock().await;
    let owns_session = world
        .character_sessions
        .get(&player.name)
        .is_some_and(|active| active.account == account && active.token == token);
    anyhow::ensure!(owns_session, "friend list receiver session owner mismatch");
    world
        .mailboxes
        .friend_list
        .take_receiver(&player.name)
        .ok_or_else(|| anyhow::anyhow!("friend list receiver already taken"))
}

pub(crate) async fn take_storage_receiver(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::UnboundedReceiver<crate::world::StorageResult>> {
    let mut world = world.lock().await;
    let owns_session = world
        .character_sessions
        .get(&player.name)
        .is_some_and(|active| active.account == account && active.token == token);
    anyhow::ensure!(
        owns_session,
        "storage result receiver session owner mismatch"
    );
    world
        .mailboxes
        .storage
        .take_receiver(&player.name)
        .ok_or_else(|| anyhow::anyhow!("storage result receiver already taken"))
}

pub(crate) async fn take_session_message_receiver(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> Result<tokio::sync::mpsc::UnboundedReceiver<S2cMsg>> {
    let mut world = world.lock().await;
    let owns_session = world
        .character_sessions
        .get(&player.name)
        .is_some_and(|active| active.account == account && active.token == token);
    anyhow::ensure!(owns_session, "session message receiver owner mismatch");
    world
        .mailboxes
        .messages
        .take_receiver(&player.name)
        .ok_or_else(|| anyhow::anyhow!("session message receiver already taken"))
}

/// Complete mutable ownership admitted to one connected transport. The same
/// combat, vending, and remote-owner receivers move into offline trust and
/// back; NPC-hit receivers exist only while a link is attached.
pub(crate) struct ConnectedCharacterOwnership {
    pub player: PlayerState,
    pub revision: i64,
    pub session_token: String,
    pub npc_hit_rx: tokio::sync::mpsc::UnboundedReceiver<crate::world::NpcAggroHit>,
    pub combat_reward_rx: tokio::sync::mpsc::UnboundedReceiver<crate::world::CombatSessionEvent>,
    pub vending_rx: tokio::sync::mpsc::UnboundedReceiver<crate::world::VendingSessionEvent>,
    pub gold_update_rx: tokio::sync::mpsc::UnboundedReceiver<crate::world::GoldUpdateSessionEvent>,
    pub remote_recall_rx:
        tokio::sync::mpsc::UnboundedReceiver<crate::world::RemoteRecallSessionEvent>,
    /// Private transport delivery shared by direct trade and scoped chat.
    /// Every playable transport must drain this receiver.
    pub session_message_rx: tokio::sync::mpsc::UnboundedReceiver<S2cMsg>,
}

/// Every per-character channel a connected transport must drain. Keeping
/// them in one struct with one `recv`/`deliver` pair means a new channel
/// cannot be wired into one transport loop and forgotten in another.
pub(crate) struct SessionChannels {
    pub npc_hit_rx: tokio::sync::mpsc::UnboundedReceiver<crate::world::NpcAggroHit>,
    pub combat_reward_rx: tokio::sync::mpsc::UnboundedReceiver<crate::world::CombatSessionEvent>,
    pub vending_rx: tokio::sync::mpsc::UnboundedReceiver<crate::world::VendingSessionEvent>,
    pub gold_update_rx: tokio::sync::mpsc::UnboundedReceiver<crate::world::GoldUpdateSessionEvent>,
    pub remote_recall_rx:
        tokio::sync::mpsc::UnboundedReceiver<crate::world::RemoteRecallSessionEvent>,
    pub friend_list_rx: tokio::sync::mpsc::UnboundedReceiver<crate::world::FriendListSessionEvent>,
    pub session_message_rx: tokio::sync::mpsc::UnboundedReceiver<S2cMsg>,
    /// Results of the session's storage jobs (`World::storage_writer`).
    pub storage_rx: tokio::sync::mpsc::UnboundedReceiver<crate::world::StorageResult>,
}

pub(crate) enum SessionChannelEvent {
    NpcHit(crate::world::NpcAggroHit),
    CombatReward(crate::world::CombatSessionEvent),
    Vending(crate::world::VendingSessionEvent),
    GoldUpdate(crate::world::GoldUpdateSessionEvent),
    RemoteRecall(crate::world::RemoteRecallSessionEvent),
    FriendList(crate::world::FriendListSessionEvent),
    SessionMessage(S2cMsg),
    Storage(crate::world::StorageResult),
}

impl SessionChannels {
    /// The next event from any channel (cancel-safe: every arm is an mpsc
    /// `recv`). `None` only when every channel is closed.
    ///
    /// Biased, private session messages first: a producer that sends a
    /// TradeState on this channel and then a request on another (the direct
    /// trade committer: "committing", then PrepareDirectTrade) must not have
    /// the later event's terminal reply overtaken by the earlier state.
    pub(crate) async fn recv(&mut self) -> Option<SessionChannelEvent> {
        tokio::select! {
            biased;
            Some(message) = self.session_message_rx.recv() => Some(SessionChannelEvent::SessionMessage(message)),
            Some(hit) = self.npc_hit_rx.recv() => Some(SessionChannelEvent::NpcHit(hit)),
            Some(reward) = self.combat_reward_rx.recv() => Some(SessionChannelEvent::CombatReward(reward)),
            Some(event) = self.vending_rx.recv() => Some(SessionChannelEvent::Vending(event)),
            Some(event) = self.gold_update_rx.recv() => Some(SessionChannelEvent::GoldUpdate(event)),
            Some(event) = self.remote_recall_rx.recv() => Some(SessionChannelEvent::RemoteRecall(event)),
            Some(event) = self.friend_list_rx.recv() => Some(SessionChannelEvent::FriendList(event)),
            Some(result) = self.storage_rx.recv() => Some(SessionChannelEvent::Storage(result)),
            else => None,
        }
    }
}

/// The messages a finished storage job produces for its session.
async fn storage_result_messages(
    _player: &PlayerState,
    _world: &SharedWorld,
    result: crate::world::StorageResult,
) -> Result<Vec<S2cMsg>> {
    match result {
        crate::world::StorageResult::TopTen { category, players } => {
            let rows = crate::ranking::player_rows(&players?, category);
            Ok(vec![S2cMsg::TopTen { category, rows }])
        }
    }
}

/// Apply and deliver one channel event. An error ends the session (the
/// transport loop breaks), exactly as each per-transport arm used to.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn deliver_session_channel_event(
    event: SessionChannelEvent,
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    let messages = match event {
        SessionChannelEvent::NpcHit(hit) => {
            advance_npc_hit(account, revision, player, world, storage_url, hit)
                .await
                .context("NPC hit transaction")?
        }
        SessionChannelEvent::CombatReward(reward) => {
            advance_combat_event(account, revision, player, world, storage_url, reward)
                .await
                .context("combat reward transaction")?
        }
        SessionChannelEvent::Vending(event) => {
            advance_vending_event(account, revision, player, world, storage_url, event)
                .await
                .context("vending transaction")?
        }
        SessionChannelEvent::GoldUpdate(event) => {
            advance_gold_update_event(account, revision, player, world, storage_url, event)
                .await
                .context("gold update transaction")?
        }
        SessionChannelEvent::RemoteRecall(event) => {
            return deliver_remote_recall_event(
                account,
                revision,
                player,
                world,
                storage_url,
                writer,
                map_rx,
                visibility,
                event,
            )
            .await
            .context("remote recall transaction");
        }
        SessionChannelEvent::FriendList(event) => vec![S2cMsg::FriendList {
            friends: event.friends,
        }],
        SessionChannelEvent::Storage(result) => {
            storage_result_messages(player, world, result).await?
        }
        SessionChannelEvent::SessionMessage(message) => {
            prepare_private_session_messages_with_visibility(player, world, visibility, message)
                .await
        }
    };
    write_s2c_messages(writer, &messages).context("session channel delivery")
}

fn source_client_variables(player: &PlayerState) -> HashMap<String, i64> {
    let mut variables = player
        .task_vars
        .iter()
        .map(|(name, value)| (name.clone(), i64::from(*value)))
        .collect::<HashMap<_, _>>();
    for (name, value) in &player.task_state.source_kill_counts {
        variables.insert(name.clone(), i64::from(*value));
    }
    variables
}

/// Overlay durable source variables onto the selected client's connection-local
/// KmScript table. Windows sends kill/task-variable changes to the client as
/// they happen; later NPC talk scripts branch on that table without querying
/// the server again. Keep unrelated client-only variables intact.
fn synchronize_source_client_variables(world: &mut crate::world::World, player: &PlayerState) {
    let durable = source_client_variables(player);
    let variables = world
        .client_script_variables
        .entry(player.name.clone())
        .or_default();
    variables.extend(durable.iter().map(|(name, value)| (name.clone(), *value)));
    if let Some(dialogue) = world.task_dialogues.get_mut(&player.name) {
        for (name, value) in durable {
            dialogue.apply_remote_client_task_variable(
                &name,
                i32::try_from(value).expect("durable source variable is an i32"),
            );
        }
    }
}

#[cfg(test)]
#[test]
fn durable_source_variable_sync_preserves_client_locals_and_refreshes_kill_counts() {
    let mut world = crate::world::World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    let mut player = PlayerState {
        name: "少侠".into(),
        ..PlayerState::default()
    };
    player.task_vars.insert("消灭害虫".into(), 1);
    player
        .task_state
        .source_kill_counts
        .insert("花蝴蝶".into(), 20);
    world.client_script_variables.insert(
        player.name.clone(),
        HashMap::from([("客户端临时选择".into(), 7), ("花蝴蝶".into(), 19)]),
    );

    synchronize_source_client_variables(&mut world, &player);

    let variables = &world.client_script_variables[&player.name];
    assert_eq!(variables["客户端临时选择"], 7);
    assert_eq!(variables["消灭害虫"], 1);
    assert_eq!(variables["花蝴蝶"], 20);
}

async fn try_reconnect_managed_character(
    world: &SharedWorld,
    account: &str,
    character: &str,
    client_kind: xlqy3_shared::models::ClientKind,
) -> Result<Option<ConnectedCharacterOwnership>> {
    let (claim_token, command_tx) = {
        let mut world = world.lock().await;
        let Some(managed) = world.managed_characters.get_mut(character) else {
            if world
                .managed_characters
                .values()
                .any(|managed| managed.account == account)
            {
                anyhow::bail!("您要登录的帐号已经在线");
            }
            return Ok(None);
        };
        anyhow::ensure!(managed.account == account, "角色已经在线");
        anyhow::ensure!(managed.claim_token.is_none(), "角色已经在线");
        let claim_token = uuid::Uuid::new_v4().to_string();
        managed.claim_token = Some(claim_token.clone());
        (claim_token, managed.command_tx.clone())
    };

    let (response, response_rx) = tokio::sync::oneshot::channel();
    if command_tx
        .send(crate::world::ManagedCharacterCommand::Takeover {
            claim_token: claim_token.clone(),
            response,
        })
        .is_err()
    {
        let mut world = world.lock().await;
        if let Some(managed) = world.managed_characters.get_mut(character) {
            if managed.claim_token.as_deref() == Some(claim_token.as_str()) {
                managed.claim_token = None;
            }
        }
        anyhow::bail!("character '{}' managed owner is unavailable", character);
    }
    let mut transfer = match response_rx.await {
        Ok(transfer) => transfer,
        Err(_) => {
            let mut world = world.lock().await;
            if let Some(managed) = world.managed_characters.get_mut(character) {
                if managed.claim_token.as_deref() == Some(claim_token.as_str()) {
                    managed.claim_token = None;
                }
            }
            anyhow::bail!("character '{}' managed takeover failed", character);
        }
    };
    transfer.player.trust_manage_requested = false;

    let mut world = world.lock().await;
    let valid_claim = world
        .managed_characters
        .get(character)
        .is_some_and(|managed| {
            managed.account == account
                && managed.claim_token.as_deref() == Some(claim_token.as_str())
        });
    anyhow::ensure!(valid_claim, "managed takeover lease changed");
    anyhow::ensure!(
        !world.character_sessions.contains_key(character),
        "角色已经在线"
    );
    anyhow::ensure!(
        !world
            .character_sessions
            .values()
            .any(|session| session.account == account),
        "您要登录的帐号已经在线"
    );

    let session_token = uuid::Uuid::new_v4().to_string();
    world.character_sessions.insert(
        character.to_string(),
        crate::world::ActiveCharacterSession {
            account: account.to_string(),
            token: session_token.clone(),
            screen_fade: crate::task_ir::SourceScreenFadeState::default(),
            dialogue_selection: 0,
            takeover: Default::default(),
            locale: Default::default(),
        },
    );
    world.managed_characters.remove(character);
    // Reattaching a client reopens the lanes that exist only with a link;
    // the friend-list receiver waits in the mailbox like at login.
    let npc_hit_rx = world.mailboxes.npc_hits.open_owned(character);
    let gold_update_rx = world.mailboxes.gold_updates.open_owned(character);
    world.mailboxes.friend_list.open(character);
    world.mailboxes.storage.open(character);
    let session_message_rx = world.mailboxes.messages.open_owned(character);
    world.client_script_variables.insert(
        character.to_string(),
        source_client_variables(&transfer.player),
    );
    transfer.player.online_client = client_kind.presented();
    world
        .online
        .insert(character.to_string(), transfer.player.clone());
    world.assistant_runtimes.insert(
        character.to_string(),
        lifecycle::restored_assistant_runtime(&transfer.player),
    );
    world.set_guild_member_presence(&transfer.player, true);
    // Reclaiming from offline trust is a new connection: friends see the
    // character online again, with the client it reconnected from.
    world.publish_friend_status(character);
    social_notices::publish_partner_presence(&world, &transfer.player, true);

    Ok(Some(ConnectedCharacterOwnership {
        player: transfer.player,
        revision: transfer.revision,
        session_token,
        npc_hit_rx,
        combat_reward_rx: transfer.combat_reward_rx,
        vending_rx: transfer.vending_rx,
        gold_update_rx,
        remote_recall_rx: transfer.remote_recall_rx,
        session_message_rx,
    }))
}

/// Admit a selected character without ever replacing a retained managed actor
/// from an older database snapshot.
pub(crate) async fn admit_character_session(
    world: &SharedWorld,
    storage_url: &str,
    account: &str,
    mut player: PlayerState,
    mut revision: i64,
    now: Instant,
    client_kind: xlqy3_shared::models::ClientKind,
) -> Result<ConnectedCharacterOwnership> {
    if let Some(ownership) =
        try_reconnect_managed_character(world, account, &player.name, client_kind).await?
    {
        return Ok(ownership);
    }
    // A fresh login starts in 和平 (design §7 Q5); a managed reconnect
    // above keeps its live state like the source `KsSpc` reuse.
    crate::social::reset_pk_mode_on_login(&mut player);
    player.online_client = client_kind.presented();

    let account_runtime = {
        let (storage_url, account) = (storage_url.to_owned(), account.to_owned());
        crate::runtime::storage_blocking(move || db::load_account_runtime(&storage_url, &account))
            .await?
    };
    player.account_kind = account_runtime.kind;
    player.member_remaining_seconds = account_runtime.member_remaining_seconds;
    prepare_player_for_session(world, storage_url, account, &mut player, &mut revision, now)
        .await?;
    let session_token = register_online_player(world, account, &player).await?;
    let receiver_result = async {
        Ok::<_, anyhow::Error>(ConnectedCharacterOwnership {
            npc_hit_rx: take_npc_hit_receiver(world, account, &player, &session_token).await?,
            combat_reward_rx: take_combat_reward_receiver(world, account, &player, &session_token)
                .await?,
            vending_rx: take_vending_receiver(world, account, &player, &session_token).await?,
            gold_update_rx: take_gold_update_receiver(world, account, &player, &session_token)
                .await?,
            remote_recall_rx: take_remote_recall_receiver(world, account, &player, &session_token)
                .await?,
            session_message_rx: take_session_message_receiver(
                world,
                account,
                &player,
                &session_token,
            )
            .await?,
            player: player.clone(),
            revision,
            session_token: session_token.clone(),
        })
    }
    .await;
    if receiver_result.is_err() {
        unregister_online_player(world, account, &player, &session_token).await;
    }
    receiver_result
}

/// Return the live process-owned player for a same-account managed reconnect,
/// while preserving the normal exclusive admission checks for every other
/// selection. This is a preview only: the managed actor remains the sole
/// mutable owner until `admit_character_session` wins its takeover lease.
pub(crate) async fn managed_character_selection_preview(
    world: &SharedWorld,
    account: &str,
    character: &str,
) -> Result<Option<PlayerState>> {
    let world = world.lock().await;
    if let Some(managed) = world.managed_characters.get(character) {
        anyhow::ensure!(managed.account == account, "角色已经在线");
        anyhow::ensure!(managed.claim_token.is_none(), "角色已经在线");
        let player = world.online.get(character).cloned().ok_or_else(|| {
            anyhow::anyhow!("managed character '{}' has no live state", character)
        })?;
        return Ok(Some(player));
    }
    if world.character_sessions.contains_key(character) {
        anyhow::bail!("角色已经在线");
    }
    if world
        .character_sessions
        .values()
        .any(|active| active.account == account)
        || world
            .managed_characters
            .values()
            .any(|managed| managed.account == account)
    {
        anyhow::bail!("您要登录的帐号已经在线");
    }
    Ok(None)
}

pub(crate) async fn unregister_online_player(
    world: &SharedWorld,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> bool {
    let mut world = world.lock().await;
    unregister_online_player_locked(&mut world, account, player, token)
}

fn unregister_online_player_locked(
    world: &mut crate::world::World,
    account: &str,
    player: &PlayerState,
    token: &str,
) -> bool {
    let owns_session = world
        .character_sessions
        .get(&player.name)
        .is_some_and(|active| active.account == account && active.token == token);
    if !owns_session {
        return false;
    }
    crate::direct_trade::cancel_for(world, &player.name, "partner-disconnected");
    world.character_sessions.remove(&player.name);
    world.mailboxes.close_all(&player.name);
    world.assistant_runtimes.remove(&player.name);
    world.assistant_navigations.remove(&player.name);
    world.assistant_exchanges.remove(&player.name);
    world.afk.rate_trackers.remove(&player.name);
    world.task_dialogues.remove(&player.name);
    world.client_script_variables.remove(&player.name);
    // 欧冶子's window and an unkept 洗练 roll are transient (world.rs):
    // the connection that opened them is gone.
    world.equipment_upgrade_windows.remove(&player.name);
    world.equipment_refine_pending.remove(&player.name);
    world.remove_owned_pet(&player.name);
    world.remove_owned_summon(&player.name);
    world.set_guild_member_presence(player, false);
    world.online.remove(&player.name);
    world.publish_friend_status(&player.name);
    social_notices::publish_partner_presence(world, player, false);
    world.clear_marriage_proposals_for(&player.name);
    world.clear_party_invites_for(&player.name);
    world.clear_friend_invites_for(&player.name);
    world.unregister_npc_detection_player(&player.name);
    // 退出游戏 leaves the team now; any other exit (a dropped link, a
    // takeover) keeps the slot for `TEAM_GRACE` so a reconnect resumes it.
    let leaves_team = world.team_leaves_on_logout.remove(&player.name);
    let team = if leaves_team {
        social_notices::leave_team_with_notices(world, &player.name)
            .map(|(update, members, _)| (update, members))
    } else {
        let now = world.simulation_clock.now();
        social_notices::suspend_with_notices(world, &player.name, now, crate::party::TEAM_GRACE)
    };
    if let Some((team_update, members)) = team {
        let leader = match &team_update {
            S2cMsg::TeamUpdate { leader, .. } => leader.as_str(),
            _ => "",
        };
        sync_party_online_projection(world, &members, leader);
        publish_private_team_update(&world, &members, "", &team_update);
    }
    if let Some(map) = world.maps.get(&player.map) {
        map.broadcast(S2cMsg::NpcDespawned {
            id: crate::world::player_entity_id(&player.name),
        });
    }
    true
}

/// Persist and release one connected character as a single admission boundary.
///
/// A replacement connection must not load the character before the old
/// session's durable save has landed. The owner check and the save image are
/// built under the world lock, but the write runs after the lock is released,
/// so a slow SQLite write (up to its busy timeout) never stalls every other
/// session. Until the write has ended the character stays registered in
/// `character_sessions`, which keeps admission waiting, and it is listed in
/// `disconnect_saves_in_flight`, which a forced takeover release respects.
///
/// The write and the release run in their own task: if this session task is
/// aborted while it waits, the character is still released.
pub(crate) async fn save_and_unregister_online_player(
    world: &SharedWorld,
    storage_url: &str,
    account: &str,
    session_token: &str,
    revision: i64,
    player: &PlayerState,
) -> Result<i64> {
    let persisted = {
        let mut locked = world.lock().await;
        match prepare_connected_disconnect_save(&mut locked, account, session_token, player) {
            Ok(persisted) => {
                locked
                    .disconnect_saves_in_flight
                    .insert(player.name.clone());
                persisted
            }
            Err(error) => {
                unregister_online_player_locked(&mut locked, account, player, session_token);
                return Err(error);
            }
        }
    };
    let release = {
        let world = world.clone();
        let storage_url = storage_url.to_owned();
        let account = account.to_owned();
        let session_token = session_token.to_owned();
        let player = player.clone();
        async move {
            let saved = {
                let (storage_url, account) = (storage_url.clone(), account.clone());
                crate::runtime::storage_blocking(move || {
                    db::save_player_if_revision(&storage_url, &account, revision, &persisted)
                })
                .await
            };
            let mut locked = world.lock().await;
            locked.disconnect_saves_in_flight.remove(&player.name);
            unregister_online_player_locked(&mut locked, &account, &player, &session_token);
            saved
        }
    };
    tokio::spawn(release)
        .await
        .map_err(|error| anyhow::anyhow!("disconnect release task failed: {error}"))?
}

pub(crate) async fn transition_connected_to_managed(
    world: &SharedWorld,
    storage_url: &str,
    account: &str,
    mut player: PlayerState,
    revision: i64,
    session_token: &str,
    combat_reward_rx: tokio::sync::mpsc::UnboundedReceiver<crate::world::CombatSessionEvent>,
    vending_rx: tokio::sync::mpsc::UnboundedReceiver<crate::world::VendingSessionEvent>,
    remote_recall_rx: tokio::sync::mpsc::UnboundedReceiver<crate::world::RemoteRecallSessionEvent>,
) -> Result<()> {
    anyhow::ensure!(
        player.trust_manage_requested,
        "offline-trust handoff was not requested"
    );
    let actor_token = uuid::Uuid::new_v4().to_string();
    let (command_tx, command_rx) = tokio::sync::mpsc::unbounded_channel();
    {
        let mut world = world.lock().await;
        let owns_session = world
            .character_sessions
            .get(&player.name)
            .is_some_and(|active| active.account == account && active.token == session_token);
        anyhow::ensure!(owns_session, "offline-trust session owner mismatch");
        anyhow::ensure!(
            !world.managed_characters.contains_key(&player.name),
            "character '{}' already has a managed owner",
            player.name
        );

        // The connection is gone: no client receives RecvSpcGetItem lines.
        let _ = assistant_statistics::drain_receipts(&mut player, &mut world);
        player = world.player_with_assistant_statistics(&player);

        crate::direct_trade::cancel_for(&mut world, &player.name, "partner-unavailable");
        world.character_sessions.remove(&player.name);
        world.mailboxes.close_link_lanes(&player.name);
        world.assistant_runtimes.remove(&player.name);
        world.assistant_navigations.remove(&player.name);
        world.assistant_exchanges.remove(&player.name);
            world.afk.rate_trackers.remove(&player.name);
        world.task_dialogues.remove(&player.name);
        world.client_script_variables.remove(&player.name);
        // 欧冶子's window and an unkept 洗练 roll are transient (world.rs):
        // the connection that opened them is gone.
        world.equipment_upgrade_windows.remove(&player.name);
        world.equipment_refine_pending.remove(&player.name);
        world.disassociate_source_player(&player.name);
        world.online.insert(player.name.clone(), player.clone());
        // Offline trust retains the actor in the simulation, but it no longer
        // owns a client session. Friend presence follows the connection, not
        // world residency, and must be pushed immediately to every observer.
        world.publish_friend_status(&player.name);
        social_notices::publish_partner_presence(&world, &player, false);
        world.clear_friend_invites_for(&player.name);
        world.managed_characters.insert(
            player.name.clone(),
            crate::world::ManagedCharacterHandle {
                account: account.to_string(),
                actor_token: actor_token.clone(),
                claim_token: None,
                command_tx,
            },
        );
    }

    let world_for_actor = world.clone();
    let storage_url = storage_url.to_string();
    let account = account.to_string();
    tokio::spawn(async move {
        run_managed_character(
            world_for_actor,
            storage_url,
            account,
            actor_token,
            player,
            revision,
            combat_reward_rx,
            vending_rx,
            remote_recall_rx,
            command_rx,
        )
        .await;
    });
    Ok(())
}

async fn managed_character_still_active(
    world: &SharedWorld,
    player_name: &str,
    actor_token: &str,
) -> bool {
    world
        .lock()
        .await
        .managed_characters
        .get(player_name)
        .is_some_and(|managed| managed.actor_token == actor_token)
}

async fn expire_managed_character(
    world: &SharedWorld,
    storage_url: &str,
    account: &str,
    actor_token: &str,
    revision: &mut i64,
    player: &PlayerState,
) -> bool {
    let save_result = {
        let mut world = world.lock().await;
        let eligible = world
            .managed_characters
            .get(&player.name)
            .is_some_and(|managed| {
                managed.account == account
                    && managed.actor_token == actor_token
                    && managed.claim_token.is_none()
            });
        if !eligible {
            return false;
        }
        // Do not release ownership between the guard and durable save: a
        // reconnect claim must not race an expired actor's statistics write.
        let mut committed = player.clone();
        // No client link remains for RecvSpcGetItem lines.
        let _ = assistant_statistics::drain_receipts(&mut committed, &mut world);
        let mut expired = player_for_disconnect_save(&world, &committed);
        expired.manage_time_seconds = 0;
        expired.trust_manage_requested = false;
        // 离线托管 ended: from now on the character is offline (离线挂机).
        let now_ms = world.simulation_clock.unix_time_ms();
        crate::afk::offline::begin(
            &mut expired,
            now_ms,
            crate::inventory::source_local_day_at(now_ms),
        );
        crate::runtime::storage_in_place(|| {
            db::save_player_if_revision(storage_url, account, *revision, &expired)
        })
    };
    let next_revision = match save_result {
        Ok(revision) => revision,
        Err(error) => {
            tracing::warn!(
                character = %player.name,
                %error,
                "offline-trust expiry save failed; retaining managed owner for retry"
            );
            return false;
        }
    };
    *revision = next_revision;

    let mut world = world.lock().await;
    let eligible = world
        .managed_characters
        .get(&player.name)
        .is_some_and(|managed| managed.actor_token == actor_token && managed.claim_token.is_none());
    if !eligible {
        return false;
    }
    world.managed_characters.remove(&player.name);
    world.mailboxes.close_all(&player.name);
    world.assistant_runtimes.remove(&player.name);
    world.assistant_navigations.remove(&player.name);
    world.assistant_exchanges.remove(&player.name);
    world.afk.rate_trackers.remove(&player.name);
    world.task_dialogues.remove(&player.name);
    world.client_script_variables.remove(&player.name);
    // 欧冶子's window and an unkept 洗练 roll are transient (world.rs):
    // the connection that opened them is gone.
    world.equipment_upgrade_windows.remove(&player.name);
    world.equipment_refine_pending.remove(&player.name);
    world.remove_owned_pet(&player.name);
    world.remove_owned_summon(&player.name);
    world.set_guild_member_presence(player, false);
    world.online.remove(&player.name);
    world.publish_friend_status(&player.name);
    world.clear_party_invites_for(&player.name);
    world.clear_friend_invites_for(&player.name);
    world.unregister_npc_detection_player(&player.name);

    if let Some((team_update, members, _)) = social_notices::leave_team_with_notices(&mut world, &player.name) {
        let leader = match &team_update {
            S2cMsg::TeamUpdate { leader, .. } => leader.as_str(),
            _ => "",
        };
        sync_party_online_projection(&mut world, &members, leader);
        publish_private_team_update(&world, &members, "", &team_update);
    }
    if let Some(map) = world.maps.get(&player.map) {
        map.broadcast(S2cMsg::NpcDespawned {
            id: crate::world::player_entity_id(&player.name),
        });
    }
    tracing::info!(
        character = %player.name,
        "offline-trust time expired; process player removed"
    );
    true
}

#[allow(clippy::too_many_arguments)]
async fn run_managed_character(
    world: SharedWorld,
    storage_url: String,
    account: String,
    actor_token: String,
    mut player: PlayerState,
    mut revision: i64,
    mut combat_reward_rx: tokio::sync::mpsc::UnboundedReceiver<crate::world::CombatSessionEvent>,
    mut vending_rx: tokio::sync::mpsc::UnboundedReceiver<crate::world::VendingSessionEvent>,
    mut remote_recall_rx: tokio::sync::mpsc::UnboundedReceiver<
        crate::world::RemoteRecallSessionEvent,
    >,
    mut command_rx: tokio::sync::mpsc::UnboundedReceiver<crate::world::ManagedCharacterCommand>,
) {
    let clock = world.lock().await.simulation_clock.clone();
    let (mut map_rx, mut visibility) = {
        let world = world.lock().await;
        let view = world.client_view(&player.map, player.x, player.y);
        let npcs = world.visible_entities_in(&player.map, &view, &player.name);
        let items = world.visible_floor_items_at(&player.map, player.x, player.y);
        (
            world.maps.get(&player.map).map(|map| map.subscribe()),
            SessionVisibility::new_with_items(
                &player.name,
                &player.map,
                view,
                &npcs,
                &items,
            ),
        )
    };
    // No client is attached: what the handlers queue for it is dropped
    // every turn.
    let mut writer = Out::new();
    let mut effect_tick_deadline = next_effect_tick_deadline(&world, clock.as_ref()).await;
    // 日志 keeps recording while offline trust runs (no client to push to).
    let mut log_watch = crate::player_log::PlayerLogWatch::new(&player);

    loop {
        writer.clear();
        if !managed_character_still_active(&world, &player.name, &actor_token).await {
            return;
        }
        log_watch.observe(&mut player);
        if player.manage_time_seconds <= 0 {
            player.manage_time_seconds = 0;
            if expire_managed_character(
                &world,
                &storage_url,
                &account,
                &actor_token,
                &mut revision,
                &player,
            )
            .await
            {
                return;
            }
        }

        tokio::select! {
            biased;
            Some(command) = command_rx.recv() => {
                match command {
                    crate::world::ManagedCharacterCommand::Takeover {
                        claim_token,
                        response,
                    } => {
                        let valid_claim = world
                            .lock()
                            .await
                            .managed_characters
                            .get(&player.name)
                            .is_some_and(|managed| {
                                managed.actor_token == actor_token
                                    && managed.claim_token.as_deref()
                                        == Some(claim_token.as_str())
                            });
                        if !valid_claim {
                            continue;
                        }
                        let transfer = crate::world::ManagedCharacterTransfer {
                            player,
                            revision,
                            combat_reward_rx,
                            vending_rx,
                            remote_recall_rx,
                        };
                        match response.send(transfer) {
                            Ok(()) => return,
                            Err(returned) => {
                                player = returned.player;
                                revision = returned.revision;
                                combat_reward_rx = returned.combat_reward_rx;
                                vending_rx = returned.vending_rx;
                                remote_recall_rx = returned.remote_recall_rx;
                                let mut world = world.lock().await;
                                if let Some(managed) =
                                    world.managed_characters.get_mut(&player.name)
                                {
                                    if managed.actor_token == actor_token
                                        && managed.claim_token.as_deref()
                                            == Some(claim_token.as_str())
                                    {
                                        managed.claim_token = None;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            _ = wait_for_effect_tick(clock.as_ref(), effect_tick_deadline) => {
                effect_tick_deadline += Duration::from_secs(1);
                if let Err(error) = advance_effect_tick(
                    &account,
                    &mut revision,
                    &mut player,
                    &world,
                    &storage_url,
                    &mut writer,
                    &mut map_rx,
                    &mut visibility,
                ).await {
                    tracing::warn!(
                        character = %player.name,
                        %error,
                        "offline-trust one-second player timer failed"
                    );
                }
                player.manage_time_seconds =
                    player.manage_time_seconds.saturating_sub(1).max(0);
                let mut world = world.lock().await;
                if world
                    .managed_characters
                    .get(&player.name)
                    .is_some_and(|managed| managed.actor_token == actor_token)
                {
                    world.online.insert(player.name.clone(), player.clone());
                }
            }
            Some(event) = combat_reward_rx.recv() => {
                if let Err(error) = advance_combat_event(
                    &account,
                    &mut revision,
                    &mut player,
                    &world,
                    &storage_url,
                    event,
                ).await {
                    tracing::warn!(character = %player.name, %error, "managed combat reward failed");
                }
            }
            Some(event) = vending_rx.recv() => {
                if let Err(error) = advance_vending_event(
                    &account,
                    &mut revision,
                    &mut player,
                    &world,
                    &storage_url,
                    event,
                ).await {
                    tracing::warn!(character = %player.name, %error, "managed vending event failed");
                }
            }
            Some(event) = remote_recall_rx.recv() => {
                if let Err(error) = deliver_remote_recall_event(
                    &account,
                    &mut revision,
                    &mut player,
                    &world,
                    &storage_url,
                    &mut writer,
                    &mut map_rx,
                    &mut visibility,
                    event,
                ).await {
                    tracing::warn!(character = %player.name, %error, "managed remote-owner event failed");
                }
            }
        }
    }
}

/// Convenience: queue an S2C message for the client.
macro_rules! send {
    ($writer:expr, $msg:expr) => {{
        $writer.push(Outgoing::Message($msg));
    }};
}

#[derive(Debug)]
pub(crate) struct AuthenticatedLobbyResult {
    pub replies: Vec<S2cMsg>,
    pub selected: Option<db::LoadedPlayer>,
}

const SOURCE_RECONNECT_RELEASE_GRACE: Duration = Duration::from_secs(2);

/// A page refresh closes the old WebSocket and opens its replacement almost
/// immediately. The old task persists its final player snapshot before it
/// releases `character_sessions`, so rejecting the replacement on its first
/// SelectChar creates a user-visible, timing-dependent "already online" login
/// failure. Wait only for the exact same account/character owner; every other
/// ownership conflict remains an immediate rejection.
async fn wait_for_connected_selection_release(
    world: &SharedWorld,
    account: &str,
    character: &str,
    grace: Duration,
) -> Result<()> {
    let deadline = tokio::time::Instant::now() + grace;
    // A disconnect save being written (outside the world lock) is waited for
    // past `grace`, up to the storage busy timeout plus a margin.
    let saving_deadline = tokio::time::Instant::now() + DISCONNECT_SAVE_WAIT_LIMIT;
    loop {
        let (waiting_for_same_owner, saving) = {
            let world = world.lock().await;
            let saving = world.disconnect_saves_in_flight.contains(character);
            let waiting = match world.character_sessions.get(character) {
                Some(active) if active.account == account => true,
                // Source RecvPlayerGet: player owned by another account.
                Some(_) => anyhow::bail!("角色帐号不对应"),
                None => {
                    if world
                        .character_sessions
                        .values()
                        .any(|active| active.account == account)
                    {
                        anyhow::bail!("您要登录的帐号已经在线");
                    }
                    false
                }
            };
            (waiting, saving)
        };
        if !waiting_for_same_owner {
            return Ok(());
        }
        let now = tokio::time::Instant::now();
        if now >= deadline && !(saving && now < saving_deadline) {
            anyhow::bail!("角色已经在线");
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// How long a selection waits for a disconnect save that is still being
/// written: the SQLite busy timeout (10 s) plus a margin.
const DISCONNECT_SAVE_WAIT_LIMIT: Duration = Duration::from_secs(15);

#[cfg(test)]
#[tokio::test]
async fn same_owner_character_selection_waits_for_disconnect_release() {
    // Arrange
    let world = std::sync::Arc::new(tokio::sync::Mutex::new(crate::world::World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    )));
    let player = PlayerState {
        name: "刷新少侠".into(),
        ..PlayerState::default()
    };
    let token = register_online_player(&world, "owner", &player)
        .await
        .expect("first session");
    let release_world = world.clone();
    let release_player = player.clone();
    let release = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(30)).await;
        unregister_online_player(&release_world, "owner", &release_player, &token).await
    });

    // Act
    let result = wait_for_connected_selection_release(
        &world,
        "owner",
        "刷新少侠",
        Duration::from_millis(250),
    )
    .await;

    // Assert
    assert!(result.is_ok(), "{result:?}");
    assert!(release.await.expect("release task"));
    assert!(world.lock().await.character_sessions.is_empty());
}

#[cfg(test)]
#[tokio::test]
async fn character_selection_does_not_wait_for_a_different_owner() {
    // Arrange
    let world = std::sync::Arc::new(tokio::sync::Mutex::new(crate::world::World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    )));
    let player = PlayerState {
        name: "占用角色".into(),
        ..PlayerState::default()
    };
    register_online_player(&world, "first-owner", &player)
        .await
        .expect("first session");

    // Act
    let result = wait_for_connected_selection_release(
        &world,
        "second-owner",
        "占用角色",
        Duration::from_secs(1),
    )
    .await;

    // Assert
    assert_eq!(
        result
            .expect_err("different owner must be rejected")
            .to_string(),
        "角色帐号不对应"
    );
}

fn lobby_result(reply: S2cMsg) -> AuthenticatedLobbyResult {
    AuthenticatedLobbyResult {
        replies: vec![reply],
        selected: None,
    }
}

fn source_character_brief(player: &PlayerState) -> xlqy3_shared::models::CharBrief {
    xlqy3_shared::models::CharBrief {
        name: player.name.clone(),
        level: player.level,
        profession: player.profession,
        gender: player.gender,
        map: player.map.clone(),
        portrait: player.portrait,
    }
}

fn source_character_creation_name_error(name: &str) -> Option<String> {
    // Intentional divergence: the source refused names on its abuse list or
    // outside its byte classes ("角色名称不合法"). The user removed that
    // check; only the GBK length limits remain.
    let (encoded, _, _) = encoding_rs::GBK.encode(name);
    if encoded.len() < 2 {
        return Some(xlqy3_shared::tr!("角色名称最少1个汉字或2个字母").into());
    }
    if encoded.len() > 16 {
        return Some(xlqy3_shared::tr!("角色名称最多8个汉字或16个字母").into());
    }
    // `db::build_source_character` still enforces the CP936 byte classes
    // (ASCII letters/digits, GB2312 hanzi). Refuse such names here with the
    // source lobby message instead of failing the whole create request.
    if !db::source_valid_character_name(name) {
        return Some(xlqy3_shared::tr!("角色名称不合法").into());
    }
    None
}

async fn source_character_creation_online_error(
    world: &SharedWorld,
    account: &str,
    name: &str,
) -> Option<String> {
    let world = world.lock().await;
    let name_online = world
        .character_sessions
        .keys()
        .chain(world.managed_characters.keys())
        .any(|online_name| online_name.eq_ignore_ascii_case(name));
    if name_online {
        return Some(xlqy3_shared::tr!("角色已经在线").into());
    }
    let account_online = world
        .character_sessions
        .values()
        .any(|session| session.account == account)
        || world
            .managed_characters
            .values()
            .any(|managed| managed.account == account);
    account_online.then(|| xlqy3_shared::tr!("帐号已经在线").into())
}

const SOURCE_NEWCOMER_SCRIPT_ID: &str = r"task\新人\新人出生.txt";
const SOURCE_NEWCOMER_SCRIPT_VIRTUAL_PATH: &str = r"\Task\新人\新人出生.txt";
const SOURCE_NEWCOMER_SCRIPT_SOURCE_PATH: &str = "Usr/GameServer/Task/新人/新人出生.txt";
const SOURCE_NEWCOMER_SCRIPT_SHA256: &str =
    "c0b9b17957d3d36e280c964c6841a6178154f30d858cdb7222c68420804cd366";

fn source_newcomer_item_names(player: &PlayerState) -> Result<&'static [&'static str; 12]> {
    let names = match (player.gender, player.profession) {
        (xlqy3_shared::models::Gender::Male, xlqy3_shared::models::Profession::Buddhist) => &[
            "尺素仙笺",
            "新手大礼包",
            "霜冥刃",
            "武圣战甲",
            "辟邪头盔",
            "鬼煞护腕",
            "赤壁回春",
            "狂战靴",
            "启缘钻戒",
            "启缘钻戒",
            "雷霆",
            "雪刃虎",
        ],
        (xlqy3_shared::models::Gender::Male, xlqy3_shared::models::Profession::Scholar) => &[
            "尺素仙笺",
            "新手大礼包",
            "炎钺杖",
            "沧海法衣",
            "金光冠",
            "霹雳护手",
            "赤壁回春",
            "魔舞之靴",
            "启缘钻戒",
            "启缘钻戒",
            "乱羽",
            "雪刃虎",
        ],
        (xlqy3_shared::models::Gender::Male, xlqy3_shared::models::Profession::Taoist) => &[
            "尺素仙笺",
            "新手大礼包",
            "斩龙剑",
            "玄武道衣",
            "麒麟道冠",
            "神机护腕",
            "赤壁回春",
            "智者之靴",
            "启缘钻戒",
            "启缘钻戒",
            "幻象",
            "雪刃虎",
        ],
        (xlqy3_shared::models::Gender::Female, xlqy3_shared::models::Profession::Buddhist) => &[
            "尺素仙笺",
            "新手大礼包",
            "祝融宝刀",
            "炎灵宝衣",
            "红玉金冠",
            "藏玉手镯",
            "吉祥项链",
            "追星踏影靴",
            "缘启钻戒",
            "缘启钻戒",
            "雷霆",
            "雪刃虎",
        ],
        (xlqy3_shared::models::Gender::Female, xlqy3_shared::models::Profession::Scholar) => &[
            "尺素仙笺",
            "新手大礼包",
            "寒戈杖",
            "澜沧法裙",
            "凤眼笄",
            "帝女手镯",
            "吉祥项链",
            "紫霞逐月靴",
            "缘启钻戒",
            "缘启钻戒",
            "乱羽",
            "雪刃虎",
        ],
        (xlqy3_shared::models::Gender::Female, xlqy3_shared::models::Profession::Taoist) => &[
            "尺素仙笺",
            "新手大礼包",
            "业火剑",
            "三霄法裙",
            "金蝶钗",
            "含香手镯",
            "吉祥项链",
            "莲花环绕靴",
            "缘启钻戒",
            "缘启钻戒",
            "幻象",
            "雪刃虎",
        ],
        (_, xlqy3_shared::models::Profession::None) => {
            anyhow::bail!("source newcomer onboarding has no profession")
        }
    };
    Ok(names)
}

fn source_newcomer_skill_ids(player: &PlayerState) -> Result<&'static [&'static str]> {
    let ids: &[&str] = match player.profession {
        xlqy3_shared::models::Profession::Buddhist => &[
            "生活/剥取",
            xlqy3_shared::tr!("生活/捕捉"),
            xlqy3_shared::tr!("生活/采集"),
            xlqy3_shared::tr!("生活/挖矿"),
            xlqy3_shared::tr!("释家/武道/001"),
            xlqy3_shared::tr!("释家/禅宗/001"),
            xlqy3_shared::tr!("释家/禅宗/002"),
            xlqy3_shared::tr!("释家/密宗/001"),
        ],
        xlqy3_shared::models::Profession::Scholar => &[
            "生活/剥取",
            xlqy3_shared::tr!("生活/捕捉"),
            xlqy3_shared::tr!("生活/采集"),
            xlqy3_shared::tr!("生活/挖矿"),
            xlqy3_shared::tr!("儒家/火系/001"),
            xlqy3_shared::tr!("儒家/火系/003"),
            xlqy3_shared::tr!("儒家/电系/001"),
            xlqy3_shared::tr!("儒家/电系/002"),
            xlqy3_shared::tr!("儒家/电系/003"),
            xlqy3_shared::tr!("儒家/冰系/001"),
            xlqy3_shared::tr!("儒家/冰系/002"),
            xlqy3_shared::tr!("儒家/冰系/003"),
        ],
        xlqy3_shared::models::Profession::Taoist => &[
            "生活/剥取",
            xlqy3_shared::tr!("生活/捕捉"),
            xlqy3_shared::tr!("生活/采集"),
            xlqy3_shared::tr!("生活/挖矿"),
            xlqy3_shared::tr!("道家/咒术/001"),
            xlqy3_shared::tr!("道家/咒术/002"),
            xlqy3_shared::tr!("道家/符术/001"),
            xlqy3_shared::tr!("道家/符术/002"),
            xlqy3_shared::tr!("道家/剑术/001"),
            xlqy3_shared::tr!("道家/剑术/002"),
        ],
        xlqy3_shared::models::Profession::None => {
            anyhow::bail!("source newcomer onboarding has no profession")
        }
    };
    Ok(ids)
}

/// Execute the exact deployed newcomer server script at the one fresh-create
/// admission boundary used by the selected client. This is intentionally not
/// a reconnect/login hook: a level-one character may reconnect many times.
fn apply_source_newcomer_onboarding(
    world: &crate::world::World,
    player: &mut PlayerState,
) -> Result<()> {
    anyhow::ensure!(
        player.level == 1
            && player.skills.is_empty()
            && player.inventory.bag.iter().all(Option::is_none)
            && player.inventory.equip.iter().all(Option::is_none),
        "source newcomer script requires pristine constructor state"
    );
    let before = player.clone();
    let ir = world
        .data
        .task_ir
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable during onboarding"))?;
    let script = ir
        .script(SOURCE_NEWCOMER_SCRIPT_ID)
        .ok_or_else(|| anyhow::anyhow!("selected source newcomer script is unavailable"))?;
    anyhow::ensure!(
        script.id == SOURCE_NEWCOMER_SCRIPT_ID
            && script.runtime == "server"
            && script.virtual_path == SOURCE_NEWCOMER_SCRIPT_VIRTUAL_PATH
            && script.entry_procedure == "Main"
            && script.source_vm_parse_status == "source-vm-parseable"
            && script.source_vm_first_invalid_line.is_none()
            && script.source.path == SOURCE_NEWCOMER_SCRIPT_SOURCE_PATH
            && script.source.sha256 == SOURCE_NEWCOMER_SCRIPT_SHA256
            && script.source.bytes == 4_045
            && script.source.encoding == "utf-8-sig"
            && !script.source.decode_replacement
            && script.operation_counts.get("host_call") == Some(&89),
        "selected source newcomer script metadata drifted"
    );

    let mut dialogue = crate::task_ir::TaskDialogueSession::new_detached_script(
        script,
        "new-character/onboarding".into(),
        player,
    )?;
    let advance = dialogue.start_with_runtime(
        player,
        &world.data.task_objectives,
        &world.data.items,
        &world.data.skills,
        ir,
    )?;
    anyhow::ensure!(
        advance.complete
            && advance.mutated
            && advance.effects.inventory_changed
            && advance.effects.skills_changed
            && advance.effects.attributes_changed,
        "selected source newcomer script did not complete both grant sets"
    );
    anyhow::ensure!(
        !advance.effects.gold_changed
            && !advance.effects.fame_changed
            && !advance.effects.honor_changed
            && !advance.effects.state_changed
            && !advance.effects.leveled_up
            && !advance.effects.travel_changed
            // AddSpcSkill's 「你学会了『%s』技能」 lines are the only
            // messages; they precede the first login and are not delivered.
            && advance.effects.system_messages.iter().all(|message| {
                player.skills.iter().any(|skill| {
                    *message == xlqy3_shared::tr!("你学会了『{}』技能", skill.name)
                })
            })
            && advance.effects.craft_results.is_empty()
            && advance.presentation_messages.is_empty()
            && advance.world_actions.is_empty()
            && advance.database_actions.is_empty(),
        "selected source newcomer script crossed its item/skill grant boundary"
    );
    anyhow::ensure!(
        matches!(
            advance.message,
            Some(S2cMsg::DialogueNode {
                kind: xlqy3_shared::models::DialogueNodeKind::End,
                ..
            })
        ),
        "selected source newcomer script yielded an interactive dialogue"
    );

    let expected_names = source_newcomer_item_names(player)?;
    let mut actual_names = player
        .inventory
        .bag
        .iter()
        .flatten()
        .map(|item| item.name.as_str())
        .collect::<Vec<_>>();
    let mut sorted_expected_names = expected_names.as_slice().to_vec();
    actual_names.sort_unstable();
    sorted_expected_names.sort_unstable();
    anyhow::ensure!(
        actual_names == sorted_expected_names,
        "selected source newcomer script granted the wrong item bundle"
    );
    for item in player.inventory.bag.iter().flatten() {
        anyhow::ensure!(
            item.quantity == 1 && item.bound && item.source_instance_id != 0,
            "selected source newcomer item '{}' lost its bound unit identity",
            item.name
        );
        match item.name.as_str() {
            "尺素仙笺" | "新手大礼包" => {}
            "雷霆" | "乱羽" | "幻象" => anyhow::ensure!(
                item.item_class == 3 && item.quality == 0 && item.appearance_flags == 0,
                "selected source newcomer effect item '{}' metadata drifted",
                item.name
            ),
            "雪刃虎" => anyhow::ensure!(
                item.item_class == 4 && item.quality == 4 && item.appearance_flags == 9_999_999,
                "selected source newcomer mount metadata drifted"
            ),
            // Source GiveTaskItem(name,4,1,7688479,1). The 满buff policy that
            // used to finalize these was removed (decision 22, 2026-11-19).
            _ => anyhow::ensure!(
                item.item_class == 4 && item.quality == 1 && item.appearance_flags == 7_688_479,
                "selected source newcomer equipment '{}' metadata drifted",
                item.name
            ),
        }
    }
    anyhow::ensure!(
        player.inventory.bag_traversal_order.len() == expected_names.len()
            && player.inventory.equip.iter().all(Option::is_none)
            && player.inventory.quick.iter().all(Option::is_none)
            && player.inventory.quick_traversal_order.is_empty()
            && player.inventory.craft.iter().all(Option::is_none)
            && player.inventory.cursor.is_none()
            && player.inventory.pending_pick_items.is_empty()
            && player.inventory.sale.iter().all(Option::is_none)
            && player.inventory.store.iter().all(Option::is_none)
            && player.inventory.trade.iter().all(Option::is_none),
        "selected source newcomer script mutated a non-bag item container"
    );

    let expected_skill_ids = source_newcomer_skill_ids(player)?;
    anyhow::ensure!(
        player
            .skills
            .iter()
            .map(|skill| skill.skill_id.as_str())
            .eq(expected_skill_ids.iter().copied())
            && player
                .skills
                .iter()
                .all(|skill| skill.level == 0 && skill.exp == 0 && skill.cooldown_ticks == 0),
        "selected source newcomer script granted the wrong skill bundle"
    );

    let mut after_without_grants = player.clone();
    after_without_grants.inventory = before.inventory.clone();
    after_without_grants.skills = before.skills.clone();
    anyhow::ensure!(
        serde_json::to_value(after_without_grants)? == serde_json::to_value(before)?,
        "selected source newcomer script changed non-grant character state"
    );
    Ok(())
}

/// Create one source character after authentication. Expected source
/// rejections remain typed lobby results; storage/catalogue failures are
/// returned to the transport as real errors.
pub(crate) async fn create_authenticated_character(
    world: &SharedWorld,
    storage_url: &str,
    account: &str,
    name: String,
    gender: u16,
    portrait: u16,
    profession: u16,
) -> Result<AuthenticatedLobbyResult> {
    if gender > 1 || portrait != 0 || profession > 2 {
        return Ok(lobby_result(S2cMsg::CreateCharResult {
            ok: false,
            reason: xlqy3_shared::tr!("角色创建数据不合法").into(),
            character: None,
        }));
    }
    let (name_error, has_source_map) = {
        let world = world.lock().await;
        (
            source_character_creation_name_error(&name),
            world.maps.contains_key(db::SOURCE_CREATION_MAP_ID),
        )
    };
    if let Some(reason) = name_error {
        return Ok(lobby_result(S2cMsg::CreateCharResult {
            ok: false,
            reason,
            character: None,
        }));
    }
    anyhow::ensure!(
        has_source_map,
        "selected source creation map '{}' is not loaded",
        db::SOURCE_CREATION_MAP_ID
    );
    if let Some(reason) = source_character_creation_online_error(world, account, &name).await {
        return Ok(lobby_result(S2cMsg::CreateCharResult {
            ok: false,
            reason,
            character: None,
        }));
    }

    let spawn_index = rand::thread_rng().gen_range(0..db::SOURCE_CREATION_SPAWNS.len()) as u8;
    let spec = db::SourceCharacterCreationSpec {
        name,
        source_gender: gender,
        source_portrait: portrait,
        source_profession: profession,
        spawn_index,
    };
    let prepared = {
        let world = world.lock().await;
        db::prepare_source_character_with_onboarding(&spec, |player| {
            new_character::onboard(&world, player)
        })?
    };
    let creation = {
        let (storage_url, account) = (storage_url.to_owned(), account.to_owned());
        crate::runtime::storage_blocking(move || {
            db::insert_prepared_source_character(&storage_url, &account, prepared)
        })
        .await?
    };
    match creation {
        db::SourceCharacterCreationOutcome::Created(loaded) => {
            let character = source_character_brief(&loaded.player);
            Ok(AuthenticatedLobbyResult {
                replies: vec![S2cMsg::CreateCharResult {
                    ok: true,
                    reason: String::new(),
                    character: Some(character),
                }],
                selected: Some(loaded),
            })
        }
        db::SourceCharacterCreationOutcome::RejectedNameOccupied => {
            Ok(lobby_result(S2cMsg::CreateCharResult {
                ok: false,
                reason: xlqy3_shared::tr!("角色名称已经存在").into(),
                character: None,
            }))
        }
    }
}

/// 删除角色 in the lobby (source CharSelect.cpp:296-311, GameServer
/// GameMain.cpp:1575-1606, ChatMain.cpp:382-409). The account is already
/// authenticated and the client has confirmed the typed name, so no password
/// is checked again. The source skipped online characters; this also refuses
/// 托管 characters and, so no guild or marriage points at a missing member,
/// a character still in a guild or married (remake decision).
pub(crate) async fn delete_authenticated_character(
    world: &SharedWorld,
    storage_url: &str,
    account: &str,
    name: String,
) -> Result<S2cMsg> {
    let refused = |reason: &str| S2cMsg::DeleteCharResult {
        ok: false,
        reason: reason.into(),
        name: name.clone(),
    };
    if name.trim().is_empty() {
        return Ok(refused(xlqy3_shared::tr!("角色名不存在")));
    }
    if let Err(error) =
        wait_for_connected_selection_release(world, account, &name, SOURCE_RECONNECT_RELEASE_GRACE)
            .await
    {
        return Ok(refused(&error.to_string()));
    }
    if world.lock().await.managed_characters.contains_key(&name) {
        return Ok(refused(xlqy3_shared::tr!("角色正在离线托管，不能删除")));
    }
    let Some(loaded) = load_player_record_blocking(storage_url, account, &name).await? else {
        return Ok(refused(xlqy3_shared::tr!("角色名不存在")));
    };
    if !loaded.player.guild_name.is_empty() {
        return Ok(refused(xlqy3_shared::tr!("请先退出帮派再删除角色")));
    }
    if loaded.player.married || !loaded.player.partner.is_empty() {
        return Ok(refused(xlqy3_shared::tr!("请先解除婚姻再删除角色")));
    }
    let deleted = {
        let (storage_url, account, name, revision) = (
            storage_url.to_owned(),
            account.to_owned(),
            name.clone(),
            loaded.revision,
        );
        crate::runtime::storage_blocking(move || {
            db::soft_delete_character(&storage_url, &account, &name, revision)
        })
        .await?
    };
    Ok(match deleted {
        db::CharacterDeleteOutcome::Deleted => S2cMsg::DeleteCharResult {
            ok: true,
            reason: String::new(),
            name,
        },
        db::CharacterDeleteOutcome::Missing => refused(xlqy3_shared::tr!("角色名不存在")),
        db::CharacterDeleteOutcome::Stale => {
            refused(xlqy3_shared::tr!("角色数据正在保存，请稍后再试"))
        }
    })
}

/// Process one message after LoginOk and before world admission. Selection is
/// strictly an owned-row lookup; only the explicit CreateChar path can insert.
/// `db::load_player_record` on the blocking thread pool.
async fn load_player_record_blocking(
    storage_url: &str,
    account: &str,
    name: &str,
) -> Result<Option<db::LoadedPlayer>> {
    let (storage_url, account, name) = (storage_url.to_owned(), account.to_owned(), name.to_owned());
    crate::runtime::storage_blocking(move || db::load_player_record(&storage_url, &account, &name))
        .await
}

pub(crate) async fn handle_authenticated_lobby(
    world: &SharedWorld,
    storage_url: &str,
    account: &str,
    message: xlqy3_shared::models::C2sMsg,
) -> Result<AuthenticatedLobbyResult> {
    use xlqy3_shared::models::C2sMsg;

    match message {
        C2sMsg::SelectChar { name } => {
            if let Err(error) = wait_for_connected_selection_release(
                world,
                account,
                &name,
                SOURCE_RECONNECT_RELEASE_GRACE,
            )
            .await
            {
                return Ok(lobby_result(S2cMsg::SelectCharFail {
                    reason: error.to_string(),
                }));
            }
            // Load only after the previous connected owner has durably saved
            // and released its admission. Loading before the wait can revive a
            // stale pre-disconnect snapshot even when admission later succeeds.
            let Some(loaded) = load_player_record_blocking(storage_url, account, &name).await?
            else {
                return Ok(lobby_result(S2cMsg::SelectCharFail {
                    reason: xlqy3_shared::tr!("角色不存在或不属于此帐号").into(),
                }));
            };
            if let Err(error) = managed_character_selection_preview(world, account, &name).await {
                return Ok(lobby_result(S2cMsg::SelectCharFail {
                    reason: error.to_string(),
                }));
            }
            Ok(AuthenticatedLobbyResult {
                replies: Vec::new(),
                selected: Some(loaded),
            })
        }
        C2sMsg::CreateChar {
            name,
            gender,
            portrait,
            profession,
        } => {
            create_authenticated_character(
                world,
                storage_url,
                account,
                name,
                gender,
                portrait,
                profession,
            )
            .await
        }
        C2sMsg::DeleteChar { name } => {
            let reply = delete_authenticated_character(world, storage_url, account, name).await?;
            Ok(lobby_result(reply))
        }
        _ => Ok(AuthenticatedLobbyResult {
            replies: Vec::new(),
            selected: None,
        }),
    }
}

/// Outcome of one pre-lobby message (source `RecvLogin` + `LoginMain`).
pub(crate) enum LoginStep {
    /// Credentials accepted: enter the character lobby as this account,
    /// logged in from this kind of client.
    Authenticated {
        account: String,
        client_kind: xlqy3_shared::models::ClientKind,
        /// Display language of this session (never saved).
        locale: xlqy3_shared::i18n::Locale,
        /// Logged in with the password (not a resume token): the transport
        /// issues a fresh resume token for the automatic reconnect.
        issue_resume_token: bool,
    },
    /// Refused; send this `LoginFail` and keep waiting.
    Refused(S2cMsg),
    /// Not a login message.
    Ignored,
}

/// How long a reconnecting client may wait for its previous session of the
/// same account to finish saving before the login counts as a duplicate.
const ACCOUNT_RELEASE_GRACE: Duration = Duration::from_secs(2);

/// Shared login/registration handling for every transport, matching the
/// source order: lowercase the account, reject an invalid name, reject an
/// account that is already online, then check the password (a new name is
/// created on first login).
pub(crate) async fn login_step(
    msg: xlqy3_shared::models::C2sMsg,
    world: &SharedWorld,
    storage_url: &str,
) -> Result<LoginStep> {
    use xlqy3_shared::models::C2sMsg;
    let refused = |reason: &str| {
        LoginStep::Refused(S2cMsg::LoginFail {
            reason: reason.into(),
        })
    };
    if let C2sMsg::Resume {
        token,
        version,
        client_kind,
        locale,
    } = msg
    {
        return resume_step(&token, version, client_kind, locale, world, storage_url).await;
    }
    let (account, password, register, client_kind, requested_locale) = match msg {
        C2sMsg::Login {
            account,
            password,
            version,
            client_kind,
            locale,
        } => {
            // Source RecvLogin compares the client check code first.
            if version != xlqy3_shared::LOGIN_VERSION {
                tracing::info!(version, "login refused: outdated client");
                return Ok(refused(xlqy3_shared::tr!("客户端版本已经过期，请更新客户端")));
            }
            (account, password, false, client_kind, locale)
        }
        // The registering client's kind only labels its presence; a
        // registration never takes over a live session.
        C2sMsg::Register {
            account,
            password,
            client_kind,
            locale,
            ..
        } => (account, password, true, client_kind, locale),
        _ => return Ok(LoginStep::Ignored),
    };
    // i18n: the session's display language. Absent (older clients) is
    // Chinese; a value this server does not know fails closed.
    let Some(locale) = requested_locale.resolve() else {
        tracing::info!(value = requested_locale.0, "login refused: unsupported locale");
        return Ok(refused(xlqy3_shared::i18n::UNSUPPORTED_LOCALE));
    };
    let authenticated = |account: String| LoginStep::Authenticated {
        account,
        client_kind,
        locale,
        issue_resume_token: true,
    };
    let account = db::normalize_account(account.trim());
    if !db::valid_account_name(&account) {
        tracing::info!(account = %account, "login refused: invalid account name");
        return Ok(refused(xlqy3_shared::tr!("你要登录的帐号不合法")));
    }
    if !register && takeover::legacy_reconnect_guarded(world, &account, client_kind).await {
        tracing::info!(account = %account, "login refused: legacy reconnect after a takeover");
        return Ok(refused(xlqy3_shared::tr!("您要登录的帐号已经在线")));
    }
    let takes_over = !register;
    if !takes_over && account_online_after_grace(world, &account, ACCOUNT_RELEASE_GRACE).await {
        tracing::info!(account = %account, "login refused: account already online");
        return Ok(refused(xlqy3_shared::tr!("您要登录的帐号已经在线")));
    }
    if register {
        let registered = {
            let (storage_url, account, password) =
                (storage_url.to_owned(), account.clone(), password.clone());
            crate::runtime::storage_blocking(move || {
                db::register_account(&storage_url, &account, &password)
            })
            .await?
        };
        return Ok(match registered {
            Ok(()) => authenticated(account),
            Err(refusal) => refused(refusal.message()),
        });
    }
    let verified = {
        let (storage_url, account, password) =
            (storage_url.to_owned(), account.clone(), password.clone());
        crate::runtime::storage_blocking(move || {
            db::verify_account(&storage_url, &account, &password)
        })
        .await?
    };
    if !verified {
        tracing::info!(account = %account, "login refused: wrong password");
        return Ok(refused(xlqy3_shared::tr!("你要登录的帐号密码有误")));
    }
    // Only a verified login may replace a live session; it always gets the
    // account (a session that does not release is forced, see `takeover`).
    if takes_over {
        takeover::take_over_account(world, &account, takeover::TAKEOVER_RELEASE_GRACE).await;
    }
    Ok(authenticated(account))
}

/// Shown when a resume token no longer resumes (a newer password login of
/// the account, expiry, or a server-side revocation): log in again.
pub(crate) const RESUME_EXPIRED: &str = xlqy3_shared::tr!("登录已失效，请重新登录");

/// `C2sResume`: the automatic reconnect logs in again with its in-memory
/// token. Same version and locale checks as `Login`; a valid token takes the
/// account over like a verified password login.
async fn resume_step(
    token: &str,
    version: u32,
    client_kind: xlqy3_shared::models::ClientKind,
    requested_locale: xlqy3_shared::i18n::RequestedLocale,
    world: &SharedWorld,
    storage_url: &str,
) -> Result<LoginStep> {
    let refused = |reason: &str| {
        LoginStep::Refused(S2cMsg::LoginFail {
            reason: reason.into(),
        })
    };
    if version != xlqy3_shared::LOGIN_VERSION {
        tracing::info!(version, "resume refused: outdated client");
        return Ok(refused(xlqy3_shared::tr!("客户端版本已经过期，请更新客户端")));
    }
    let Some(locale) = requested_locale.resolve() else {
        return Ok(refused(xlqy3_shared::i18n::UNSUPPORTED_LOCALE));
    };
    let resumed = {
        let (storage_url, token) = (storage_url.to_owned(), token.to_owned());
        tokio::task::spawn_blocking(move || db::resume_tokens::resume(&storage_url, &token))
            .await??
    };
    let Some(account) = resumed else {
        tracing::info!("resume refused: unknown or expired token");
        return Ok(refused(RESUME_EXPIRED));
    };
    tracing::info!(account = %account, "resumed after a dropped connection");
    takeover::take_over_account(world, &account, takeover::TAKEOVER_RELEASE_GRACE).await;
    Ok(LoginStep::Authenticated {
        account,
        client_kind,
        locale,
        issue_resume_token: false,
    })
}

/// Whether any character of `account` still has a live session.
async fn account_online(world: &SharedWorld, account: &str) -> bool {
    world
        .lock()
        .await
        .character_sessions
        .values()
        .any(|active| active.account == account)
}

async fn account_online_after_grace(world: &SharedWorld, account: &str, grace: Duration) -> bool {
    let deadline = tokio::time::Instant::now() + grace;
    loop {
        if !account_online(world, account).await {
            return false;
        }
        if tokio::time::Instant::now() >= deadline {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn enter_stand_state(player: &mut PlayerState, world: &SharedWorld, direction: u8) {
    enter_stand_state_in(player, &mut *world.lock().await, direction);
}

/// [`enter_stand_state`] on the world itself (inside a world job).
fn enter_stand_state_in(player: &mut PlayerState, w: &mut crate::world::World, direction: u8) {
    clear_basic_attack(player);
    cancel_pending_skill_cast(player);
    let interrupted_resource = interrupt_pending_resource_action(player, "interrupted-by-action");
    movement::stand(player, direction);
    player.entity_state = EntityState::Stand;
    player.appearance_action = 0;
    if let Some(online) = w.online.get_mut(&player.name) {
        online.move_running = false;
        online.move_direction = player.move_direction;
        online.entity_state = player.entity_state;
        online.appearance_action = 0;
        online.pending_resource_action = None;
    }
    if let (Some(map), Some(message)) = (w.maps.get(&player.map), interrupted_resource) {
        map.broadcast(message);
    }
}

/// Server-owned `RecvSpcLife` mount knock-off (GameClient GameMain.cpp:
/// 1259-1263): a rider that lost life is dismounted on a 1-in-5 roll.
pub(crate) async fn knock_off_mount_after_hit(
    player: &mut PlayerState,
    life_before: i32,
    world: &SharedWorld,
    rng: &mut impl rand::Rng,
) -> bool {
    let world = world.lock().await;
    let now = world.simulation_clock.now();
    let ground_passable =
        world
            .data
            .passability
            .is_passable(&player.map, player.x, player.y, false);
    let roll = rng.gen_range(1..=5u8);
    if !crate::mounts::source_hit_knocks_off_mount(player, life_before, ground_passable, now, roll)
    {
        return false;
    }
    player.mount_active = false;
    player.last_mount_toggle = Some(now);
    world.data.mounts.synchronize_player(player);
    true
}

/// Source `KmGame::RecvSpcEnterMap` (GameClient GameMain.cpp:1219-1248) ends
/// with `m_Spc.DoStand()`: every map entry lands the character in NPC_STAND,
/// keeping its mount bit. A Run/MountedRun that crossed a portal must not
/// survive onto the new map, or Q (`只能在站立状态上下坐骑`) and the
/// Assistant's GetDownMount-before-attack keep failing until a manual step.
pub(crate) fn stand_after_enter_map(player: &mut PlayerState) {
    movement::reset_run(player);
    clear_basic_attack(player);
    if !player.dead {
        player.entity_state = EntityState::Stand;
        player.appearance_action = 0;
    }
}

async fn enter_current_stand_state(player: &mut PlayerState, world: &SharedWorld) {
    let direction = player.move_direction;
    enter_stand_state(player, world, direction).await;
}

/// [`enter_current_stand_state`] on the world itself (inside a world job).
fn enter_current_stand_state_in(player: &mut PlayerState, w: &mut crate::world::World) {
    let direction = player.move_direction;
    enter_stand_state_in(player, w, direction);
}

fn player_action_result(
    player: &PlayerState,
    kind: ActionKind,
    result: ActionResultKind,
    target_id: &str,
    ability: &str,
    target_x: u16,
    target_y: u16,
    item_name: &str,
    quantity: u32,
    map_id: &str,
    reason: &str,
) -> S2cMsg {
    S2cMsg::ActionResult {
        kind,
        result,
        actor_id: crate::world::player_entity_id(&player.name),
        target_id: target_id.to_string(),
        ability: ability.to_string(),
        actor_x: player.x,
        actor_y: player.y,
        target_x,
        target_y,
        direction: player.move_direction,
        damage: 0,
        target_life: 0,
        target_life_max: 0,
        critical: false,
        item_name: item_name.to_string(),
        quantity,
        map_id: map_id.to_string(),
        reason: reason.to_string(),
        skill_id: String::new(),
        client_action_id: 0,
    }
}

fn correlate_skill_action(
    mut message: S2cMsg,
    stable_skill_id: &str,
    source_client_action_id: u64,
) -> S2cMsg {
    correlate_skill_action_in_place(&mut message, stable_skill_id, source_client_action_id);
    message
}

fn correlate_skill_action_in_place(
    message: &mut S2cMsg,
    stable_skill_id: &str,
    source_client_action_id: u64,
) {
    if let S2cMsg::ActionResult {
        skill_id,
        client_action_id,
        ..
    } = message
    {
        *skill_id = stable_skill_id.to_string();
        *client_action_id = source_client_action_id;
    }
}

fn released_skill_presentations(
    player: &PlayerState,
    cast: &PendingSkillCast,
    move_code: i32,
) -> Vec<S2cMsg> {
    let identity = cast.geometry_seed.to_string();
    crate::skills::source_visual_release_objects(
        move_code,
        cast.actor_x,
        cast.actor_y,
        cast.target_x,
        cast.target_y,
        cast.direction,
        cast.geometry_seed,
    )
    .into_iter()
    .map(|object| S2cMsg::SkillPresentation {
        kind: SkillPresentationKind::Released,
        cast_id: identity.clone(),
        geometry_seed: identity.clone(),
        actor_id: crate::world::player_entity_id(&player.name),
        target_id: cast.target_id.clone(),
        skill_id: cast.skill_id.clone(),
        level: cast.learned_level,
        actor_x: object.origin_x,
        actor_y: object.origin_y,
        target_x: object.destination_x,
        target_y: object.destination_y,
        direction: cast.direction,
        geometry_phase: object.geometry_phase,
        retire_x: 0,
        retire_y: 0,
        explode: false,
        map_id: cast.map_id.clone(),
        timer_carry: 0,
        duration_ms: u32::try_from(object.launch_delay.as_millis()).unwrap_or(u32::MAX),
    })
    .collect()
}

fn preparing_skill_presentation(
    player: &PlayerState,
    cast: &PendingSkillCast,
    duration_ms: u32,
) -> S2cMsg {
    let identity = cast.geometry_seed.to_string();
    S2cMsg::SkillPresentation {
        kind: SkillPresentationKind::Preparing,
        cast_id: identity.clone(),
        geometry_seed: identity,
        actor_id: crate::world::player_entity_id(&player.name),
        target_id: cast.target_id.clone(),
        skill_id: cast.skill_id.clone(),
        level: cast.learned_level,
        actor_x: cast.actor_x,
        actor_y: cast.actor_y,
        target_x: cast.target_x,
        target_y: cast.target_y,
        direction: cast.direction,
        geometry_phase: 0,
        retire_x: 0,
        retire_y: 0,
        explode: false,
        map_id: cast.map_id.clone(),
        timer_carry: 0,
        duration_ms,
    }
}

fn retired_skill_presentation(
    player: &PlayerState,
    impact: &PendingSkillImpact,
    retire_x: u16,
    retire_y: u16,
    explode: bool,
) -> S2cMsg {
    S2cMsg::SkillPresentation {
        kind: SkillPresentationKind::Retired,
        cast_id: impact.cast_token.to_string(),
        geometry_seed: impact.geometry_seed.to_string(),
        actor_id: crate::world::player_entity_id(&player.name),
        target_id: impact.target_id.clone(),
        skill_id: impact.skill_id.clone(),
        level: impact.learned_level,
        actor_x: impact.actor_x,
        actor_y: impact.actor_y,
        target_x: impact.target_x,
        target_y: impact.target_y,
        direction: impact.direction,
        geometry_phase: impact.geometry_phase,
        retire_x,
        retire_y,
        explode,
        map_id: impact.map_id.clone(),
        timer_carry: impact.timer_carry,
        duration_ms: 0,
    }
}

fn rejected_player_action(
    player: &PlayerState,
    kind: ActionKind,
    target_id: &str,
    ability: &str,
    reason: &str,
) -> S2cMsg {
    player_action_result(
        player,
        kind,
        ActionResultKind::Rejected,
        target_id,
        ability,
        0,
        0,
        "",
        0,
        &player.map,
        reason,
    )
}

fn appearance_action_name(action: u8) -> Option<&'static str> {
    match action {
        20 => Some(xlqy3_shared::tr!("抱拳")),
        21 => Some(xlqy3_shared::tr!("跪拜")),
        22 => Some(xlqy3_shared::tr!("睡觉")),
        23 => Some(xlqy3_shared::tr!("吹笛子")),
        24 => Some(xlqy3_shared::tr!("吹萧")),
        25 => Some(xlqy3_shared::tr!("弹琴")),
        26 => Some(xlqy3_shared::tr!("坐椅子")),
        27 => Some(xlqy3_shared::tr!("打伞")),
        28 => Some(xlqy3_shared::tr!("提灯笼")),
        _ => None,
    }
}

fn appearance_action_rejection(player: &PlayerState, action: u8) -> Option<&'static str> {
    if appearance_action_name(action).is_none() {
        Some("appearance-action-unknown")
    } else if player.is_mounted() {
        Some("appearance-action-mounted")
    } else if player.is_body_transformed() {
        Some("appearance-action-transformed")
    } else if player.dead {
        Some("appearance-action-dead")
    } else {
        None
    }
}

fn rejected_skill_action(
    player: &PlayerState,
    target_id: &str,
    ability: &str,
    stable_skill_id: &str,
    client_action_id: u64,
    reason: &str,
) -> S2cMsg {
    correlate_skill_action(
        rejected_player_action(player, ActionKind::Skill, target_id, ability, reason),
        stable_skill_id,
        client_action_id,
    )
}

#[cfg(test)]
#[test]
fn skill_action_results_preserve_stable_skill_and_client_action_ids() {
    let player = PlayerState {
        name: "少侠".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let event = rejected_skill_action(
        &player,
        "npc-7",
        "三昧真火",
        "儒家/火系/014",
        42,
        "cooldown",
    );
    assert!(matches!(
        event,
        S2cMsg::ActionResult {
            kind: ActionKind::Skill,
            result: ActionResultKind::Rejected,
            ref skill_id,
            client_action_id: 42,
            ref reason,
            ..
        } if skill_id == "儒家/火系/014" && reason == "cooldown"
    ));
}

#[cfg(test)]
#[test]
fn expression_guards_match_the_selected_client() {
    // Arrange / Act / Assert: unknown ids fail closed.
    let mut player = PlayerState::default();
    assert_eq!(
        appearance_action_rejection(&player, 19),
        Some("appearance-action-unknown")
    );

    // Arrange / Act / Assert: mounted state has source precedence.
    player.inventory.equip[8] = Some(xlqy3_shared::models::ItemSlot {
        name: "雪刃虎".into(),
        quantity: 1,
        ..xlqy3_shared::models::ItemSlot::default()
    });
    player.mount_id = 1;
    player.mount_active = true;
    assert_eq!(
        appearance_action_rejection(&player, 20),
        Some("appearance-action-mounted")
    );

    // Arrange / Act / Assert: transformation and death retain exact reasons.
    player.mount_active = false;
    player.cloth_appearance = 7 << 8;
    assert_eq!(
        appearance_action_rejection(&player, 20),
        Some("appearance-action-transformed")
    );
    player.cloth_appearance = 0;
    player.dead = true;
    assert_eq!(
        appearance_action_rejection(&player, 28),
        Some("appearance-action-dead")
    );
    player.dead = false;
    assert_eq!(appearance_action_rejection(&player, 28), None);
}

#[cfg(test)]
#[test]
fn joining_observer_receives_only_visible_persistent_expression_poses() {
    // Arrange
    let visible_player = PlayerState {
        name: "弹琴者".into(),
        x: 100,
        y: 200,
        move_direction: 6,
        appearance_action: 25,
        ..PlayerState::default()
    };
    let hidden_player = PlayerState {
        name: "隐藏者".into(),
        appearance_action: 20,
        ..PlayerState::default()
    };
    let idle_player = PlayerState {
        name: "站立者".into(),
        appearance_action: 0,
        ..PlayerState::default()
    };
    let online = [visible_player.clone(), hidden_player, idle_player.clone()]
        .into_iter()
        .map(|player| (player.name.clone(), player))
        .collect();
    let visible = [visible_player, idle_player]
        .into_iter()
        .map(|player| {
            crate::world::player_view_with(&player, &crate::skills::SkillCatalogue::default(), None)
        })
        .collect::<Vec<_>>();

    // Act
    let poses = visible_appearance_poses(&online, &visible);

    // Assert
    assert!(matches!(
        poses.as_slice(),
        [S2cMsg::PlayerStand {
            id,
            x: 100,
            y: 200,
            direction: 6,
            appearance_action: 25,
            ..
        }] if id == "entity/player/弹琴者"
    ));
}

fn authorize_shop(
    world: &crate::world::World,
    player: &PlayerState,
    shop_id: &str,
    npc_id: &str,
) -> std::result::Result<(crate::shop::ShopDefinition, String), &'static str> {
    let shop = world
        .data
        .shops
        .shop(shop_id)
        .ok_or("unknown-shop")?
        .clone();
    if shop.kind == ShopKind::Normal {
        if npc_id.is_empty() {
            let map_pk_mode = world.maps.get(&player.map).map(|map| map.pk_mode);
            crate::shop::authorize_assistant_transaction(&world.data.shops, map_pk_mode, shop_id)
                .map_err(|error| error.0)?;
            return Ok((shop, String::new()));
        }
        let map = world.maps.get(&player.map).ok_or("unknown-map")?;
        if map.pk_mode != 0 {
            return Err("normal-shop-disabled-outside-city");
        }
    }
    if shop.kind == ShopKind::Cash && shop.global_access {
        world
            .data
            .shops
            .authorize(shop_id, &player.map, None)
            .map_err(|error| error.0)?;
        return Ok((shop, String::new()));
    }
    if player.dead || npc_id.is_empty() {
        return Err("invalid-shop-npc");
    }
    let npc_name = world
        .validate_entity_target(&player.map, player.x, player.y, npc_id, EntityIntent::Talk)
        .map_err(|_| "invalid-shop-npc")?
        .template
        .name
        .clone();
    world
        .data
        .shops
        .authorize(shop_id, &player.map, Some(&npc_name))
        .map_err(|error| error.0)?;
    Ok((shop, npc_name))
}

fn rejected_shop_result(
    player: &PlayerState,
    reason: &str,
    shop_id: &str,
    item_name: &str,
    quantity: u16,
) -> S2cMsg {
    S2cMsg::ShopResult {
        ok: false,
        reason: reason.to_string(),
        shop_id: shop_id.to_string(),
        item_name: item_name.to_string(),
        quantity,
        currency: ShopCurrency::Unspecified,
        unit_price: 0,
        total_price: 0,
        gold: player.gold,
        store_gold: player.store_gold,
        item_gold: player.item_gold,
    }
}

/// 日志 entry of an accepted shop purchase or sale; the purchase's item
/// receipt is covered by it.
fn record_shop_log(
    player: &mut PlayerState,
    transaction: &crate::shop::ShopTransaction,
    bought: bool,
) {
    use xlqy3_shared::player_log::{PlayerLogEntry, CURRENCY_GOLD, CURRENCY_ITEM_GOLD};
    let currency = if transaction.currency == ShopCurrency::ItemGold {
        CURRENCY_ITEM_GOLD
    } else {
        CURRENCY_GOLD
    };
    let entry = PlayerLogEntry::shop(
        bought,
        &transaction.item_name,
        u64::from(transaction.quantity),
        transaction.total_price,
        currency,
    );
    crate::player_log::record(player, entry);
    crate::player_log::absorb_receipts(player);
}

fn accepted_shop_result(transaction: crate::shop::ShopTransaction) -> S2cMsg {
    S2cMsg::ShopResult {
        ok: true,
        reason: String::new(),
        shop_id: transaction.shop_id,
        item_name: transaction.item_name,
        quantity: transaction.quantity,
        currency: transaction.currency,
        unit_price: transaction.unit_price,
        total_price: transaction.total_price,
        gold: transaction.gold,
        store_gold: transaction.store_gold,
        item_gold: transaction.item_gold,
    }
}

fn currency_shop_result(player: &PlayerState, operation: &str, transferred: u64) -> S2cMsg {
    S2cMsg::ShopResult {
        ok: true,
        reason: String::new(),
        shop_id: String::new(),
        item_name: operation.to_string(),
        quantity: 0,
        currency: ShopCurrency::Gold,
        unit_price: 0,
        total_price: transferred,
        gold: player.gold,
        store_gold: player.store_gold,
        item_gold: player.item_gold,
    }
}

async fn begin_basic_attack_cycle(
    target_id: &str,
    require_source_approach_range: bool,
    now: Instant,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<bool> {
    begin_attack_cycle(
        target_id,
        require_source_approach_range,
        None,
        now,
        player,
        world,
        writer,
    )
    .await
}

/// Source action index `NPC_ATTACK`: the plain swing a transformed player's
/// forced attack uses (GameClient GameMain.cpp:740-741).
const SOURCE_NPC_ATTACK_ACTION: u8 = 6;

/// Ctrl+left click on the ground (强制攻击, GameClient GameMain.cpp:736-744):
/// `KmNpc::DoAttack` swings toward the snapped cell with no object
/// (blade2/src/KmNpc.cpp:319-370). The server picks whatever that swing
/// would hit ([`crate::world::World::forced_attack_victim`]; players only
/// through `combat::can_damage`) and runs one swing, never an auto-repeat.
async fn begin_forced_attack(
    x: u16,
    y: u16,
    now: Instant,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<bool> {
    let direction = movement::source_direction_from_vector(
        i32::from(x) - i32::from(player.x),
        i32::from(y) - i32::from(player.y),
    );
    let victim = world
        .lock()
        .await
        .forced_attack_victim(player, direction)
        .unwrap_or_default();
    begin_attack_cycle(&victim, false, Some((x, y)), now, player, world, writer).await
}

/// Whether the source client AI swings again after a basic attack. The
/// player's `TYPE_SPC` loop (blade2/src/KmNpc.cpp:1074-1086) calls
/// `DoWithObject` inside the strict 64x32 box; otherwise it re-runs
/// `DoRun(target)`, and a refused `FindPath` there is `DoWithObject` again
/// (KmNpc.cpp:255-262), so the swing continues from where the actor stands.
/// The physical-hit rectangle has already been validated by the caller.
fn source_repeat_attack_in_reach(
    world: &crate::world::World,
    player: &PlayerState,
    target: (u16, u16),
) -> bool {
    if player.x.abs_diff(target.0) < crate::world::SOURCE_BASIC_ATTACK_APPROACH_X
        && player.y.abs_diff(target.1) < crate::world::SOURCE_BASIC_ATTACK_APPROACH_Y
    {
        return true;
    }
    if !world.data.passability.contains_map(&player.map) {
        return false;
    }
    let mounted = player.is_mounted();
    let occupancy = crate::world::source_player_path_occupancy(world, &player.map, mounted);
    world
        .data
        .passability
        .find_source_path_with_occupancy(
            &player.map,
            player.x,
            player.y,
            target.0,
            target.1,
            mounted,
            &occupancy,
        )
        .is_none()
}

async fn begin_attack_cycle(
    target_id: &str,
    require_source_approach_range: bool,
    forced_point: Option<(u16, u16)>,
    now: Instant,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<bool> {
    if player.is_mounted() {
        send!(
            writer,
            rejected_player_action(
                player,
                ActionKind::BasicAttack,
                target_id,
                xlqy3_shared::tr!("普通攻击"),
                "mounted",
            )
        );
        send!(
            writer,
            S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text: xlqy3_shared::tr!("坐骑状态不能攻击").into(),
            }
        );
        return Ok(false);
    }
    if player.dead {
        send!(
            writer,
            rejected_player_action(
                player,
                ActionKind::BasicAttack,
                target_id,
                xlqy3_shared::tr!("普通攻击"),
                "invalid-state",
            )
        );
        return Ok(false);
    }
    if matches!(player.entity_state, EntityState::Sit | EntityState::Magic) {
        send!(
            writer,
            rejected_player_action(
                player,
                ActionKind::BasicAttack,
                target_id,
                xlqy3_shared::tr!("普通攻击"),
                "invalid-state",
            )
        );
        return Ok(false);
    }
    // `KmNpc::DoAttack`: no swing while stunned or immune (applies to both
    // targeted basic attacks and forced-point swings).
    if player.effects.timers[crate::effects::TIMER_FAINT] > 0
        || player.effects.timers[crate::effects::TIMER_IMMUNITY] > 0
    {
        send!(
            writer,
            rejected_player_action(
                player,
                ActionKind::BasicAttack,
                target_id,
                xlqy3_shared::tr!("普通攻击"),
                "invalid-state",
            )
        );
        return Ok(false);
    }
    if player.basic_attack_phase != BASIC_ATTACK_IDLE {
        let reason = if player.basic_attack_phase == BASIC_ATTACK_WINDING_UP {
            "attack-windup"
        } else {
            "attack-recovery"
        };
        send!(
            writer,
            rejected_player_action(
                player,
                ActionKind::BasicAttack,
                target_id,
                xlqy3_shared::tr!("普通攻击"),
                reason,
            )
        );
        return Ok(false);
    }

    let target = if let (Some(point), true) = (forced_point, target_id.is_empty()) {
        Ok(point)
    } else {
        let world = world.lock().await;
        match world.validate_basic_attack_target(&player.map, player.x, player.y, target_id) {
            Ok(target) => {
                if require_source_approach_range
                    && !source_repeat_attack_in_reach(&world, player, (target.x, target.y))
                {
                    Err(EntityTargetError::OutOfRange)
                } else {
                    Ok((target.x, target.y))
                }
            }
            Err(npc_error) => {
                match world.validate_basic_player_target(&player.map, player.x, player.y, target_id)
                {
                    Ok(target) => {
                        let pk_mode = world.maps.get(&player.map).map_or(1, |map| map.pk_mode);
                        let same_party = world.players_share_party(&player.name, &target.name);
                        if crate::social::can_pk(
                            target,
                            player,
                            pk_mode,
                            &world.data.pk_rules,
                            same_party,
                        ) && (!require_source_approach_range
                            || source_repeat_attack_in_reach(&world, player, (target.x, target.y)))
                        {
                            Ok((target.x, target.y))
                        } else {
                            Err(EntityTargetError::InvalidState)
                        }
                    }
                    Err(_) => world
                        .validate_basic_summon_target(player, target_id)
                        .and_then(|target| {
                            if require_source_approach_range
                                && !source_repeat_attack_in_reach(
                                    &world,
                                    player,
                                    (target.x, target.y),
                                )
                            {
                                Err(EntityTargetError::OutOfRange)
                            } else {
                                Ok((target.x, target.y))
                            }
                        })
                        .or(Err(npc_error)),
                }
            }
        }
    };
    let (target_x, target_y) = match target {
        Ok(target) => target,
        Err(error) => {
            send!(
                writer,
                rejected_player_action(
                    player,
                    ActionKind::BasicAttack,
                    target_id,
                    xlqy3_shared::tr!("普通攻击"),
                    entity_target_reason(error),
                )
            );
            return Ok(false);
        }
    };

    // A forced swing faces the clicked cell, not the victim it found there.
    let (target_x, target_y) = forced_point.unwrap_or((target_x, target_y));

    enter_current_stand_state(player, world).await;
    player.move_direction = movement::source_direction_from_vector(
        i32::from(target_x) - i32::from(player.x),
        i32::from(target_y) - i32::from(player.y),
    );
    let action = if forced_point.is_some() && player.is_body_transformed() {
        SOURCE_NPC_ATTACK_ACTION
    } else if rand::random::<bool>() {
        13
    } else {
        14
    };
    player.basic_attack_forced = forced_point.is_some();
    player.basic_attack_target = target_id.to_string();
    player.basic_attack_phase = BASIC_ATTACK_WINDING_UP;
    player.basic_attack_action = action;
    player.basic_attack_cycle_started = Some(now);
    player.basic_attack_action_until = Some(now + BASIC_ATTACK_ANIMATION);
    player.basic_attack_deadline = Some(now + BASIC_ATTACK_WIND_UP);

    let accepted = player_action_result(
        player,
        ActionKind::BasicAttack,
        ActionResultKind::Accepted,
        target_id,
        basic_attack_ability(action),
        target_x,
        target_y,
        "",
        0,
        &player.map,
        "",
    );
    world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            if let Some(online) = world.online.get_mut(&player.name) {
                online.move_direction = player.move_direction;
                online.move_running = false;
            }
            if let Some(map) = world.maps.get(&player.map) {
                map.broadcast(accepted.clone());
            }
        })
    })
    .await;
    send!(writer, accepted);
    Ok(true)
}

pub(crate) fn next_basic_attack_deadline(player: &PlayerState) -> Option<Instant> {
    player.basic_attack_deadline
}

pub(crate) fn next_skill_deadline(player: &PlayerState) -> Option<Instant> {
    player
        .pending_skill_cast
        .as_ref()
        .map(|cast| cast.ready_at)
        .into_iter()
        .chain(player.skill_release_tail.as_ref().map(|tail| tail.ends_at))
        .chain(
            player
                .pending_skill_impacts
                .iter()
                .map(|impact| impact.impact_at),
        )
        .min()
}

pub(crate) async fn next_source_sleep_deadline(
    world: &SharedWorld,
    player_name: &str,
) -> Option<Instant> {
    world
        .lock()
        .await
        .task_dialogues
        .get(player_name)
        .and_then(crate::task_ir::TaskDialogueSession::source_sleep_deadline)
}

pub(crate) async fn next_screen_fade_deadline(
    world: &SharedWorld,
    player_name: &str,
) -> Option<Instant> {
    world
        .lock()
        .await
        .task_dialogues
        .get(player_name)
        .and_then(crate::task_ir::TaskDialogueSession::screen_fade_deadline)
}

/// Enter the post-swing wait (`m_AttackTimer`) without a hit.
fn recover_after_swing(player: &mut PlayerState, now: Instant) {
    let cycle_started = player.basic_attack_cycle_started.unwrap_or(now);
    player.basic_attack_phase = BASIC_ATTACK_RECOVERING;
    player.basic_attack_deadline =
        Some(cycle_started + BASIC_ATTACK_ANIMATION + BASIC_ATTACK_RECOVERY);
}

async fn advance_basic_attack_inner(
    now: Instant,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<Vec<crate::combat::AttackPublication>> {
    let mut publications = Vec::new();
    let Some(deadline) = player.basic_attack_deadline else {
        return Ok(publications);
    };
    if deadline > now {
        return Ok(publications);
    }

    match player.basic_attack_phase {
        BASIC_ATTACK_WINDING_UP => {
            let target_id = player.basic_attack_target.clone();
            let action = player.basic_attack_action;
            if player.dead || player.is_mounted() {
                clear_basic_attack(player);
                send!(
                    writer,
                    rejected_player_action(
                        player,
                        ActionKind::BasicAttack,
                        &target_id,
                        basic_attack_ability(action),
                        "invalid-state",
                    )
                );
                return Ok(publications);
            }
            // A forced swing at empty ground still plays out; it hits nobody.
            if player.basic_attack_forced && target_id.is_empty() {
                recover_after_swing(player, now);
                return Ok(publications);
            }

            let player_target = target_id.starts_with("entity/player/");
            let summon_target = target_id.starts_with("entity/summon/");
            let validation = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    if player_target {
                        world
                            .validate_basic_player_target(
                                &player.map,
                                player.x,
                                player.y,
                                &target_id,
                            )
                            .and_then(|target| {
                                let pk_mode =
                                    world.maps.get(&player.map).map_or(1, |map| map.pk_mode);
                                let same_party =
                                    world.players_share_party(&player.name, &target.name);
                                crate::social::can_pk(
                                    target,
                                    player,
                                    pk_mode,
                                    &world.data.pk_rules,
                                    same_party,
                                )
                                .then_some(())
                                .ok_or(EntityTargetError::InvalidState)
                            })
                    } else if summon_target {
                        world
                            .validate_basic_summon_target(player, &target_id)
                            .map(|_| ())
                    } else {
                        world
                            .validate_basic_attack_target(
                                &player.map,
                                player.x,
                                player.y,
                                &target_id,
                            )
                            .map(|_| ())
                    }
                })
            })
            .await;
            if let Err(error) = validation {
                // The forced swing's victim walked away: a miss, not a refusal.
                if player.basic_attack_forced {
                    recover_after_swing(player, now);
                    return Ok(publications);
                }
                clear_basic_attack(player);
                send!(
                    writer,
                    rejected_player_action(
                        player,
                        ActionKind::BasicAttack,
                        &target_id,
                        basic_attack_ability(action),
                        entity_target_reason(error),
                    )
                );
                return Ok(publications);
            }

            if player_target {
                if process_pvp_basic_attack(&target_id, player, world, basic_attack_ability(action))
                    .await?
                {
                    // Weapon wear (SubWeaponWear) may have changed durability.
                    send!(writer, inventory_update(player));
                    let cycle_started = player.basic_attack_cycle_started.unwrap_or(now);
                    player.basic_attack_phase = BASIC_ATTACK_RECOVERING;
                    player.basic_attack_deadline =
                        Some(cycle_started + BASIC_ATTACK_ANIMATION + BASIC_ATTACK_RECOVERY);
                } else if player.basic_attack_forced {
                    recover_after_swing(player, now);
                } else {
                    clear_basic_attack(player);
                    send!(
                        writer,
                        rejected_player_action(
                            player,
                            ActionKind::BasicAttack,
                            &target_id,
                            basic_attack_ability(action),
                            "invalid-target-or-state",
                        )
                    );
                }
            } else if let Some(mut result) = if summon_target {
                process_summon_target_attack(
                    &target_id,
                    player,
                    world,
                    ActionKind::BasicAttack,
                    basic_attack_ability(action),
                )
                .await?
            } else {
                process_attack(
                    &target_id,
                    player,
                    world,
                    ActionKind::BasicAttack,
                    basic_attack_ability(action),
                )
                .await?
            } {
                // `process_attack` applies the actor's kill credit directly
                // to this authenticated PlayerState. Remote/team recipients
                // pass through `advance_combat_reward` below, but the actor
                // does not; run the same hash-pinned Moon Box completion edge
                // here before the enclosing transaction is serialized.
                let moon_box_recheck = if result.killed {
                    run_moon_box_kill_recheck(player, world, &result.npc_name).await?
                } else {
                    None
                };
                send!(writer, result.action_result.clone());
                for event in result.direct_events.drain(..) {
                    send!(writer, event);
                }
                if let Some(advance) = &moon_box_recheck {
                    let task_data = std::sync::Arc::clone(&world.lock().await.data);
                    for message in moon_box_recheck_direct_messages(player, &task_data, advance) {
                        send!(writer, message);
                    }
                }
                send!(writer, state_update(player, world).await);
                if result.killed {
                    send!(writer, attr_update(player, world).await);
                }
                if result.killed && result.leveled_up {
                    send!(
                        writer,
                        S2cMsg::LevelUp {
                            level: result.new_level,
                            base_pts: player.base_pts,
                        }
                    );
                    send!(
                        writer,
                        crate::session::level_effect::publish_player_level_effect(player, world)
                            .await
                    );
                }
                if let Some(publication) = result.publication.as_mut() {
                    if let Some(advance) = &moon_box_recheck {
                        for message in moon_box_recheck_public_messages(advance) {
                            publication.push_public_event(message);
                        }
                    }
                }
                if let Some(publication) = result.publication.take() {
                    publications.push(publication);
                }

                if result.killed {
                    clear_basic_attack(player);
                } else {
                    let cycle_started = player.basic_attack_cycle_started.unwrap_or(now);
                    player.basic_attack_phase = BASIC_ATTACK_RECOVERING;
                    player.basic_attack_deadline =
                        Some(cycle_started + BASIC_ATTACK_ANIMATION + BASIC_ATTACK_RECOVERY);
                }
            } else if player.basic_attack_forced {
                recover_after_swing(player, now);
            } else {
                clear_basic_attack(player);
                send!(
                    writer,
                    rejected_player_action(
                        player,
                        ActionKind::BasicAttack,
                        &target_id,
                        basic_attack_ability(action),
                        "invalid-target-or-state",
                    )
                );
            }
        }
        BASIC_ATTACK_RECOVERING => {
            let target_id = player.basic_attack_target.clone();
            // `m_Object = NULL` (GameMain.cpp:667): a forced swing never repeats.
            let forced = player.basic_attack_forced;
            clear_basic_attack(player);
            if forced {
                return Ok(publications);
            }
            let _ = begin_basic_attack_cycle(&target_id, true, now, player, world, writer).await?;
        }
        _ => clear_basic_attack(player),
    }
    Ok(publications)
}

/// Advance one server-owned basic-attack deadline and commit any durable
/// reward before its direct result is released to the connection.
pub(crate) async fn advance_basic_attack(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    _storage_url: &str,
    writer: &mut Out,
) -> Result<()> {
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    let before = player.clone();
    let before_durable = serde_json::to_vec(player)?;
    let mut response = Out::new();
    let now = world.lock().await.simulation_clock.now();
    let publications = match advance_basic_attack_inner(now, player, world, &mut response).await {
        Ok(publications) => publications,
        Err(error) => {
            restore_authenticated_player(player, &before, world).await;
            return Err(error);
        }
    };
    let task_data = std::sync::Arc::clone(&world.lock().await.data);
    if let Err(error) = coalesce_buffered_task_snapshot(
        &mut response,
        player,
        &task_data,
        player.task_state.transition_seq != before.task_state.transition_seq,
    ) {
        for publication in publications.iter().rev() {
            publication.rollback(world).await;
        }
        restore_authenticated_player(player, &before, world).await;
        return Err(error);
    }

    let after_durable = match serde_json::to_vec(player) {
        Ok(after) => after,
        Err(error) => {
            for publication in publications.iter().rev() {
                publication.rollback(world).await;
            }
            restore_authenticated_player(player, &before, world).await;
            return Err(error.into());
        }
    };
    if after_durable != before_durable {
        let mut world = world.lock().await;
        world.snapshot_player_nonblocking(account, revision, player);
        synchronize_source_client_variables(&mut world, player);
        if world.online.contains_key(&player.name) {
            world.online.insert(player.name.clone(), player.clone());
        }
    }
    if before.dead != player.dead || before.map != player.map {
        // The combat object is a scene pointer; death and map loads drop it.
        player.combat_object.clear();
        let mut world = world.lock().await;
        if before.map != player.map {
            if let Some(map) = world.maps.get(&before.map) {
                map.broadcast(S2cMsg::NpcDespawned {
                    id: crate::world::player_entity_id(&player.name),
                });
            }
        }
        if world.online.contains_key(&player.name) {
            world.online.insert(player.name.clone(), player.clone());
        }
        if let Some(map) = world.maps.get(&player.map) {
            let event = if before.map != player.map {
                S2cMsg::NpcSpawned {
                    npc: crate::world::player_view(player, &world.data),
                }
            } else {
                S2cMsg::NpcChanged {
                    npc: crate::world::player_view(player, &world.data),
                }
            };
            map.broadcast(event);
        }
    }
    crate::session::outgoing::push_batch(writer, &mut response);
    for publication in publications {
        publication.publish(world).await;
    }
    Ok(())
}

/// Advance the next connection-local preparation/projectile deadline.
///
/// Released damage and rewards reserve world mutations exactly like the
/// basic-attack timer. Durable resource, inventory, cooldown, EXP, and task
/// changes commit before direct or map-visible results.
pub(crate) async fn advance_skill_deadline(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    _storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    let before = player.clone();
    let before_durable = serde_json::to_vec(player)?;
    let task_transition_before = player.task_state.transition_seq;
    let mut response = Out::new();
    let mut publications = Vec::new();
    let mut player_state_publications = Vec::new();
    let mut session_relocation_publications = Vec::new();
    let now = world.lock().await.simulation_clock.now();

    if player
        .pending_skill_cast
        .as_ref()
        .is_some_and(|cast| cast.ready_at <= now)
    {
        let cast = player
            .pending_skill_cast
            .take()
            .expect("checked pending skill cast");
        let position_before_release = (player.x, player.y);
        if let Err(error) = release_source_skill(
            cast,
            now,
            player,
            world,
            &mut response,
            &mut publications,
            &mut player_state_publications,
        )
        .await
        {
            for publication in publications.iter().rev() {
                publication.rollback(world).await;
            }
            restore_authenticated_player(player, &before, world).await;
            return Err(error);
        }
        if (player.x, player.y) != position_before_release
            && visibility.needs_refresh(&player.map, player.x, player.y)
        {
            if let Err(error) = prepare_source_skill_visibility_refresh(
                player,
                visibility,
                world,
                &mut response,
                &mut session_relocation_publications,
            )
            .await
            {
                for publication in publications.iter().rev() {
                    publication.rollback(world).await;
                }
                restore_authenticated_player(player, &before, world).await;
                return Err(error);
            }
        }
    }

    let mut due = Vec::new();
    player.pending_skill_impacts.retain(|impact| {
        if impact.impact_at <= now {
            due.push(impact.clone());
            false
        } else {
            true
        }
    });
    let had_impacts = !due.is_empty();
    for impact in due {
        if let Err(error) =
            apply_source_skill_impact(impact, player, world, &mut response, &mut publications).await
        {
            for publication in publications.iter().rev() {
                publication.rollback(world).await;
            }
            restore_authenticated_player(player, &before, world).await;
            return Err(error);
        }
    }
    if skill_release::finish_due(player, now) {
        let stand = S2cMsg::PlayerStand {
            id: crate::world::player_entity_id(&player.name),
            x: player.x,
            y: player.y,
            direction: player.move_direction,
            appearance_action: 0,
            contact_name: String::new(),
        };
        send!(&mut response, stand.clone());
        publications.push(WorldMutationPublication::MapEvent(MapEventPublication {
            map_id: player.map.clone(),
            event: stand,
        }));
        send!(&mut response, state_update(player, world).await);
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
    }
    if had_impacts {
        send!(&mut response, state_update(player, world).await);
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
    }

    let task_data = std::sync::Arc::clone(&world.lock().await.data);
    if let Err(error) = coalesce_buffered_task_snapshot(
        &mut response,
        player,
        &task_data,
        player.task_state.transition_seq != task_transition_before,
    ) {
        for publication in publications.iter().rev() {
            publication.rollback(world).await;
        }
        restore_authenticated_player(player, &before, world).await;
        return Err(error);
    }

    let after_durable = match serde_json::to_vec(player) {
        Ok(after) => after,
        Err(error) => {
            for publication in publications.iter().rev() {
                publication.rollback(world).await;
            }
            restore_authenticated_player(player, &before, world).await;
            return Err(error.into());
        }
    };
    if after_durable != before_durable {
        let mut world = world.lock().await;
        world.snapshot_player_nonblocking(account, revision, player);
        synchronize_source_client_variables(&mut world, player);
        if world.online.contains_key(&player.name) {
            world.online.insert(player.name.clone(), player.clone());
        }
    }

    crate::session::outgoing::push_batch(writer, &mut response);
    for publication in session_relocation_publications {
        publication.publish(map_rx, visibility);
    }
    for publication in publications {
        publication.publish(world).await;
    }
    for publication in player_state_publications {
        publication.publish(&before, world).await;
    }
    Ok(())
}

pub(crate) async fn wait_for_effect_tick(clock: &dyn SimulationClock, deadline: Instant) {
    clock.sleep_until(deadline).await;
}

pub(crate) async fn next_effect_tick_deadline(
    world: &SharedWorld,
    clock: &dyn SimulationClock,
) -> Instant {
    let epoch = world.lock().await.movement_timer_epoch;
    movement::next_global_timer_boundary(epoch, clock.now())
}

/// Advance the original server's one-second `SpcOnTimer` boundary.
///
/// Transient slots stay connection-local and are mirrored into `World::online`
/// for combat. Resource pools and skill cooldowns remain durable and are
/// committed before their client updates are released.
/// Source `AddFriendFavor` (GameMain.cpp:7293): for each team member who is
/// on this player's 好友列表 and online, add `value` when the friendship is
/// mutual; otherwise drop the one-sided entry.
///
/// The source erases a one-sided 好友列表 key and sends 删除好友, so the row
/// leaves the client list too (GameMain.cpp:7316-7320).
fn add_source_friend_favor(
    player: &mut PlayerState,
    world: &crate::world::World,
    value: i32,
) -> FriendFavorOutcome {
    const FRIENDS: &str = "好友列表";
    let mut outcome = FriendFavorOutcome::default();
    let Some(party) = world.parties.find_by_member(&player.name) else {
        return outcome;
    };
    let members: Vec<String> = party
        .members
        .iter()
        .map(|member| member.name.clone())
        .collect();
    for member in members {
        let listed = player
            .task_state
            .source_values
            .get(FRIENDS)
            .is_some_and(|values| values.contains_key(&member));
        if !listed {
            continue;
        }
        let Some(other) = world.online.get(&member) else {
            continue;
        };
        let mutual = other
            .task_state
            .source_values
            .get(FRIENDS)
            .is_some_and(|values| values.contains_key(&player.name));
        if mutual {
            let before = crate::task_state::source_value(player, FRIENDS, &member);
            let _ = crate::task_state::set_source_value(player, FRIENDS, &member, before + value);
            outcome.favor_changed |=
                crate::task_state::source_value(player, FRIENDS, &member) != before;
        } else {
            set_ordinary_friend(player, &member, false);
            outcome.removed.push(member);
        }
    }
    outcome
}

/// `removed` names the one-sided friends dropped; `favor_changed` reports a
/// raised 好感, which the source pushes with `NM_SPC_FRIEND`
/// (GameMain.cpp:7310-7314).
#[derive(Debug, Default, PartialEq, Eq)]
struct FriendFavorOutcome {
    removed: Vec<String>,
    favor_changed: bool,
}

pub(crate) async fn advance_effect_tick(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    advance_effect_tick_inner(
        account,
        revision,
        player,
        world,
        storage_url,
        writer,
        map_rx,
        visibility,
    )
    .await?;
    // Timer grants (采集/挖矿/剥取, 制造, item use) committed this second:
    // show their RecvSpcGetItem lines now instead of on the next callback.
    let receipts = world_job::run(world, player, |w, job_player| {
        world_job::with_player(w, job_player, |w, player| {
            let receipts = assistant_statistics::drain_receipts(player, &mut *w);
            if receipts.statistics_changed {
                w.snapshot_player_nonblocking(account, revision, player);
            }
            receipts
        })
    })
    .await;
    receipts.deliver(writer).await
}

#[allow(clippy::too_many_arguments)]
async fn advance_effect_tick_inner(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    // Grants queued by already-committed events (offline-trust characters
    // have no per-iteration hook) become ledger rows first.
    crate::rewards::session::flush_pending_grants(player, world).await;
    let before = player.clone();
    let before_durable = serde_json::to_vec(player)?;
    let before_resources = (player.life, player.thew, player.mana, player.dander);
    let before_skills = player.skills.clone();
    let task_transition_before = player.task_state.transition_seq;
    player.skill_cast_attempts_this_second = 0;
    // SpcOnTimer `m_Check[6]--` (GameMain.cpp:12098-12102).
    player.source_magic_window_secs = (player.source_magic_window_secs - 1).max(0);
    player.online_time_secs = player.online_time_secs.saturating_add(1);
    let minute_boundary = player.online_time_secs.rem_euclid(60) == 0;
    let mut activity_messages = Vec::new();
    let daily_reset = if minute_boundary {
        let (today, data) = {
            let world = world.lock().await;
            (
                crate::inventory::source_local_day_at(world.simulation_clock.unix_time_ms()),
                std::sync::Arc::clone(&world.data),
            )
        };
        let outcome = match crate::task_state::reset_daily_values(player, today) {
            Ok(outcome) => outcome,
            Err(error) => {
                restore_authenticated_player(player, &before, world).await;
                return Err(error);
            }
        };
        // 活跃度: online minutes (5 points per full hour, two hours a day),
        // 循环任务 catch-up, and 元神 minted from capped EXP to the ledger.
        crate::rewards::tick_online_minute(player, data.goals.as_deref(), today);
        crate::rewards::reconcile_cycle(player, data.goals.as_deref(), today);
        crate::rewards::queue_exp_conversion_grant(player, today);
        // 离线挂机 efficiency sample of this minute; today's 每日委托.
        activity_messages = afk_requests::minute(player, world, today).await;
        outcome
    } else {
        crate::task_state::DailyResetOutcome::default()
    };
    for text in activity_messages {
        send!(
            writer,
            S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text,
            }
        );
    }
    let flag_outcome = if minute_boundary {
        crate::source_flags::tick_minute(player)
    } else {
        crate::source_flags::MinuteOutcome::default()
    };
    // Source SpcTimer `m_OnlineTime % 600 == 0` (GameMain.cpp:12264-12269):
    // AddFriendFavor(Spc, 1) and natural armour wear SubEquipWear(Spc, 0,
    // TRUE) run at the ten-minute boundary below (`ten_minute_wear`).
    // SpcOnTimer returns for a dead character before every periodic block.
    if minute_boundary && !player.dead {
        crate::world_chat::tick_minute(player);
    }
    // The timed 灵泉 buff on pets runs out with the local day (minute check).
    let spring_expired = if minute_boundary {
        let today = {
            let world = world.lock().await;
            crate::inventory::source_local_day_at(world.simulation_clock.unix_time_ms())
        };
        crate::pet_mount::spring::expire(player, today)
    } else {
        Vec::new()
    };
    for pet in &spring_expired {
        send!(
            writer,
            S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text: crate::pet_mount::spring::expiry_message(pet),
            }
        );
    }
    if !spring_expired.is_empty() {
        send!(writer, inventory_update(player));
    }
    let ten_minute_wear = if player.online_time_secs.rem_euclid(600) == 0 && !player.dead {
        let mut w = world.lock().await;
        let favor = add_source_friend_favor(player, &w, 1);
        if favor.favor_changed || !favor.removed.is_empty() {
            if let Some(online) = w.online.get_mut(&player.name) {
                online.friends.clone_from(&player.friends);
                online.task_state.clone_from(&player.task_state);
            }
            for name in &favor.removed {
                send!(
                    writer,
                    xlqy3_shared::chat_channel::system_text(xlqy3_shared::tr!(
                        "{}已不是你的好友",
                        name
                    ))
                );
            }
            send!(writer, friend_list_message(&w, player));
        }
        // `m_Check[10]++`: one more free world-chat line.
        crate::world_chat::grant_free_world_line(player);
        // SubEquipWear(Spc, 0, TRUE): natural wear adds each piece's 单位伤害.
        crate::combat::apply_source_armour_wear(player, &w.data.items, 0, true)
    } else {
        crate::equipment::WeaponWearOutcome::default()
    };
    // `m_OnlineTime % 3600`: AddGroupExp(Spc, 1) for members at level 20+.
    if player.online_time_secs.rem_euclid(3_600) == 0
        && !player.dead
        && !player.guild_name.is_empty()
        && player.level >= crate::guild::SOURCE_HOURLY_GUILD_EXP_LEVEL
    {
        let mut w = world.lock().await;
        let guild_name = player.guild_name.clone();
        if let Some(leveled) = w.guilds.add_source_member_exp(&guild_name, &player.name, 1) {
            w.snapshot_guilds_nonblocking();
            w.publish_guild_info(&guild_name);
            if leveled {
                let notice = xlqy3_shared::chat_channel::guild_notice(&guild_name, xlqy3_shared::tr!("帮派升级了"));
                if let Some(guild) = w.guilds.guilds.get(&guild_name) {
                    for member in &guild.member_order {
                        w.mailboxes.messages.post(member, notice.clone());
                    }
                }
            }
        }
    }
    if ten_minute_wear.durability_changed {
        send!(writer, inventory_update(player));
    }

    let (effect_changed, effect_inventory_changed, resource_maxima) = {
        let world = world.lock().await;
        if flag_outcome.attributes_changed {
            crate::equipment::recalculate_player(
                player,
                &world.data.items,
                crate::inventory::source_local_day(),
            );
            crate::effects::clamp_player_resources(player, &world.data.skills);
        }
        if flag_outcome.leveled_up {
            crate::effects::refill_player_resources_to_effective_max(player, &world.data.skills);
        }
        let result = crate::effects::tick_player_effects_with_item_catalogue(
            player,
            &world.data.skills,
            &world.data.items,
            1,
        );
        let stats = crate::effects::effective_player_stats(player, &world.data.skills);
        (
            result.changed,
            result.inventory_changed,
            [
                stats.life_max,
                stats.thew_max,
                stats.mana_max,
                stats.dander_max,
            ],
        )
    };
    // Windows consumes the cash-shop reserve banks after ordinary recovery
    // effects, using only the amount still missing from each current pool.
    let recovery_outcome = crate::recovery::tick_with_maxima(player, resource_maxima);
    let mut partner_life_changed = false;
    if !player.dead && !player.partner.is_empty() && !player.flower.is_empty() {
        let bonus = world_job::run(world, player, |w, job_player| {
            world_job::with_player(w, job_player, |w, player| {
                crate::social::partner_life_bonus(player, w.online.get(&player.partner))
            })
        })
        .await;
        if bonus > 0 {
            let life_before = player.life;
            player.life =
                crate::effects::source_add_resource(player.life, bonus, resource_maxima[0]);
            partner_life_changed = player.life != life_before;
        }
    }
    let vending_fee = crate::vending::tick_fee(player, crate::inventory::source_local_day());
    let item_use_ready = item_preparation::advance_timer(player);
    let resource_action_ready = if let Some(pending) = player.pending_resource_action.as_mut() {
        pending.ticks_remaining = pending.ticks_remaining.saturating_sub(1);
        pending.ticks_remaining == 0
    } else {
        false
    };
    let craft_outcome = if let Some(pending) = player.pending_craft.as_mut() {
        pending.ticks_remaining = pending.ticks_remaining.saturating_sub(1);
        if pending.ticks_remaining == 0 {
            let pending = player.pending_craft.take().expect("completed craft timer");
            let world = world.lock().await;
            let outcome = crate::crafting::execute(
                pending.action,
                &pending.recipe,
                player,
                &world.data.crafting,
                &world.data.items,
                crate::inventory::source_local_day(),
                &mut rand::thread_rng(),
            );
            let remaining = pending.quantity_remaining.saturating_sub(1);
            if outcome.ok && remaining > 0 {
                player.pending_craft = Some(PendingCraft {
                    action: pending.action,
                    recipe: pending.recipe,
                    ticks_remaining: crate::crafting::SOURCE_CRAFT_DELAY_SECONDS,
                    quantity_remaining: remaining,
                });
                Some((outcome, remaining))
            } else {
                Some((outcome, 0))
            }
        } else {
            None
        }
    } else {
        None
    };
    let (objective_result, party_members) = {
        let world = world.lock().await;
        let result = world
            .data
            .task_objectives
            .materialize_item_requirements(player, &world.data.items)
            .and_then(|_| {
                world
                    .data
                    .task_objectives
                    .materialize_timer_requirements(player)
            });
        let party_members = world
            .parties
            .find_by_member(&player.name)
            .map(|party| party.members.len())
            .unwrap_or(0);
        (result, party_members)
    };
    let objective_result = objective_result
        .and_then(|_| crate::task_objectives::reconcile_item_progress(player))
        .and_then(|_| crate::task_objectives::reconcile_source_kill_counters(player))
        .and_then(|_| crate::task_objectives::reconcile_party_progress(player, party_members))
        .and_then(|_| crate::task_objectives::advance_timers(player, 1));
    if let Err(error) = objective_result {
        restore_authenticated_player(player, &before, world).await;
        return Err(error);
    }
    let pet_recovery_changed = if player.entity_state == EntityState::Sit && !player.dead {
        let recovery = world_job::run(world, player, |world, job_player| {
            world_job::with_player(world, job_player, |world, player| {
                world
                    .maps
                    .get(&player.map)
                    .and_then(|map| map.standing_pet_recovery(&player.name))
            })
        })
        .await;
        recovery.is_some_and(|(before_life, after_life)| {
            player.inventory.equip[9].as_mut().is_some_and(|pet| {
                if pet.kind == 8 && pet.pet_life == before_life {
                    pet.pet_life = after_life;
                    true
                } else {
                    false
                }
            })
        })
    } else {
        false
    };
    // 宠物灵泉回血 (pet/mount progression): while the timed 灵泉 buff lasts
    // the equipped live pet heals a flat amount every few seconds.
    let spring_changed = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            let today =
                crate::inventory::source_local_day_at(world.simulation_clock.unix_time_ms());
            world.data.items.pet_mount_rules().is_some_and(|rules| {
                crate::pet_mount::spring::tick_player(
                    player,
                    &world.data.items,
                    &rules.spring,
                    today,
                )
            })
        })
    })
    .await;
    // 神兽自动回血 (owner request 2026-11-26): a summoned live 神兽 regains a
    // fixed amount every second, in or out of combat. Runs after the 打坐
    // and 灵泉 heals of this second, on the life any owned-pet hit already
    // committed; a pet killed earlier (life 0) stays dead.
    let divine_regen = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            let summoned = world.maps.get(&player.map).is_some_and(|map| {
                map.npcs.iter().any(|npc| {
                    npc.entity_kind == EntityKind::Pet
                        && npc.owner_name == player.name
                        && npc.hp > 0
                })
            });
            crate::pet_mount::divine_regen::tick_player(player, &world.data.items, summoned)
        })
    })
    .await;
    let divine_regen_changed = divine_regen.is_some();
    let task_state_changed = player.task_state.transition_seq != task_transition_before;
    let vending_changed = matches!(
        vending_fee,
        crate::vending::FeeOutcome::Charged(_) | crate::vending::FeeOutcome::Stopped
    );
    let changed = effect_changed
        || recovery_outcome.changed()
        || flag_outcome.changed
        || craft_outcome.is_some()
        || vending_changed
        || task_state_changed
        || pet_recovery_changed
        || spring_changed
        || divine_regen_changed
        // SpcOnTimer 花名夫妻自动回复生命 (GameMain.cpp:11946-11961) is a
        // real life change: without this it was dropped by the early return
        // below (no StateUpdate, snapshot or World::online mirror).
        || partner_life_changed;
    if !changed {
        if player.entity_state == EntityState::Sit && !player.dead {
            let mut world = world.lock().await;
            if let Some(map) = world.maps.get_mut(&player.map) {
                map.recover_standing_owned_entities(&player.name);
            }
        }
        if item_use_ready {
            complete_pending_item_use(
                account,
                revision,
                player,
                world,
                storage_url,
                writer,
                map_rx,
                visibility,
            )
            .await?;
        }
        if resource_action_ready {
            complete_pending_resource_action(account, revision, player, world, storage_url, writer)
                .await?;
        }
        return Ok(());
    }

    // The source accumulates online time every second but saves on its normal
    // character-save cadence. Ignore this clock alone when deciding whether
    // the effect tick needs an immediate storage revision; logout and any real
    // durable mutation still persist the current value.
    let mut durable_comparison = player.clone();
    durable_comparison.online_time_secs = before.online_time_secs;
    let after_durable = match serde_json::to_vec(&durable_comparison) {
        Ok(after) => after,
        Err(error) => {
            restore_authenticated_player(player, &before, world).await;
            return Err(error.into());
        }
    };
    if after_durable != before_durable {
        world
            .lock()
            .await
            .snapshot_player_nonblocking(account, revision, player);
    }

    world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            let observer_changed = crate::world::player_view(&before, &world.data)
                != crate::world::player_view(player, &world.data);
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
            if pet_recovery_changed || spring_changed {
                world.sync_owned_pet(player);
            } else if let Some((before_life, after_life)) = divine_regen {
                // In place keeps the pet's route, timers and effects; if the
                // runtime life no longer matches, rebuild it from the durable
                // item so the two never drift apart.
                let applied = world.maps.get_mut(&player.map).is_some_and(|map| {
                    map.set_owned_pet_life(&player.name, before_life, after_life)
                });
                if !applied {
                    world.sync_owned_pet(player);
                }
            }
            let team_update = world.sync_party_player_projection(player);
            if player.entity_state == EntityState::Sit && !player.dead {
                if let Some(map) = world.maps.get_mut(&player.map) {
                    map.recover_standing_owned_entities(&player.name);
                }
            }
            // Nearby and party life bars expose both the current pool and the
            // derived maximum. An effect can therefore require a public refresh
            // even when no recovery point was consumed on this tick.
            if observer_changed || team_update.is_some() {
                if let Some(map) = world.maps.get(&player.map) {
                    if observer_changed {
                        map.broadcast(S2cMsg::NpcChanged {
                            npc: crate::world::player_view(player, &world.data),
                        });
                    }
                }
                if let Some(team_update) = team_update {
                    publish_private_team_message(&world, "", &team_update);
                }
            }
        })
    })
    .await;

    if task_state_changed {
        writer.push(Outgoing::Message(task_snapshot(player, world).await));
    }
    if daily_reset.reset {
        writer.push(Outgoing::Message(S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: xlqy3_shared::tr!("每日任务已经重置").into(),
        }));
    }

    if flag_outcome.leveled_up {
        writer.push(Outgoing::Message(S2cMsg::LevelUp {
            level: player.level,
            base_pts: player.base_pts,
        }));
        let level_effect =
            crate::session::level_effect::publish_player_level_effect(player, world).await;
        writer.push(Outgoing::Message(level_effect));
    }
    if flag_outcome.attributes_changed {
        writer.push(Outgoing::Message(attr_update(player, world).await));
    }

    if before_resources != (player.life, player.thew, player.mana, player.dander)
        || before.effects != player.effects
        || flag_outcome.exp_added != 0
        || flag_outcome.numen_added != 0
        || flag_outcome.attributes_changed
    {
        writer.push(Outgoing::Message(state_update(player, world).await));
    }
    if before_skills
        .iter()
        .map(|skill| skill.cooldown_ticks)
        .ne(player.skills.iter().map(|skill| skill.cooldown_ticks))
    {
        writer.push(Outgoing::Message(S2cMsg::SkillList {
            skills: player.skills.clone(),
            quick_skill_ids: player.quick_skill_ids.to_vec(),
        }));
    }
    if effect_inventory_changed || pet_recovery_changed || divine_regen_changed {
        writer.push(Outgoing::Message(inventory_update(player)));
    }
    match vending_fee {
        crate::vending::FeeOutcome::Charged(_) => {
            writer.push(Outgoing::Message(inventory_update(player)));
        }
        crate::vending::FeeOutcome::Stopped => {
            writer.push(Outgoing::Message(vending_result(
                player,
                VendingCommand::Stop,
                true,
                "insufficient-stall-fee",
                &crate::world::player_entity_id(&player.name),
                0,
                "",
                0,
                0,
                0,
            )));
            writer.push(Outgoing::Message(state_update(player, world).await));
            let world = world.lock().await;
            if let Some(map) = world.maps.get(&player.map) {
                map.broadcast(S2cMsg::NpcChanged {
                    npc: crate::world::player_view(player, &world.data),
                });
            }
        }
        crate::vending::FeeOutcome::None | crate::vending::FeeOutcome::LicenseExempt => {}
    }
    if let Some((mut outcome, remaining)) = craft_outcome {
        if let Some(item) = outcome.floor_output.take() {
            let mut world = world.lock().await;
            if let Some(map) = world.maps.get_mut(&player.map) {
                let mut rng = rand::thread_rng();
                let x = (i32::from(player.x) + rand::Rng::gen_range(&mut rng, -32..=32))
                    .clamp(0, i32::from(u16::MAX)) as u16;
                let y = (i32::from(player.y) + rand::Rng::gen_range(&mut rng, -16..=16))
                    .clamp(0, i32::from(u16::MAX)) as u16;
                let id = map.drop_item_with_rng(item, x, y, player.name.clone(), &mut rng);
                let view = map
                    .floor_items
                    .iter()
                    .rev()
                    .find(|floor| floor.id == id)
                    .map(crate::world::floor_item_view)
                    .expect("new medicine floor item");
                map.broadcast(S2cMsg::FloorItem {
                    item: view,
                    appeared: true,
                });
            } else {
                outcome.ok = false;
                outcome.reason = "map-not-loaded".to_string();
            }
        }
        let operation = CraftOperation::from_u8(outcome.action)
            .map(CraftOperation::source_name)
            .unwrap_or_default()
            .to_string();
        writer.push(Outgoing::Message(S2cMsg::CraftResult {
            phase: if remaining > 0 {
                CraftPhase::Pending
            } else {
                CraftPhase::Completed
            },
            ok: outcome.ok,
            action: outcome.action,
            operation,
            recipe: outcome.recipe,
            output: outcome.output,
            quantity: outcome.quantity,
            consumed: outcome.consumed,
            reason: outcome.reason,
            delay_seconds: if remaining > 0 {
                crate::crafting::SOURCE_CRAFT_DELAY_SECONDS
            } else {
                0
            },
            gold: player.gold,
            numen: player.numen,
            skill_name: outcome.skill_name,
            skill_level: outcome.skill_level,
            skill_exp: outcome.skill_exp,
            remaining,
        }));
        writer.push(Outgoing::Message(S2cMsg::Inventory {
            inv: player.inventory.clone(),
            gold: player.gold,
            store_gold: player.store_gold,
            item_gold: player.item_gold,
            cloth_appearance: player.cloth_appearance,
            weapon_appearance: player.weapon_appearance,
        }));
        if before_skills != player.skills {
            writer.push(Outgoing::Message(S2cMsg::SkillList {
                skills: player.skills.clone(),
                quick_skill_ids: player.quick_skill_ids.to_vec(),
            }));
        }
    }
    if item_use_ready {
        complete_pending_item_use(
            account,
            revision,
            player,
            world,
            storage_url,
            writer,
            map_rx,
            visibility,
        )
        .await?;
    }
    if resource_action_ready {
        complete_pending_resource_action(account, revision, player, world, storage_url, writer)
            .await?;
    }
    Ok(())
}

struct SourceGatheringRandomPhase {
    reward: Option<crate::gathering::ResourceReward>,
    floor_id: Option<String>,
    floor_index: Option<usize>,
    floor_event: Option<S2cMsg>,
    node_events: Vec<S2cMsg>,
    inventory_changed: bool,
}

/// Which source reward routine places a gathered item on the floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SourceGatheringDropKind {
    /// `SendSpcExploreItem`: around the player, GameMain.cpp:15920-15921.
    Explore,
    /// `SendSpcPeelItem`: around the corpse, GameMain.cpp:16046-16047.
    Peel,
}

fn source_gathering_drop_position_with_rng<R: Rng>(
    kind: SourceGatheringDropKind,
    origin_x: u16,
    origin_y: u16,
    rng: &mut R,
) -> (u16, u16) {
    let (spread_x, spread_y) = match kind {
        SourceGatheringDropKind::Explore => (64, 32),
        SourceGatheringDropKind::Peel => (32, 16),
    };
    let x = (i32::from(origin_x) + rng.gen_range(-spread_x..=spread_x))
        .clamp(0, i32::from(u16::MAX)) as u16;
    let y = (i32::from(origin_y) + rng.gen_range(-spread_y..=spread_y))
        .clamp(0, i32::from(u16::MAX)) as u16;
    (x, y)
}

/// Apply the RNG-consuming portion of one selected `SendSpcExploreItem`.
///
/// Keep this synchronous and injectable so the original call sequence stays
/// regression-testable: ordered reward rows, quality, item X/Y, RandomName,
/// placement, then (only after the item identity exists) `InitNpcPos`.
fn apply_source_gathering_random_phase_with_rng<R: Rng>(
    world: &mut crate::world::World,
    player: &mut PlayerState,
    pending: &PendingResourceAction,
    npc_index: usize,
    npc_before: &xlqy3_shared::models::NpcInstance,
    catalogue_before: &crate::gathering::SourceGatheringCatalogue,
    rng: &mut R,
) -> Result<SourceGatheringRandomPhase> {
    let reward = world
        .source_gathering
        .roll(pending.interaction, &pending.resource_name, rng);
    let mut reward_item = match reward.as_ref() {
        Some(reward) => {
            let score = crate::gathering::source_quality_roll(reward.required_level, rng);
            let mut item = world
                .data
                .items
                .new_slot(&reward.item_name, 1)
                .with_context(|| {
                    format!(
                        "create gathering reward '{}' from '{}'",
                        reward.item_name, pending.resource_name
                    )
                })
                .map_err(|error| {
                    world.source_gathering = catalogue_before.clone();
                    error
                })?;
            let durability_max = world
                .data
                .items
                .definition(&reward.item_name)
                .map_or(0, |definition| definition.stats.durability_max);
            crate::gathering::apply_source_quality(&mut item, score, durability_max);
            Some(item)
        }
        None => None,
    };
    let peeling = pending.interaction == EntityInteraction::Item;
    let drop_position = reward.as_ref().map(|_| {
        source_gathering_drop_position_with_rng(
            if peeling {
                SourceGatheringDropKind::Peel
            } else {
                SourceGatheringDropKind::Explore
            },
            if peeling { npc_before.x } else { player.x },
            if peeling { npc_before.y } else { player.y },
            rng,
        )
    });

    let mut floor_id = None;
    let mut floor_index = None;
    let mut floor_event = None;
    let mut inventory_changed = false;
    if let (Some(_reward), Some(item), Some((drop_x, drop_y))) =
        (reward.as_ref(), reward_item.take(), drop_position)
    {
        if player.inventory.cursor.is_none() {
            // `KsItem::RandomName` happens before the source chooses the
            // pick slot or protected floor destination.
            for _ in 0..10 {
                let _ = rng.gen_range(0..36);
            }
            // The selected client immediately merges `SendSpcGetItem` into
            // carry inventory and checks TaskLog. Only a full carry list
            // leaves the received item in the pick slot.
            if crate::inventory::add_to_bag(&mut player.inventory, &world.data.items, item.clone())
                .is_err()
            {
                player.inventory.cursor = Some(item);
            }
            inventory_changed = true;
        } else {
            let map = world
                .maps
                .get_mut(&pending.map_id)
                .expect("validated gathering map disappeared before floor reward");
            let index = map.floor_items.len();
            let id = map.drop_item_with_rng(item, drop_x, drop_y, player.name.clone(), rng);
            floor_event = map
                .floor_items
                .iter()
                .rev()
                .find(|floor| floor.id == id)
                .map(|floor| S2cMsg::FloorItem {
                    item: crate::world::floor_item_view(floor),
                    appeared: true,
                });
            floor_id = Some(id);
            floor_index = Some(index);
        }
    }

    // `InitNpcPos` is after RandomName and placement in both the successful
    // cursor and protected-floor branches. A miss reaches this point without
    // consuming quality, position, or identity RNG.
    let reset_position = if (peeling && reward.is_some()) || (!peeling && npc_before.hp <= 1) {
        if npc_before.template.fixed_position {
            Some(crate::passability::SourceNpcPosition {
                x: npc_before.home_x,
                y: npc_before.home_y,
                direction: npc_before.direction,
            })
        } else {
            world
                .data
                .passability
                .random_source_npc_position(&pending.map_id, rng)
        }
    } else {
        None
    };

    let mut node_events = Vec::new();
    {
        let map = world
            .maps
            .get_mut(&pending.map_id)
            .expect("validated gathering map disappeared under its world lock");
        let npc = map
            .npcs
            .get_mut(npc_index)
            .filter(|npc| npc.id == pending.npc_id)
            .expect("validated gathering node changed under its world lock");
        if peeling {
            if reward.is_some() {
                node_events.push(S2cMsg::NpcDespawned { id: npc.id.clone() });
                if let Some(position) = reset_position {
                    npc.x = position.x;
                    npc.y = position.y;
                    npc.direction = position.direction;
                    npc.hp = npc.template.life_max;
                    npc.state = EntityState::Stand;
                    npc.entity_kind = npc.template.entity_kind;
                    npc.interaction = npc.template.interaction;
                    npc.source_action = npc.template.source_action;
                    npc.relive_timer = 0;
                    npc.ai_timer = 0;
                    npc.death_effect_cleanup_pending = false;
                    npc.clear_target();
                    node_events.push(S2cMsg::NpcSpawned {
                        npc: crate::world::npc_view(npc),
                    });
                }
            }
        } else {
            npc.hp = npc.hp.saturating_sub(1);
        }
        if !peeling && npc.hp <= 0 {
            node_events.push(S2cMsg::NpcDespawned { id: npc.id.clone() });
            if let Some(position) = reset_position {
                npc.x = position.x;
                npc.y = position.y;
                npc.direction = position.direction;
                npc.hp = npc.template.life_max;
                npc.state = EntityState::Stand;
                npc.entity_kind = npc.template.entity_kind;
                npc.interaction = npc.template.interaction;
                npc.source_action = npc.template.source_action;
                npc.relive_timer = 0;
                npc.ai_timer = 0;
                npc.death_effect_cleanup_pending = false;
                npc.clear_target();
                node_events.push(S2cMsg::NpcSpawned {
                    npc: crate::world::npc_view(npc),
                });
            } else {
                npc.state = EntityState::Dead;
            }
        }
    }

    Ok(SourceGatheringRandomPhase {
        reward,
        floor_id,
        floor_index,
        floor_event,
        node_events,
        inventory_changed,
    })
}

/// Complete one selected Windows `SendSpcExploreItem` boundary.
///
/// The world mutex keeps reward-key order, node life/reset, cursor/floor
/// destination, and skill proficiency in one in-memory commit. The accepted
/// player state is mirrored to storage afterward without blocking gameplay.
async fn complete_pending_resource_action(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    _storage_url: &str,
    writer: &mut Out,
) -> Result<()> {
    let Some(pending) = player.pending_resource_action.as_ref() else {
        return Ok(());
    };
    if pending.ticks_remaining != 0 {
        return Ok(());
    }
    if pending.treasure {
        return treasure::complete(account, revision, player, world, writer).await;
    }
    let pending = pending.clone();
    let before = player.clone();
    let task_transition_before = player.task_state.transition_seq;
    let mut direct_messages = Vec::new();
    let mut inventory_changed = false;
    let mut skill_changed = false;

    {
        let mut w = world.lock().await;
        let expected_state = match pending.interaction {
            EntityInteraction::Item => EntityState::Gather,
            EntityInteraction::Dig => EntityState::Dig,
            EntityInteraction::Gather => EntityState::Gather,
            _ => EntityState::Unspecified,
        };
        let intent = match pending.interaction {
            EntityInteraction::Item => Some(EntityIntent::Item),
            EntityInteraction::Dig => Some(EntityIntent::Dig),
            EntityInteraction::Gather => Some(EntityIntent::Gather),
            _ => None,
        };
        let context = (|| -> std::result::Result<_, &'static str> {
            let intent = intent.ok_or("invalid-resource-interaction")?;
            if player.dead
                || player.is_mounted()
                || player.is_body_transformed()
                || player.on_sale
                || player.map != pending.map_id
                || player.entity_state != expected_state
            {
                return Err("invalid-state");
            }
            let npc = w
                .validate_entity_target(&player.map, player.x, player.y, &pending.npc_id, intent)
                .map_err(|_| "invalid-target-or-range")?;
            if npc.template.name != pending.resource_name {
                return Err("resource-changed-or-depleted");
            }
            if pending.interaction == EntityInteraction::Item {
                if npc.state != EntityState::Dead || npc.hp > 0 {
                    return Err("peeling-target-not-dead");
                }
            } else if npc.hp <= 0 || npc.interaction != pending.interaction {
                return Err("resource-changed-or-depleted");
            }
            let rule = w
                .source_gathering
                .rule(pending.interaction, &npc.template.name)
                .ok_or("unknown-resource-table")?;
            if rule.skill_id != pending.skill_id
                || (pending.interaction != EntityInteraction::Item
                    && rule.source_action != npc.source_action)
            {
                return Err("resource-contract-changed");
            }
            let skill = player
                .skills
                .iter()
                .find(|skill| skill.skill_id == rule.skill_id)
                .ok_or("life-skill-not-learned")?;
            if pending.interaction != EntityInteraction::Item
                && player.level < rule.required_level.saturating_mul(10)
            {
                return Err("player-level-too-low");
            }
            if skill.level < rule.required_level {
                return Err("life-skill-level-too-low");
            }
            let map = w.maps.get(&player.map).ok_or("map-not-loaded")?;
            let npc_index = map
                .npcs
                .iter()
                .position(|npc| npc.id == pending.npc_id)
                .ok_or("resource-changed-or-depleted")?;
            Ok((rule, npc_index, npc.clone()))
        })();

        let (rule, npc_index, npc_before) = match context {
            Ok(context) => context,
            Err(reason) => {
                player.pending_resource_action = None;
                movement::stand(player, player.move_direction);
                player.entity_state = EntityState::Stand;
                // The preparing event carried the stable life-skill identity.
                // Preserve that same correlation on every terminal rejection
                // so the owner can retire the exact progress bar and actor
                // animation even when the resource despawns mid-action.
                let action = correlate_skill_action(
                    rejected_player_action(
                        player,
                        ActionKind::Interact,
                        &pending.npc_id,
                        "",
                        reason,
                    ),
                    &pending.skill_id,
                    0,
                );
                w.snapshot_player_nonblocking(account, revision, player);
                if w.online.contains_key(&player.name) {
                    w.online.insert(player.name.clone(), player.clone());
                }
                let view = crate::world::player_view(player, &w.data);
                if let Some(map) = w.maps.get(&player.map) {
                    map.broadcast(action.clone());
                    map.broadcast(S2cMsg::NpcChanged { npc: view });
                }
                direct_messages.push(action);
                drop(w);
                for message in direct_messages {
                    writer.push(Outgoing::Message(message));
                }
                return Ok(());
            }
        };

        let catalogue_before = w.source_gathering.clone();
        let mut rng = rand::thread_rng();
        let random_phase = apply_source_gathering_random_phase_with_rng(
            &mut w,
            player,
            &pending,
            npc_index,
            &npc_before,
            &catalogue_before,
            &mut rng,
        )?;
        let reward = random_phase.reward;
        let floor_id = random_phase.floor_id;
        let floor_index = random_phase.floor_index;
        let floor_event = random_phase.floor_event;
        let node_events = random_phase.node_events;
        inventory_changed |= random_phase.inventory_changed;

        if reward.is_some() {
            let skill_index = player
                .skills
                .iter()
                .position(|skill| skill.skill_id == rule.skill_id)
                .expect("validated gathering skill disappeared");
            let skill_before = player.skills[skill_index].clone();
            if i32::from(skill_before.level) - i32::from(rule.required_level) < 2 {
                let live_exp =
                    crate::source_flags::live_exp(player, i32::from(rule.required_level) + 1);
                crate::gathering::add_source_live_exp(&mut player.skills[skill_index], live_exp);
            }
            skill_changed = player.skills[skill_index] != skill_before;
            // 每日委托: one successful 采集 from this node.
            if rule.interaction == EntityInteraction::Gather {
                if let Some(catalogue) = w.afk.commissions.as_ref() {
                    let today = crate::rewards::session::today(&w);
                    for completed in crate::afk::commissions::record_gather(
                        player,
                        catalogue,
                        &w.data.items,
                        w.data.goals.as_deref(),
                        &npc_before.template.name,
                        &pending.map_id,
                        today,
                    ) {
                        inventory_changed = true;
                        direct_messages.push(S2cMsg::Chat {
                            channel: xlqy3_shared::chat_channel::SYSTEM,
                            from: String::new(),
                            to: String::new(),
                            text: completed.message,
                        });
                    }
                }
            }
        }
        if let Err(error) = crate::task_objectives::reconcile_item_progress(player) {
            *player = before.clone();
            w.source_gathering = catalogue_before.clone();
            let map = w
                .maps
                .get_mut(&pending.map_id)
                .expect("gathering rollback map disappeared");
            map.npcs[npc_index] = npc_before.clone();
            if let Some(index) = floor_index {
                let removed = map.floor_items.remove(index);
                debug_assert_eq!(floor_id.as_deref(), Some(removed.id.as_str()));
            }
            return Err(error);
        }

        player.pending_resource_action = None;
        movement::stand(player, player.move_direction);
        player.entity_state = EntityState::Stand;
        if random_phase.inventory_changed {
            if let Some(reward) = &reward {
                crate::inventory::record_source_item_receipt(
                    &mut player.inventory,
                    &reward.item_name,
                    1,
                );
            }
        }
        let action = correlate_skill_action(
            player_action_result(
                player,
                ActionKind::Interact,
                if reward.is_some() {
                    ActionResultKind::Hit
                } else {
                    ActionResultKind::Miss
                },
                &pending.npc_id,
                &rule.server_command,
                npc_before.x,
                npc_before.y,
                reward
                    .as_ref()
                    .map(|reward| reward.item_name.as_str())
                    .unwrap_or_default(),
                u32::from(reward.is_some()),
                &pending.map_id,
                if reward.is_some() {
                    ""
                } else {
                    "nothing-found"
                },
            ),
            &rule.skill_id,
            0,
        );

        w.snapshot_player_nonblocking(account, revision, player);
        if w.online.contains_key(&player.name) {
            w.online.insert(player.name.clone(), player.clone());
        }
        let player_view = crate::world::player_view(player, &w.data);
        let map = w
            .maps
            .get(&pending.map_id)
            .expect("committed gathering map disappeared");
        for event in node_events {
            map.broadcast(event);
        }
        if let Some(event) = floor_event {
            map.broadcast(event);
        }
        map.broadcast(action.clone());
        map.broadcast(S2cMsg::NpcChanged { npc: player_view });
        direct_messages.push(action);
        if reward.is_none() {
            // SendSpcExploreItem says 您什么也没有找到; SendSpcPeelItem says
            // 剥取失败 (GameServer GameMain.cpp:15955, 16076).
            let text = if pending.interaction == EntityInteraction::Item {
                xlqy3_shared::tr!("剥取失败")
            } else {
                xlqy3_shared::tr!("您什么也没有找到")
            };
            direct_messages.push(xlqy3_shared::chat_channel::system_text(text));
        }
    }

    for message in direct_messages {
        writer.push(Outgoing::Message(message));
    }
    if inventory_changed {
        writer.push(Outgoing::Message(inventory_update(player)));
    }
    if skill_changed {
        writer.push(Outgoing::Message(S2cMsg::SkillList {
            skills: player.skills.clone(),
            quick_skill_ids: player.quick_skill_ids.to_vec(),
        }));
    }
    if player.task_state.transition_seq != task_transition_before {
        writer.push(Outgoing::Message(task_snapshot(player, world).await));
    }
    Ok(())
}

/// Apply one world-tick NPC hit through the owning authenticated session.
///
/// This is intentionally separate from the public map broadcast path: the
/// player and owned-pet map state commit together in memory, then the player
/// snapshot is mirrored without blocking the world tick.
async fn advance_owned_pet_hit(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    _storage_url: &str,
    hit: crate::world::NpcAggroHit,
) -> Result<Vec<S2cMsg>> {
    if hit.target_entity_id != format!("entity/pet/{}", player.name)
        || hit.target_player != player.name
        || hit.map_id != player.map
    {
        return Ok(Vec::new());
    }

    let before = player.clone();
    let mut rng = rand::rngs::SmallRng::from_entropy();
    let mut world = world.lock().await;
    let skills = world.data.skills.clone();
    let Some(plan) = world
        .maps
        .get(&hit.map_id)
        .and_then(|map| map.prepare_owned_pet_hit(&hit, &skills, &mut rng))
    else {
        return Ok(Vec::new());
    };
    let valid_equipped_pet = player.inventory.equip[9].as_ref().is_some_and(|item| {
        item.kind == 8
            && item.pet_life > 0
            && item.pet_life == plan.target_life_before()
            && world.data.items.definition(&item.name).is_some()
    });
    if !valid_equipped_pet {
        return Ok(Vec::new());
    }
    player.inventory.equip[9]
        .as_mut()
        .expect("validated equipped pet")
        .pet_life = plan.target_life_after();
    if plan.target_life_after() == 0 {
        // PetBeAttackByNpc: death costs one faith unless a scroll is carried.
        crate::pets::services::apply_death_faith_loss(player, crate::inventory::source_local_day());
    }

    let committed = world
        .maps
        .get_mut(&hit.map_id)
        .is_some_and(|map| map.commit_owned_pet_hit(plan));
    if !committed {
        *player = before;
        anyhow::bail!("owned-pet hit could not commit to authoritative map");
    }
    world.snapshot_player_nonblocking(account, revision, player);
    if world.online.contains_key(&player.name) {
        world.online.insert(player.name.clone(), player.clone());
    }
    Ok(vec![inventory_update(player)])
}

pub(crate) async fn advance_npc_hit(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    _storage_url: &str,
    hit: crate::world::NpcAggroHit,
) -> Result<Vec<S2cMsg>> {
    let mut npc_hit_armour_wear = crate::equipment::WeaponWearOutcome::default();
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    if hit.target_kind == xlqy3_shared::models::NpcTargetKind::Pet {
        return advance_owned_pet_hit(account, revision, player, world, _storage_url, hit).await;
    }
    if hit.target_kind != xlqy3_shared::models::NpcTargetKind::Player
        || hit.target_entity_id != crate::world::player_entity_id(&player.name)
        || hit.target_player != player.name
        || hit.map_id != player.map
        || player.dead
        || player.life <= 0
        || player.effects.timers[crate::effects::TIMER_HIDE] > 0
        || crate::source_flags::active(player, crate::source_flags::HIDE)
    {
        return Ok(Vec::new());
    }

    let before = player.clone();
    let mut rng = rand::rngs::SmallRng::from_entropy();
    let (npc_x, npc_y, resolved, applied, reaction, player_stats) = {
        let world = world.lock().await;
        let Some(npc) = world
            .maps
            .get(&hit.map_id)
            .and_then(|map| map.find_npc(&hit.npc_id))
            .filter(|npc| npc.is_alive())
            .cloned()
        else {
            return Ok(Vec::new());
        };
        let resolved = resolve_npc_player_hit(
            &npc,
            player,
            &world.data.skills,
            hit.attack_kind,
            &hit.ability,
            &mut rng,
        );
        let impact_x = match hit.attack_kind {
            NpcAttackKind::Physical => 64,
            NpcAttackKind::Magic => resolved.impact_range,
        }
        .clamp(0, i32::from(u16::MAX)) as u16;
        let impact_y = match hit.attack_kind {
            NpcAttackKind::Physical => 32,
            NpcAttackKind::Magic => resolved.impact_range / 2,
        }
        .clamp(0, i32::from(u16::MAX)) as u16;
        if player.x.abs_diff(hit.target_origin_x) > impact_x
            || player.y.abs_diff(hit.target_origin_y) > impact_y
        {
            return Ok(Vec::new());
        }

        if hit.attack_kind == NpcAttackKind::Physical {
            control_timers::release_faint_on_physical_hit(player);
        }
        if let Some((template, level)) = &resolved.skill {
            crate::effects::apply_npc_skill_to_player(
                player,
                &world.data.skills,
                template,
                level,
                npc.template.magic_level,
            );
        }
        player.effects.values[crate::effects::VALUE_SUCK] = resolved.hit.shield_remaining.max(0);
        let player_stats = crate::effects::effective_player_stats(player, &world.data.skills);
        let applied = if resolved.hit.is_miss {
            crate::effects::AppliedPlayerDamage::default()
        } else {
            crate::effects::apply_damage_to_player_with_maxima(
                player,
                resolved.hit.damage,
                player_stats.life_max,
                player_stats.dander_max,
            )
        };
        // Source SpcBeAttackByNpc: SubEquipWear(Spc, Life) on the clamped
        // hit (GameMain.cpp:4909), before the dander gain.
        if !resolved.hit.is_miss {
            npc_hit_armour_wear = crate::combat::apply_source_armour_wear(
                player,
                &world.data.items,
                applied.requested,
                false,
            );
        }
        // The source applies physical-hit life/mana recovery after damage and
        // sends rebound damage through NpcBeAttackBySpc.
        let reaction = crate::effects::apply_on_hit_reaction(
            player,
            &world.data.skills,
            applied.requested,
            hit.attack_kind == NpcAttackKind::Magic,
        );
        (npc.x, npc.y, resolved, applied, reaction, player_stats)
    };

    let rebound_result = match crate::combat::process_reflected_npc_damage(
        &hit.npc_id,
        player,
        world,
        reaction.reflected_damage,
    )
    .await
    {
        Ok(result) => result,
        Err(error) => {
            restore_authenticated_player(player, &before, world).await;
            return Err(error);
        }
    };

    let died = applied.killed && crate::death::finish_npc_death(player, true);
    let knocked_off_mount =
        !died && knock_off_mount_after_hit(player, before.life, world, &mut rng).await;
    if died {
        let killer = xlqy3_shared::player_log::KILLER_MONSTER;
        crate::player_log::killed_by(player, &hit.npc_name, killer);
        clear_basic_attack(player);
        let world = world.lock().await;
        crate::equipment::recalculate_player(
            player,
            &world.data.items,
            crate::inventory::source_local_day(),
        );
        crate::effects::clamp_player_resources(player, &world.data.skills);
        world.data.mounts.synchronize_player(player);
    }

    let death_dialogue_start = if died {
        match begin_source_player_death_dialogue(player, world).await {
            Ok(started) => Some(started),
            Err(error) => {
                restore_authenticated_player(player, &before, world).await;
                return Err(error).context("selected source player-death dialogue failed");
            }
        }
    } else {
        None
    };
    let death_task_messages = if let Some((_, advance)) = death_dialogue_start.as_ref() {
        task_mutation_messages(player, world, &advance.effects).await
    } else {
        Vec::new()
    };

    world
        .lock()
        .await
        .snapshot_player_nonblocking(account, revision, player);
    let death_dialogue = if let Some((mut publication, advance)) = death_dialogue_start {
        publication.synchronize_durable_variables(player);
        publication.publish(world).await;
        Some(advance)
    } else {
        None
    };

    let target_id = crate::world::player_entity_id(&player.name);
    let direction = movement::source_direction_from_vector(
        i32::from(player.x) - i32::from(npc_x),
        i32::from(player.y) - i32::from(npc_y),
    );
    let attack = S2cMsg::ActionResult {
        kind: match hit.attack_kind {
            NpcAttackKind::Physical => ActionKind::BasicAttack,
            NpcAttackKind::Magic => ActionKind::Skill,
        },
        result: if resolved.hit.is_miss {
            ActionResultKind::Miss
        } else if died {
            ActionResultKind::Killed
        } else {
            ActionResultKind::Hit
        },
        actor_id: hit.npc_id.clone(),
        target_id: target_id.clone(),
        ability: hit.ability,
        actor_x: npc_x,
        actor_y: npc_y,
        target_x: player.x,
        target_y: player.y,
        direction,
        damage: if resolved.hit.is_miss {
            0
        } else {
            applied.requested
        },
        target_life: player.life,
        target_life_max: player_stats.life_max,
        critical: resolved.hit.is_crit && !resolved.hit.is_miss,
        item_name: String::new(),
        quantity: 0,
        map_id: player.map.clone(),
        reason: String::new(),
        skill_id: String::new(),
        client_action_id: 0,
    };
    let legacy_hit = S2cMsg::PlayerHit {
        target: player.name.clone(),
        attacker: hit.npc_name,
        damage: if resolved.hit.is_miss {
            0
        } else {
            applied.requested
        },
        element: resolved.hit.element,
        is_crit: resolved.hit.is_crit,
        is_miss: resolved.hit.is_miss,
    };
    let death = died.then(|| S2cMsg::ActionResult {
        kind: ActionKind::Death,
        result: ActionResultKind::Killed,
        actor_id: target_id,
        target_id: hit.npc_id,
        ability: String::new(),
        actor_x: player.x,
        actor_y: player.y,
        target_x: npc_x,
        target_y: npc_y,
        direction: 0,
        damage: 0,
        target_life: 0,
        target_life_max: player_stats.life_max,
        critical: false,
        item_name: String::new(),
        quantity: 0,
        map_id: player.map.clone(),
        reason: String::new(),
        skill_id: String::new(),
        client_action_id: 0,
    });

    world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            if died {
                world.clear_owned_summon_target_on_owner_death(&player.name, &player.map);
                world.remove_player_contributions_on_death(&player.name, &player.map);
            }
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
            let team_update = world.sync_party_player_projection(player);
            if let Some(map) = world.maps.get(&player.map) {
                map.broadcast(attack.clone());
                map.broadcast(legacy_hit.clone());
                if let Some(death) = &death {
                    map.broadcast(death.clone());
                }
                map.broadcast(S2cMsg::NpcChanged {
                    npc: crate::world::player_view(player, &world.data),
                });
            }
            if let Some(team_update) = team_update {
                publish_private_team_message(&world, "", &team_update);
            }
        })
    })
    .await;

    let mut direct = vec![attack, legacy_hit];
    if let Some(death) = death {
        direct.push(death);
    }
    if knocked_off_mount {
        direct.push(mount_appearance(player, &world.lock().await.data));
    }
    direct.push(state_update(player, world).await);
    if npc_hit_armour_wear.durability_changed && !died {
        direct.push(inventory_update(player));
    }
    if died {
        direct.push(attr_update(player, world).await);
        direct.push(S2cMsg::Inventory {
            inv: player.inventory.clone(),
            gold: player.gold,
            store_gold: player.store_gold,
            item_gold: player.item_gold,
            cloth_appearance: player.cloth_appearance,
            weapon_appearance: player.weapon_appearance,
        });
        if let Some(advance) = death_dialogue {
            direct.extend(advance.presentation_messages);
            if let Some(message) = advance.message {
                direct.push(message);
            }
            direct.extend(death_task_messages);
            if advance.mutated {
                direct.push(task_snapshot(player, world).await);
            }
        }
    }
    if let Some(mut rebound) = rebound_result {
        direct.append(&mut rebound.direct_events);
        if rebound.killed && rebound.leveled_up {
            direct.push(S2cMsg::LevelUp {
                level: rebound.new_level,
                base_pts: player.base_pts,
            });
            direct.push(
                crate::session::level_effect::publish_player_level_effect(player, world).await,
            );
        }
        if let Some(publication) = rebound.publication.take() {
            publication.publish(world).await;
        }
    }
    Ok(direct)
}

pub(crate) const SOURCE_PLAYER_DEATH_SCRIPT_ID: &str = "talk\\主角\\主角死亡.txt";
const SOURCE_PLAYER_DEATH_SCRIPT_SHA256: &str =
    "aa1bb72eb6a351d813b2f57e1b3e74f469b73e85b7de28c3c396de0efdb6095a";

/// Start the selected client's exact death -> revive-check -> revive-menu
/// script chain. `GameMain.cpp::SpcDie` invokes this client script after the
/// authoritative death transition; keeping it here makes every transport use
/// the same session-bound dialogue capability.
async fn begin_source_player_death_dialogue(
    player: &mut PlayerState,
    world: &SharedWorld,
) -> Result<(TaskDialoguePublication, crate::task_ir::DialogueAdvance)> {
    anyhow::ensure!(player.dead && player.life == 0, "player is not dead");
    let checkpoint = player.clone();
    let result = async {
        let mut world = world.lock().await;
        let script = world
            .data
            .task_ir
            .as_ref()
            .and_then(|catalogue| catalogue.script(SOURCE_PLAYER_DEATH_SCRIPT_ID))
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("selected source player-death script is unavailable"))?;
        anyhow::ensure!(
            script.id == SOURCE_PLAYER_DEATH_SCRIPT_ID
                && script.runtime == "client"
                && script.virtual_path == "\\Talk\\主角\\主角死亡.txt"
                && script.entry_procedure == "Main"
                && script.source_vm_parse_status == "source-vm-parseable"
                && script.source_vm_first_invalid_line.is_none()
                && script.source.sha256 == SOURCE_PLAYER_DEATH_SCRIPT_SHA256
                && script.source.bytes == 58
                && !script.source.decode_replacement,
            "selected source player-death script metadata drifted"
        );

        let previous = world.task_dialogues.get(&player.name).cloned();
        let mut dialogue = crate::task_ir::TaskDialogueSession::new_detached_script(
            &script,
            "player-death/revive".into(),
            player,
        )?;
        dialogue.apply_source_unix_ms(world.simulation_clock.unix_time_ms());
        if let Some(client_variables) = world.client_script_variables.get(&player.name).cloned() {
            dialogue.apply_connection_client_variables(&client_variables);
        }
        if let Some(active) = world.character_sessions.get(&player.name) {
            dialogue.apply_connection_screen_fade(&active.screen_fade);
            dialogue.apply_connection_compact_selection(active.dialogue_selection);
        }
        let online_players = world.source_connection_snapshot();
        let crate::world::World {
            data: game_data,
            maps,
            source_drops,
            source_death_scripts,
            ..
        } = &mut *world;
        let crate::world::GameData {
            task_ir,
            task_objectives,
            items,
            crafting,
            skills,
            source_portals,
            passability,
            source_flowers,
            ..
        } = &**game_data;
        let advance = dialogue.start_with_authoritative_world_runtime(
            player,
            task_objectives,
            items,
            crafting,
            skills,
            task_ir
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?,
            &online_players,
            maps,
            source_portals,
            passability,
            source_drops,
            source_flowers,
            source_death_scripts,
        )?;
        anyhow::ensure!(
            !advance.complete && !advance.effects.travel_changed,
            "selected source player-death script did not yield its revive menu"
        );
        anyhow::ensure!(
            advance.world_actions.is_empty() && advance.database_actions.is_empty(),
            "selected source player-death menu crossed its dialogue boundary"
        );
        anyhow::ensure!(
            matches!(
                advance.message.as_ref(),
                Some(S2cMsg::DialogueNode {
                    kind: xlqy3_shared::models::DialogueNodeKind::Choice,
                    choices,
                    ..
                }) if choices.iter().map(|choice| choice.label.as_str()).eq([
                    xlqy3_shared::tr!("1.回城复活"),
                    xlqy3_shared::tr!("2.还魂丹原地复活"),
                    xlqy3_shared::tr!("3.花费仙币原地复活"),
                ])
            ),
            "selected source player-death script yielded the wrong revive menu"
        );
        let publication = TaskDialoguePublication {
            player_name: player.name.clone(),
            before: previous,
            client_variables: dialogue.connection_client_variables().clone(),
            screen_fade: dialogue.connection_screen_fade().clone(),
            compact_selection: dialogue.connection_compact_selection(),
            after: Some(dialogue),
        };
        Ok((publication, advance))
    }
    .await;
    if result.is_err() {
        *player = checkpoint;
    }
    result
}

/// Resolve the lifecycle-only part of dialogue target validation. Detached
/// source scripts (login, item and player-death flows) have no NPC target and
/// remain valid while the character is dead. Entity-owned conversations still
/// require a living player before the world can validate range and identity.
fn prevalidate_dialogue_response_target(
    player_dead: bool,
    requires_entity_target: bool,
) -> Option<bool> {
    if !requires_entity_target {
        Some(true)
    } else if player_dead {
        Some(false)
    } else {
        None
    }
}

/// `Assistant.cpp::MainLoop` only returns while the player is dead; it leaves
/// `m_Running` set. The detached source revive menu therefore is not a manual
/// assistant takeover even though ordinary NPC dialogue choices are.
fn preserves_assistant_for_dead_detached_dialogue(
    player_dead: bool,
    requires_entity_target: Option<bool>,
    message: &C2sMsg,
) -> bool {
    player_dead
        && requires_entity_target == Some(false)
        && matches!(message, C2sMsg::DialogueResponse { .. })
}

/// Apply a player hit through the victim's authenticated session. This keeps
/// both death punishment and public combat packets behind the victim's CAS
/// commit, matching the synchronous source order without cross-session state
/// mutation.
pub(crate) async fn advance_pvp_hit(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    _storage_url: &str,
    hit: crate::world::PvpHit,
) -> Result<Vec<S2cMsg>> {
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    if hit.target_player != player.name
        || hit.map_id != player.map
        || player.dead
        || player.life <= 0
        || crate::source_flags::active(player, crate::source_flags::HIDE)
    {
        return Ok(Vec::new());
    }

    let (attacker, attacker_id, map_pk_mode, same_party, rules, player_stats, skill_effect) = {
        let world = world.lock().await;
        let Some(attacker) = world
            .online
            .get(&hit.attacker_name)
            .filter(|attacker| attacker.map == player.map && !attacker.dead)
            .cloned()
        else {
            return Ok(Vec::new());
        };
        let target_id = crate::world::player_entity_id(&player.name);
        let attacker_id = hit.attacker_entity_id.clone();
        let current_target = match &hit.source {
            crate::world::PvpHitSource::Basic => {
                if attacker_id != crate::world::player_entity_id(&attacker.name) {
                    return Ok(Vec::new());
                }
                match world.validate_basic_player_target(
                    &player.map,
                    attacker.x,
                    attacker.y,
                    &target_id,
                ) {
                    Ok(target) => Some(target),
                    Err(_) => return Ok(Vec::new()),
                }
            }
            crate::world::PvpHitSource::Owned => {
                let Some(map) = world.maps.get(&player.map) else {
                    return Ok(Vec::new());
                };
                // Pets (TYPE_PET) and summons (TYPE_SMN) both hit players for
                // their owner (`RecvSpcBeAttack`, GameMain.cpp:4688-4729).
                let Some(summon) = map.find_npc(&attacker_id).filter(|summon| {
                    crate::combat::matches_queued_owned_attack(summon, &attacker.name, &target_id)
                        && summon.x == hit.attacker_x
                        && summon.y == hit.attacker_y
                }) else {
                    return Ok(Vec::new());
                };
                let Some(target) = world.online.get(&player.name).filter(|target| {
                    target.map == player.map
                        && !target.dead
                        && target.life > 0
                        && summon.x.abs_diff(target.x) <= crate::world::SOURCE_OWNED_ATTACK_X
                        && summon.y.abs_diff(target.y) <= crate::world::SOURCE_OWNED_ATTACK_Y
                        && world.data.passability.is_segment_passable(
                            &player.map,
                            summon.x,
                            summon.y,
                            target.x,
                            target.y,
                            summon.template.flying,
                        )
                }) else {
                    return Ok(Vec::new());
                };
                Some(target)
            }
            // The world tick already resolved the `DelSpcHurt` geometry;
            // a rebound has no geometry.
            crate::world::PvpHitSource::Skill { .. } | crate::world::PvpHitSource::Rebound => None,
        };
        if current_target.is_some_and(|current_target| {
            current_target.x != player.x
                || current_target.y != player.y
                || current_target.life != player.life
                || current_target.dead != player.dead
        }) {
            return Ok(Vec::new());
        }
        let map_pk_mode = world.maps.get(&player.map).map_or(1, |map| map.pk_mode);
        let same_party = world.players_share_party(&player.name, &attacker.name);
        let skill_effect = match &hit.source {
            crate::world::PvpHitSource::Skill {
                skill_id,
                level,
                learned_level,
            } => world
                .data
                .skills
                .get_by_id(skill_id)
                .cloned()
                .map(|template| (template, (**level).clone(), *learned_level)),
            _ => None,
        };
        let player_stats = crate::effects::effective_player_stats(player, &world.data.skills);
        (
            attacker,
            attacker_id,
            map_pk_mode,
            same_party,
            world.data.pk_rules,
            player_stats,
            skill_effect,
        )
    };
    // The single PvP damage gate: hide, `IsCanPk`, life, 护身符.
    if !crate::combat::can_damage(
        &attacker,
        crate::combat::SkillDamageTarget::Player {
            victim: player,
            relation: crate::combat::PvpRelation {
                map_pk_mode,
                same_party,
                rules: &rules,
            },
        },
    ) {
        return Ok(Vec::new());
    }
    let magical = matches!(hit.source, crate::world::PvpHitSource::Skill { .. });

    let before = player.clone();
    // `DelSpcHurt` runs `SetSpcStateEffect(Spc, Skill, FALSE)` before the
    // `SpcBeAttackByMpc` damage.
    if let Some((template, level, learned_level)) = &skill_effect {
        let world = world.lock().await;
        crate::effects::apply_npc_skill_to_player(
            player,
            &world.data.skills,
            template,
            level,
            *learned_level,
        );
    }
    let applied = if hit.is_miss {
        crate::effects::AppliedPlayerDamage::default()
    } else {
        player.effects.values[crate::effects::VALUE_SUCK] = hit.shield_remaining.max(0);
        crate::effects::apply_damage_to_player_with_maxima(
            player,
            hit.damage,
            player_stats.life_max,
            player_stats.dander_max,
        )
    };
    // Source SpcBeAttackByMpc: SubEquipWear(Spc, Life) on the victim's armour
    // with the clamped hit (GameMain.cpp:4995).
    let pvp_armour_wear = if hit.is_miss {
        crate::equipment::WeaponWearOutcome::default()
    } else {
        let world_guard = world.lock().await;
        crate::combat::apply_source_armour_wear(
            player,
            &world_guard.data.items,
            applied.requested,
            false,
        )
    };
    let died = applied.killed;
    // `RecvSpcBeAttack` / `DelSpcHurt`: rebound (`EFFECT_REBOUND_ATTACK` for
    // physical, `EFFECT_REBOUND_MAGIC` for skills) goes back to the attacking
    // player through `SpcBeAttackByMpc`; a physical hit also runs the fixed
    // life/mana recovery. A rebound never rebounds, and no owned magic hits
    // players, so summon magic never reflects (design §7 Q2).
    let reaction =
        if hit.is_miss || died || matches!(hit.source, crate::world::PvpHitSource::Rebound) {
            crate::effects::OnHitReaction::default()
        } else {
            let world = world.lock().await;
            crate::effects::apply_on_hit_reaction(
                player,
                &world.data.skills,
                applied.requested,
                magical,
            )
        };
    let knocked_off_mount = !died
        && knock_off_mount_after_hit(
            player,
            before.life,
            world,
            &mut rand::rngs::SmallRng::from_entropy(),
        )
        .await;
    let mut penalty = crate::death::DeathPenalty::default();
    let mut honor_gain = 0;
    let mut arena_exp = 0;
    let mut hostile_death = false;
    let mut enemy_added = false;
    let mut capture_exile = None;
    if died {
        crate::death::enter_death_state(player);
        let killer = xlqy3_shared::player_log::KILLER_PLAYER;
        crate::player_log::killed_by(player, &attacker.name, killer);
        clear_basic_attack(player);
        // `SpcBeAttackByMpc` death order (GameMain.cpp:5035-5099): the
        // killer's PK value, the personal-arena return, then the hostile
        // branch. A mutual 切磋 death skips all criminal accounting (§7 Q1).
        if crate::social::kill_gains_honor(&attacker, &before, map_pk_mode, &rules) {
            honor_gain = 1;
        }
        arena_exp = crate::social::arena_kill_exp(&before, map_pk_mode);
        hostile_death =
            crate::social::pvp_death_is_hostile(&before, &attacker, map_pk_mode, &rules);
        if hostile_death {
            enemy_added = crate::social::record_enemy(player, &attacker.name);
            if crate::social::pvp_death_is_punished(&before, &attacker, map_pk_mode, &rules) {
                penalty = crate::death::apply_pvp_death_penalty(
                    player,
                    rules.allow_feud,
                    map_pk_mode,
                    || rand::random::<u8>() % 5,
                );
            }
            capture_exile = crate::social::capture_exile_hours(player);
            if let Some(hours) = capture_exile {
                // The victim is dead: `SendSpcToPrison` sets the flags and
                // the return point but does not move it.
                crate::social::apply_prison(player, hours);
            }
        }
        let world = world.lock().await;
        crate::equipment::recalculate_player(
            player,
            &world.data.items,
            crate::inventory::source_local_day(),
        );
        crate::effects::clamp_player_resources(player, &world.data.skills);
        world.data.mounts.synchronize_player(player);
    }

    let death_dialogue_start = if died {
        match begin_source_player_death_dialogue(player, world).await {
            Ok(started) => Some(started),
            Err(error) => {
                restore_authenticated_player(player, &before, world).await;
                return Err(error).context("selected source PvP-death dialogue failed");
            }
        }
    } else {
        None
    };
    let death_task_messages = if let Some((_, advance)) = death_dialogue_start.as_ref() {
        task_mutation_messages(player, world, &advance.effects).await
    } else {
        Vec::new()
    };

    world
        .lock()
        .await
        .snapshot_player_nonblocking(account, revision, player);
    let death_dialogue = if let Some((mut publication, advance)) = death_dialogue_start {
        publication.synchronize_durable_variables(player);
        publication.publish(world).await;
        Some(advance)
    } else {
        None
    };

    let target_id = crate::world::player_entity_id(&player.name);
    let attack = S2cMsg::ActionResult {
        kind: hit.action_kind,
        result: if hit.is_miss {
            ActionResultKind::Miss
        } else if died {
            ActionResultKind::Killed
        } else {
            ActionResultKind::Hit
        },
        actor_id: attacker_id.clone(),
        target_id: target_id.clone(),
        ability: hit.ability,
        actor_x: hit.attacker_x,
        actor_y: hit.attacker_y,
        target_x: player.x,
        target_y: player.y,
        direction: hit.direction,
        damage: applied.requested,
        target_life: player.life,
        target_life_max: player_stats.life_max,
        critical: hit.critical,
        item_name: String::new(),
        quantity: 0,
        map_id: player.map.clone(),
        reason: String::new(),
        skill_id: String::new(),
        client_action_id: 0,
    };
    let legacy_hit = S2cMsg::PlayerHit {
        target: player.name.clone(),
        attacker: attacker.name.clone(),
        damage: applied.requested,
        element: hit.element,
        is_crit: hit.critical,
        is_miss: hit.is_miss,
    };
    let death = died.then(|| S2cMsg::ActionResult {
        kind: ActionKind::Death,
        result: ActionResultKind::Killed,
        actor_id: target_id,
        target_id: attacker_id,
        ability: String::new(),
        actor_x: player.x,
        actor_y: player.y,
        target_x: hit.attacker_x,
        target_y: hit.attacker_y,
        direction: 0,
        damage: 0,
        target_life: 0,
        target_life_max: player_stats.life_max,
        critical: false,
        item_name: String::new(),
        quantity: 0,
        map_id: player.map.clone(),
        reason: String::new(),
        skill_id: String::new(),
        client_action_id: 0,
    });

    let mut appeared_items = Vec::new();
    world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            if died {
                world.clear_owned_summon_target_on_owner_death(&player.name, &player.map);
                world.remove_player_contributions_on_death(&player.name, &player.map);
            }
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
            let team_update = world.sync_party_player_projection(player);
            let player_view = crate::world::player_view(player, &world.data);
            if let Some(map) = world.maps.get_mut(&player.map) {
                let mut rng = rand::thread_rng();
                for item in &penalty.dropped {
                    let x = (i32::from(player.x) + rand::Rng::gen_range(&mut rng, -64..=64))
                        .clamp(0, i32::from(u16::MAX)) as u16;
                    let y = (i32::from(player.y) + rand::Rng::gen_range(&mut rng, -32..=32))
                        .clamp(0, i32::from(u16::MAX)) as u16;
                    let id = map.drop_item_with_rng(item.clone(), x, y, String::new(), &mut rng);
                    let floor = map
                        .floor_items
                        .iter()
                        .rev()
                        .find(|floor| floor.id == id)
                        .expect("new player-death floor item");
                    appeared_items.push(crate::world::floor_item_view(floor));
                }
                map.broadcast(attack.clone());
                map.broadcast(legacy_hit.clone());
                if let Some(death) = &death {
                    map.broadcast(death.clone());
                }
                map.broadcast(S2cMsg::NpcChanged { npc: player_view });
                for item in &appeared_items {
                    map.broadcast(S2cMsg::FloorItem {
                        item: item.clone(),
                        appeared: true,
                    });
                }
            }
            if let Some(team_update) = team_update {
                publish_private_team_message(&world, "", &team_update);
            }

            if reaction.reflected_damage > 0 {
                world.mailboxes.combat.post(
                    &attacker.name,
                    crate::world::CombatSessionEvent::PlayerHit(crate::world::PvpHit {
                        target_player: attacker.name.clone(),
                        attacker_name: player.name.clone(),
                        attacker_entity_id: crate::world::player_entity_id(&player.name),
                        map_id: player.map.clone(),
                        action_kind: hit.action_kind,
                        ability: String::new(),
                        attacker_x: player.x,
                        attacker_y: player.y,
                        direction: crate::movement::source_direction_from_vector(
                            i32::from(attacker.x) - i32::from(player.x),
                            i32::from(attacker.y) - i32::from(player.y),
                        ),
                        damage: reaction.reflected_damage,
                        shield_remaining: attacker.effects.values[crate::effects::VALUE_SUCK]
                            .max(0),
                        critical: false,
                        is_miss: false,
                        element: hit.element,
                        source: crate::world::PvpHitSource::Rebound,
                    }),
                );
            }
            if died {
                // `AddSpcHonor(Mpc, 1)` is owned by the killer's session.
                if honor_gain != 0 {
                    world.mailboxes.remote_recall.post(
                        &attacker.name,
                        crate::world::RemoteRecallSessionEvent::PvpKill(
                            crate::world::PvpKillCredit {
                                killer: attacker.name.clone(),
                                victim: player.name.clone(),
                                map_id: player.map.clone(),
                                honor: honor_gain,
                            },
                        ),
                    );
                }
                // Personal arena: `AddSpcExp(Mpc, Exp)` and a world announcement.
                if arena_exp > 0 {
                    world.mailboxes.combat.post(
                        &attacker.name,
                        crate::world::CombatSessionEvent::Reward(crate::world::CombatReward {
                            target_player: attacker.name.clone(),
                            map_id: player.map.clone(),
                            npc_name: player.name.clone(),
                            pet_exp_calls: Vec::new(),
                            exp: arena_exp,
                            numen: 0,
                            favor: 0,
                            honor: 0,
                            kill_credit: false,
                            fetch_on_kill: false,
                            script_operations: Vec::new(),
                            script_messages: Vec::new(),
                            message: String::new(),
                        }),
                    );
                    pvp::announce_to_world(
                        &mut *world,
                        xlqy3_shared::tr!(
                            "『{}』在比武中战胜『{}』，获得{}经验",
                            attacker.name,
                            player.name,
                            arena_exp
                        )
                        .to_string(),
                    );
                }
                if hostile_death {
                    pvp::publish_kill_notices(&world, player, &attacker.name);
                    if let Some(hours) = capture_exile {
                        pvp::announce_to_world(
                            &mut *world,
                            xlqy3_shared::tr!(
                                "通缉犯『{}』被『{}』捉拿归案并流放{}小时",
                                player.name,
                                attacker.name,
                                hours
                            )
                            .to_string(),
                        );
                    }
                }
            }
        })
    })
    .await;

    let mut direct = vec![attack, legacy_hit];
    if let Some(death) = death {
        direct.push(death);
        if hostile_death {
            direct.push(xlqy3_shared::chat_channel::system_text(xlqy3_shared::tr!(
                "你被『{}』杀死了",
                attacker.name
            )));
        }
    }
    if enemy_added {
        direct.push(friend_relations_message(player));
    }
    if knocked_off_mount {
        direct.push(mount_appearance(player, &world.lock().await.data));
    }
    direct.push(state_update(player, world).await);
    if pvp_armour_wear.durability_changed && !died {
        direct.push(inventory_update(player));
    }
    if died {
        direct.push(attr_update(player, world).await);
        direct.push(S2cMsg::Inventory {
            inv: player.inventory.clone(),
            gold: player.gold,
            store_gold: player.store_gold,
            item_gold: player.item_gold,
            cloth_appearance: player.cloth_appearance,
            weapon_appearance: player.weapon_appearance,
        });
        if let Some(advance) = death_dialogue {
            direct.extend(advance.presentation_messages);
            if let Some(message) = advance.message {
                direct.push(message);
            }
            direct.extend(death_task_messages);
            if advance.mutated {
                direct.push(task_snapshot(player, world).await);
            }
        }
    }
    Ok(direct)
}

pub(crate) async fn advance_combat_event(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    event: crate::world::CombatSessionEvent,
) -> Result<Vec<S2cMsg>> {
    match event {
        crate::world::CombatSessionEvent::Reward(reward) => {
            advance_combat_reward(account, revision, player, world, storage_url, reward).await
        }
        crate::world::CombatSessionEvent::PlayerHit(hit) => {
            advance_pvp_hit(account, revision, player, world, storage_url, hit).await
        }
        crate::world::CombatSessionEvent::OwnedSummonAttack(attack) => {
            advance_owned_summon_attack(account, revision, player, world, storage_url, attack).await
        }
        crate::world::CombatSessionEvent::PlayerSkillEffect(effect) => {
            advance_player_skill_effect(account, revision, player, world, storage_url, effect).await
        }
    }
}

async fn advance_player_skill_effect(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    _storage_url: &str,
    effect: crate::world::PlayerSkillEffect,
) -> Result<Vec<S2cMsg>> {
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    if effect.target_player != player.name
        || effect.map_id != player.map
        || effect.learned_level == 0
    {
        return Ok(Vec::new());
    }
    let (template, level, function, pk_mode, life_max) = {
        let world = world.lock().await;
        let Some(template) = world.data.skills.get_by_id(&effect.skill_id).cloned() else {
            return Ok(Vec::new());
        };
        let Some(function) = crate::skills::source_skill_function(&template) else {
            return Ok(Vec::new());
        };
        if !matches!(
            function,
            crate::skills::SourceSkillFunction::Enhance
                | crate::skills::SourceSkillFunction::Recover
                | crate::skills::SourceSkillFunction::Relive
                | crate::skills::SourceSkillFunction::Turn
        ) {
            return Ok(Vec::new());
        }
        let Some(level) = template
            .levels
            .get(usize::from(effect.learned_level.saturating_sub(1)))
            .cloned()
        else {
            return Ok(Vec::new());
        };
        let pk_mode = world.maps.get(&player.map).map_or(1, |map| map.pk_mode);
        let life_max = crate::effects::effective_player_stats(player, &world.data.skills).life_max;
        (template, level, function, pk_mode, life_max)
    };
    if (function == crate::skills::SourceSkillFunction::Relive) != player.dead {
        return Ok(Vec::new());
    }

    let before = player.clone();
    let changed = if function == crate::skills::SourceSkillFunction::Relive {
        let revived = crate::death::revive_on_site_with_life_max(
            player,
            crate::death::REVIVE_OTHER_PLAYER,
            pk_mode,
            true,
            life_max,
        )
        .is_ok();
        if revived {
            crate::effects::record_received_skill(
                &mut player.effects,
                &template.id,
                effect.learned_level,
                i32::from(level.timing.duration),
            );
        }
        revived
    } else {
        let world = world.lock().await;
        crate::effects::apply_incoming_player_skill(
            player,
            &world.data.skills,
            &template,
            &level,
            effect.learned_level,
        )
    };
    if !changed {
        return Ok(Vec::new());
    }

    let before_durable = serde_json::to_vec(&before)?;
    let after_durable = serde_json::to_vec(&*player)?;
    if before_durable != after_durable {
        world
            .lock()
            .await
            .snapshot_player_nonblocking(account, revision, player);
    }

    let mut lifecycle_messages = Vec::new();
    world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| -> anyhow::Result<_> {
            Ok({
                if world.online.contains_key(&player.name) {
                    world.online.insert(player.name.clone(), player.clone());
                }
                if function == crate::skills::SourceSkillFunction::Relive {
                    if let Some(mut dialogue) = world.task_dialogues.get(&player.name).cloned() {
                        let ended = dialogue.abort_for_authoritative_lifecycle()?;
                        world.task_dialogues.remove(&player.name);
                        world.client_script_variables.insert(
                            player.name.clone(),
                            dialogue.connection_client_variables().clone(),
                        );
                        if let Some(active) = world.character_sessions.get_mut(&player.name) {
                            active.screen_fade = dialogue.connection_screen_fade().clone();
                            active.dialogue_selection = dialogue.connection_compact_selection();
                        }
                        lifecycle_messages.extend(ended.presentation_messages);
                        lifecycle_messages.extend(ended.message);
                    }
                }
                let team_update = world.sync_party_player_projection(player);
                if crate::world::player_view(&before, &world.data)
                    != crate::world::player_view(player, &world.data)
                {
                    if let Some(map) = world.maps.get(&player.map) {
                        map.broadcast(S2cMsg::NpcChanged {
                            npc: crate::world::player_view(player, &world.data),
                        });
                    }
                }
                if let Some(team_update) = team_update {
                    publish_private_team_message(&world, "", &team_update);
                }
            })
        })
    })
    .await?;
    lifecycle_messages.push(state_update(player, world).await);
    Ok(lifecycle_messages)
}

async fn advance_owned_summon_attack(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    _storage_url: &str,
    attack: crate::world::OwnedSummonAttack,
) -> Result<Vec<S2cMsg>> {
    if attack.target_kind != EntityKind::Enemy
        || !attack.target_player.is_empty()
        || attack.owner_name != player.name
        || attack.map_id != player.map
        || player.dead
    {
        return Ok(Vec::new());
    }
    let before = player.clone();
    let before_durable = serde_json::to_vec(player)?;
    let Some(mut result) =
        crate::combat::process_owned_summon_attack(&attack, player, world).await?
    else {
        return Ok(Vec::new());
    };
    let mut publication = result
        .publication
        .take()
        .expect("an accepted summon hit owns a deferred publication");
    let moon_box_recheck = if result.killed {
        match run_moon_box_kill_recheck(player, world, &result.npc_name).await {
            Ok(advance) => advance,
            Err(error) => {
                publication.rollback(world).await;
                restore_authenticated_player(player, &before, world).await;
                return Err(error);
            }
        }
    } else {
        None
    };
    if let Some(advance) = &moon_box_recheck {
        for message in moon_box_recheck_public_messages(advance) {
            publication.push_public_event(message);
        }
    }

    let after_durable = match serde_json::to_vec(player) {
        Ok(after) => after,
        Err(error) => {
            publication.rollback(world).await;
            restore_authenticated_player(player, &before, world).await;
            return Err(error.into());
        }
    };
    if after_durable != before_durable {
        let mut world = world.lock().await;
        world.snapshot_player_nonblocking(account, revision, player);
        synchronize_source_client_variables(&mut world, player);
        if world.online.contains_key(&player.name) {
            world.online.insert(player.name.clone(), player.clone());
        }
        if player.inventory.equip[9] != before.inventory.equip[9] {
            world.sync_owned_pet(player);
        }
    }

    let mut direct = vec![state_update(player, world).await];
    direct.append(&mut result.direct_events);
    if let Some(advance) = &moon_box_recheck {
        let task_data = std::sync::Arc::clone(&world.lock().await.data);
        direct.extend(moon_box_recheck_direct_messages(
            player, &task_data, advance,
        ));
    }
    if result.killed && result.leveled_up {
        direct.push(S2cMsg::LevelUp {
            level: result.new_level,
            base_pts: player.base_pts,
        });
        direct.push(crate::session::level_effect::publish_player_level_effect(player, world).await);
    }
    if result.killed {
        direct.push(attr_update(player, world).await);
    }
    // An equipped pet is an owned summon, so its kill credit is committed by
    // this private session event rather than either player attack deadline.
    // Keep the owner's task HUD on the same authoritative transition that was
    // just persisted instead of waiting for an unrelated later command.
    if player.task_state.transition_seq != before.task_state.transition_seq {
        direct.push(task_snapshot(player, world).await);
    }
    publication.publish(world).await;
    Ok(direct)
}

fn vending_result(
    player: &PlayerState,
    command: VendingCommand,
    ok: bool,
    reason: &str,
    seller_id: &str,
    slot: u8,
    item_name: &str,
    quantity: u16,
    unit_price: u64,
    total_price: u64,
) -> S2cMsg {
    S2cMsg::VendingResult {
        command,
        ok,
        reason: reason.to_string(),
        seller_id: seller_id.to_string(),
        slot,
        item_name: item_name.to_string(),
        quantity,
        unit_price,
        total_price,
        gold: player.gold,
        on_sale: player.on_sale,
        advertisement: player.sale_ad.clone(),
        buyer_name: String::new(),
    }
}

async fn execute_vending_words_command(
    player: &mut PlayerState,
    world: &SharedWorld,
    command: VendingCommand,
    target_id: &str,
    index: u8,
    word: &str,
) -> std::result::Result<
    (String, String, Vec<xlqy3_shared::models::VendingWord>, bool),
    crate::vending::VendingError,
> {
    let self_id = crate::world::player_entity_id(&player.name);
    if target_id == self_id {
        let changed = match command {
            VendingCommand::ViewWords => false,
            VendingCommand::PostWord => {
                crate::vending::post_word(player, &player.name.clone(), word)?;
                true
            }
            VendingCommand::DeleteWord => {
                crate::vending::delete_word(player, usize::from(index))?;
                true
            }
            _ => return Err(crate::vending::VendingError("invalid-vending-word-command")),
        };
        return Ok((
            self_id,
            player.name.clone(),
            crate::vending::words(player),
            changed,
        ));
    }
    if command == VendingCommand::DeleteWord {
        return Err(crate::vending::VendingError("vending-word-owner-only"));
    }
    let remote = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            world
                .online
                .values()
                .find(|seller| {
                    crate::world::player_entity_id(&seller.name) == target_id
                        && seller.map == player.map
                })
                .and_then(|seller| {
                    world
                        .mailboxes
                        .vending
                        .address(&seller.name)
                        .map(|sender| (seller.name.clone(), sender))
                })
        })
    })
    .await;
    let Some((seller_name, sender)) = remote else {
        return Err(crate::vending::VendingError("seller-unavailable"));
    };
    let operation = match command {
        VendingCommand::ViewWords => crate::world::VendingWordsOperation::View,
        VendingCommand::PostWord => crate::world::VendingWordsOperation::Post {
            author: player.name.clone(),
            word: word.to_owned(),
        },
        _ => return Err(crate::vending::VendingError("invalid-vending-word-command")),
    };
    let (response, receiver) = tokio::sync::oneshot::channel();
    sender
        .send(crate::world::VendingSessionEvent::Words(
            crate::world::VendingWordsRequest {
                operation,
                response,
            },
        ))
        .map_err(|_| crate::vending::VendingError("seller-unavailable"))?;
    let words = receiver
        .await
        .map_err(|_| crate::vending::VendingError("seller-unavailable"))??;
    Ok((target_id.to_owned(), seller_name, words, false))
}

/// Adopt a currency snapshot produced by a transaction owned by another
/// player. The event carries absolute balances so multiple refunds/credits can
/// be queued without applying a stale delta twice.
pub(crate) async fn advance_gold_update_event(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    _storage_url: &str,
    event: crate::world::GoldUpdateSessionEvent,
) -> Result<Vec<S2cMsg>> {
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    player.gold = event.gold;
    player.store_gold = event.store_gold;
    player.item_gold = event.item_gold;
    world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            world.snapshot_player_nonblocking(account, revision, player);
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
        })
    })
    .await;
    let mut messages = vec![S2cMsg::GoldUpdate {
        gold: player.gold,
        store_gold: player.store_gold,
    }];
    if !event.reason.trim().is_empty() {
        messages.push(S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: event.reason,
        });
    }
    Ok(messages)
}

/// Apply a tentative purchase inside the seller's owning session. The seller
/// does not publish or adopt it until the buyer acknowledges that the atomic
/// two-row storage transaction committed.
pub(crate) async fn advance_vending_event(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    event: crate::world::VendingSessionEvent,
) -> Result<Vec<S2cMsg>> {
    let request = match event {
        crate::world::VendingSessionEvent::PreparePurchase(request) => request,
        crate::world::VendingSessionEvent::PrepareDirectTrade(request) => {
            return advance_direct_trade_event(
                account,
                revision,
                player,
                world,
                storage_url,
                request,
            )
            .await;
        }
        crate::world::VendingSessionEvent::Words(request) => {
            return advance_vending_words_event(account, revision, player, world, request).await;
        }
    };
    let mut buyer = request.buyer;
    let buyer_name = buyer.name.clone();
    let mut seller = player.clone();
    let outcome = {
        let world = world.lock().await;
        crate::vending::purchase(
            &mut buyer,
            &mut seller,
            request.slot,
            request.quantity,
            request.expected_unit_price,
            &world.data.items,
            crate::inventory::source_local_day(),
        )
    };
    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(error) => {
            let _ = request.response.send(Err(error));
            return Ok(Vec::new());
        }
    };
    let (commit, committed) = tokio::sync::oneshot::channel();
    let proposal = crate::world::VendingPurchaseProposal {
        buyer,
        seller: seller.clone(),
        outcome: outcome.clone(),
        seller_account: account.to_string(),
        seller_revision: *revision,
        commit,
    };
    if request.response.send(Ok(proposal)).is_err() {
        return Ok(Vec::new());
    }

    let next_revision = match committed.await {
        Ok(Some(next_revision)) => next_revision,
        Ok(None) => return Ok(Vec::new()),
        Err(_) => {
            // If the buyer vanished after commit but before acknowledgement,
            // reconcile from the CAS row. If it vanished before commit, the
            // revision is unchanged and this is a no-op.
            let loaded = crate::runtime::storage_in_place(|| {
                db::load_player_record(storage_url, account, &player.name)
            })
            .ok()
            .flatten();
            let Some(loaded) = loaded.filter(|loaded| loaded.revision > *revision) else {
                return Ok(Vec::new());
            };
            seller = loaded.player;
            loaded.revision
        }
    };
    *player = seller;
    *revision = next_revision;
    world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
        })
    })
    .await;
    let mut sold = vending_result(
        player,
        VendingCommand::Buy,
        true,
        "",
        &crate::world::player_entity_id(&player.name),
        request.slot,
        &outcome.item_name,
        outcome.quantity,
        outcome.unit_price,
        outcome.total_price,
    );
    // GameMain.cpp:11176-11178 names the buyer to the seller only.
    if let S2cMsg::VendingResult {
        buyer_name: name, ..
    } = &mut sold
    {
        *name = buyer_name;
    }
    Ok(vec![sold, inventory_update(player)])
}

async fn advance_vending_words_event(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    request: crate::world::VendingWordsRequest,
) -> Result<Vec<S2cMsg>> {
    let mut changed = false;
    let result = match request.operation {
        crate::world::VendingWordsOperation::View => Ok(crate::vending::words(player)),
        crate::world::VendingWordsOperation::Post { author, word } => {
            crate::vending::post_word(player, &author, &word).map(|_| {
                changed = true;
                crate::vending::words(player)
            })
        }
    };
    if changed {
        let mut world = world.lock().await;
        world.snapshot_player_nonblocking(account, revision, player);
        if world.online.contains_key(&player.name) {
            world.online.insert(player.name.clone(), player.clone());
        }
    }
    let outgoing = result.as_ref().ok().map(|words| S2cMsg::VendingWords {
        seller_id: crate::world::player_entity_id(&player.name),
        seller_name: player.name.clone(),
        words: words.clone(),
    });
    let response = result.clone();
    let _ = request.response.send(response);
    Ok(if changed {
        outgoing.into_iter().collect()
    } else {
        Vec::new()
    })
}

/// Prepare the remote half of a direct trade inside that character's owning
/// session. The target session cannot process another mutation while it waits
/// for the initiator to either commit the two-row CAS or reject the proposal.
async fn advance_direct_trade_event(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    request: crate::world::DirectTradePrepareRequest,
) -> Result<Vec<S2cMsg>> {
    if request.partner_name != player.name {
        let _ = request.response.send(Err("trade-partner-mismatch"));
        return Ok(Vec::new());
    }

    let partner_name = {
        let world = world.lock().await;
        let Some(session) = world.direct_trades.get(&request.session_id) else {
            let _ = request.response.send(Err("trade-session-missing"));
            return Ok(Vec::new());
        };
        if !session.committing || !session.contains(&player.name) {
            let _ = request.response.send(Err("trade-session-not-ready"));
            return Ok(Vec::new());
        }
        let Some((_, partner)) = session.sides(&player.name) else {
            let _ = request.response.send(Err("trade-session-mismatch"));
            return Ok(Vec::new());
        };
        partner.name.clone()
    };

    let (commit, committed) = tokio::sync::oneshot::channel();
    let proposal = crate::world::DirectTradeProposal {
        player: player.clone(),
        account: account.to_string(),
        revision: *revision,
        commit,
    };
    if request.response.send(Ok(proposal)).is_err() {
        return Ok(Vec::new());
    }

    let committed = match committed.await {
        Ok(Some(committed)) => committed,
        Ok(None) => return Ok(Vec::new()),
        Err(_) => {
            // The initiating socket may vanish after the database transaction
            // commits but before sending its acknowledgement. Reconcile from
            // the optimistic row exactly as the vending path does.
            let loaded = crate::runtime::storage_in_place(|| {
                db::load_player_record(storage_url, account, &player.name)
            })
            .ok()
            .flatten();
            let Some(loaded) = loaded.filter(|loaded| loaded.revision > *revision) else {
                return Ok(Vec::new());
            };
            crate::world::DirectTradeCommit {
                player: loaded.player,
                revision: loaded.revision,
            }
        }
    };
    anyhow::ensure!(
        committed.player.name == player.name,
        "direct-trade commit targeted the wrong character"
    );
    *player = committed.player;
    *revision = committed.revision;
    world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
        })
    })
    .await;
    Ok(vec![
        crate::direct_trade::terminal_message(&partner_name, true, "completed"),
        inventory_update(player),
    ])
}

struct RemoteRecallAdvance {
    messages: Vec<S2cMsg>,
    session_publication: Option<SessionTeleportPublication>,
    world_publication: Option<TeleportPublication>,
}

impl RemoteRecallAdvance {
    fn empty() -> Self {
        Self {
            messages: Vec::new(),
            session_publication: None,
            world_publication: None,
        }
    }
}

/// Prepare a source `SendSpcRecall` relocation inside the target character's
/// owning session. The tentative player stays private until the initiating
/// session acknowledges an atomic database commit.
async fn advance_remote_recall_event(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    event: crate::world::RemoteRecallSessionEvent,
) -> Result<RemoteRecallAdvance> {
    let crate::world::RemoteRecallSessionEvent::Prepare(request) = event else {
        anyhow::bail!("non-recall event reached the recall advance");
    };
    let crate::world::RemoteRecallRequest {
        actor_name,
        destination_map,
        destination_x,
        destination_y,
        interaction_id,
        policy,
        response,
    } = request;
    if actor_name == player.name {
        let _ = response.send(Err("recall target is the initiating character".into()));
        return Ok(RemoteRecallAdvance::empty());
    }
    let rejection = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| match policy {
            crate::task_ir::TaskRemoteRecallPolicy::RandomFate { actor_gender } => {
                (!world.maps.contains_key(&destination_map)
                    || player.gender == actor_gender
                    || !player.partner.is_empty()
                    || !world
                        .maps
                        .get(&player.map)
                        .is_some_and(|map| map.pk_mode < 2))
                .then(|| xlqy3_shared::tr!("没有找到和你有缘分的人").to_string())
            }
            crate::task_ir::TaskRemoteRecallPolicy::NamedPlayer => {
                if !world
                    .maps
                    .get(&destination_map)
                    .is_some_and(|map| map.pk_mode < 2)
                {
                    Some(xlqy3_shared::tr!("你所在的地图不能召唤").into())
                } else if !world
                    .maps
                    .get(&player.map)
                    .is_some_and(|map| map.pk_mode < 2)
                {
                    Some(xlqy3_shared::tr!("对方所在的地图不能召唤").into())
                } else if player.on_sale {
                    Some(xlqy3_shared::tr!("不能召唤正在摆摊的角色").into())
                } else if crate::source_flags::active(player, crate::source_flags::PUNISH) {
                    Some(xlqy3_shared::tr!("不能召唤正在流放的角色").into())
                } else {
                    None
                }
            }
            crate::task_ir::TaskRemoteRecallPolicy::NamedRedPlayer => {
                if !world
                    .maps
                    .get(&destination_map)
                    .is_some_and(|map| map.pk_mode < 2)
                {
                    Some(xlqy3_shared::tr!("你所在的地图不能召唤").into())
                } else if player.honor < crate::social::RED_NAME_VALUE {
                    Some(xlqy3_shared::tr!("不能召唤白名的角色").into())
                } else if crate::source_flags::active(player, crate::source_flags::PUNISH) {
                    Some(xlqy3_shared::tr!("不能召唤正在流放的角色").into())
                } else if !world
                    .maps
                    .get(&player.map)
                    .is_some_and(|map| map.pk_mode < 2)
                {
                    Some(xlqy3_shared::tr!("对方所在的地图不能召唤").into())
                } else {
                    None
                }
            }
            crate::task_ir::TaskRemoteRecallPolicy::TeamMember { party_id } => {
                if !world
                    .maps
                    .get(&destination_map)
                    .is_some_and(|map| map.pk_mode < 2)
                {
                    Some(xlqy3_shared::tr!("你所在的地图不能召唤").into())
                } else {
                    let actor_party = world.parties.find_by_member(&actor_name);
                    let target_party = world.parties.find_by_member(&player.name);
                    let same_live_party = actor_party
                        .is_some_and(|party| party.id == party_id && party.leader == actor_name)
                        && target_party.is_some_and(|party| party.id == party_id);
                    (!same_live_party
                        || !world
                            .data
                            .source_portals
                            .source_recall_region_matches(&destination_map, &player.map))
                    .then(String::new)
                }
            }
        })
    })
    .await;
    if let Some(message) = rejection {
        let _ = response.send(Err(message));
        return Ok(RemoteRecallAdvance::empty());
    }

    let before = player.clone();
    let mut target = before.clone();
    target.map = destination_map;
    target.x = destination_x;
    target.y = destination_y;
    // The recall's EnterMap makes the source client DoStand.
    stand_after_enter_map(&mut target);

    let (commit, committed) = tokio::sync::oneshot::channel();
    let proposal = crate::world::RemoteRecallProposal {
        target: target.clone(),
        target_account: account.to_string(),
        target_revision: *revision,
        commit,
    };
    if response.send(Ok(proposal)).is_err() {
        return Ok(RemoteRecallAdvance::empty());
    }

    let next_revision = match committed.await {
        Ok(Some(next_revision)) => next_revision,
        Ok(None) => return Ok(RemoteRecallAdvance::empty()),
        Err(_) => {
            // The initiating connection may disappear after committing but
            // before acknowledging. Reconcile only when the CAS row advanced;
            // otherwise the private proposal was never durable.
            let loaded = crate::runtime::storage_in_place(|| {
                db::load_player_record(storage_url, account, &player.name)
            })
            .ok()
            .flatten();
            let Some(loaded) = loaded.filter(|loaded| loaded.revision > *revision) else {
                return Ok(RemoteRecallAdvance::empty());
            };
            target = loaded.player;
            loaded.revision
        }
    };
    *player = target;
    *revision = next_revision;

    let (view, npcs, items, pk_mode, destination_rx) = {
        let world = world.lock().await;
        let map = world
            .maps
            .get(&player.map)
            .ok_or_else(|| anyhow::anyhow!("committed recall destination map is unavailable"))?;
        (
            world.client_view(&player.map, player.x, player.y),
            world.visible_entities_at(&player.map, player.x, player.y, &player.name),
            world.visible_floor_items_at(&player.map, player.x, player.y),
            map.pk_mode,
            Some(map.subscribe()),
        )
    };
    let action = player_action_result(
        player,
        ActionKind::Teleport,
        ActionResultKind::Accepted,
        &crate::world::player_entity_id(&actor_name),
        &format!("task-recall/{interaction_id}"),
        player.x,
        player.y,
        "",
        0,
        &player.map,
        "",
    );
    // Owned before the statement: a guard temporary would live through it.
    let portals = world
        .lock()
        .await
        .data
        .source_portals
        .portal_markers(&player.map);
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
    let motion_plans = npc_motion::plans_for_projection(world, &player.map, &enter_map).await;
    let mut messages = vec![action.clone(), enter_map];
    messages.extend(motion_plans);
    Ok(RemoteRecallAdvance {
        messages,
        session_publication: Some(SessionTeleportPublication {
            map_rx: destination_rx,
            visibility: SessionVisibility::new_with_items(
                &player.name,
                &player.map,
                view,
                &npcs,
                &items,
            ),
        }),
        world_publication: Some(TeleportPublication {
            old_map: before.map.clone(),
            old_player: before,
            player: player.clone(),
            action,
        }),
    })
}

/// Prepare the exact selected-server teammate task-state writes inside the
/// target character's owning session. The target remains private until the
/// initiating session atomically saves both character rows.
async fn advance_remote_teammate_mutation_event(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    request: crate::world::RemoteTeammateMutationRequest,
) -> Result<Vec<S2cMsg>> {
    let crate::world::RemoteTeammateMutationRequest {
        actor_name,
        actor_map,
        party_id,
        mutations,
        response,
    } = request;
    if actor_name == player.name || mutations.is_empty() {
        let _ = response.send(Err(String::new()));
        return Ok(Vec::new());
    }
    let party_experience_only = mutations.iter().all(|mutation| {
        matches!(
            mutation,
            crate::task_ir::TaskTeammateMutation::AddPartyExperience { .. }
        )
    });
    let global_partner_release = mutations
        .iter()
        .all(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::FreePartner));
    let global_marriage_release = mutations
        .iter()
        .all(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::FreeMarry));
    let global_relationship_release = global_partner_release || global_marriage_release;
    if !global_relationship_release
        && mutations.iter().any(|mutation| {
            matches!(
                mutation,
                crate::task_ir::TaskTeammateMutation::FreePartner
                    | crate::task_ir::TaskTeammateMutation::FreeMarry
            )
        })
    {
        let _ = response.send(Err(
            "global relationship release cannot share a teammate mutation batch".into(),
        ));
        return Ok(Vec::new());
    }

    let (eligible, actor_snapshot, mut dialogue_after) = {
        let world = world.lock().await;
        let actor_snapshot = world.online.get(&actor_name).cloned();
        let actor_party = world.parties.find_by_member(&actor_name);
        let target_party = world.parties.find_by_member(&player.name);
        let eligible = if global_partner_release {
            actor_snapshot
                .as_ref()
                .is_some_and(|actor| !actor.married && actor.partner == player.name)
        } else if global_marriage_release {
            actor_snapshot
                .as_ref()
                .is_some_and(|actor| actor.married && actor.partner == player.name)
        } else if party_experience_only {
            actor_snapshot
                .as_ref()
                .is_some_and(|actor| actor.map == actor_map)
                && !player.dead
                && player.map == actor_map
                && actor_party.is_some_and(|party| {
                    party.id == party_id
                        && party.members.iter().any(|member| member.name == actor_name)
                        && party
                            .members
                            .iter()
                            .any(|member| member.name == player.name)
                })
                && target_party.is_some_and(|party| party.id == party_id)
        } else {
            actor_snapshot.is_some()
                && player.map == actor_map
                && actor_party.is_some_and(|party| {
                    party.id == party_id
                        && party.members.len() == 2
                        && party.members.iter().any(|member| member.name == actor_name)
                        && party
                            .members
                            .iter()
                            .any(|member| member.name == player.name)
                })
                && target_party.is_some_and(|party| party.id == party_id)
        };
        (
            eligible,
            actor_snapshot,
            world.task_dialogues.get(&player.name).cloned(),
        )
    };
    if !eligible {
        let _ = response.send(Err(String::new()));
        return Ok(Vec::new());
    }

    let mut target = player.clone();
    let mut added_tasks = Vec::new();
    let mut accepted_any = false;
    let mut publish_task_snapshot = false;
    let mut publish_direct_state = false;
    let mut publish_player_state = false;
    let mut publish_gold = false;
    let mut publish_fame = false;
    let mut publish_inventory = false;
    let mut publish_attributes = false;
    let mut leveled_up = false;
    for mutation in &mutations {
        let result = match mutation {
            crate::task_ir::TaskTeammateMutation::SetVariable { name, value } => {
                accepted_any = true;
                publish_task_snapshot = true;
                if let Some(dialogue) = dialogue_after.as_mut() {
                    dialogue.apply_remote_client_task_variable(name, *value);
                }
                crate::task_state::set_source_var(&mut target, name, *value)
            }
            crate::task_ir::TaskTeammateMutation::AddLog { name } => {
                accepted_any = true;
                publish_task_snapshot = true;
                if crate::task_state::source_log(&target, name) == 0 {
                    match crate::task_state::activate_from_source(&mut target, name, name, 0, false)
                    {
                        Ok(()) => added_tasks.push(name.clone()),
                        Err(error) => {
                            let _ = response.send(Err(error.to_string()));
                            return Ok(Vec::new());
                        }
                    }
                }
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::SetLog { name, value } => {
                accepted_any = true;
                publish_task_snapshot = true;
                crate::task_state::set_source_log(&mut target, name, *value)
            }
            crate::task_ir::TaskTeammateMutation::DeleteLog { name } => {
                accepted_any = true;
                publish_task_snapshot = true;
                crate::task_state::delete_source_log(&mut target, name)
            }
            crate::task_ir::TaskTeammateMutation::SetPartnerBody { appearance } => {
                // Both partner hosts gate only on target->actor naming. The
                // actor's own partner string is deliberately irrelevant.
                if target.partner == actor_name {
                    target.cloth_appearance = *appearance;
                    // The source SetBody path clears m_Weapon and the complete
                    // mount identity before publishing the replacement body.
                    target.weapon_appearance = 0;
                    target.mount_id = 0;
                    target.mount_active = false;
                    target.speed = crate::mounts::SOURCE_BASE_SPEED;
                    accepted_any = true;
                    publish_direct_state = true;
                    publish_player_state = true;
                }
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::AddPartnerFavor { value } => {
                if target.partner == actor_name {
                    let value = crate::source_flags::favor(&target, *value);
                    if value > 0 {
                        target.favor = target.favor.saturating_add(value);
                        accepted_any = true;
                        publish_direct_state = true;
                    }
                }
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::MakePartner => {
                if !actor_snapshot
                    .as_ref()
                    .is_some_and(|actor| actor.partner.is_empty() && actor.gender != target.gender)
                {
                    // A required pair change rejects the complete target
                    // batch. Another accepted teammate mutation must never
                    // disguise this race and allow one-sided actor state.
                    let _ = response.send(Err(String::new()));
                    return Ok(Vec::new());
                }
                // The selected server checks only the actor's existing
                // partner string. It intentionally overwrites any target
                // relationship and ignores both marriage flags.
                target.partner.clone_from(&actor_name);
                target.favor = 0;
                accepted_any = true;
                publish_direct_state = true;
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::FreePartner => {
                if target.partner == actor_name {
                    target.partner.clear();
                    target.favor = 0;
                    accepted_any = true;
                    publish_direct_state = true;
                }
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::MakeMarry => {
                if !actor_snapshot.as_ref().is_some_and(|actor| {
                    !actor.married
                        && actor.partner == target.name
                        && actor.gender != target.gender
                        && target.partner == actor_name
                }) {
                    let _ = response.send(Err(String::new()));
                    return Ok(Vec::new());
                }
                // The Windows host deliberately does not inspect the
                // target's existing marriage flag.
                target.married = true;
                accepted_any = true;
                publish_direct_state = true;
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::FreeMarry => {
                if target.partner == actor_name {
                    target.favor = 0;
                    target.married = false;
                    target.partner.clear();
                    accepted_any = true;
                    publish_direct_state = true;
                }
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::BecomeMaster => {
                if !actor_snapshot.as_ref().is_some_and(|actor| {
                    actor.level >= 30
                        && actor.master.is_empty()
                        && actor.prentice.is_empty()
                        && target.level < 30
                        && target.master.is_empty()
                        && target.prentice.is_empty()
                }) {
                    let _ = response.send(Err(String::new()));
                    return Ok(Vec::new());
                }
                target.master.clone_from(&actor_name);
                accepted_any = true;
                publish_direct_state = true;
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::ReleaseMaster => {
                if !actor_snapshot
                    .as_ref()
                    .is_some_and(|actor| actor.prentice == target.name)
                    || target.level < 30
                    || target.master != actor_name
                {
                    let _ = response.send(Err(String::new()));
                    return Ok(Vec::new());
                }
                target.master.clear();
                accepted_any = true;
                publish_direct_state = true;
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::AddExperience { value }
            | crate::task_ir::TaskTeammateMutation::AddPartyExperience { value } => {
                let gained = i64::from(*value);
                if target.exp.checked_add(gained).is_none() {
                    Err(anyhow::anyhow!("teammate experience would overflow"))
                } else {
                    let (leveled, _) = xlqy3_shared::formulas::add_exp(&mut target, gained);
                    accepted_any = true;
                    // AddSpcExp publishes the target's EXP even when no level
                    // changes. The web protocol carries EXP in StateUpdate.
                    publish_direct_state = true;
                    publish_attributes |= leveled;
                    publish_player_state |= leveled;
                    leveled_up |= leveled;
                    Ok(false)
                }
            }
            crate::task_ir::TaskTeammateMutation::GiveGold { value } => {
                crate::gold::add_gold(&mut target.gold, i128::from(*value));
                accepted_any = true;
                // AddSpcGold always sends its currency packet, including when
                // the source clamp leaves the stored value unchanged.
                publish_gold = true;
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::AddFame { value } => {
                target.fame = target.fame.saturating_add(*value).max(0);
                accepted_any = true;
                // AddSpcFame also publishes for a zero or clamped delta.
                publish_fame = true;
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::ConsumeCarryItem { expected, quantity } => {
                let today = crate::inventory::source_local_day();
                target.inventory.normalize_source_item_order();
                let selected = target
                    .inventory
                    .source_ordered_bag_indices()
                    .into_iter()
                    .find(|index| {
                        target.inventory.bag[*index].as_ref().is_some_and(|item| {
                            item.name == expected.name
                                && item.quantity >= *quantity
                                && !crate::inventory::is_expired(item, today)
                        })
                    });
                let Some(index) = selected else {
                    let _ = response.send(Err(String::new()));
                    return Ok(Vec::new());
                };
                let selected = target.inventory.bag[index]
                    .as_ref()
                    .expect("located teammate carry item");
                if selected.source_instance_id != expected.source_instance_id
                    || selected.quantity != expected.quantity
                    || selected.expires_at_day != expected.expires_at_day
                    || crate::world::SourceItemAuditSnapshot::from_item(selected) != expected.audit
                {
                    let _ = response.send(Err(String::new()));
                    return Ok(Vec::new());
                }
                let selected = target.inventory.bag[index]
                    .as_mut()
                    .expect("validated teammate carry item");
                selected.quantity -= *quantity;
                if selected.quantity == 0 {
                    let source_instance_id = selected.source_instance_id;
                    target.inventory.bag[index] = None;
                    target
                        .inventory
                        .note_source_item_removed(source_instance_id);
                }
                accepted_any = true;
                publish_inventory = true;
                Ok(false)
            }
            crate::task_ir::TaskTeammateMutation::GrantSourceItem { item }
            | crate::task_ir::TaskTeammateMutation::GrantTaskItem { item } => {
                let world = world.lock().await;
                if let Err(error) = crate::inventory::receive_source_item_to_bag(
                    &mut target.inventory,
                    &world.data.items,
                    item.clone(),
                ) {
                    let _ = response.send(Err(error.to_string()));
                    return Ok(Vec::new());
                }
                accepted_any = true;
                publish_inventory = true;
                Ok(false)
            }
        };
        if let Err(error) = result {
            let _ = response.send(Err(error.to_string()));
            return Ok(Vec::new());
        }
    }
    // A relationship race after the actor's immutable VM snapshot is the
    // source silent no-op. Do not advance the target row revision merely
    // because a now-ineligible intent crossed the owner channel.
    if !accepted_any {
        let _ = response.send(Err(String::new()));
        return Ok(Vec::new());
    }
    if publish_attributes {
        let world = world.lock().await;
        crate::equipment::recalculate_player(
            &mut target,
            &world.data.items,
            crate::inventory::source_local_day(),
        );
        crate::effects::clamp_player_resources(&mut target, &world.data.skills);
        world.data.mounts.synchronize_player(&mut target);
    }

    let (commit, committed) = tokio::sync::oneshot::channel();
    let proposal = crate::world::RemoteTeammateMutationProposal {
        target: target.clone(),
        target_account: account.to_string(),
        target_revision: *revision,
        publish_inventory,
        publish_player_state,
        commit,
    };
    if response.send(Ok(proposal)).is_err() {
        return Ok(Vec::new());
    }

    let next_revision = match committed.await {
        Ok(Some(next_revision)) => next_revision,
        Ok(None) => return Ok(Vec::new()),
        Err(_) => {
            // Reconcile the same post-commit acknowledgement race as remote
            // recall: an advanced CAS row proves the initiating transaction
            // committed even if its acknowledgement channel disappeared.
            let loaded = crate::runtime::storage_in_place(|| {
                db::load_player_record(storage_url, account, &player.name)
            })
            .ok()
            .flatten();
            let Some(loaded) = loaded.filter(|loaded| loaded.revision > *revision) else {
                return Ok(Vec::new());
            };
            target = loaded.player;
            loaded.revision
        }
    };
    *player = target;
    *revision = next_revision;
    world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
            world.task_dialogues.remove(&player.name);
            if let Some(dialogue) = dialogue_after {
                world.task_dialogues.insert(player.name.clone(), dialogue);
            }
        })
    })
    .await;

    let mut messages = added_tasks
        .into_iter()
        .map(|name| S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: xlqy3_shared::tr!(fmt "你接到了『{name}』任务"),
        })
        .collect::<Vec<_>>();
    if publish_task_snapshot {
        // The Windows hosts send NM_TASK_VAR/NM_TASK_LOG/增加任务/删除任务
        // immediately. The web protocol publishes one final authoritative
        // task snapshot after the atomic commit so intermediate states never
        // leak.
        messages.push(task_snapshot(player, world).await);
    }
    if publish_inventory {
        messages.push(inventory_update(player));
    }
    if publish_gold {
        messages.push(S2cMsg::GoldUpdate {
            gold: player.gold,
            store_gold: player.store_gold,
        });
    }
    if publish_fame {
        messages.push(S2cMsg::PkUpdate {
            pk: player.pk,
            honor: player.honor,
            fame: player.fame,
        });
    }
    if leveled_up {
        messages.push(S2cMsg::LevelUp {
            level: player.level,
            base_pts: player.base_pts,
        });
        messages
            .push(crate::session::level_effect::publish_player_level_effect(player, world).await);
    }
    if publish_attributes {
        messages.push(attr_update(player, world).await);
    }
    if publish_direct_state {
        // This is the existing web equivalent of NM_SPC_CHANGE/NM_SPC_FAVOR
        // for the owning browser. Observer appearance is ordered separately
        // by the initiating committed transaction.
        messages.push(state_update(player, world).await);
    }
    Ok(messages)
}

/// Prepare one `AddExpToAll` recipient inside its authenticated mutable owner.
///
/// The owner keeps the proposal private until the world-timer coordinator has
/// atomically saved every changed process-player row. This same function runs
/// in connected transports and in the process-local offline-trust actor.
async fn advance_global_experience_event(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    request: crate::world::GlobalExperienceRequest,
) -> Result<Vec<S2cMsg>> {
    let crate::world::GlobalExperienceRequest { value, response } = request;
    if account.trim().is_empty() {
        let _ = response.send(Err("global experience owner has no account".into()));
        return Ok(Vec::new());
    }
    let still_owned = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            world.process_player_account(&player.name) == Some(account)
                && world.online.contains_key(&player.name)
        })
    })
    .await;
    if !still_owned {
        let _ = response.send(Err(
            "global experience target is no longer process-owned".into()
        ));
        return Ok(Vec::new());
    }

    // The selected `AddSpcExp` adds no EXP for positive experience at the
    // class-specific cap; 满级经验转元神 (2026-11-19) still converts it, so
    // the capped character takes part (`formulas::add_exp`).
    let mut target = player.clone();
    let gained = i64::from(value);
    if target.exp.checked_add(gained).is_none() {
        let _ = response.send(Err("global experience would overflow".into()));
        return Ok(Vec::new());
    }
    let (leveled_up, _) = xlqy3_shared::formulas::add_exp(&mut target, gained);
    if leveled_up {
        let world = world.lock().await;
        crate::equipment::recalculate_player(
            &mut target,
            &world.data.items,
            crate::inventory::source_local_day(),
        );
        world.data.mounts.synchronize_player(&mut target);
        crate::effects::refill_player_resources_to_effective_max(&mut target, &world.data.skills);
        crate::effects::clamp_player_resources(&mut target, &world.data.skills);
    }
    let save_required = serde_json::to_vec(&target)? != serde_json::to_vec(&*player)?;

    let (commit, committed) = tokio::sync::oneshot::channel();
    let proposal = crate::world::GlobalExperienceProposal {
        target: target.clone(),
        target_account: account.to_string(),
        target_revision: *revision,
        save_required,
        leveled_up,
        commit,
    };
    if response.send(Ok(Some(proposal))).is_err() {
        return Ok(Vec::new());
    }

    let next_revision = match committed.await {
        Ok(Some(next_revision)) => next_revision,
        Ok(None) => return Ok(Vec::new()),
        Err(_) if save_required => {
            // A dropped acknowledgement after the atomic save must converge
            // to that committed row rather than retain a stale owner copy.
            let loaded = crate::runtime::storage_in_place(|| {
                db::load_player_record(storage_url, account, &player.name)
            })
            .ok()
            .flatten();
            let Some(loaded) = loaded.filter(|loaded| loaded.revision > *revision) else {
                return Ok(Vec::new());
            };
            target = loaded.player;
            loaded.revision
        }
        Err(_) => return Ok(Vec::new()),
    };
    if save_required {
        anyhow::ensure!(
            next_revision > *revision,
            "committed global experience did not advance the target revision"
        );
    } else {
        anyhow::ensure!(
            next_revision == *revision,
            "zero-change global experience unexpectedly advanced the target revision"
        );
    }
    *player = target;
    *revision = next_revision;

    world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
            // The team refresh and the level-up notice follow from the shared
            // `publish_player_level_effect` below.
            if leveled_up {
                if let Some(map) = world.maps.get(&player.map) {
                    map.broadcast(S2cMsg::NpcChanged {
                        npc: crate::world::player_view(player, &world.data),
                    });
                }
            }
        })
    })
    .await;

    // StateUpdate is the web equivalent of the source EXP packet and is sent
    // for every accepted value, including zero. A positive capped value
    // returned above and therefore produces no private output.
    let mut messages = vec![state_update(player, world).await];
    if leveled_up {
        messages.push(S2cMsg::LevelUp {
            level: player.level,
            base_pts: player.base_pts,
        });
        messages
            .push(crate::session::level_effect::publish_player_level_effect(player, world).await);
        messages.push(attr_update(player, world).await);
    }
    Ok(messages)
}

/// Prepare one `GiveItemToAll` or `BuyItemForMap` recipient inside its
/// authenticated mutable owner. Each grant constructs a fresh source item
/// instance, including its independent Wu Xing roll. Connected owners replay
/// the selected client's merge/place/cursor receipt; linkless managed owners
/// retain the new source pickup node without fabricating a client receipt.
async fn advance_global_item_event(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    request: crate::world::GlobalItemRequest,
) -> Result<Vec<S2cMsg>> {
    let crate::world::GlobalItemRequest {
        owner_scope,
        expected_connected,
        operations,
        response,
    } = request;
    if account.trim().is_empty() {
        let _ = response.send(Err("global item owner has no account".into()));
        return Ok(Vec::new());
    }
    if operations.is_empty() {
        let _ = response.send(Err("global item request has no operations".into()));
        return Ok(Vec::new());
    }

    let mut target = player.clone();
    let mut audits = Vec::new();
    let mut post_commit_messages = Vec::new();
    let mut save_required = false;
    {
        let mut world = world.lock().await;
        let current_connected = match &owner_scope {
            crate::task_ir::TaskGlobalItemOwnerScope::AcceptedConnections => world
                .source_connected_player_owners()?
                .iter()
                .find(|owner| owner.name == player.name && owner.account == account)
                .map(|_| true),
            crate::task_ir::TaskGlobalItemOwnerScope::MapPlayers { map_id } => world
                .source_map_player_owners(map_id)?
                .iter()
                .find(|owner| owner.name == player.name && owner.account == account)
                .map(|owner| owner.connected),
        };
        let Some(current_connected) = current_connected else {
            let _ = response.send(Err("global item target left its source population".into()));
            return Ok(Vec::new());
        };
        if current_connected != expected_connected {
            let _ = response.send(Err(
                "global item target connection state changed during transaction".into(),
            ));
            return Ok(Vec::new());
        }
        for operation in operations {
            match (operation.grant, operation.full_message) {
                (Some(grant), None) => {
                    save_required = true;
                    let mut item = match world
                        .data
                        .items
                        .new_source_slot(&grant.name, grant.quantity)
                    {
                        Ok(item) => item,
                        Err(error) => {
                            let _ = response.send(Err(format!(
                                "global item '{}' could not be created: {error}",
                                grant.name
                            )));
                            return Ok(Vec::new());
                        }
                    };
                    item.bound = grant.bound;
                    item.cash_shop = grant.cash_shop;
                    item.expires_at_day = if item.kind == 8 {
                        0
                    } else {
                        grant.expires_at_day
                    };
                    audits.push(crate::task_ir::source_item_audit_from_slot(
                        xlqy3_shared::tr!("任务奖励"),
                        &player.name,
                        &item,
                    ));
                    let receipt = if expected_connected {
                        crate::inventory::receive_source_item(
                            &mut target.inventory,
                            &world.data.items,
                            item,
                        )
                        .map(|_| ())
                    } else {
                        crate::inventory::queue_source_pick_item(
                            &mut target.inventory,
                            &world.data.items,
                            item,
                        )
                    };
                    if let Err(error) = receipt {
                        let _ = response.send(Err(format!(
                            "global item receipt rejected for '{}': {error}",
                            player.name
                        )));
                        return Ok(Vec::new());
                    }
                }
                (None, Some(message)) => {
                    audits.push(None);
                    if expected_connected {
                        post_commit_messages.push(message);
                    }
                }
                _ => {
                    let _ = response.send(Err(
                        "global item operation must grant or report a full carry list".into(),
                    ));
                    return Ok(Vec::new());
                }
            }
        }
    }

    let (commit, committed) = tokio::sync::oneshot::channel();
    let proposal = crate::world::GlobalItemProposal {
        target: target.clone(),
        target_account: account.to_string(),
        target_revision: *revision,
        save_required,
        audits,
        commit,
    };
    if response.send(Ok(proposal)).is_err() {
        return Ok(Vec::new());
    }

    let next_revision = match committed.await {
        Ok(Some(next_revision)) => next_revision,
        Ok(None) => return Ok(Vec::new()),
        Err(_) => {
            if !save_required {
                return Ok(Vec::new());
            }
            // A coordinator can disappear after its revision-checked save.
            // Reload the newer row so this owner cannot continue from a stale
            // pre-grant copy.
            let loaded = crate::runtime::storage_in_place(|| {
                db::load_player_record(storage_url, account, &player.name)
            })
            .ok()
            .flatten();
            let Some(loaded) = loaded.filter(|loaded| loaded.revision > *revision) else {
                return Ok(Vec::new());
            };
            target = loaded.player;
            loaded.revision
        }
    };
    if save_required {
        anyhow::ensure!(
            next_revision > *revision,
            "committed global item did not advance the target revision"
        );
        *player = target;
        *revision = next_revision;
        world_job::run(world, player, |world, job_player| {
            world_job::with_player(world, job_player, |world, player| {
                if world.online.contains_key(&player.name) {
                    world.online.insert(player.name.clone(), player.clone());
                }
            })
        })
        .await;
    } else {
        anyhow::ensure!(
            next_revision == *revision,
            "unchanged global item proposal changed the target revision"
        );
    }
    let mut messages = save_required
        .then(|| inventory_update(player))
        .into_iter()
        .collect::<Vec<_>>();
    messages.extend(post_commit_messages.into_iter().map(|text| S2cMsg::Chat {
        channel: xlqy3_shared::chat_channel::SYSTEM,
        from: String::new(),
        to: String::new(),
        text,
    }));
    Ok(messages)
}

struct PreparedGlobalExperience {
    proposal: crate::world::GlobalExperienceProposal,
}

fn reject_global_experience_proposals(prepared: Vec<PreparedGlobalExperience>) {
    for prepared in prepared {
        let _ = prepared.proposal.commit.send(None);
    }
}

/// Execute one source `AddExpToAll` pass through every process-player owner.
///
/// Recipients are snapshotted in `m_PlayerList` order, including offline-trust
/// actors. All changed rows cross one revision-checked save before any owner
/// adopts or publishes the proposal.
pub(crate) async fn commit_global_experience_to_all(
    world: &SharedWorld,
    storage_url: &str,
    value: i32,
) -> Result<usize> {
    anyhow::ensure!(
        !storage_url.trim().is_empty(),
        "global experience requires the process database"
    );
    let recipients = world.lock().await.source_process_player_owners()?;
    if recipients.is_empty() {
        return Ok(0);
    }

    let mut pending = Vec::with_capacity(recipients.len());
    for recipient in recipients {
        let (response, receive) = tokio::sync::oneshot::channel();
        let request = crate::world::GlobalExperienceRequest { value, response };
        if recipient
            .sender
            .send(crate::world::RemoteRecallSessionEvent::PrepareGlobalExperience(request))
            .is_err()
        {
            anyhow::bail!(
                "global experience owner channel closed for '{}'",
                recipient.name
            );
        }
        pending.push((recipient.name, recipient.account, receive));
    }

    let mut prepared = Vec::with_capacity(pending.len());
    for (expected_name, expected_account, receive) in pending {
        let response = match tokio::time::timeout(Duration::from_secs(5), receive).await {
            Ok(Ok(response)) => response,
            Ok(Err(_)) => {
                reject_global_experience_proposals(prepared);
                anyhow::bail!("global experience owner response closed for '{expected_name}'");
            }
            Err(_) => {
                reject_global_experience_proposals(prepared);
                anyhow::bail!("global experience owner timed out for '{expected_name}'");
            }
        };
        let Some(proposal) = (match response {
            Ok(proposal) => proposal,
            Err(message) => {
                reject_global_experience_proposals(prepared);
                anyhow::bail!(
                    "global experience owner '{expected_name}' rejected the pass: {message}"
                );
            }
        }) else {
            // Exact positive-at-cap no-op.
            continue;
        };
        let valid = proposal.target.name == expected_name
            && proposal.target_account == expected_account
            && proposal.target_revision >= 0
            && (!proposal.leveled_up
                || proposal.target.level
                    > world
                        .lock()
                        .await
                        .online
                        .get(&expected_name)
                        .map_or(0, |player| player.level));
        if !valid {
            let _ = proposal.commit.send(None);
            reject_global_experience_proposals(prepared);
            anyhow::bail!(
                "global experience owner returned an invalid proposal for '{expected_name}'"
            );
        }
        prepared.push(PreparedGlobalExperience { proposal });
    }
    if prepared.is_empty() {
        return Ok(0);
    }

    let save_result = crate::runtime::storage_in_place(|| -> Result<Vec<i64>> {
        let rows = prepared
            .iter()
            .filter(|prepared| prepared.proposal.save_required)
            .map(|prepared| {
                (
                    prepared.proposal.target_account.as_str(),
                    prepared.proposal.target_revision,
                    &prepared.proposal.target,
                )
            })
            .collect::<Vec<_>>();
        if rows.is_empty() {
            Ok(Vec::new())
        } else {
            db::save_players_if_revisions(storage_url, &rows)
        }
    });
    let revisions = match save_result {
        Ok(revisions) => revisions,
        Err(error) => {
            reject_global_experience_proposals(prepared);
            return Err(error);
        }
    };
    anyhow::ensure!(
        revisions.len()
            == prepared
                .iter()
                .filter(|prepared| prepared.proposal.save_required)
                .count(),
        "atomic global experience save returned an incomplete revision set"
    );

    let committed = prepared.len();
    let mut revisions = revisions.into_iter();
    for prepared in prepared {
        let next_revision = if prepared.proposal.save_required {
            revisions
                .next()
                .expect("validated global experience revision count")
        } else {
            prepared.proposal.target_revision
        };
        let _ = prepared.proposal.commit.send(Some(next_revision));
    }
    Ok(committed)
}

/// Prepare the selected-client `组队变量`/`TaskVar` delivery inside the live
/// teammate's owning session. Unlike the server mutation family, this updates
/// only the connection-local client script variable table and any active or
/// suspended client VM. The actor decides commit only after its own command
/// save succeeds.
async fn advance_remote_client_team_variable_event(
    account: &str,
    player: &PlayerState,
    world: &SharedWorld,
    request: crate::world::RemoteClientTeamVariableRequest,
) -> Result<Vec<S2cMsg>> {
    let crate::world::RemoteClientTeamVariableRequest {
        actor_name,
        actor_map,
        party_id,
        variables,
        response,
    } = request;
    if actor_name == player.name || variables.is_empty() {
        let _ = response.send(Err(String::new()));
        return Ok(Vec::new());
    }

    let (eligible, mut client_variables_after, mut dialogue_after) = {
        let world = world.lock().await;
        let actor_party = world.parties.find_by_member(&actor_name);
        let target_party = world.parties.find_by_member(&player.name);
        let eligible = world.online.contains_key(&actor_name)
            && player.map == actor_map
            && actor_party.is_some_and(|party| {
                party.id == party_id
                    && party.members.len() == 2
                    && party.members.iter().any(|member| member.name == actor_name)
                    && party
                        .members
                        .iter()
                        .any(|member| member.name == player.name)
            })
            && target_party.is_some_and(|party| party.id == party_id);
        (
            eligible,
            world.client_script_variables.get(&player.name).cloned(),
            world.task_dialogues.get(&player.name).cloned(),
        )
    };
    let Some(client_variables_after) = client_variables_after.as_mut() else {
        let _ = response.send(Err(String::new()));
        return Ok(Vec::new());
    };
    if !eligible {
        let _ = response.send(Err(String::new()));
        return Ok(Vec::new());
    }
    for (name, value) in &variables {
        client_variables_after.insert(name.clone(), i64::from(*value));
        if let Some(dialogue) = dialogue_after.as_mut() {
            dialogue.apply_remote_client_task_variable(name, *value);
        }
    }

    let (commit, committed) = tokio::sync::oneshot::channel();
    let proposal = crate::world::RemoteClientTeamVariableProposal {
        target_name: player.name.clone(),
        target_account: account.to_string(),
        commit,
    };
    if response.send(Ok(proposal)).is_err() || !matches!(committed.await, Ok(true)) {
        return Ok(Vec::new());
    }

    let mut world = world.lock().await;
    let still_owned = world
        .character_sessions
        .get(&player.name)
        .is_some_and(|session| session.account == account)
        && world.online.contains_key(&player.name);
    if !still_owned {
        return Ok(Vec::new());
    }
    world
        .client_script_variables
        .insert(player.name.clone(), client_variables_after.clone());
    world.task_dialogues.remove(&player.name);
    if let Some(dialogue) = dialogue_after {
        world.task_dialogues.insert(player.name.clone(), dialogue);
    }
    Ok(Vec::new())
}

/// Prepare one side of the original ordinary-friend relationship inside the
/// remote character's owning session.  The mutation remains private until the
/// initiating owner atomically commits both durable player rows.
fn set_ordinary_friend(player: &mut PlayerState, name: &str, present: bool) {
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

#[cfg(test)]
#[test]
fn ordinary_friend_membership_and_favor_source_change_atomically() {
    let mut player = PlayerState::default();
    set_ordinary_friend(&mut player, "灵儿", true);
    assert_eq!(player.friends, vec!["灵儿"]);
    assert_eq!(player.task_state.source_values["好友列表"]["灵儿"], 0);

    player
        .task_state
        .source_values
        .get_mut("好友列表")
        .unwrap()
        .insert("灵儿".into(), 137);
    set_ordinary_friend(&mut player, "灵儿", true);
    assert_eq!(player.friends, vec!["灵儿"], "re-add is idempotent");
    assert_eq!(player.task_state.source_values["好友列表"]["灵儿"], 137);

    set_ordinary_friend(&mut player, "灵儿", false);
    assert!(player.friends.is_empty());
    assert!(!player.task_state.source_values.contains_key("好友列表"));
}

async fn advance_friend_mutation_event(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    request: crate::world::FriendMutationRequest,
) -> Result<Vec<S2cMsg>> {
    let crate::world::FriendMutationRequest {
        actor_name,
        present,
        response,
    } = request;
    if actor_name.is_empty() || actor_name == player.name {
        let _ = response.send(Err("invalid friend mutation actor".into()));
        return Ok(Vec::new());
    }
    let eligible = {
        let world = world.lock().await;
        world.mailboxes.messages.is_open(&actor_name) && world.online.contains_key(&actor_name)
    };
    if !eligible {
        let _ = response.send(Err("friend mutation actor is no longer online".into()));
        return Ok(Vec::new());
    }

    let mut target = player.clone();
    if present {
        if !target.friends.iter().any(|name| name == &actor_name) {
            if target.friends.len() >= 100 {
                let _ = response.send(Err("friend list is full".into()));
                return Ok(Vec::new());
            }
        }
        set_ordinary_friend(&mut target, &actor_name, true);
    } else {
        set_ordinary_friend(&mut target, &actor_name, false);
    }

    let (commit, committed) = tokio::sync::oneshot::channel();
    let proposal = crate::world::FriendMutationProposal {
        target: target.clone(),
        target_account: account.to_string(),
        target_revision: *revision,
        commit,
    };
    if response.send(Ok(proposal)).is_err() {
        return Ok(Vec::new());
    }
    let next_revision = match committed.await {
        Ok(Some(next_revision)) => next_revision,
        Ok(None) | Err(_) => return Ok(Vec::new()),
    };
    *player = target;
    *revision = next_revision;
    let message = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            world.online.insert(player.name.clone(), player.clone());
            friend_list_message(&world, player)
        })
    })
    .await;
    Ok(vec![message])
}

/// Deliver a committed recall to the target, then switch its private map
/// subscription and publish observer membership even if the socket write
/// itself fails. This mirrors the ordinary authenticated teleport boundary.
pub(crate) async fn deliver_remote_recall_event(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
    event: crate::world::RemoteRecallSessionEvent,
) -> Result<()> {
    match event {
        crate::world::RemoteRecallSessionEvent::Operations(event) => {
            Box::pin(operations::deliver_event(
                account, revision, player, world, writer, event,
            ))
            .await
        }
        crate::world::RemoteRecallSessionEvent::PvpKill(credit) => {
            Box::pin(pvp::deliver_kill_credit(
                account, revision, player, world, writer, map_rx, visibility, credit,
            ))
            .await
        }
        crate::world::RemoteRecallSessionEvent::Dungeon(event) => {
            Box::pin(instance::deliver_dungeon_event(
                account, revision, player, world, writer, map_rx, visibility, event,
            ))
            .await
        }
        crate::world::RemoteRecallSessionEvent::Prepare(request) => {
            let advance = advance_remote_recall_event(
                account,
                revision,
                player,
                world,
                storage_url,
                crate::world::RemoteRecallSessionEvent::Prepare(request),
            )
            .await?;
            let write_result = write_s2c_messages(writer, &advance.messages);
            if let Some(publication) = advance.session_publication {
                publication.publish(map_rx, visibility);
            }
            if let Some(publication) = advance.world_publication {
                publication.publish(world).await;
            }
            write_result
        }
        crate::world::RemoteRecallSessionEvent::PrepareTeammateMutation(request) => {
            let messages = advance_remote_teammate_mutation_event(
                account,
                revision,
                player,
                world,
                storage_url,
                request,
            )
            .await?;
            write_s2c_messages(writer, &messages)
        }
        crate::world::RemoteRecallSessionEvent::PrepareClientTeamVariable(request) => {
            let messages =
                advance_remote_client_team_variable_event(account, player, world, request).await?;
            write_s2c_messages(writer, &messages)
        }
        crate::world::RemoteRecallSessionEvent::PrepareGlobalExperience(request) => {
            // Keep the large cloned-player prepare state out of the shared
            // session-event future. Inlining it here inflates every unrelated
            // authenticated command future enough to exhaust the test/runtime
            // thread stack before this rare minute event is even selected.
            let messages = Box::pin(advance_global_experience_event(
                account,
                revision,
                player,
                world,
                storage_url,
                request,
            ))
            .await?;
            write_s2c_messages(writer, &messages)
        }
        crate::world::RemoteRecallSessionEvent::PrepareGlobalItem(request) => {
            // Like global EXP, the cloned inventory proposal is deliberately
            // boxed so this rare host does not inflate every session-event
            // future on the runtime stack.
            let messages = Box::pin(advance_global_item_event(
                account,
                revision,
                player,
                world,
                storage_url,
                request,
            ))
            .await?;
            write_s2c_messages(writer, &messages)
        }
        crate::world::RemoteRecallSessionEvent::PrepareIdentityRename(request) => {
            // A reciprocal proposal retains one complete cloned player across
            // its owner-commit wait. Box this rare branch so every ordinary
            // authenticated session does not inherit that stack cost.
            let messages = Box::pin(advance_identity_rename_event(
                account,
                revision,
                player,
                world,
                storage_url,
                request,
            ))
            .await?;
            write_s2c_messages(writer, &messages)
        }
        crate::world::RemoteRecallSessionEvent::PrepareFriendMutation(request) => {
            let messages = Box::pin(advance_friend_mutation_event(
                account, revision, player, world, request,
            ))
            .await?;
            write_s2c_messages(writer, &messages)
        }
        crate::world::RemoteRecallSessionEvent::GuildProjection(event) => {
            player.guild_name = event.guild_name;
            player.guild_place = event.guild_place;
            player.guild_title = event.guild_title;
            let mut world = world.lock().await;
            world.online.insert(player.name.clone(), player.clone());
            world.snapshot_player_nonblocking(account, revision, player);
            Ok(())
        }
    }
}

/// Prepare the selected server's online-partner reciprocal rename inside that
/// character's owning session. The initiating actor commits both rows before
/// this owner adopts the proposal or emits the private `结缘` presentation.
async fn advance_identity_rename_event(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    request: crate::world::IdentityRenameRequest,
) -> Result<Vec<S2cMsg>> {
    let crate::world::IdentityRenameRequest {
        actor_old_name,
        actor_new_name,
        response,
    } = request;
    let eligible = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            actor_old_name != player.name
                && actor_old_name != actor_new_name
                && world
                    .online
                    .get(&actor_old_name)
                    .is_some_and(|actor| actor.partner == player.name)
                && world.process_player_account(&player.name) == Some(account)
        })
    })
    .await;
    if !eligible {
        let _ = response.send(Err(String::new()));
        return Ok(Vec::new());
    }

    let mut partner = player.clone();
    partner.partner = actor_new_name.clone();
    let (commit, committed) = tokio::sync::oneshot::channel();
    let proposal = crate::world::IdentityRenameProposal {
        partner: partner.clone(),
        partner_account: account.to_string(),
        partner_revision: *revision,
        commit,
    };
    if response.send(Ok(proposal)).is_err() {
        return Ok(Vec::new());
    }

    let next_revision = match committed.await {
        Ok(Some(next_revision)) => next_revision,
        Ok(None) => return Ok(Vec::new()),
        Err(_) => {
            // The initiating socket can vanish after storage committed but
            // before acknowledging. Adopt only a newer row containing the
            // exact reciprocal name; otherwise the private proposal vanished.
            let loaded = crate::runtime::storage_in_place(|| {
                db::load_player_record(storage_url, account, &player.name)
            })
            .ok()
            .flatten();
            let Some(loaded) = loaded.filter(|loaded| {
                loaded.revision > *revision && loaded.player.partner == actor_new_name
            }) else {
                return Ok(Vec::new());
            };
            partner = loaded.player;
            loaded.revision
        }
    };
    *player = partner;
    *revision = next_revision;
    let mut world = world.lock().await;
    if world.online.contains_key(&player.name) {
        world.online.insert(player.name.clone(), player.clone());
    }
    drop(world);
    Ok(vec![S2cMsg::PlayerRenamed {
        old_name: actor_old_name,
        new_name: actor_new_name,
        self_renamed: false,
    }])
}

fn direct_trade_blocks_client_command(msg: &xlqy3_shared::models::C2sMsg) -> bool {
    !matches!(
        msg,
        xlqy3_shared::models::C2sMsg::TradeCommand { .. }
            | xlqy3_shared::models::C2sMsg::Chat { .. }
            | xlqy3_shared::models::C2sMsg::Run { .. }
            | xlqy3_shared::models::C2sMsg::Move { .. }
            | xlqy3_shared::models::C2sMsg::Jump { .. }
            | xlqy3_shared::models::C2sMsg::Stand { .. }
            | xlqy3_shared::models::C2sMsg::Sit
            | xlqy3_shared::models::C2sMsg::TopTenRequest { .. }
            | xlqy3_shared::models::C2sMsg::FriendAdd { .. }
            | xlqy3_shared::models::C2sMsg::FriendRemove { .. }
            | xlqy3_shared::models::C2sMsg::FriendRelationSet { .. }
            | xlqy3_shared::models::C2sMsg::AssistantStatisticsRefresh { .. }
            | xlqy3_shared::models::C2sMsg::AssistantStatisticsClear { .. }
            | xlqy3_shared::models::C2sMsg::AssistantStatisticsImport { .. }
            | xlqy3_shared::models::C2sMsg::Quit
    )
}

async fn deliver_direct_trade_state(
    world: &SharedWorld,
    writer: &mut Out,
    session: &crate::direct_trade::DirectTradeSession,
    viewer: &str,
    reason: &str,
) -> Result<()> {
    let own = crate::direct_trade::state_message(session, viewer, reason)
        .ok_or_else(|| anyhow::anyhow!("direct-trade viewer is not a participant"))?;
    let (_, partner) = session
        .sides(viewer)
        .ok_or_else(|| anyhow::anyhow!("direct-trade viewer is not a participant"))?;
    let partner_name = partner.name.clone();
    let partner_message = crate::direct_trade::state_message(session, &partner_name, reason)
        .ok_or_else(|| anyhow::anyhow!("direct-trade partner is not a participant"))?;
    let partner_sender = world.lock().await.mailboxes.messages.address(&partner_name);

    send!(writer, own);
    if let Some(sender) = partner_sender {
        let _ = sender.send(partner_message);
    }
    Ok(())
}

async fn send_direct_trade_reason(
    world: &SharedWorld,
    writer: &mut Out,
    viewer: &str,
    partner_hint: &str,
    reason: &str,
) -> Result<()> {
    let session = {
        let world = world.lock().await;
        world
            .direct_trade_by_player
            .get(viewer)
            .and_then(|session_id| world.direct_trades.get(session_id))
            .cloned()
    };
    if let Some(session) = session {
        // A refused command changes nothing for the partner; the reason is
        // the viewer's own system line, so only the viewer receives it.
        let own = crate::direct_trade::state_message(&session, viewer, reason)
            .ok_or_else(|| anyhow::anyhow!("direct-trade viewer is not a participant"))?;
        send!(writer, own);
        Ok(())
    } else {
        send!(
            writer,
            crate::direct_trade::terminal_message(partner_hint, false, reason)
        );
        Ok(())
    }
}

async fn abort_direct_trade_session(
    world: &SharedWorld,
    writer: &mut Out,
    session_id: &str,
    viewer: &str,
    partner_hint: &str,
    reason: &str,
) -> Result<()> {
    let (partner_name, partner_sender) = {
        let mut world = world.lock().await;
        match world.direct_trade_by_player.get(viewer).cloned() {
            Some(active_id) if active_id == session_id => {
                if let Some(session) = crate::direct_trade::remove_session(&mut world, session_id) {
                    let partner_name = session
                        .sides(viewer)
                        .map(|(_, partner)| partner.name.clone())
                        .unwrap_or_else(|| partner_hint.to_string());
                    let sender = world.mailboxes.messages.address(&partner_name);
                    (partner_name, sender)
                } else {
                    (partner_hint.to_string(), None)
                }
            }
            _ => (partner_hint.to_string(), None),
        }
    };
    if let Some(sender) = partner_sender {
        let _ = sender.send(crate::direct_trade::terminal_message(viewer, false, reason));
    }
    send!(
        writer,
        crate::direct_trade::terminal_message(&partner_name, false, reason)
    );
    Ok(())
}

async fn finalize_direct_trade(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    session: crate::direct_trade::DirectTradeSession,
    partner_channel: crate::world::mailboxes::Address<crate::world::VendingSessionEvent>,
) -> Result<()> {
    let (_, partner_side) = session
        .sides(&player.name)
        .ok_or_else(|| anyhow::anyhow!("direct-trade initiator is not a participant"))?;
    let partner_name = partner_side.name.clone();
    let (response, response_rx) = tokio::sync::oneshot::channel();
    if partner_channel
        .send(crate::world::VendingSessionEvent::PrepareDirectTrade(
            crate::world::DirectTradePrepareRequest {
                session_id: session.id.clone(),
                partner_name: partner_name.clone(),
                response,
            },
        ))
        .is_err()
    {
        return abort_direct_trade_session(
            world,
            writer,
            &session.id,
            &player.name,
            &partner_name,
            "partner-unavailable",
        )
        .await;
    }

    let proposal = match tokio::time::timeout(Duration::from_secs(5), response_rx).await {
        Ok(Ok(Ok(proposal))) => proposal,
        Ok(Ok(Err(reason))) => {
            return abort_direct_trade_session(
                world,
                writer,
                &session.id,
                &player.name,
                &partner_name,
                reason,
            )
            .await;
        }
        Ok(Err(_)) | Err(_) => {
            return abort_direct_trade_session(
                world,
                writer,
                &session.id,
                &player.name,
                &partner_name,
                "partner-unavailable",
            )
            .await;
        }
    };
    if proposal.player.name != partner_name {
        let _ = proposal.commit.send(None);
        return abort_direct_trade_session(
            world,
            writer,
            &session.id,
            &player.name,
            &partner_name,
            "trade-partner-moved",
        )
        .await;
    }

    let mut left = if session.left.name == player.name {
        player.clone()
    } else {
        proposal.player.clone()
    };
    let mut right = if session.right.name == player.name {
        player.clone()
    } else {
        proposal.player.clone()
    };
    let exchange_result = {
        let world = world.lock().await;
        crate::direct_trade::exchange(
            &mut left,
            &mut right,
            &session,
            &world.data.items,
            crate::inventory::source_local_day(),
        )
    };
    if let Err(error) = exchange_result {
        let _ = proposal.commit.send(None);
        return abort_direct_trade_session(
            world,
            writer,
            &session.id,
            &player.name,
            &partner_name,
            error.0,
        )
        .await;
    }

    let (own_next, partner_next) = if session.left.name == player.name {
        (left, right)
    } else {
        (right, left)
    };
    let save_result = crate::runtime::storage_in_place(|| -> Result<(i64, i64)> {
        db::save_two_players_if_revisions(
            storage_url,
            account,
            *revision,
            &own_next,
            &proposal.account,
            proposal.revision,
            &partner_next,
        )
    });
    let (own_revision, partner_revision) = match save_result {
        Ok(revisions) => revisions,
        Err(error) => {
            let _ = proposal.commit.send(None);
            tracing::warn!(
                character = %player.name,
                partner = %partner_name,
                "direct-trade CAS rejected: {error}"
            );
            return abort_direct_trade_session(
                world,
                writer,
                &session.id,
                &player.name,
                &partner_name,
                "concurrent-trade-update",
            )
            .await;
        }
    };

    *player = own_next;
    *revision = own_revision;
    let _ = proposal.commit.send(Some(crate::world::DirectTradeCommit {
        player: partner_next.clone(),
        revision: partner_revision,
    }));
    world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            let current = world
                .direct_trade_by_player
                .get(&player.name)
                .is_some_and(|active_id| active_id == &session.id);
            if current {
                crate::direct_trade::remove_session(&mut *world, &session.id);
            }
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
            if world.online.contains_key(&partner_next.name) {
                world.online.insert(partner_next.name.clone(), partner_next);
            }
        })
    })
    .await;
    send!(
        writer,
        crate::direct_trade::terminal_message(&partner_name, true, "completed")
    );
    send!(writer, inventory_update(player));
    Ok(())
}

/// Return staged offers left in `m_TradeItem` by a trade that ended other
/// than by completion (see `direct_trade::restore_staged_offers_when_idle`).
async fn restore_idle_staged_trade_offers(
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<()> {
    if player.inventory.trade.iter().all(Option::is_none) {
        return Ok(());
    }
    let moved = world_job::run(world, player, |w, job_player| {
        world_job::with_player(w, job_player, |w, player| {
            crate::direct_trade::restore_staged_offers_when_idle(
                player,
                &w.data.items,
                &w.direct_trade_by_player,
            )
        })
    })
    .await;
    if moved > 0 {
        send!(writer, inventory_update(player));
    }
    Ok(())
}

async fn handle_direct_trade_command(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    command: xlqy3_shared::models::TradeCommand,
    target_id: String,
    partner_name: String,
    bag_slot: u8,
    offer_slot: u8,
    gold: u64,
) -> Result<()> {
    use xlqy3_shared::models::TradeCommand;

    // Trade commands bypass `handle_msg_inner`, so they must return a
    // finished trade's staged offers too before a new trade reuses the slots.
    restore_idle_staged_trade_offers(player, world, writer).await?;

    match command {
        TradeCommand::Request => {
            let requested = {
                let mut world = world.lock().await;
                let target = if !target_id.is_empty() {
                    world
                        .online
                        .values()
                        .find(|target| crate::world::player_entity_id(&target.name) == target_id)
                        .cloned()
                } else {
                    world.online.get(&partner_name).cloned()
                };
                let result = (|| -> std::result::Result<_, &'static str> {
                    let target = target.ok_or("trade-target-unavailable")?;
                    if target.name == player.name {
                        return Err("cannot-trade-with-self");
                    }
                    if player.on_sale || target.on_sale {
                        return Err("vending-player-cannot-trade");
                    }
                    if !world.character_sessions.contains_key(&target.name)
                        || world.managed_characters.contains_key(&target.name)
                    {
                        return Err("trade-target-unavailable");
                    }
                    if world.direct_trade_by_player.contains_key(&player.name)
                        || world.direct_trade_by_player.contains_key(&target.name)
                    {
                        return Err("trade-player-busy");
                    }
                    if !crate::direct_trade::players_are_near(player, &target) {
                        return Err("trade-target-too-far");
                    }
                    if target.blocked.iter().any(|blocked| blocked == &player.name) {
                        return Ok((target.name, None));
                    }
                    if world
                        .pending_trade_invites
                        .iter()
                        .any(|(pending_target, requester)| {
                            (pending_target == &player.name
                                || requester == &player.name
                                || pending_target == &target.name
                                || requester == &target.name)
                                && !(pending_target == &target.name && requester == &player.name)
                        })
                    {
                        return Err("trade-request-pending");
                    }
                    let sender = world
                        .mailboxes
                        .messages
                        .address(&target.name)
                        .ok_or("trade-target-unavailable")?;
                    world
                        .pending_trade_invites
                        .insert(target.name.clone(), player.name.clone());
                    Ok((target.name, Some(sender)))
                })();
                result
            };
            match requested {
                Ok((target_name, Some(sender))) => {
                    if sender
                        .send(S2cMsg::TradeInvitation {
                            requester_id: crate::world::player_entity_id(&player.name),
                            requester_name: player.name.clone(),
                        })
                        .is_err()
                    {
                        world
                            .lock()
                            .await
                            .pending_trade_invites
                            .remove(&target_name);
                        send!(
                            writer,
                            crate::direct_trade::terminal_message(
                                &target_name,
                                false,
                                "trade-target-unavailable"
                            )
                        );
                    }
                }
                Ok((_target_name, None)) => {}
                Err(reason) => {
                    send!(
                        writer,
                        crate::direct_trade::terminal_message(&partner_name, false, reason)
                    );
                }
            }
            return Ok(());
        }
        TradeCommand::Accept => {
            let accepted = {
                let mut world = world.lock().await;
                let requester = world.pending_trade_invites.get(&player.name).cloned();
                let result = (|| -> std::result::Result<_, &'static str> {
                    let requester = requester.ok_or("trade-invitation-missing")?;
                    if !partner_name.is_empty() && partner_name != requester {
                        return Err("trade-invitation-mismatch");
                    }
                    let requester_player = world
                        .online
                        .get(&requester)
                        .cloned()
                        .ok_or("trade-target-unavailable")?;
                    if player.on_sale || requester_player.on_sale {
                        return Err("vending-player-cannot-trade");
                    }
                    if !world.character_sessions.contains_key(&requester)
                        || world.managed_characters.contains_key(&requester)
                    {
                        return Err("trade-target-unavailable");
                    }
                    if world.direct_trade_by_player.contains_key(&player.name)
                        || world.direct_trade_by_player.contains_key(&requester)
                    {
                        return Err("trade-player-busy");
                    }
                    let session_id = format!("trade/{}", uuid::Uuid::new_v4());
                    let session = crate::direct_trade::DirectTradeSession::new(
                        session_id.clone(),
                        requester.clone(),
                        player.name.clone(),
                    );
                    world.pending_trade_invites.remove(&player.name);
                    world
                        .direct_trade_by_player
                        .insert(requester, session_id.clone());
                    world
                        .direct_trade_by_player
                        .insert(player.name.clone(), session_id.clone());
                    world.direct_trades.insert(session_id, session.clone());
                    Ok(session)
                })();
                result
            };
            match accepted {
                Ok(session) => {
                    deliver_direct_trade_state(world, writer, &session, &player.name, "accepted")
                        .await?;
                }
                Err(reason) => {
                    if reason != "trade-invitation-mismatch" {
                        world
                            .lock()
                            .await
                            .pending_trade_invites
                            .remove(&player.name);
                    }
                    send!(
                        writer,
                        crate::direct_trade::terminal_message(&partner_name, false, reason)
                    );
                }
            }
            return Ok(());
        }
        TradeCommand::Decline => {
            let (requester, requester_sender) = {
                let mut world = world.lock().await;
                let requester = world
                    .pending_trade_invites
                    .get(&player.name)
                    .filter(|requester| {
                        partner_name.is_empty() || partner_name == requester.as_str()
                    })
                    .cloned();
                if requester.is_some() {
                    world.pending_trade_invites.remove(&player.name);
                }
                let sender = requester
                    .as_ref()
                    .and_then(|requester| world.mailboxes.messages.address(requester));
                (requester, sender)
            };
            let Some(requester) = requester else {
                let reason = if world
                    .lock()
                    .await
                    .pending_trade_invites
                    .contains_key(&player.name)
                {
                    "trade-invitation-mismatch"
                } else {
                    "trade-invitation-missing"
                };
                send!(
                    writer,
                    crate::direct_trade::terminal_message(&partner_name, false, reason)
                );
                return Ok(());
            };
            if let Some(sender) = requester_sender {
                let _ = sender.send(crate::direct_trade::terminal_message(
                    &player.name,
                    false,
                    "declined",
                ));
            }
            // Only the requester is told "%s拒绝与你交易" (GameMain.cpp:11698);
            // the decliner's own window just closes.
            send!(
                writer,
                crate::direct_trade::terminal_message(&requester, false, "invitation-declined")
            );
            return Ok(());
        }
        TradeCommand::Cancel => {
            let (session_id, pending_partners) = {
                let mut world = world.lock().await;
                let session_id = world.direct_trade_by_player.get(&player.name).cloned();
                let mut pending_partners = Vec::new();
                if session_id.is_none() {
                    for (target, requester) in crate::direct_trade::drain_pending_invitations_for(
                        &mut world.pending_trade_invites,
                        &player.name,
                    ) {
                        let pending_partner = if target == player.name {
                            requester
                        } else {
                            target
                        };
                        world.mailboxes.messages.post(
                            &pending_partner,
                            crate::direct_trade::terminal_message(&player.name, false, "cancelled"),
                        );
                        pending_partners.push(pending_partner);
                    }
                }
                (session_id, pending_partners)
            };
            if let Some(session_id) = session_id {
                abort_direct_trade_session(
                    world,
                    writer,
                    &session_id,
                    &player.name,
                    &partner_name,
                    "cancelled",
                )
                .await?;
                // The canceller's terminal state is written directly, not
                // queued, so return its staged offers here; the partner's are
                // returned when its queued terminal state is delivered.
                return restore_idle_staged_trade_offers(player, world, writer).await;
            }
            if let Some(pending_partner) = pending_partners.first() {
                send!(
                    writer,
                    crate::direct_trade::terminal_message(pending_partner, false, "cancelled")
                );
                return Ok(());
            }
            send!(
                writer,
                crate::direct_trade::terminal_message(
                    &partner_name,
                    false,
                    "trade-session-missing"
                )
            );
            return Ok(());
        }
        _ => {}
    }

    // Source RecvTradeAdd moves the item out of the bag into m_TradeItem, so
    // it cannot be moved, used or sold while it is on offer. It is staged
    // here and unstaged again if the trade refuses the offer.
    let staged = if command == TradeCommand::AddItem {
        let world = world.lock().await;
        Some(crate::direct_trade::stage_offer(
            player,
            bag_slot,
            offer_slot,
            &world.data.items,
            crate::inventory::source_local_day(),
        ))
    } else {
        None
    };
    let stage_error = match &staged {
        Some(Err(error)) => Some(error.0),
        _ => None,
    };
    let offered_item = staged
        .as_ref()
        .and_then(|result| result.as_ref().ok().cloned());
    let update = {
        let mut world = world.lock().await;
        (|| -> std::result::Result<
            (
                crate::direct_trade::DirectTradeSession,
                bool,
                Option<
                    crate::world::mailboxes::Address<crate::world::VendingSessionEvent>,
                >,
            ),
            &'static str,
        > {
            let session_id = world
                .direct_trade_by_player
                .get(&player.name)
                .cloned()
                .ok_or("trade-session-missing")?;
            if let Some(item) = offered_item.as_ref() {
                crate::direct_trade::validate_offer_item(
                    item,
                    &world.data.items,
                    crate::inventory::source_local_day(),
                )
                .map_err(|error| error.0)?;
            }
            let (snapshot, finalize, partner_name) = {
                let session = world
                    .direct_trades
                    .get_mut(&session_id)
                    .ok_or("trade-session-missing")?;
                if session.committing {
                    return Err("trade-commit-in-progress");
                }
                let (own, partner) = session
                    .sides_mut(&player.name)
                    .ok_or("trade-session-mismatch")?;
                let mut finalize = false;
                match command {
                    TradeCommand::AddItem => {
                        if own.locked {
                            return Err("trade-side-locked");
                        }
                        if let Some(error) = stage_error {
                            return Err(error);
                        }
                        let index = usize::from(offer_slot);
                        if index >= crate::direct_trade::SOURCE_TRADE_SLOTS {
                            return Err("trade-offer-slot-out-of-range");
                        }
                        if own.offers[index].is_some() {
                            return Err("trade-offer-slot-occupied");
                        }
                        let item = offered_item
                            .clone()
                            .ok_or("trade-bag-slot-empty")?;
                        let duplicate = own.offers.iter().flatten().any(|existing| {
                            if item.source_instance_id != 0 {
                                existing.source_instance_id == item.source_instance_id
                            } else {
                                existing == &item
                            }
                        });
                        if duplicate {
                            return Err("duplicate-offer-item");
                        }
                        own.offers[index] = Some(item);
                        own.confirmed = false;
                        partner.locked = false;
                        partner.confirmed = false;
                    }
                    TradeCommand::RemoveItem => {
                        if own.locked {
                            return Err("trade-side-locked");
                        }
                        let index = usize::from(offer_slot);
                        if index >= crate::direct_trade::SOURCE_TRADE_SLOTS {
                            return Err("trade-offer-slot-out-of-range");
                        }
                        if own.offers[index].take().is_none() {
                            return Err("trade-offer-slot-empty");
                        }
                        own.confirmed = false;
                        partner.locked = false;
                        partner.confirmed = false;
                    }
                    TradeCommand::SetGold => {
                        if own.locked {
                            return Err("trade-side-locked");
                        }
                        if gold > crate::direct_trade::SOURCE_TRADE_GOLD_MAX {
                            return Err("trade-gold-too-large");
                        }
                        if gold > player.gold {
                            return Err("insufficient-trade-gold");
                        }
                        if own.gold != gold {
                            own.gold = gold;
                            own.confirmed = false;
                            partner.locked = false;
                            partner.confirmed = false;
                        }
                    }
                    TradeCommand::Lock => {
                        if player.level < crate::direct_trade::SOURCE_TRADE_MIN_LEVEL {
                            return Err("trade-level-too-low");
                        }
                        if player.item_lock {
                            return Err("item-lock-active");
                        }
                        own.locked = true;
                        own.confirmed = false;
                        partner.confirmed = false;
                    }
                    TradeCommand::Unlock => {
                        own.locked = false;
                        own.confirmed = false;
                        partner.confirmed = false;
                    }
                    TradeCommand::Confirm => {
                        if player.item_lock {
                            return Err("item-lock-active");
                        }
                        if !own.locked || !partner.locked {
                            return Err("trade-not-locked");
                        }
                        own.confirmed = true;
                        finalize = partner.confirmed;
                    }
                    TradeCommand::Unspecified
                    | TradeCommand::Request
                    | TradeCommand::Accept
                    | TradeCommand::Decline
                    | TradeCommand::Cancel => return Err("invalid-trade-command"),
                }
                let partner_name = partner.name.clone();
                if finalize {
                    session.committing = true;
                }
                (session.clone(), finalize, partner_name)
            };
            let partner_channel = if finalize {
                Some(
                    world
                        .mailboxes.vending.address(&partner_name)
                        .ok_or("partner-unavailable")?,
                )
            } else {
                None
            };
            Ok((snapshot, finalize, partner_channel))
        })()
    };
    let (session, finalize, partner_channel) = match update {
        Ok(update) => update,
        Err(reason) => {
            if offered_item.is_some() {
                let world_guard = world.lock().await;
                let _ =
                    crate::direct_trade::unstage_offer(player, offer_slot, &world_guard.data.items);
                drop(world_guard);
                send!(writer, inventory_update(player));
            }
            return send_direct_trade_reason(world, writer, &player.name, &partner_name, reason)
                .await;
        }
    };
    if command == TradeCommand::RemoveItem {
        let world_guard = world.lock().await;
        let _ = crate::direct_trade::unstage_offer(player, offer_slot, &world_guard.data.items);
        drop(world_guard);
    }
    if matches!(command, TradeCommand::AddItem | TradeCommand::RemoveItem) {
        send!(writer, inventory_update(player));
    }
    deliver_direct_trade_state(
        world,
        writer,
        &session,
        &player.name,
        if finalize { "committing" } else { "" },
    )
    .await?;
    if finalize {
        return finalize_direct_trade(
            account,
            revision,
            player,
            world,
            storage_url,
            writer,
            session,
            partner_channel.expect("finalizing trade has partner channel"),
        )
        .await;
    }
    Ok(())
}

async fn handle_vending_purchase(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    seller_id: String,
    slot: u8,
    quantity: u16,
    expected_unit_price: u64,
) -> Result<()> {
    if player.on_sale {
        send!(
            writer,
            vending_result(
                player,
                VendingCommand::Buy,
                false,
                "buyer-is-vending",
                &seller_id,
                slot,
                "",
                quantity,
                expected_unit_price,
                0,
            )
        );
        return Ok(());
    }
    let seller_channel = {
        let world = world.lock().await;
        world
            .online
            .values()
            .find(|seller| crate::world::player_entity_id(&seller.name) == seller_id)
            .and_then(|seller| world.mailboxes.vending.address(&seller.name))
    };
    let Some(seller_channel) = seller_channel else {
        send!(
            writer,
            vending_result(
                player,
                VendingCommand::Buy,
                false,
                "seller-unavailable",
                &seller_id,
                slot,
                "",
                quantity,
                expected_unit_price,
                0,
            )
        );
        return Ok(());
    };
    let (response, response_rx) = tokio::sync::oneshot::channel();
    if seller_channel
        .send(crate::world::VendingSessionEvent::PreparePurchase(
            crate::world::VendingPurchaseRequest {
                buyer: player.clone(),
                slot,
                quantity,
                expected_unit_price,
                response,
            },
        ))
        .is_err()
    {
        send!(
            writer,
            vending_result(
                player,
                VendingCommand::Buy,
                false,
                "seller-unavailable",
                &seller_id,
                slot,
                "",
                quantity,
                expected_unit_price,
                0,
            )
        );
        return Ok(());
    }
    let proposal = match tokio::time::timeout(Duration::from_secs(5), response_rx).await {
        Ok(Ok(Ok(proposal))) => proposal,
        Ok(Ok(Err(error))) => {
            send!(
                writer,
                vending_result(
                    player,
                    VendingCommand::Buy,
                    false,
                    error.0,
                    &seller_id,
                    slot,
                    "",
                    quantity,
                    expected_unit_price,
                    0,
                )
            );
            return Ok(());
        }
        Ok(Err(_)) | Err(_) => {
            send!(
                writer,
                vending_result(
                    player,
                    VendingCommand::Buy,
                    false,
                    "seller-unavailable",
                    &seller_id,
                    slot,
                    "",
                    quantity,
                    expected_unit_price,
                    0,
                )
            );
            return Ok(());
        }
    };

    let save_result = crate::runtime::storage_in_place(|| -> Result<(i64, i64)> {
        db::save_two_players_if_revisions(
            storage_url,
            account,
            *revision,
            &proposal.buyer,
            &proposal.seller_account,
            proposal.seller_revision,
            &proposal.seller,
        )
    });
    let (buyer_revision, seller_revision) = match save_result {
        Ok(revisions) => revisions,
        Err(error) => {
            let _ = proposal.commit.send(None);
            tracing::warn!(buyer = %player.name, seller = %seller_id, "vending CAS rejected: {error}");
            send!(
                writer,
                vending_result(
                    player,
                    VendingCommand::Buy,
                    false,
                    "concurrent-vending-update",
                    &seller_id,
                    slot,
                    "",
                    quantity,
                    expected_unit_price,
                    0,
                )
            );
            return Ok(());
        }
    };

    *player = proposal.buyer.clone();
    *revision = buyer_revision;
    let _ = proposal.commit.send(Some(seller_revision));
    world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
            if world.online.contains_key(&proposal.seller.name) {
                world
                    .online
                    .insert(proposal.seller.name.clone(), proposal.seller.clone());
            }
        })
    })
    .await;
    send!(
        writer,
        vending_result(
            player,
            VendingCommand::Buy,
            true,
            "",
            &seller_id,
            slot,
            &proposal.outcome.item_name,
            proposal.outcome.quantity,
            proposal.outcome.unit_price,
            proposal.outcome.total_price,
        )
    );
    send!(writer, inventory_update(player));
    Ok(())
}

/// Commit an EXP/numen/task-credit share produced by another contributor's
/// NPC kill. The reward is private until the target session has persisted it,
/// which prevents `World::online` from outrunning that character's CAS row.
pub(crate) async fn advance_combat_reward(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    _storage_url: &str,
    reward: crate::world::CombatReward,
) -> Result<Vec<S2cMsg>> {
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    if reward.target_player != player.name {
        return Ok(Vec::new());
    }

    let before = player.clone();
    let pet_exp_outcome = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            crate::pets::apply_combat_exp_calls(player, &world.data.items, &reward.pet_exp_calls)
        })
    })
    .await;
    let pet_exp_outcome = match pet_exp_outcome {
        Ok(outcome) => outcome,
        Err(error) => {
            restore_authenticated_player(player, &before, world).await;
            return Err(error);
        }
    };
    let (mut leveled_up, _) = if reward.exp > 0 {
        xlqy3_shared::formulas::add_exp(player, reward.exp)
    } else {
        (false, player.level)
    };
    player.numen = player.numen.saturating_add(reward.numen.max(0));
    player.favor = player.favor.saturating_add(reward.favor.max(0));
    player.honor = player.honor.saturating_add(reward.honor).max(0);
    if reward.kill_credit {
        crate::task_objectives::record_kill(&reward.npc_name, player)?;
        crate::player_log::kill(player, &reward.npc_name, &reward.map_id, reward.exp);
        // 活跃度: timed-event and world-boss kills of a contributor.
        let (today, manual, data) = {
            let world = world.lock().await;
            (
                crate::rewards::session::today(&world),
                !crate::rewards::session::assistant_running(&world, &player.name),
                std::sync::Arc::clone(&world.data),
            )
        };
        crate::rewards::credit_kill(
            player,
            data.goals.as_deref(),
            &reward.npc_name,
            today,
            manual,
        );
    }
    // 每日委托: kill progress; a reached count grants its reward at once.
    let commission_texts: Vec<String> = if reward.kill_credit {
        let world = world.lock().await;
        let today = crate::rewards::session::today(&world);
        world
            .afk
            .commissions
            .as_ref()
            .map(|catalogue| {
                crate::afk::commissions::record_kill(
                    player,
                    catalogue,
                    &world.data.items,
                    world.data.goals.as_deref(),
                    &reward.npc_name,
                    &reward.map_id,
                    today,
                )
            })
            .unwrap_or_default()
            .into_iter()
            .map(|completed| completed.message)
            .collect()
    } else {
        Vec::new()
    };
    let moon_box_recheck = if reward.kill_credit {
        match run_moon_box_kill_recheck(player, world, &reward.npc_name).await {
            Ok(advance) => advance,
            Err(error) => {
                restore_authenticated_player(player, &before, world).await;
                return Err(error);
            }
        }
    } else {
        None
    };
    let script_applied = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            crate::death_scripts::apply_player_operations(
                player,
                &reward.script_operations,
                &world.data.items,
                crate::inventory::source_local_day(),
            )
        })
    })
    .await;
    leveled_up |= script_applied.leveled_up;
    let fetch_maxima = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            crate::equipment::recalculate_player(
                player,
                &world.data.items,
                crate::inventory::source_local_day(),
            );
            crate::effects::clamp_player_resources(player, &world.data.skills);
            world.data.mounts.synchronize_player(player);
            let stats = if leveled_up {
                crate::effects::refill_player_resources_to_effective_max(player, &world.data.skills)
            } else {
                crate::effects::effective_player_stats(player, &world.data.skills)
            };
            [stats.life_max, stats.thew_max, stats.mana_max]
        })
    })
    .await;
    if reward.fetch_on_kill {
        crate::effects::apply_equipment_fetch_with_maxima(player, fetch_maxima);
    }
    let new_level = player.level;

    let pet_level_effect = (pet_exp_outcome.levels_gained > 0)
        .then(|| crate::pets::level_effect_message(player, rand::thread_rng().gen_range(1..=5)));
    world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            world.snapshot_player_nonblocking(account, revision, player);
            synchronize_source_client_variables(&mut *world, player);
            if world.online.contains_key(&player.name) {
                world.online.insert(player.name.clone(), player.clone());
            }
            if pet_exp_outcome.changed {
                world.sync_owned_pet(player);
            }
            if let Some(effect) = pet_level_effect.clone() {
                if let Some(map) = world.maps.get(&player.map) {
                    map.broadcast(effect);
                }
            }
            if let Some(advance) = &moon_box_recheck {
                world.publish_task_world_actions(advance.world_actions.clone());
            }
        })
    })
    .await;

    // The 你得到了N经验/元神/好感 lines are client projections of the stat
    // deltas (GameClient GameMain.cpp RecvSpcExp/Numen/Favor), so the server
    // sends only a scripted reward message.
    let reward_lines = if reward.message.is_empty() {
        Vec::new()
    } else {
        vec![reward.message]
    };
    let mut messages = reward_lines
        .into_iter()
        .map(xlqy3_shared::chat_channel::system_text)
        .collect::<Vec<_>>();
    messages.extend(
        reward.script_messages
            .into_iter()
            .map(crate::death_scripts::ScriptLine::into_message),
    );
    if let Some(advance) = &moon_box_recheck {
        messages.extend(task_presentation_messages(&advance.effects));
        messages.extend(advance.presentation_messages.iter().cloned());
        messages.extend(
            advance
                .effects
                .system_messages
                .iter()
                .cloned()
                .map(|text| S2cMsg::Chat {
                    channel: xlqy3_shared::chat_channel::SYSTEM,
                    from: String::new(),
                    to: String::new(),
                    text,
                }),
        );
    }
    let changed_fame = reward.script_operations.iter().any(|operation| {
        matches!(
            operation,
            crate::death_scripts::SourcePlayerOperation::AddFame(_)
        )
    });
    if reward.honor != 0 || changed_fame {
        messages.push(S2cMsg::PkUpdate {
            pk: player.pk,
            honor: player.honor,
            fame: player.fame,
        });
    }
    if leveled_up {
        messages.push(S2cMsg::LevelUp {
            level: new_level,
            base_pts: player.base_pts,
        });
        messages
            .push(crate::session::level_effect::publish_player_level_effect(player, world).await);
    }
    if reward.numen != 0
        || reward.script_operations.iter().any(|operation| {
            matches!(
                operation,
                crate::death_scripts::SourcePlayerOperation::AddNumen(_)
            )
        })
    {
        messages.push(attr_update(player, world).await);
    }
    if pet_exp_outcome.levels_gained > 0 {
        messages.push(S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: xlqy3_shared::tr!(
                "恭喜『{}』的宠物升到了{}级",
                player.name,
                player.inventory.equip[9]
                    .as_ref()
                    .map_or(0, |pet| pet.pet_level)
            ),
        });
    }
    if !script_applied.added_items.is_empty()
        || pet_exp_outcome.changed
        || moon_box_recheck
            .as_ref()
            .is_some_and(|advance| advance.effects.inventory_changed)
    {
        messages.push(S2cMsg::Inventory {
            inv: player.inventory.clone(),
            gold: player.gold,
            store_gold: player.store_gold,
            item_gold: player.item_gold,
            cloth_appearance: player.cloth_appearance,
            weapon_appearance: player.weapon_appearance,
        });
    }
    messages.push(state_update(player, world).await);
    if player.task_state.transition_seq != before.task_state.transition_seq {
        messages.push(task_snapshot(player, world).await);
    }
    if !commission_texts.is_empty() {
        messages.push(inventory_update(player));
        for text in commission_texts {
            messages.push(S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text,
            });
        }
    }
    if reward.honor != 0
        || reward.exp != 0
        || reward.favor != 0
        || !reward.script_operations.is_empty()
    {
        let world = world.lock().await;
        if let Some(map) = world.maps.get(&player.map) {
            map.broadcast(S2cMsg::NpcChanged {
                npc: crate::world::player_view(player, &world.data),
            });
        }
    }
    Ok(messages)
}

/// Re-run the exact selected 月光宝盒 server task only when the fourth
/// authoritative guardian subscription becomes complete. The source client
/// never emits a second RunTask for state 3, making its intermediate box grant
/// unreachable without this server-owned completion edge.
async fn run_moon_box_kill_recheck(
    player: &mut PlayerState,
    world: &SharedWorld,
    killed_npc: &str,
) -> Result<Option<crate::task_ir::DialogueAdvance>> {
    const GUARDIANS: [&str; 4] = ["守月火蟾精", "守月毒蟾蜍", "守月蓝毒蛙", "守月绿毒蛙"];
    if !GUARDIANS.contains(&killed_npc)
        || player.task_vars.get("月光宝盒") != Some(&3)
        || !player
            .task_state
            .records
            .get("月光宝盒")
            .is_some_and(|record| {
                record.status == xlqy3_shared::models::TaskLifecycleStatus::Active
                    && record.step == 1
            })
        || !GUARDIANS
            .iter()
            .all(|name| crate::task_objectives::source_kill_count(player, name) >= 1)
    {
        return Ok(None);
    }

    let advance = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| -> anyhow::Result<_> {
            Ok({
                let ir = world
                    .data
                    .task_ir
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?;
                let script = ir.moon_box_kill_recheck_script().ok_or_else(|| {
                    anyhow::anyhow!("hash-pinned 月光宝盒 kill recheck script is unavailable")
                })?;
                let mut dialogue = crate::task_ir::TaskDialogueSession::new_detached_script(
                    script,
                    xlqy3_shared::tr!("task-completion/月光宝盒/四守月怪").into(),
                    player,
                )?;
                dialogue.start_with_runtime(
                    player,
                    &world.data.task_objectives,
                    &world.data.items,
                    &world.data.skills,
                    ir,
                )?
            })
        })
    })
    .await?;
    anyhow::ensure!(advance.complete, "月光宝盒 kill recheck attempted to yield");
    anyhow::ensure!(
        advance
            .world_actions
            .iter()
            .all(|action| matches!(action, crate::task_ir::TaskWorldAction::ActorEffect(_)))
            && advance.database_actions.is_empty(),
        "月光宝盒 kill recheck escaped its player-local capability"
    );
    anyhow::ensure!(
        player.task_vars.get("月光宝盒") == Some(&4)
            && player
                .task_state
                .records
                .get("月光宝盒")
                .is_some_and(|record| {
                    record.status == xlqy3_shared::models::TaskLifecycleStatus::Active
                        && record.step == 2
                }),
        "月光宝盒 kill recheck did not reach the source box-grant state"
    );
    Ok(Some(advance))
}

fn moon_box_recheck_public_messages(advance: &crate::task_ir::DialogueAdvance) -> Vec<S2cMsg> {
    advance
        .world_actions
        .iter()
        .filter_map(|action| match action {
            crate::task_ir::TaskWorldAction::ActorEffect(effect) => Some(effect.message()),
            _ => None,
        })
        .collect()
}

fn moon_box_recheck_direct_messages(
    player: &PlayerState,
    data: &crate::world::GameData,
    advance: &crate::task_ir::DialogueAdvance,
) -> Vec<S2cMsg> {
    let mut messages = task_presentation_messages(&advance.effects);
    messages.extend(advance.presentation_messages.iter().cloned());
    messages.extend(
        advance
            .effects
            .system_messages
            .iter()
            .cloned()
            .map(|text| S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text,
            }),
    );
    if advance.effects.inventory_changed {
        messages.push(inventory_update(player));
    }
    messages.push(crate::task_state::snapshot(player, data));
    messages
}

pub(crate) fn write_s2c_messages(writer: &mut Out, messages: &[S2cMsg]) -> Result<()> {
    for message in messages {
        writer.push(Outgoing::Message(message.clone()));
    }
    Ok(())
}

/// Apply source assistant automation and reconcile a private session packet.
///
/// Every playable transport drains the same private-message channel. Keeping
/// the automation here prevents WebSocket, HTTP/3, QUIC, and gRPC sessions
/// from silently bypassing source features such as assistant auto-team.
pub(crate) async fn prepare_private_session_messages(
    player: &mut PlayerState,
    world: &SharedWorld,
    message: S2cMsg,
) -> Vec<S2cMsg> {
    let mut messages = assistant_team::auto_accept(player, world, &message)
        .await
        .unwrap_or_else(|| vec![message]);
    for message in &messages {
        apply_private_session_message_to_player(player, message);
    }
    if let Some(update) = restore_staged_offers_after_trade_end(player, world, &messages).await {
        messages.push(update);
    }
    messages
}

/// A trade that ends other than by completion (`取消`, decline, partner
/// disconnect) reaches both players as a queued terminal `TradeState`. Return
/// their staged `m_TradeItem` offers to the bag right then, instead of on the
/// owner's next command: an idle player would otherwise keep seeing a bag
/// without the offered items until they happened to act.
async fn restore_staged_offers_after_trade_end(
    player: &mut PlayerState,
    world: &SharedWorld,
    messages: &[S2cMsg],
) -> Option<S2cMsg> {
    let trade_ended = messages
        .iter()
        .any(|message| matches!(message, S2cMsg::TradeState { active: false, .. }));
    if !trade_ended || player.inventory.trade.iter().all(Option::is_none) {
        return None;
    }
    let moved = world_job::run(world, player, |w, job_player| {
        world_job::with_player(w, job_player, |w, player| {
            crate::direct_trade::restore_staged_offers_when_idle(
                player,
                &w.data.items,
                &w.direct_trade_by_player,
            )
        })
    })
    .await;
    (moved > 0).then(|| inventory_update(player))
}

/// Retain private team introductions across the next whole-map near-list
/// snapshot on every playable transport.
pub(crate) async fn prepare_private_session_messages_with_visibility(
    player: &mut PlayerState,
    world: &SharedWorld,
    visibility: &mut SessionVisibility,
    message: S2cMsg,
) -> Vec<S2cMsg> {
    let messages = prepare_private_session_messages(player, world, message).await;
    reconcile_private_session_messages_with_visibility(player, world, visibility, messages).await
}

/// Also used by immediate team-accept replies: these introductions can race
/// with a teammate's map event just like queued private packets can.
pub(crate) async fn reconcile_private_session_messages_with_visibility(
    player: &PlayerState,
    world: &SharedWorld,
    visibility: &mut SessionVisibility,
    messages: Vec<S2cMsg>,
) -> Vec<S2cMsg> {
    let mut reconciled = Vec::with_capacity(messages.len());
    for message in messages {
        let authoritative =
            crate::world::player_lifecycle_snapshot_for_event(world, &message, &player.name).await;
        if let Some(message) = visibility.reconcile_private_player_lifecycle(
            message,
            authoritative.as_ref(),
            player.x,
            player.y,
        ) {
            visibility.observe_private_event(&message);
            reconciled.push(message);
        }
    }
    reconciled
}

/// Reconcile a private source team packet into the connection-owned player.
///
/// Team packets are scoped to roster sessions, unlike map combat events, so
/// every transport calls this before forwarding a `session_message` packet.
pub(crate) fn apply_private_session_message_to_player(
    player: &mut PlayerState,
    event: &S2cMsg,
) -> bool {
    match event {
        S2cMsg::TeamUpdate {
            leader, members, ..
        } => {
            let was = player.party_leader.clone();
            let is_member = members.iter().any(|member| member.name == player.name);
            player.party_leader = if is_member && leader != &player.name {
                leader.clone()
            } else {
                String::new()
            };
            player.party_leader != was
        }
        S2cMsg::GuildInfo { name, members, .. } => {
            let was = (player.guild_name.clone(), player.guild_place.clone());
            let own_rank = members
                .iter()
                .find(|member| member.name == player.name)
                .map(|member| member.rank.clone());
            if let Some(rank) = own_rank {
                player.guild_name.clone_from(name);
                player.guild_place = rank;
            } else {
                player.guild_name.clear();
                player.guild_place.clear();
            }
            (player.guild_name.clone(), player.guild_place.clone()) != was
        }
        S2cMsg::FriendList { friends } => {
            let next = friends
                .iter()
                .map(|friend| friend.name.clone())
                .collect::<Vec<_>>();
            if player.friends == next {
                false
            } else {
                player.friends = next;
                true
            }
        }
        _ => false,
    }
}

#[cfg(test)]
mod guild_session_projection_tests {
    use super::{apply_private_session_message_to_player, empty_guild_info};
    use xlqy3_shared::models::{GuildMemberView, PlayerState, S2cMsg};

    #[test]
    fn typed_guild_info_updates_and_clears_the_session_owned_player() {
        let mut player = PlayerState {
            name: "成员".into(),
            guild_name: "旧帮".into(),
            guild_place: "旧职位".into(),
            ..PlayerState::default()
        };
        let joined = S2cMsg::GuildInfo {
            revision: 1,
            scope: xlqy3_shared::models::GuildViewScope::Own,
            name: "新帮".into(),
            master: "掌门".into(),
            level: 1,
            exp: 0,
            fame: 0,
            money: 0,
            members: vec![GuildMemberView {
                name: "成员".into(),
                rank: "长老".into(),
                title: "护法".into(),
                level: 42,
                online: true,
                contribution: 7,
                online_client: Default::default(),
            }],
            notices: Vec::new(),
        };
        assert!(apply_private_session_message_to_player(
            &mut player,
            &joined
        ));
        assert_eq!(player.guild_name, "新帮");
        assert_eq!(player.guild_place, "长老");

        assert!(apply_private_session_message_to_player(
            &mut player,
            &empty_guild_info()
        ));
        assert!(player.guild_name.is_empty());
        assert!(player.guild_place.is_empty());
    }
}

/// Apply map-wide authoritative outcomes to the connection-local player copy.
///
/// NPC hits now arrive through the private transactional session channel. This
/// compatibility hook only reconciles an older/public authoritative packet
/// when the local life value still differs; replaying the session's own map
/// broadcast is therefore idempotent and cannot add dander twice.
pub(crate) fn apply_authoritative_event_to_player_with_stats(
    player: &mut PlayerState,
    event: &S2cMsg,
    stats: crate::effects::EffectivePlayerStats,
) -> bool {
    if matches!(event, S2cMsg::TeamUpdate { .. }) {
        return apply_private_session_message_to_player(player, event);
    }
    if let S2cMsg::NpcDespawned { id } = event {
        return clear_npc_target_references(player, |target| target == id);
    }
    let previous_resources = (player.life, player.thew, player.mana, player.dander);
    let previous_mount = player.mount_active;
    let previous_effects = player.effects.clone();
    let local_id = crate::world::player_entity_id(&player.name);
    let S2cMsg::ActionResult {
        kind,
        result,
        actor_id,
        target_id,
        target_life,
        damage,
        ..
    } = event
    else {
        return false;
    };

    if target_id == &local_id
        && matches!(kind, ActionKind::BasicAttack | ActionKind::Skill)
        && matches!(result, ActionResultKind::Hit | ActionResultKind::Killed)
        && player.life != (*target_life).clamp(0, stats.life_max)
    {
        crate::effects::apply_damage_to_player_with_maxima(
            player,
            *damage,
            stats.life_max,
            stats.dander_max,
        );
        // Preserve the authoritative life packet even if a stale connection
        // copy had already diverged before receiving this world event.
        player.life = (*target_life).clamp(0, stats.life_max);
    }
    if actor_id == &local_id
        && *kind == ActionKind::Death
        && *result == ActionResultKind::Killed
        && !player.dead
    {
        player.life = 0;
        player.dead = true;
    }
    if player.dead {
        player.mount_active = false;
        movement::reset_run(player);
        clear_basic_attack(player);
        player.combat_object.clear();
        cancel_pending_skill_cast(player);
    }
    (player.life, player.thew, player.mana, player.dander) != previous_resources
        || player.mount_active != previous_mount
        || player.effects != previous_effects
}

/// Run one authenticated gameplay command and atomically persist every
/// durable field changed by that command under the login account.
///
/// `PlayerState` is stored as one versioned JSON value, so inventory, rewards,
/// task flags, stats, and currencies share the same storage commit boundary.
/// Direct response frames are buffered until that statement commits. A failed
/// write restores the complete pre-command player copy before the session is
/// terminated; the final disconnect save therefore cannot commit a partial
/// in-memory mutation under a different key or report an uncommitted success.
async fn restore_authenticated_player(
    player: &mut PlayerState,
    before: &PlayerState,
    world: &SharedWorld,
) {
    *player = before.clone();
    let mut world = world.lock().await;
    if world.online.contains_key(&player.name) {
        world.online.insert(player.name.clone(), player.clone());
    }
}

/// World-visible half of a portal transition. The authenticated session first
/// commits the destination and any fare, then publishes this map membership
/// change so observers can never see a transition that failed to persist.
struct TeleportPublication {
    old_map: String,
    old_player: PlayerState,
    player: PlayerState,
    action: S2cMsg,
}

/// A pickup reserves the floor item before the player save. Publication is
/// delayed until that save commits; rollback restores the exact reserved item
/// with its remaining ownership and lifetime timers.
struct FloorPickupPublication {
    map_id: String,
    item: xlqy3_shared::models::FloorItem,
    index: usize,
    action: S2cMsg,
}

/// Equipment/stat mutations update the session copy first. The online combat
/// copy and observer appearance are published only after the durable player
/// row commits.
struct PlayerStatePublication {
    player: PlayerState,
}

/// One shared-world mutation reserved while an authenticated command is
/// evaluated. The owning player row must commit before its observer packets
/// are released; a failed save restores the exact reservation.
enum WorldMutationPublication {
    Attack(crate::combat::AttackPublication),
    Catch(CatchPublication),
    MapEvent(MapEventPublication),
    PlayerSkillEffect(crate::world::PlayerSkillEffect),
    PvpSkill(crate::world::pvp_skill::PvpSkillCast),
    SkillRelocation(SkillRelocationPublication),
    SummonSacrifice(SummonSacrificePublication),
    SummonReplace(crate::summons::SourceSummonIntent),
}

struct MapEventPublication {
    map_id: String,
    event: S2cMsg,
}

enum CatchPublication {
    Success {
        map_id: String,
        index: usize,
        before: xlqy3_shared::models::NpcInstance,
        after: xlqy3_shared::models::NpcInstance,
    },
    FailureAggro {
        map_id: String,
        target_id: String,
        player_name: String,
    },
}

struct SummonSacrificePublication {
    map_id: String,
    before: xlqy3_shared::models::NpcInstance,
}

struct SkillRelocationPublication {
    player: PlayerState,
}

impl From<crate::combat::AttackPublication> for WorldMutationPublication {
    fn from(publication: crate::combat::AttackPublication) -> Self {
        Self::Attack(publication)
    }
}

impl WorldMutationPublication {
    async fn rollback(&self, world: &SharedWorld) {
        match self {
            Self::Attack(publication) => publication.rollback(world).await,
            Self::Catch(publication) => publication.rollback(world).await,
            Self::MapEvent(_) => {}
            Self::PlayerSkillEffect(_) => {}
            Self::PvpSkill(_) => {}
            Self::SkillRelocation(_) => {}
            Self::SummonSacrifice(publication) => publication.rollback(world).await,
            Self::SummonReplace(_) => {}
        }
    }

    async fn publish(self, world: &SharedWorld) {
        match self {
            Self::Attack(publication) => publication.publish(world).await,
            Self::Catch(publication) => publication.publish(world).await,
            Self::MapEvent(publication) => publication.publish(world).await,
            Self::PlayerSkillEffect(effect) => {
                let world = world.lock().await;
                let target = effect.target_player.clone();
                world.mailboxes.combat.post(
                    &target,
                    crate::world::CombatSessionEvent::PlayerSkillEffect(effect),
                );
            }
            Self::PvpSkill(cast) => world.lock().await.queue_spc_pk_mpc(&cast),
            Self::SkillRelocation(publication) => publication.publish(world).await,
            Self::SummonSacrifice(publication) => publication.publish(world).await,
            Self::SummonReplace(intent) => {
                world.lock().await.publish_task_world_actions(vec![
                    crate::task_ir::TaskWorldAction::ReplaceSummon(intent),
                ]);
            }
        }
    }
}

impl SkillRelocationPublication {
    async fn publish(self, world: &SharedWorld) {
        let mut world = world.lock().await;
        if world.online.contains_key(&self.player.name) {
            world
                .online
                .insert(self.player.name.clone(), self.player.clone());
            world.sync_owned_pet(&self.player);
        }
        let team_update = world.sync_party_player_projection(&self.player);
        if let Some(map) = world.maps.get(&self.player.map) {
            let id = crate::world::player_entity_id(&self.player.name);
            map.broadcast(S2cMsg::NpcDespawned { id });
            map.broadcast(S2cMsg::NpcSpawned {
                npc: crate::world::player_view(&self.player, &world.data),
            });
        }
        if let Some(team_update) = team_update {
            publish_private_team_message(&world, "", &team_update);
        }
    }
}

impl CatchPublication {
    async fn rollback(&self, world: &SharedWorld) {
        let Self::Success {
            map_id,
            index,
            before,
            ..
        } = self
        else {
            return;
        };
        let mut world = world.lock().await;
        let Some(map) = world.maps.get_mut(map_id) else {
            return;
        };
        if map.npcs.iter().any(|npc| npc.id == before.id) {
            return;
        }
        map.npcs
            .insert((*index).min(map.npcs.len()), before.clone());
    }

    async fn publish(self, world: &SharedWorld) {
        let mut world = world.lock().await;
        match self {
            Self::Success {
                map_id,
                index,
                before,
                after,
            } => {
                let Some(map) = world.maps.get_mut(&map_id) else {
                    return;
                };
                if map.npcs.iter().any(|npc| npc.id == before.id) {
                    return;
                }
                map.broadcast(S2cMsg::NpcDespawned {
                    id: before.id.clone(),
                });
                let view = crate::world::npc_view(&after);
                map.npcs.insert(index.min(map.npcs.len()), after);
                map.broadcast(S2cMsg::NpcSpawned { npc: view });
            }
            Self::FailureAggro {
                map_id,
                target_id,
                player_name,
            } => {
                let Some(map) = world.maps.get_mut(&map_id) else {
                    return;
                };
                let Some(npc) = map
                    .find_npc_mut(&target_id)
                    .filter(|npc| npc.is_alive() && npc.target_player.is_empty())
                else {
                    return;
                };
                npc.target_player = player_name;
                npc.target_kind = xlqy3_shared::models::NpcTargetKind::Player;
                npc.active_ai = true;
                let view = crate::world::npc_view(npc);
                map.broadcast(S2cMsg::NpcChanged { npc: view });
            }
        }
    }
}

impl MapEventPublication {
    async fn publish(self, world: &SharedWorld) {
        let world = world.lock().await;
        if let Some(map) = world.maps.get(&self.map_id) {
            map.broadcast(self.event);
        }
    }
}

impl SummonSacrificePublication {
    async fn rollback(&self, world: &SharedWorld) {
        let mut world = world.lock().await;
        let Some(current) = world
            .maps
            .get_mut(&self.map_id)
            .and_then(|map| map.find_npc_mut(&self.before.id))
        else {
            return;
        };
        if current.entity_kind == EntityKind::Summon
            && current.owner_name == self.before.owner_name
            && current.hp == 0
            && current.state == EntityState::Dead
        {
            *current = self.before.clone();
        }
    }

    async fn publish(self, world: &SharedWorld) {
        let world = world.lock().await;
        let Some(map) = world.maps.get(&self.map_id) else {
            return;
        };
        let Some(summon) = map.find_npc(&self.before.id) else {
            return;
        };
        if summon.entity_kind == EntityKind::Summon
            && summon.owner_name == self.before.owner_name
            && summon.hp == 0
            && summon.state == EntityState::Dead
        {
            map.broadcast(S2cMsg::NpcChanged {
                npc: crate::world::npc_view(summon),
            });
        }
    }
}

async fn reserve_owned_summon_sacrifice(
    owner: &PlayerState,
    world: &SharedWorld,
) -> Option<SummonSacrificePublication> {
    let mut world = world.lock().await;
    let map = world.maps.get_mut(&owner.map)?;
    let summon = map.npcs.iter_mut().find(|npc| {
        npc.entity_kind == EntityKind::Summon
            && npc.owner_name == owner.name
            && npc.hp > 0
            && npc.state != EntityState::Dead
    })?;
    let before = summon.clone();
    // `SetSpcStateEffect` sets only these two source fields before
    // `SendSummonDie`; unlike combat death, the sacrifice branch does not
    // reset the summon timer or target slots.
    summon.hp = 0;
    summon.state = EntityState::Dead;
    Some(SummonSacrificePublication {
        map_id: owner.map.clone(),
        before,
    })
}

/// A map transition changes connection-local routing as well as durable
/// player state. Keep the new subscription and visibility window private
/// until the player row commits, just like world map publication.
struct SessionTeleportPublication {
    map_rx: Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: SessionVisibility,
}

impl SessionTeleportPublication {
    fn publish(
        self,
        map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
        visibility: &mut SessionVisibility,
    ) {
        *map_rx = self.map_rx;
        *visibility = self.visibility;
    }
}

/// Source dialogue execution mutates both the durable player and its
/// short-lived interpreter session. Keep the interpreter change private until
/// the player row commits so a rejected save cannot leave the VM ahead of the
/// inventory, rewards, or task variables it changed.
struct TaskDialoguePublication {
    player_name: String,
    before: Option<crate::task_ir::TaskDialogueSession>,
    client_variables: HashMap<String, i64>,
    screen_fade: crate::task_ir::SourceScreenFadeState,
    compact_selection: i64,
    after: Option<crate::task_ir::TaskDialogueSession>,
}

struct TaskWorldPublication {
    actions: Vec<crate::task_ir::TaskWorldAction>,
}

struct PlayerIdentityPublication {
    old_name: String,
    new_name: String,
    player: Box<PlayerState>,
}

struct PreparedRemoteRecall {
    proposal: crate::world::RemoteRecallProposal,
}

struct PreparedRemoteTeammateMutation {
    proposal: crate::world::RemoteTeammateMutationProposal,
}

/// Post-commit observer publication for `SetPartnerBody` or a teammate EXP
/// level-up. The target session owns and applies the state, while the
/// initiating transaction publishes the changed nearby-player projection in
/// deterministic source order.
#[derive(Debug)]
struct RemoteTeammatePlayerPublication {
    player: PlayerState,
}

struct PreparedRemoteClientTeamVariable {
    proposal: crate::world::RemoteClientTeamVariableProposal,
}

struct PreparedGlobalItem {
    proposal: crate::world::GlobalItemProposal,
    /// `(intent index, recipient index)` for each proposal grant.
    positions: Vec<(usize, usize)>,
}

struct PreparedIdentityRename {
    proposal: Box<crate::world::IdentityRenameProposal>,
}

struct RemoteTeammateMutationBatch {
    target_name: String,
    actor_map: String,
    party_id: String,
    mutations: Vec<crate::task_ir::TaskTeammateMutation>,
}

struct RemoteClientTeamVariableBatch {
    target_name: String,
    actor_map: String,
    party_id: String,
    variables: Vec<(String, i32)>,
}

fn take_remote_recall_intents(
    publications: &mut Vec<TaskWorldPublication>,
) -> Vec<crate::task_ir::TaskRemoteRecallIntent> {
    let mut intents = Vec::new();
    let mut retained_publications = Vec::with_capacity(publications.len());
    for publication in publications.drain(..) {
        let mut retained_actions = Vec::with_capacity(publication.actions.len());
        for action in publication.actions {
            match action {
                crate::task_ir::TaskWorldAction::RemoteRecall(intent) => intents.push(intent),
                action => retained_actions.push(action),
            }
        }
        if !retained_actions.is_empty() {
            retained_publications.push(TaskWorldPublication {
                actions: retained_actions,
            });
        }
    }
    *publications = retained_publications;
    intents
}

fn take_remote_teammate_mutation_intents(
    publications: &mut Vec<TaskWorldPublication>,
) -> Vec<crate::task_ir::TaskRemoteTeammateMutationIntent> {
    let mut intents = Vec::new();
    let mut retained_publications = Vec::with_capacity(publications.len());
    for publication in publications.drain(..) {
        let mut retained_actions = Vec::with_capacity(publication.actions.len());
        for action in publication.actions {
            match action {
                crate::task_ir::TaskWorldAction::RemoteTeammateMutation(intent) => {
                    intents.push(intent);
                }
                action => retained_actions.push(action),
            }
        }
        if !retained_actions.is_empty() {
            retained_publications.push(TaskWorldPublication {
                actions: retained_actions,
            });
        }
    }
    *publications = retained_publications;
    intents
}

fn required_remote_teammate_mutation_targets(
    intents: &[crate::task_ir::TaskRemoteTeammateMutationIntent],
) -> HashSet<String> {
    intents
        .iter()
        .filter(|intent| {
            matches!(
                intent.mutation,
                crate::task_ir::TaskTeammateMutation::MakePartner
                    | crate::task_ir::TaskTeammateMutation::MakeMarry
                    | crate::task_ir::TaskTeammateMutation::BecomeMaster
                    | crate::task_ir::TaskTeammateMutation::ReleaseMaster
                    | crate::task_ir::TaskTeammateMutation::ConsumeCarryItem { .. }
                    | crate::task_ir::TaskTeammateMutation::GrantSourceItem { .. }
                    | crate::task_ir::TaskTeammateMutation::GrantTaskItem { .. }
            )
        })
        .map(|intent| intent.target_name.clone())
        .collect()
}

fn missing_required_remote_teammate_mutation_target(
    required_targets: &HashSet<String>,
    prepared: &[PreparedRemoteTeammateMutation],
) -> bool {
    if required_targets.is_empty() {
        return false;
    }
    let prepared_targets = prepared
        .iter()
        .map(|prepared| prepared.proposal.target.name.as_str())
        .collect::<HashSet<_>>();
    required_targets
        .iter()
        .any(|target| !prepared_targets.contains(target.as_str()))
}

fn resolve_remote_teammate_audits(
    publications: &mut Vec<TaskWorldPublication>,
    prepared: &[PreparedRemoteTeammateMutation],
) {
    let accepted_targets = prepared
        .iter()
        .map(|prepared| prepared.proposal.target.name.as_str())
        .collect::<HashSet<_>>();
    let mut retained_publications = Vec::with_capacity(publications.len());
    for publication in publications.drain(..) {
        let mut retained_actions = Vec::with_capacity(publication.actions.len());
        for action in publication.actions {
            match action {
                crate::task_ir::TaskWorldAction::RemoteTeammateAudits {
                    target_name,
                    audits,
                } => {
                    if accepted_targets.contains(target_name.as_str()) {
                        retained_actions.extend(audits.into_iter().map(|audit| {
                            crate::task_ir::TaskWorldAction::AuditLog {
                                category: audit.category,
                                actor: audit.actor,
                                text: audit.text,
                            }
                        }));
                    }
                }
                action => retained_actions.push(action),
            }
        }
        if !retained_actions.is_empty() {
            retained_publications.push(TaskWorldPublication {
                actions: retained_actions,
            });
        }
    }
    *publications = retained_publications;
}

fn take_remote_client_team_variable_intents(
    publications: &mut Vec<TaskWorldPublication>,
) -> Vec<crate::task_ir::TaskRemoteClientTeamVariableIntent> {
    let mut intents = Vec::new();
    let mut retained_publications = Vec::with_capacity(publications.len());
    for publication in publications.drain(..) {
        let mut retained_actions = Vec::with_capacity(publication.actions.len());
        for action in publication.actions {
            match action {
                crate::task_ir::TaskWorldAction::RemoteClientTeamVariable(intent) => {
                    intents.push(intent);
                }
                action => retained_actions.push(action),
            }
        }
        if !retained_actions.is_empty() {
            retained_publications.push(TaskWorldPublication {
                actions: retained_actions,
            });
        }
    }
    *publications = retained_publications;
    intents
}

fn take_global_item_intents(
    publications: &mut Vec<TaskWorldPublication>,
) -> Vec<crate::task_ir::TaskGlobalItemIntent> {
    let mut intents = Vec::new();
    let mut retained_publications = Vec::with_capacity(publications.len());
    for publication in publications.drain(..) {
        let mut retained_actions = Vec::with_capacity(publication.actions.len());
        for action in publication.actions {
            match action {
                crate::task_ir::TaskWorldAction::GlobalItem(intent) => intents.push(intent),
                action => retained_actions.push(action),
            }
        }
        if !retained_actions.is_empty() {
            retained_publications.push(TaskWorldPublication {
                actions: retained_actions,
            });
        }
    }
    *publications = retained_publications;
    intents
}

/// Split source actions around a task travel. Hosts validate that one VM
/// advance can stage at most one live-player barrier, so flattening here
/// preserves the complete source order without exposing the marker to
/// `World`.
fn take_pre_task_travel_publications(
    publications: &mut Vec<TaskWorldPublication>,
) -> Vec<TaskWorldPublication> {
    let Some(barrier) = publications
        .iter()
        .flat_map(|publication| publication.actions.iter())
        .position(|action| matches!(action, crate::task_ir::TaskWorldAction::TaskTravelBarrier))
    else {
        return Vec::new();
    };

    let mut actions = publications
        .drain(..)
        .flat_map(|publication| publication.actions)
        .collect::<Vec<_>>();
    debug_assert_eq!(
        actions
            .iter()
            .filter(|action| matches!(action, crate::task_ir::TaskWorldAction::TaskTravelBarrier))
            .count(),
        1
    );
    let after = actions.split_off(barrier + 1);
    let marker = actions.pop();
    debug_assert!(matches!(
        marker,
        Some(crate::task_ir::TaskWorldAction::TaskTravelBarrier)
    ));

    if !after.is_empty() {
        publications.push(TaskWorldPublication { actions: after });
    }
    if actions.is_empty() {
        Vec::new()
    } else {
        vec![TaskWorldPublication { actions }]
    }
}

async fn append_remote_recall_failure(response: &mut Out, message: &str) -> Result<()> {
    if message.is_empty() {
        return Ok(());
    }
    write_s2c_messages(
        response,
        &[S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: message.to_string(),
        }],
    )
}

async fn prepare_identity_rename(
    actor_before: &PlayerState,
    new_name: &str,
    world: &SharedWorld,
) -> Result<Option<PreparedIdentityRename>> {
    if actor_before.partner.is_empty() {
        return Ok(None);
    }
    let partner_name = actor_before.partner.clone();
    let (sender, expected_account) = {
        let world = world.lock().await;
        (
            world
                .online
                .contains_key(&partner_name)
                .then(|| world.mailboxes.remote_recall.address(&partner_name))
                .flatten(),
            world
                .process_player_account(&partner_name)
                .map(str::to_string),
        )
    };
    let (Some(sender), Some(expected_account)) = (sender, expected_account) else {
        // Source updates only a partner still present in m_PlayerList.
        return Ok(None);
    };
    let (response, proposal) = tokio::sync::oneshot::channel();
    let request = crate::world::IdentityRenameRequest {
        actor_old_name: actor_before.name.clone(),
        actor_new_name: new_name.to_string(),
        response,
    };
    if sender
        .send(crate::world::RemoteRecallSessionEvent::PrepareIdentityRename(request))
        .is_err()
    {
        return Ok(None);
    }
    let proposal = match tokio::time::timeout(Duration::from_secs(5), proposal).await {
        Ok(Ok(Ok(proposal))) => proposal,
        Ok(Ok(Err(_))) | Ok(Err(_)) | Err(_) => return Ok(None),
    };
    let valid = proposal.partner.name == partner_name
        && proposal.partner_account == expected_account
        && proposal.partner_revision >= 0
        && proposal.partner.partner == new_name;
    if !valid {
        let _ = proposal.commit.send(None);
        anyhow::bail!("identity rename returned an invalid partner-owner proposal");
    }
    Ok(Some(PreparedIdentityRename {
        proposal: Box::new(proposal),
    }))
}

fn reject_identity_rename(prepared: Option<PreparedIdentityRename>) {
    if let Some(prepared) = prepared {
        let proposal = *prepared.proposal;
        let _ = proposal.commit.send(None);
    }
}

fn commit_identity_rename(
    account: &str,
    revision: &mut i64,
    actor_old_name: &str,
    player: &PlayerState,
    storage_url: &str,
    prepared: Option<PreparedIdentityRename>,
) -> Result<()> {
    let save_result = crate::runtime::storage_in_place(|| -> Result<(i64, Option<i64>)> {
        let partner = prepared.as_ref().map(|prepared| {
            (
                prepared.proposal.partner_account.as_str(),
                prepared.proposal.partner_revision,
                &prepared.proposal.partner,
            )
        });
        db::rename_player_and_partner_if_revisions(
            storage_url,
            account,
            actor_old_name,
            *revision,
            player,
            partner,
        )
    });
    let (actor_revision, partner_revision) = match save_result {
        Ok(revisions) => revisions,
        Err(error) => {
            reject_identity_rename(prepared);
            return Err(error);
        }
    };
    *revision = actor_revision;
    if let Some(prepared) = prepared {
        let proposal = *prepared.proposal;
        let expected_revision = proposal.partner_revision + 1;
        debug_assert_eq!(
            partner_revision,
            Some(expected_revision),
            "committed identity rename returned the wrong partner revision",
        );
        // storage has already committed both rows. Publication must therefore
        // be infallible even if a future storage adapter violates the return
        // shape; the owner can safely adopt the revision implied by the
        // compare-and-swap it prepared.
        let _ = proposal
            .commit
            .send(Some(partner_revision.unwrap_or(expected_revision)));
    } else {
        debug_assert!(
            partner_revision.is_none(),
            "actor-only identity rename returned a partner revision",
        );
    }
    Ok(())
}

async fn prepare_remote_recall_intents(
    actor: &PlayerState,
    world: &SharedWorld,
    response: &mut Out,
    intents: Vec<crate::task_ir::TaskRemoteRecallIntent>,
) -> Result<Vec<PreparedRemoteRecall>> {
    let mut prepared = Vec::with_capacity(intents.len());
    let mut target_names = std::collections::HashSet::with_capacity(intents.len());
    for intent in intents {
        if intent.target_name == actor.name || !target_names.insert(intent.target_name.clone()) {
            append_remote_recall_failure(response, &intent.unavailable_message).await?;
            continue;
        }
        let (sender, expected_account) = {
            let world = world.lock().await;
            let sender = world
                .online
                .contains_key(&intent.target_name)
                .then(|| world.mailboxes.remote_recall.address(&intent.target_name))
                .flatten();
            let account = world
                .process_player_account(&intent.target_name)
                .map(str::to_string);
            (sender, account)
        };
        let (Some(sender), Some(expected_account)) = (sender, expected_account) else {
            append_remote_recall_failure(response, &intent.unavailable_message).await?;
            continue;
        };

        let (proposal_tx, proposal_rx) = tokio::sync::oneshot::channel();
        let request = crate::world::RemoteRecallRequest {
            actor_name: actor.name.clone(),
            destination_map: intent.destination_map.clone(),
            destination_x: intent.destination_x,
            destination_y: intent.destination_y,
            interaction_id: intent.interaction_id,
            policy: intent.policy,
            response: proposal_tx,
        };
        if sender
            .send(crate::world::RemoteRecallSessionEvent::Prepare(request))
            .is_err()
        {
            append_remote_recall_failure(response, &intent.unavailable_message).await?;
            continue;
        }
        let proposal = match tokio::time::timeout(Duration::from_secs(5), proposal_rx).await {
            Ok(Ok(Ok(proposal))) => proposal,
            Ok(Ok(Err(message))) => {
                append_remote_recall_failure(
                    response,
                    if message.is_empty() {
                        &intent.unavailable_message
                    } else {
                        &message
                    },
                )
                .await?;
                continue;
            }
            Ok(Err(_)) | Err(_) => {
                append_remote_recall_failure(response, &intent.unavailable_message).await?;
                continue;
            }
        };
        let valid = proposal.target.name == intent.target_name
            && proposal.target_account == expected_account
            && proposal.target_revision >= 0
            && proposal.target.map == intent.destination_map
            && proposal.target.x == intent.destination_x
            && proposal.target.y == intent.destination_y;
        if !valid {
            let _ = proposal.commit.send(None);
            append_remote_recall_failure(response, &intent.unavailable_message).await?;
            continue;
        }
        prepared.push(PreparedRemoteRecall { proposal });
    }
    Ok(prepared)
}

fn reject_remote_recall_proposals(prepared: Vec<PreparedRemoteRecall>) {
    for prepared in prepared {
        let _ = prepared.proposal.commit.send(None);
    }
}

fn commit_remote_recall_proposals(
    account: &str,
    revision: &mut i64,
    player: &PlayerState,
    actor_changed: bool,
    storage_url: &str,
    prepared: Vec<PreparedRemoteRecall>,
) -> Result<()> {
    if prepared.is_empty() {
        return Ok(());
    }
    let save_result = crate::runtime::storage_in_place(|| -> Result<Vec<i64>> {
        let mut rows = Vec::with_capacity(prepared.len() + usize::from(actor_changed));
        if actor_changed {
            rows.push((account, *revision, player));
        }
        for prepared in &prepared {
            rows.push((
                prepared.proposal.target_account.as_str(),
                prepared.proposal.target_revision,
                &prepared.proposal.target,
            ));
        }
        db::save_players_if_revisions(storage_url, &rows)
    });
    let revisions = match save_result {
        Ok(revisions) => revisions,
        Err(error) => {
            reject_remote_recall_proposals(prepared);
            return Err(error);
        }
    };
    anyhow::ensure!(
        revisions.len() == prepared.len() + usize::from(actor_changed),
        "atomic recall save returned an incomplete revision set"
    );
    let mut revisions = revisions.into_iter();
    if actor_changed {
        *revision = revisions
            .next()
            .expect("validated atomic recall actor revision");
    }
    for (prepared, target_revision) in prepared.into_iter().zip(revisions) {
        let _ = prepared.proposal.commit.send(Some(target_revision));
    }
    Ok(())
}

async fn prepare_remote_teammate_mutation_intents(
    actor: &PlayerState,
    world: &SharedWorld,
    intents: Vec<crate::task_ir::TaskRemoteTeammateMutationIntent>,
) -> Result<Vec<PreparedRemoteTeammateMutation>> {
    let mut batches = Vec::<RemoteTeammateMutationBatch>::new();
    for intent in intents {
        if intent.target_name == actor.name {
            continue;
        }
        if let Some(batch) = batches
            .iter_mut()
            .find(|batch| batch.target_name == intent.target_name)
        {
            anyhow::ensure!(
                batch.actor_map == intent.actor_map && batch.party_id == intent.party_id,
                "one teammate mutation advance resolved conflicting target contexts"
            );
            batch.mutations.push(intent.mutation);
        } else {
            batches.push(RemoteTeammateMutationBatch {
                target_name: intent.target_name,
                actor_map: intent.actor_map,
                party_id: intent.party_id,
                mutations: vec![intent.mutation],
            });
        }
    }

    let mut prepared = Vec::with_capacity(batches.len());
    for batch in batches {
        let global_partner_release = batch
            .mutations
            .iter()
            .all(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::FreePartner));
        let global_marriage_release = batch
            .mutations
            .iter()
            .all(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::FreeMarry));
        let global_relationship_release = global_partner_release || global_marriage_release;
        anyhow::ensure!(
            global_relationship_release
                || !batch.mutations.iter().any(|mutation| matches!(
                    mutation,
                    crate::task_ir::TaskTeammateMutation::FreePartner
                        | crate::task_ir::TaskTeammateMutation::FreeMarry
                )),
            "global relationship release cannot share a teammate mutation batch"
        );
        let expected_partner_appearance = batch.mutations.iter().rev().find_map(|mutation| {
            if let crate::task_ir::TaskTeammateMutation::SetPartnerBody { appearance } = mutation {
                Some(*appearance)
            } else {
                None
            }
        });
        let adds_experience = batch.mutations.iter().any(|mutation| {
            matches!(
                mutation,
                crate::task_ir::TaskTeammateMutation::AddExperience { .. }
                    | crate::task_ir::TaskTeammateMutation::AddPartyExperience { .. }
            )
        });
        let changes_inventory = batch.mutations.iter().any(|mutation| {
            matches!(
                mutation,
                crate::task_ir::TaskTeammateMutation::ConsumeCarryItem { .. }
                    | crate::task_ir::TaskTeammateMutation::GrantSourceItem { .. }
                    | crate::task_ir::TaskTeammateMutation::GrantTaskItem { .. }
            )
        });
        let makes_partner = batch
            .mutations
            .iter()
            .any(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::MakePartner));
        let frees_partner = batch
            .mutations
            .iter()
            .any(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::FreePartner));
        let makes_marriage = batch
            .mutations
            .iter()
            .any(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::MakeMarry));
        let frees_marriage = batch
            .mutations
            .iter()
            .any(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::FreeMarry));
        let becomes_master = batch
            .mutations
            .iter()
            .any(|mutation| matches!(mutation, crate::task_ir::TaskTeammateMutation::BecomeMaster));
        let releases_master = batch.mutations.iter().any(|mutation| {
            matches!(
                mutation,
                crate::task_ir::TaskTeammateMutation::ReleaseMaster
            )
        });
        let (sender, expected_account) = {
            let world = world.lock().await;
            let sender = world
                .online
                .contains_key(&batch.target_name)
                .then(|| world.mailboxes.remote_recall.address(&batch.target_name))
                .flatten();
            let account = world
                .process_player_account(&batch.target_name)
                .map(str::to_string);
            (sender, account)
        };
        let (Some(sender), Some(expected_account)) = (sender, expected_account) else {
            continue;
        };

        let (proposal_tx, proposal_rx) = tokio::sync::oneshot::channel();
        let request = crate::world::RemoteTeammateMutationRequest {
            actor_name: actor.name.clone(),
            actor_map: batch.actor_map.clone(),
            party_id: batch.party_id,
            mutations: batch.mutations,
            response: proposal_tx,
        };
        if sender
            .send(crate::world::RemoteRecallSessionEvent::PrepareTeammateMutation(request))
            .is_err()
        {
            continue;
        }
        let proposal = match tokio::time::timeout(Duration::from_secs(5), proposal_rx).await {
            Ok(Ok(Ok(proposal))) => proposal,
            Ok(Ok(Err(message))) if message.is_empty() => continue,
            Ok(Ok(Err(message))) => {
                reject_remote_teammate_mutation_proposals(prepared);
                anyhow::bail!("remote teammate mutation rejected: {message}");
            }
            Ok(Err(_)) | Err(_) => continue,
        };
        let valid = proposal.target.name == batch.target_name
            && proposal.target_account == expected_account
            && proposal.target_revision >= 0
            && (global_relationship_release || proposal.target.map == batch.actor_map)
            && (!makes_partner
                || (proposal.target.partner == actor.name && proposal.target.favor == 0))
            && (!frees_partner
                || (proposal.target.partner.is_empty() && proposal.target.favor == 0))
            && (!makes_marriage
                || (proposal.target.married && proposal.target.partner == actor.name))
            && (!frees_marriage
                || (!proposal.target.married
                    && proposal.target.partner.is_empty()
                    && proposal.target.favor == 0))
            && (!becomes_master || proposal.target.master == actor.name)
            && (!releases_master || proposal.target.master.is_empty())
            && (expected_partner_appearance.is_none()
                || expected_partner_appearance.is_some_and(|appearance| {
                    proposal.target.partner == actor.name
                        && proposal.target.cloth_appearance == appearance
                        && proposal.target.weapon_appearance == 0
                        && proposal.target.mount_id == 0
                        && !proposal.target.mount_active
                        && proposal.target.speed == crate::mounts::SOURCE_BASE_SPEED
                }))
            && proposal.publish_inventory == changes_inventory
            && (!proposal.publish_player_state
                || expected_partner_appearance.is_some()
                || adds_experience);
        if !valid {
            let _ = proposal.commit.send(None);
            reject_remote_teammate_mutation_proposals(prepared);
            anyhow::bail!("remote teammate mutation returned an invalid owner proposal");
        }
        prepared.push(PreparedRemoteTeammateMutation { proposal });
    }
    Ok(prepared)
}

fn reject_remote_teammate_mutation_proposals(prepared: Vec<PreparedRemoteTeammateMutation>) {
    for prepared in prepared {
        let _ = prepared.proposal.commit.send(None);
    }
}

fn commit_remote_teammate_mutation_proposals(
    account: &str,
    revision: &mut i64,
    player: &PlayerState,
    actor_changed: bool,
    storage_url: &str,
    prepared: Vec<PreparedRemoteTeammateMutation>,
) -> Result<Vec<RemoteTeammatePlayerPublication>> {
    if prepared.is_empty() {
        return Ok(Vec::new());
    }
    let save_result = crate::runtime::storage_in_place(|| -> Result<Vec<i64>> {
        let mut rows = Vec::with_capacity(prepared.len() + usize::from(actor_changed));
        if actor_changed {
            rows.push((account, *revision, player));
        }
        for prepared in &prepared {
            rows.push((
                prepared.proposal.target_account.as_str(),
                prepared.proposal.target_revision,
                &prepared.proposal.target,
            ));
        }
        db::save_players_if_revisions(storage_url, &rows)
    });
    let revisions = match save_result {
        Ok(revisions) => revisions,
        Err(error) => {
            reject_remote_teammate_mutation_proposals(prepared);
            return Err(error);
        }
    };
    anyhow::ensure!(
        revisions.len() == prepared.len() + usize::from(actor_changed),
        "atomic teammate mutation save returned an incomplete revision set"
    );
    let mut revisions = revisions.into_iter();
    if actor_changed {
        *revision = revisions
            .next()
            .expect("validated atomic teammate mutation actor revision");
    }
    let publications = prepared
        .iter()
        .filter(|prepared| prepared.proposal.publish_player_state)
        .map(|prepared| RemoteTeammatePlayerPublication {
            player: prepared.proposal.target.clone(),
        })
        .collect();
    for (prepared, target_revision) in prepared.into_iter().zip(revisions) {
        let _ = prepared.proposal.commit.send(Some(target_revision));
    }
    Ok(publications)
}

async fn prepare_remote_client_team_variable_intents(
    actor: &PlayerState,
    world: &SharedWorld,
    intents: Vec<crate::task_ir::TaskRemoteClientTeamVariableIntent>,
) -> Result<Vec<PreparedRemoteClientTeamVariable>> {
    let mut batches = Vec::<RemoteClientTeamVariableBatch>::new();
    for intent in intents {
        if intent.target_name == actor.name {
            continue;
        }
        if let Some(batch) = batches
            .iter_mut()
            .find(|batch| batch.target_name == intent.target_name)
        {
            anyhow::ensure!(
                batch.actor_map == intent.actor_map && batch.party_id == intent.party_id,
                "one client team-variable advance resolved conflicting target contexts"
            );
            batch.variables.push((intent.name, intent.value));
        } else {
            batches.push(RemoteClientTeamVariableBatch {
                target_name: intent.target_name,
                actor_map: intent.actor_map,
                party_id: intent.party_id,
                variables: vec![(intent.name, intent.value)],
            });
        }
    }

    let mut prepared = Vec::with_capacity(batches.len());
    for batch in batches {
        let (sender, expected_account) = {
            let world = world.lock().await;
            let sender = world
                .online
                .contains_key(&batch.target_name)
                .then(|| world.mailboxes.remote_recall.address(&batch.target_name))
                .flatten();
            let account = world
                .process_player_account(&batch.target_name)
                .map(str::to_string);
            (sender, account)
        };
        let (Some(sender), Some(expected_account)) = (sender, expected_account) else {
            continue;
        };

        let (proposal_tx, proposal_rx) = tokio::sync::oneshot::channel();
        let request = crate::world::RemoteClientTeamVariableRequest {
            actor_name: actor.name.clone(),
            actor_map: batch.actor_map,
            party_id: batch.party_id,
            variables: batch.variables,
            response: proposal_tx,
        };
        if sender
            .send(crate::world::RemoteRecallSessionEvent::PrepareClientTeamVariable(request))
            .is_err()
        {
            continue;
        }
        let proposal = match tokio::time::timeout(Duration::from_secs(5), proposal_rx).await {
            Ok(Ok(Ok(proposal))) => proposal,
            Ok(Ok(Err(message))) if message.is_empty() => continue,
            Ok(Ok(Err(message))) => {
                reject_remote_client_team_variable_proposals(prepared);
                anyhow::bail!("remote client team variable rejected: {message}");
            }
            Ok(Err(_)) | Err(_) => continue,
        };
        if proposal.target_name != batch.target_name || proposal.target_account != expected_account
        {
            let _ = proposal.commit.send(false);
            reject_remote_client_team_variable_proposals(prepared);
            anyhow::bail!("remote client team variable returned an invalid owner proposal");
        }
        prepared.push(PreparedRemoteClientTeamVariable { proposal });
    }
    Ok(prepared)
}

fn reject_remote_client_team_variable_proposals(prepared: Vec<PreparedRemoteClientTeamVariable>) {
    for prepared in prepared {
        let _ = prepared.proposal.commit.send(false);
    }
}

fn commit_remote_client_team_variable_proposals(
    account: &str,
    revision: &mut i64,
    player: &PlayerState,
    actor_changed: bool,
    storage_url: &str,
    prepared: Vec<PreparedRemoteClientTeamVariable>,
) -> Result<()> {
    if prepared.is_empty() {
        return Ok(());
    }
    if actor_changed {
        let save_result = crate::runtime::storage_in_place(|| -> Result<i64> {
            db::save_player_if_revision(storage_url, account, *revision, player)
        });
        match save_result {
            Ok(next_revision) => *revision = next_revision,
            Err(error) => {
                reject_remote_client_team_variable_proposals(prepared);
                return Err(error);
            }
        }
    }
    for prepared in prepared {
        let _ = prepared.proposal.commit.send(true);
    }
    Ok(())
}

async fn prepare_global_item_intents(
    actor: &PlayerState,
    world: &SharedWorld,
    intents: &[crate::task_ir::TaskGlobalItemIntent],
) -> Result<Vec<PreparedGlobalItem>> {
    // Every authenticated command shares the same finalizer, but only a
    // GiveItemToAll advance may require the accepted-connection owner set.
    // Avoid imposing that cross-owner invariant on unrelated local commands.
    if intents.is_empty() {
        return Ok(Vec::new());
    }

    #[derive(Debug)]
    struct Batch {
        target_name: String,
        expected_account: String,
        sender: crate::world::mailboxes::Address<crate::world::RemoteRecallSessionEvent>,
        owner_scope: crate::task_ir::TaskGlobalItemOwnerScope,
        expected_connected: bool,
        operations: Vec<crate::task_ir::TaskGlobalItemOperation>,
        positions: Vec<(usize, usize)>,
    }

    let mut batches = Vec::<Batch>::new();
    {
        let mut world = world.lock().await;
        for (intent_index, intent) in intents.iter().enumerate() {
            anyhow::ensure!(
                intent.actor_name == actor.name,
                "global item intent actor changed inside one authenticated command"
            );
            let owners = match &intent.owner_scope {
                crate::task_ir::TaskGlobalItemOwnerScope::AcceptedConnections => world
                    .source_connected_player_owners()?
                    .into_iter()
                    .map(|owner| (owner.name, owner.account, owner.sender, true))
                    .collect::<Vec<_>>(),
                crate::task_ir::TaskGlobalItemOwnerScope::MapPlayers { map_id } => world
                    .source_map_player_owners(map_id)?
                    .into_iter()
                    .map(|owner| (owner.name, owner.account, owner.sender, owner.connected))
                    .collect::<Vec<_>>(),
            };
            let mut seen = HashSet::new();
            for (recipient_index, recipient) in intent.recipients.iter().enumerate() {
                anyhow::ensure!(
                    seen.insert(&recipient.name),
                    "global item intent repeats source recipient '{}'",
                    recipient.name
                );
                if recipient.name == actor.name {
                    continue;
                }
                let owner = owners
                    .iter()
                    .find(|(name, _, _, _)| name == &recipient.name)
                    .ok_or_else(|| {
                        anyhow::anyhow!(
                            "global item recipient '{}' left before transaction prepare",
                            recipient.name
                        )
                    })?;
                anyhow::ensure!(
                    owner.3 == recipient.connected,
                    "global item recipient '{}' connection state changed",
                    recipient.name
                );
                let operation = crate::task_ir::TaskGlobalItemOperation {
                    grant: recipient.receive.then(|| intent.grant.clone()),
                    full_message: (!recipient.receive).then(|| xlqy3_shared::tr!("物品栏已满").to_string()),
                };
                if let Some(batch) = batches
                    .iter_mut()
                    .find(|batch| batch.target_name == recipient.name)
                {
                    anyhow::ensure!(
                        batch.expected_account == owner.1
                            && batch.owner_scope == intent.owner_scope
                            && batch.expected_connected == recipient.connected,
                        "global item recipient ownership changed during one transaction"
                    );
                    batch.operations.push(operation);
                    batch.positions.push((intent_index, recipient_index));
                } else {
                    batches.push(Batch {
                        target_name: recipient.name.clone(),
                        expected_account: owner.1.clone(),
                        sender: owner.2.clone(),
                        owner_scope: intent.owner_scope.clone(),
                        expected_connected: recipient.connected,
                        operations: vec![operation],
                        positions: vec![(intent_index, recipient_index)],
                    });
                }
            }
        }
    }

    let mut pending = Vec::with_capacity(batches.len());
    for batch in batches {
        let expected_save_required = batch
            .operations
            .iter()
            .any(|operation| operation.grant.is_some());
        let (response, receive) = tokio::sync::oneshot::channel();
        let request = crate::world::GlobalItemRequest {
            owner_scope: batch.owner_scope,
            expected_connected: batch.expected_connected,
            operations: batch.operations,
            response,
        };
        if batch
            .sender
            .send(crate::world::RemoteRecallSessionEvent::PrepareGlobalItem(
                request,
            ))
            .is_err()
        {
            anyhow::bail!(
                "global item owner channel closed for '{}'",
                batch.target_name
            );
        }
        pending.push((
            batch.target_name,
            batch.expected_account,
            batch.positions,
            expected_save_required,
            receive,
        ));
    }

    let mut prepared = Vec::with_capacity(pending.len());
    for (expected_name, expected_account, positions, expected_save_required, receive) in pending {
        let proposal = match tokio::time::timeout(Duration::from_secs(5), receive).await {
            Ok(Ok(Ok(proposal))) => proposal,
            Ok(Ok(Err(message))) => {
                reject_global_item_proposals(prepared);
                anyhow::bail!(
                    "global item owner '{expected_name}' rejected the transaction: {message}"
                );
            }
            Ok(Err(_)) => {
                reject_global_item_proposals(prepared);
                anyhow::bail!("global item owner response closed for '{expected_name}'");
            }
            Err(_) => {
                reject_global_item_proposals(prepared);
                anyhow::bail!("global item owner timed out for '{expected_name}'");
            }
        };
        let valid = proposal.target.name == expected_name
            && proposal.target_account == expected_account
            && proposal.target_revision >= 0
            && proposal.save_required == expected_save_required
            && proposal.audits.len() == positions.len();
        if !valid {
            let _ = proposal.commit.send(None);
            reject_global_item_proposals(prepared);
            anyhow::bail!("global item owner returned an invalid proposal for '{expected_name}'");
        }
        prepared.push(PreparedGlobalItem {
            proposal,
            positions,
        });
    }
    Ok(prepared)
}

fn global_item_audit_actions(
    intents: &[crate::task_ir::TaskGlobalItemIntent],
    prepared: &[PreparedGlobalItem],
) -> Result<Vec<crate::task_ir::TaskWorldAction>> {
    let mut actions = Vec::new();
    for (intent_index, intent) in intents.iter().enumerate() {
        for (recipient_index, recipient) in intent.recipients.iter().enumerate() {
            if !recipient.receive {
                continue;
            }
            let audit = if recipient.name == intent.actor_name {
                intent.actor_audit.clone()
            } else {
                let batch = prepared
                    .iter()
                    .find(|batch| batch.proposal.target.name == recipient.name)
                    .ok_or_else(|| {
                        anyhow::anyhow!(
                            "prepared global item recipient '{}' is missing",
                            recipient.name
                        )
                    })?;
                let grant_index = batch
                    .positions
                    .iter()
                    .position(|position| *position == (intent_index, recipient_index))
                    .ok_or_else(|| {
                        anyhow::anyhow!(
                            "prepared global item audit position is missing for '{}'",
                            recipient.name
                        )
                    })?;
                batch.proposal.audits[grant_index].clone()
            };
            if let Some(audit) = audit {
                actions.push(crate::task_ir::TaskWorldAction::AuditLog {
                    category: audit.category,
                    actor: audit.actor,
                    text: audit.text,
                });
            }
        }
    }
    Ok(actions)
}

fn reject_global_item_proposals(prepared: Vec<PreparedGlobalItem>) {
    for prepared in prepared {
        let _ = prepared.proposal.commit.send(None);
    }
}

fn commit_global_item_proposals(
    account: &str,
    revision: &mut i64,
    player: &PlayerState,
    actor_changed: bool,
    storage_url: &str,
    prepared: Vec<PreparedGlobalItem>,
) -> Result<()> {
    if prepared.is_empty() {
        return Ok(());
    }
    let changed_target_count = prepared
        .iter()
        .filter(|prepared| prepared.proposal.save_required)
        .count();
    let save_result = crate::runtime::storage_in_place(|| -> Result<Vec<i64>> {
        let mut rows = Vec::with_capacity(changed_target_count + usize::from(actor_changed));
        if actor_changed {
            rows.push((account, *revision, player));
        }
        for prepared in &prepared {
            if prepared.proposal.save_required {
                rows.push((
                    prepared.proposal.target_account.as_str(),
                    prepared.proposal.target_revision,
                    &prepared.proposal.target,
                ));
            }
        }
        db::save_players_if_revisions(storage_url, &rows)
    });
    let revisions = match save_result {
        Ok(revisions) => revisions,
        Err(error) => {
            reject_global_item_proposals(prepared);
            return Err(error);
        }
    };
    anyhow::ensure!(
        revisions.len() == changed_target_count + usize::from(actor_changed),
        "atomic global item save returned an incomplete revision set"
    );
    let mut revisions = revisions.into_iter();
    if actor_changed {
        *revision = revisions
            .next()
            .expect("validated atomic global item actor revision");
    }
    for prepared in prepared {
        let target_revision = if prepared.proposal.save_required {
            revisions
                .next()
                .expect("validated changed global item target revision")
        } else {
            prepared.proposal.target_revision
        };
        let _ = prepared.proposal.commit.send(Some(target_revision));
    }
    Ok(())
}

impl TaskWorldPublication {
    async fn publish(self, world: &SharedWorld) {
        world.lock().await.publish_task_world_actions(self.actions);
    }
}

impl PlayerIdentityPublication {
    async fn publish(self, world: &SharedWorld) {
        world.lock().await.publish_player_identity_rename(
            &self.old_name,
            &self.new_name,
            self.player.as_ref(),
        );
    }
}

impl TaskDialoguePublication {
    fn synchronize_durable_variables(&mut self, player: &PlayerState) {
        let durable = source_client_variables(player);
        self.client_variables
            .extend(durable.iter().map(|(name, value)| (name.clone(), *value)));
        if let Some(dialogue) = self.after.as_mut() {
            for (name, value) in durable {
                dialogue.apply_remote_client_task_variable(
                    &name,
                    i32::try_from(value).expect("durable source variable is an i32"),
                );
            }
        }
    }

    async fn rollback(&self, world: &SharedWorld) {
        let mut world = world.lock().await;
        world.task_dialogues.remove(&self.player_name);
        if let Some(dialogue) = &self.before {
            world
                .task_dialogues
                .insert(self.player_name.clone(), dialogue.clone());
        }
    }

    async fn publish(self, world: &SharedWorld) {
        let mut world = world.lock().await;
        world.task_dialogues.remove(&self.player_name);
        if world.character_sessions.contains_key(&self.player_name) {
            world
                .client_script_variables
                .insert(self.player_name.clone(), self.client_variables);
            if let Some(active) = world.character_sessions.get_mut(&self.player_name) {
                active.screen_fade = self.screen_fade;
                active.dialogue_selection = self.compact_selection;
            }
        }
        if let Some(dialogue) = self.after {
            world.task_dialogues.insert(self.player_name, dialogue);
        }
    }
}

impl PlayerStatePublication {
    async fn publish(self, before: &PlayerState, world: &SharedWorld) {
        let mut world = world.lock().await;
        // Only fields present in the nearby-player projection are public.
        // Inventory, gold, numen, task data, and automatic-recovery reserves
        // remain actor-private; life/stat/appearance changes still publish.
        // Compare against the command's pre-mutation actor, not `World::online`:
        // the durable commit installs the new online copy before publications
        // run, so consulting it here suppresses the exact observer transition
        // this publication is responsible for (for example, starting a stall).
        let observer_changed =
            player_observer_projection_changed(before, &self.player, &world.data);
        tracing::debug!(
            player = %self.player.name,
            before_on_sale = before.on_sale,
            after_on_sale = self.player.on_sale,
            observer_changed,
            "committing nearby-player projection"
        );
        if world.online.contains_key(&self.player.name) {
            world
                .online
                .insert(self.player.name.clone(), self.player.clone());
            world.sync_owned_pet(&self.player);
        }
        let team_update = world.sync_party_player_projection(&self.player);
        if observer_changed {
            if let Some(map) = world.maps.get(&self.player.map) {
                map.broadcast(S2cMsg::NpcChanged {
                    npc: crate::world::player_view(&self.player, &world.data),
                });
            }
        }
        if let Some(team_update) = team_update {
            publish_private_team_message(&world, "", &team_update);
        }
    }
}

fn player_observer_projection_changed(
    before: &PlayerState,
    after: &PlayerState,
    data: &crate::world::GameData,
) -> bool {
    crate::world::player_view(before, data) != crate::world::player_view(after, data)
}

#[cfg(test)]
#[test]
fn observer_projection_detects_vending_but_not_private_economy_changes() {
    // Arrange
    let before = PlayerState {
        name: "摊主甲".into(),
        ..PlayerState::default()
    };
    let mut vending = before.clone();
    vending.on_sale = true;
    vending.sale_ad = "好货".into();
    let mut private_inventory = before.clone();
    private_inventory.gold = 9_999;
    let world = crate::world::World::new(
        Default::default(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        Default::default(),
    );

    // Act
    let vending_changed = player_observer_projection_changed(&before, &vending, &world.data);
    let private_inventory_changed =
        player_observer_projection_changed(&before, &private_inventory, &world.data);

    // Assert
    assert!(vending_changed);
    assert!(!private_inventory_changed);
}

impl RemoteTeammatePlayerPublication {
    async fn publish(self, world: &SharedWorld) {
        let mut world = world.lock().await;
        // Never resurrect a target which disconnected after the atomic save.
        // While it remains online, install the committed owner proposal and
        // emit the source body-change packet even when the appearance word was
        // already identical.
        if !world.online.contains_key(&self.player.name) {
            return;
        }
        world
            .online
            .insert(self.player.name.clone(), self.player.clone());
        world.sync_owned_pet(&self.player);
        let team_update = world.sync_party_player_projection(&self.player);
        if let Some(map) = world.maps.get(&self.player.map) {
            map.broadcast(S2cMsg::NpcChanged {
                npc: crate::world::player_view(&self.player, &world.data),
            });
        }
        if let Some(team_update) = team_update {
            publish_private_team_message(&world, "", &team_update);
        }
    }
}

async fn rollback_source_script_state(
    world: &SharedWorld,
    before: Option<&crate::death_scripts::SourceScriptState>,
    drops_before: Option<&crate::loot::SourceDropCatalogue>,
) {
    if before.is_some() || drops_before.is_some() {
        let mut world = world.lock().await;
        if let Some(before) = before {
            world.source_death_scripts.restore_state(before.clone());
        }
        if let Some(before) = drops_before {
            world.source_drops = before.clone();
        }
    }
}

impl FloorPickupPublication {
    async fn rollback(&self, world: &SharedWorld) {
        let mut world = world.lock().await;
        let Some(map) = world.maps.get_mut(&self.map_id) else {
            return;
        };
        if !map.floor_items.iter().any(|item| item.id == self.item.id) {
            map.floor_items
                .insert(self.index.min(map.floor_items.len()), self.item.clone());
        }
    }

    async fn publish(self, world: &SharedWorld) {
        let world = world.lock().await;
        if let Some(map) = world.maps.get(&self.map_id) {
            map.broadcast(self.action);
            map.broadcast(S2cMsg::FloorItem {
                item: crate::world::floor_item_view(&self.item),
                appeared: false,
            });
        }
    }
}

impl TeleportPublication {
    async fn publish(self, world: &SharedWorld) {
        let mut world = world.lock().await;
        let departed = S2cMsg::NpcDespawned {
            id: crate::world::player_entity_id(&self.player.name),
        };
        world.publish_distant_team_actor_event(&self.old_player, &departed);
        if let Some(map) = world.maps.get(&self.old_map) {
            map.broadcast(self.action);
            map.broadcast(departed);
        }
        if world.online.contains_key(&self.player.name) {
            world
                .online
                .insert(self.player.name.clone(), self.player.clone());
            world.publish_friend_status(&self.player.name);
        }
        let team_update = world.sync_party_player_projection(&self.player);
        if let Some(map) = world.maps.get(&self.player.map) {
            map.broadcast(S2cMsg::NpcSpawned {
                npc: crate::world::player_view(&self.player, &world.data),
            });
        }
        world.publish_distant_team_actor_event(
            &self.player,
            &S2cMsg::NpcSpawned {
                npc: crate::world::player_view(&self.player, &world.data),
            },
        );
        if let Some(team_update) = team_update {
            publish_private_team_message(&world, "", &team_update);
        }
        world.sync_owned_pet(&self.player);
        world.transition_owned_summon(
            &self.player.name,
            &self.player.map,
            self.player.x,
            self.player.y,
            self.player.move_direction,
        );
    }
}

enum AuthenticatedInput {
    Client(xlqy3_shared::models::C2sMsg),
    Assistant(xlqy3_shared::models::C2sMsg),
    AssistantExchangeScript(&'static str),
    SourceSleep,
    ScreenFadeDeadline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommandOrigin {
    Client,
    Assistant,
}

async fn write_private_system_text(writer: &mut Out, text: &str) -> Result<()> {
    writer.push(Outgoing::Message(S2cMsg::Chat {
        channel: xlqy3_shared::chat_channel::SYSTEM,
        from: String::new(),
        to: String::new(),
        text: text.to_string(),
    }));
    Ok(())
}

/// Deliver one accepted selected-client chat line without exposing scoped
/// channels to map observers. Windows sends only to other links because the
/// client paints its own line immediately; the web client instead receives
/// one authoritative direct echo after recipient routing succeeds.
async fn deliver_source_chat(
    player: &PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    channel: u8,
    text: String,
    to: String,
) -> Result<()> {
    // Every source channel handler silently drops while FLAG_FORBID is active.
    if crate::source_flags::active(player, crate::source_flags::FORBID_CHAT) {
        return Ok(());
    }

    let message = S2cMsg::Chat {
        channel,
        from: player.name.clone(),
        to,
        text,
    };
    let private_target = match &message {
        S2cMsg::Chat { to, .. } => to.as_str(),
        _ => unreachable!("constructed source chat message"),
    };
    let delivery = {
        let world = world.lock().await;
        match world.source_chat_route(player, channel, private_target) {
            crate::world::SourceChatRoute::Recipients(names) => Ok(names
                .into_iter()
                .filter_map(|name| world.mailboxes.messages.address(&name))
                .collect::<Vec<_>>()),
            crate::world::SourceChatRoute::Unavailable(reason) => Err(reason),
        }
    };

    let recipients = match delivery {
        Ok(recipients) => recipients,
        Err(reason) => {
            writer.push(Outgoing::Message(S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text: reason.to_string(),
            }));
            return Ok(());
        }
    };

    let expected_private_recipient =
        channel == xlqy3_shared::chat_channel::PRIVATE && !recipients.is_empty();
    let mut delivered = false;
    for recipient in recipients {
        delivered |= recipient.send(message.clone()).is_ok();
    }
    if expected_private_recipient && !delivered {
        writer.push(Outgoing::Message(S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: xlqy3_shared::tr!("私聊对象不在线").into(),
        }));
        return Ok(());
    }

    writer.push(Outgoing::Message(message));
    Ok(())
}

/// Validate and stage the explicit connected → managed handoff.
///
/// The current milestone keeps the actor only inside this process. The
/// existing process-memory revision store still commits the connected
/// snapshot first so a failed transition leaves the socket attached.
/// A 离线托管 refusal keeps the link like the source (GS:16244-16247), and
/// the typed rejected result lets the client clear its pending logout
/// instead of timing out and disconnecting.
async fn refuse_trust_manage(player: &PlayerState, writer: &mut Out, text: &str) -> Result<()> {
    write_private_system_text(writer, text).await?;
    writer.push(Outgoing::Message(rejected_player_action(
        player,
        ActionKind::TrustManage,
        &crate::world::player_entity_id(&player.name),
        xlqy3_shared::tr!("离线托管"),
        TRUST_MANAGE_REFUSED,
    )));
    Ok(())
}

/// Reason code of the typed 离线托管 refusal.
pub(crate) const TRUST_MANAGE_REFUSED: &str = "trust-manage-refused";

pub(crate) async fn request_trust_manage(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
) -> Result<()> {
    if player.level < 20 {
        return refuse_trust_manage(player, writer, xlqy3_shared::tr!("等级不到20级不能离线托管")).await;
    }
    if player.manage_time_seconds <= 0 {
        return refuse_trust_manage(player, writer, xlqy3_shared::tr!("没有托管时间无法离线托管")).await;
    }
    let map_allowed = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            world
                .maps
                .get(&player.map)
                .is_some_and(|map| map.pk_mode < 2)
                && !world
                    .data
                    .source_portals
                    .trust_manage_map_file_blocked(&player.map)
        })
    })
    .await;
    if !map_allowed {
        return refuse_trust_manage(player, writer, xlqy3_shared::tr!("当前地图不能离线托管")).await;
    }

    let before = player.clone();
    if player.inventory.cursor.is_some() && !player.inventory.recover_source_cursor_into_bag() {
        return refuse_trust_manage(player, writer, xlqy3_shared::tr!("离线托管失败")).await;
    }
    clear_basic_attack(player);
    cancel_pending_skill_cast(player);
    player.move_running = false;
    player.entity_state = EntityState::Stand;
    let save_result = crate::runtime::storage_in_place(|| -> Result<i64> {
        db::save_player_if_revision(storage_url, account, *revision, player)
    });
    let next_revision = match save_result {
        Ok(revision) => revision,
        Err(error) => {
            restore_authenticated_player(player, &before, world).await;
            tracing::warn!(
                character = %before.name,
                %error,
                "offline-trust entry snapshot failed; retaining connected owner"
            );
            return refuse_trust_manage(player, writer, xlqy3_shared::tr!("离线托管失败")).await;
        }
    };
    *revision = next_revision;
    player.trust_manage_requested = true;
    let mut world = world.lock().await;
    if world.character_sessions.contains_key(&player.name) {
        world.online.insert(player.name.clone(), player.clone());
    }
    Ok(())
}

pub async fn handle_authenticated_msg(
    msg: xlqy3_shared::models::C2sMsg,
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    if assistant_control::is_toggle(&msg) {
        return Box::pin(assistant_control::handle(
            msg,
            account,
            revision,
            player,
            world,
            storage_url,
            writer,
            map_rx,
            visibility,
        ))
        .await;
    }
    if matches!(msg, xlqy3_shared::models::C2sMsg::TrustManage) {
        if world
            .lock()
            .await
            .direct_trade_by_player
            .contains_key(&player.name)
        {
            return refuse_trust_manage(player, writer, xlqy3_shared::tr!("交易进行中，不能离线托管。")).await;
        }
        return request_trust_manage(account, revision, player, world, storage_url, writer).await;
    }
    // `handle_authenticated_input` intentionally owns the complete command
    // transaction surface and is therefore a very large async state machine.
    // Keep it on the heap so each socket/test caller does not need that full
    // state machine on its thread stack.
    Box::pin(handle_authenticated_input(
        AuthenticatedInput::Client(msg),
        account,
        revision,
        player,
        world,
        storage_url,
        writer,
        map_rx,
        visibility,
    ))
    .await
}

pub(crate) async fn handle_source_sleep_timer(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    // This is the same complete transactional state machine used by ordinary
    // authenticated input. Keep it behind the same heap boundary so merely
    // enabling a pending source Sleep timer does not embed that large future
    // in every socket session's `tokio::select!` stack frame.
    Box::pin(handle_authenticated_input(
        AuthenticatedInput::SourceSleep,
        account,
        revision,
        player,
        world,
        storage_url,
        writer,
        map_rx,
        visibility,
    ))
    .await
}

pub(crate) async fn handle_screen_fade_timer(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    // Screen-fade continuation shares the large authenticated transaction
    // machine too. Boxing it here keeps the rare task continuation from
    // inflating every unrelated connection future on the runtime stack.
    Box::pin(handle_authenticated_input(
        AuthenticatedInput::ScreenFadeDeadline,
        account,
        revision,
        player,
        world,
        storage_url,
        writer,
        map_rx,
        visibility,
    ))
    .await
}

async fn handle_assistant_command(
    msg: xlqy3_shared::models::C2sMsg,
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
) -> Result<Out> {
    let owner_pose = assistant_meditation::OwnerPose::for_command(&msg);
    let mut response = Out::new();
    Box::pin(handle_authenticated_input(
        AuthenticatedInput::Assistant(msg),
        account,
        revision,
        player,
        world,
        storage_url,
        &mut response,
        map_rx,
        visibility,
    ))
    .await?;
    if let Some(message) = owner_pose.and_then(|pose| pose.confirmed(player)) {
        response.push(Outgoing::Message(message));
    }
    Ok(response)
}

fn assistant_action_was_accepted(response: &Out, action_id: u64) -> bool {
    outgoing::game_messages(response)
        .into_iter()
        .any(|message| {
            matches!(
                message,
                S2cMsg::ActionResult {
                    result,
                    client_action_id,
                    ..
                } if (client_action_id == action_id || client_action_id == 0)
                    && result != ActionResultKind::Rejected
            )
        })
}

/// Apply the original server's reciprocal ordinary-friend update without
/// mutating another live session's cached player behind its back.  Online
/// pairs commit both rows atomically; an offline delete retains the source
/// behavior and removes only the initiating player's row.
async fn commit_friend_mutation(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    target_name: &str,
    present: bool,
) -> Result<bool> {
    let (sender, expected_account) = {
        let world = world.lock().await;
        (
            world.mailboxes.remote_recall.address(target_name),
            world
                .process_player_account(target_name)
                .map(str::to_string),
        )
    };
    let (Some(sender), Some(expected_account)) = (sender, expected_account) else {
        if present {
            return Ok(false);
        }
        set_ordinary_friend(player, target_name, false);
        let mut world = world.lock().await;
        world.online.insert(player.name.clone(), player.clone());
        world.snapshot_player_nonblocking(account, revision, player);
        return Ok(true);
    };

    let (response, receive) = tokio::sync::oneshot::channel();
    sender
        .send(
            crate::world::RemoteRecallSessionEvent::PrepareFriendMutation(
                crate::world::FriendMutationRequest {
                    actor_name: player.name.clone(),
                    present,
                    response,
                },
            ),
        )
        .map_err(|_| anyhow::anyhow!("friend owner channel closed"))?;
    let proposal = tokio::time::timeout(Duration::from_secs(5), receive)
        .await
        .map_err(|_| anyhow::anyhow!("friend owner proposal timed out"))?
        .map_err(|_| anyhow::anyhow!("friend owner proposal channel closed"))?
        .map_err(anyhow::Error::msg)?;
    let relation_matches = proposal
        .target
        .friends
        .iter()
        .any(|name| name == &player.name)
        == present;
    if proposal.target.name != target_name
        || proposal.target_account != expected_account
        || proposal.target_revision < 0
        || !relation_matches
    {
        let _ = proposal.commit.send(None);
        anyhow::bail!("friend owner returned an invalid proposal");
    }

    let mut actor = player.clone();
    if present {
        if !actor.friends.iter().any(|name| name == target_name) {
            if actor.friends.len() >= 100 {
                let _ = proposal.commit.send(None);
                return Ok(false);
            }
        }
        set_ordinary_friend(&mut actor, target_name, true);
    } else {
        set_ordinary_friend(&mut actor, target_name, false);
    }
    let save = crate::runtime::storage_in_place(|| {
        db::save_two_players_if_revisions(
            storage_url,
            account,
            *revision,
            &actor,
            &proposal.target_account,
            proposal.target_revision,
            &proposal.target,
        )
    });
    let (actor_revision, target_revision) = match save {
        Ok(revisions) => revisions,
        Err(error) => {
            let _ = proposal.commit.send(None);
            return Err(error);
        }
    };
    *player = actor;
    *revision = actor_revision;
    let _ = proposal.commit.send(Some(target_revision));
    world
        .lock()
        .await
        .online
        .insert(player.name.clone(), player.clone());
    Ok(true)
}

async fn handle_authoritative_friend_command(
    command: C2sMsg,
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
) -> Result<()> {
    match command {
        C2sMsg::FriendDecision { requester, accept } => {
            let requester = requester.trim().to_string();
            let (requester_sender, valid) = {
                let mut world = world.lock().await;
                let valid = world
                    .pending_friend_invites
                    .get(&player.name)
                    .is_some_and(|value| value == &requester);
                if valid {
                    world.pending_friend_invites.remove(&player.name);
                }
                (
                    valid
                        .then(|| world.mailboxes.messages.address(&requester))
                        .flatten(),
                    valid,
                )
            };
            let accepted = valid
                && accept
                && commit_friend_mutation(
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    &requester,
                    true,
                )
                .await?;
            send!(
                writer,
                S2cMsg::FriendInvitation {
                    requester: requester.clone(),
                    active: false,
                }
            );
            if let Some(sender) = requester_sender {
                let _ = sender.send(xlqy3_shared::chat_channel::system_text(if accepted {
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
                    xlqy3_shared::chat_channel::system_text(xlqy3_shared::tr!(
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
                commit_friend_mutation(account, revision, player, world, storage_url, &name, false)
                    .await?;
            }
            let list = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    if removed {
                        // DelSpcFriend (GameMain.cpp:10307-10316) pushes 删除好友
                        // to the online friend, whose client logs DelFriend.
                        world.mailboxes.messages.post(
                            &name,
                            xlqy3_shared::chat_channel::system_text(xlqy3_shared::tr!(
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
                    xlqy3_shared::chat_channel::system_text(xlqy3_shared::tr!(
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

#[cfg(test)]
#[test]
fn assistant_action_correlation_reads_typed_flatbuffer_frames() {
    let accepted = S2cMsg::ActionResult {
        kind: ActionKind::Skill,
        result: ActionResultKind::Accepted,
        actor_id: "player/助手测试".into(),
        target_id: "npc/强盗".into(),
        ability: "雷啸千里".into(),
        actor_x: 100,
        actor_y: 200,
        target_x: 300,
        target_y: 400,
        direction: 3,
        damage: 0,
        target_life: 100,
        target_life_max: 100,
        critical: false,
        item_name: String::new(),
        quantity: 0,
        map_id: "武夷山".into(),
        reason: String::new(),
        skill_id: "skill/雷啸千里".into(),
        client_action_id: 77,
    };
    assert!(assistant_action_was_accepted(
        &one(Outgoing::Encoded(xlqy3_shared::encode::encode_s2c(&accepted))),
        77
    ));
    let mut rejected = accepted.clone();
    let S2cMsg::ActionResult { result, reason, .. } = &mut rejected else {
        unreachable!("constructed action result")
    };
    *result = ActionResultKind::Rejected;
    *reason = "cooldown".into();
    assert!(!assistant_action_was_accepted(
        &one(Outgoing::Encoded(xlqy3_shared::encode::encode_s2c(&rejected))),
        77,
    ));

    fn one(outgoing: Outgoing) -> Out {
        let mut out = Out::new();
        out.push(outgoing);
        out
    }
}

pub(crate) async fn handle_assistant_tick(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    // Every WebSocket session uses this callback, including idle runs.
    // Drain committed peer/timer receipts before any Run/Stop-sensitive work.
    let receipts = world_job::run(world, player, |w, job_player| {
        world_job::with_player(w, job_player, |w, player| {
            let receipts = assistant_statistics::drain_receipts(player, &mut *w);
            if receipts.statistics_changed {
                w.snapshot_player_nonblocking(account, revision, player);
            }
            receipts
        })
    })
    .await;
    receipts.deliver(writer).await?;
    let now_ms = world.lock().await.simulation_clock.unix_time_ms();
    let source_callback = assistant_medicine::tick(
        account,
        revision,
        player,
        world,
        storage_url,
        writer,
        map_rx,
        visibility,
        now_ms,
    )
    .await?;
    if let Some(callback_counter) = source_callback {
        assistant_maintenance::execute(
            account,
            revision,
            player,
            world,
            storage_url,
            writer,
            map_rx,
            visibility,
            callback_counter,
        )
        .await?;
    }
    // In the source frame GameMain::OnTimerEvent (and Assistant::MainLoop)
    // precedes KmNpc::Activate/OnRun. Snapshot the exchange range before this
    // session tick advances its retained route: entering the rectangle later
    // in this same callback cannot retroactively send the exchange script.
    let exchange_outside_at_source_callback = if source_callback.is_some() {
        let w = world.lock().await;
        w.assistant_exchanges
            .get(&player.name)
            .is_some_and(|exchange| {
                !assistant_exchange::at_exchange_point(
                    player,
                    assistant_exchange::spec(exchange.kind).destination,
                )
            })
    } else {
        false
    };
    let exchange_run_issued_before_navigation = if source_callback.is_some() {
        assistant_exchange::before_navigation_callback(player, world, now_ms).await
    } else {
        false
    };
    let active = world_job::run(world, player, |w, job_player| {
        world_job::with_player(w, job_player, |w, player| {
            w.assistant_navigations.contains_key(&player.name)
                || w.assistant_exchanges.contains_key(&player.name)
                || w.assistant_runtimes
                    .get(&player.name)
                    .is_some_and(|runtime| runtime.phase != crate::assistant::Phase::Idle)
        })
    })
    .await;
    if !active {
        // The callback has already run AutoEatItem and observed Running=false.
        // Starting later at this same timestamp must not replay that callback.
        if let Some(runtime) = world.lock().await.assistant_runtimes.get_mut(&player.name) {
            runtime.take_main_loop_callback(now_ms);
        }
        return Ok(());
    }
    let mut direct_messages = Vec::new();
    let mut moved = false;

    {
        let mut port = assistant_cast::SessionPort {
            account,
            revision,
            player,
            world,
            storage_url,
            map_rx,
            visibility,
            response: Out::new(),
        };
        assistant_motion::interrupt(&mut port, now_ms).await?;
        crate::session::outgoing::push_batch(writer, &mut port.response);
    }

    {
        let mut w = world.lock().await;
        if let Some(mut navigation) = w.assistant_navigations.remove(&player.name) {
            let advance = crate::assistant::advance_navigation_visible(
                &mut navigation,
                player,
                &w,
                visibility,
                now_ms,
            );
            if navigation.presentation_replan.is_some() {
                w.next_assistant_movement_id = w
                    .next_assistant_movement_id
                    .max(navigation.movement_id)
                    .saturating_add(1)
                    .max(1);
                let movement_id = w.next_assistant_movement_id;
                if let Some(messages) =
                    crate::assistant::motion_replanned(&mut navigation, player, movement_id)
                {
                    direct_messages.extend(messages);
                }
            }
            moved = (player.x, player.y)
                != w.online
                    .get(&player.name)
                    .map(|online| (online.x, online.y))
                    .unwrap_or((player.x, player.y));
            match advance {
                crate::assistant::NavigationAdvance::Progress => {
                    w.assistant_navigations
                        .insert(player.name.clone(), navigation);
                }
                crate::assistant::NavigationAdvance::Reached => {
                    if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                        runtime.navigation_reached(navigation.navigation_id);
                    }
                    player.move_running = false;
                    player.entity_state = EntityState::Stand;
                    direct_messages.push(crate::assistant::motion_stopped(
                        &navigation,
                        player,
                        now_ms,
                        xlqy3_shared::models::MotionStopReason::Arrived,
                    ));
                }
                crate::assistant::NavigationAdvance::RouteFinished => {
                    if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                        // Keep the source AutoAttack target. The next admitted
                        // MainLoop must recheck range, not count a path failure
                        // or assume this route end is a skill-ready arrival.
                        runtime.navigation_stopped(navigation.navigation_id);
                    }
                    player.move_running = false;
                    player.entity_state = EntityState::Stand;
                    direct_messages.push(crate::assistant::motion_stopped(
                        &navigation,
                        player,
                        now_ms,
                        xlqy3_shared::models::MotionStopReason::Arrived,
                    ));
                }
                crate::assistant::NavigationAdvance::CheckpointRejected => {
                    // RecvSpcPos restores the latest Run origin; its correction
                    // makes the original client DoStand. Retire this owned
                    // route without treating a speed rejection as an
                    // unreachable Assistant target.
                    if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                        runtime.navigation_stopped(navigation.navigation_id);
                    }
                    player.move_running = false;
                    player.entity_state = EntityState::Stand;
                    direct_messages.push(S2cMsg::MoveResult {
                        x: player.x,
                        y: player.y,
                        accepted: false,
                    });
                    direct_messages.push(crate::assistant::motion_stopped(
                        &navigation,
                        player,
                        now_ms,
                        xlqy3_shared::models::MotionStopReason::ActorStateChanged,
                    ));
                }
                crate::assistant::NavigationAdvance::Blocked
                | crate::assistant::NavigationAdvance::TargetLost => {
                    if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                        runtime.navigation_rejected(navigation.navigation_id);
                    }
                    player.move_running = false;
                    player.entity_state = EntityState::Stand;
                    direct_messages.push(crate::assistant::motion_stopped(
                        &navigation,
                        player,
                        now_ms,
                        xlqy3_shared::models::MotionStopReason::Blocked,
                    ));
                }
                crate::assistant::NavigationAdvance::MapChanged => {
                    if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                        runtime.navigation_rejected(navigation.navigation_id);
                    }
                    direct_messages.push(crate::assistant::motion_stopped(
                        &navigation,
                        player,
                        now_ms,
                        xlqy3_shared::models::MotionStopReason::MapChanged,
                    ));
                }
            }
            let runtime_changed = w.online.get(&player.name).is_some_and(|online| {
                online.move_checkpoints != player.move_checkpoints
                    || online.move_window_started != player.move_window_started
                    || online.move_running != player.move_running
                    || online.entity_state != player.entity_state
            });
            if moved || runtime_changed {
                w.online.insert(player.name.clone(), player.clone());
            }
            if moved {
                let view = crate::world::player_view(player, &w.data);
                if let Some(map) = w.maps.get(&player.map) {
                    map.broadcast(S2cMsg::NpcChanged { npc: view });
                }
            }
        }
    }
    if moved {
        world
            .lock()
            .await
            .snapshot_player_nonblocking(account, revision, player);
    }

    // Navigation may finish on the same assistant tick that begins an
    // exchange. Publish its terminal motion receipt before the exchange path
    // returns early, otherwise the client keeps the final movement active and
    // its predicted position permanently diverges from the server position.
    for message in direct_messages {
        let motion_map_id = match &message {
            S2cMsg::ActorMotionPlan { plan } => Some(plan.map_id.as_str()),
            S2cMsg::ActorMotionStopped { map_id, .. } => Some(map_id.as_str()),
            _ => None,
        };
        if let Some(motion_map_id) = motion_map_id {
            let w = world.lock().await;
            if let Some(map) = w.maps.get(motion_map_id) {
                map.broadcast(message.clone());
            }
            if motion_map_id == player.map {
                w.publish_same_map_team_event(player, &message);
            }
        }
        send!(writer, message);
    }

    // RecvSpcRun/Stand refreshes the source near list once the player has
    // moved beyond half of its introduction window. Assistant-owned motion
    // advances the same authoritative player position without a C2s Move, so
    // it must publish that refresh here before the next assistant observation.
    if moved && visibility.needs_refresh(&player.map, player.x, player.y) {
        let (view, npcs, items) = {
            let w = world.lock().await;
            let npcs = w.visible_entities_at(&player.map, player.x, player.y, &player.name);
            let items = w.visible_floor_items_at(&player.map, player.x, player.y);
            (w.client_view(&player.map, player.x, player.y), npcs, items)
        };
        let snapshot =
            visibility.replace_with_items(&player.map, view, &npcs, &items);
        npc_motion::write_projection(world, &player.map, writer, snapshot).await?;
    }

    let exchange_active = world
        .lock()
        .await
        .assistant_exchanges
        .contains_key(&player.name);
    if exchange_active {
        // Source OnSwapItem runs only inside the admitted one-second MainLoop.
        // Navigation above still advances on every 100 ms session tick, but
        // arrival, exhaustion, and task-script decisions must wait for the
        // next live callback rather than running ten times per source second.
        let exchange_decision_due = if source_callback.is_some() {
            let mut w = world.lock().await;
            let observation = assistant_pickup::observe(player, &w, visibility);
            let entered_after_source_callback = exchange_outside_at_source_callback
                && w.assistant_exchanges
                    .get(&player.name)
                    .is_some_and(|exchange| {
                        assistant_exchange::at_exchange_point(
                            player,
                            assistant_exchange::spec(exchange.kind).destination,
                        )
                    });
            if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                let due = runtime.phase == crate::assistant::Phase::Exchanging
                    && runtime.pending_main_loop_counter(now_ms).is_some()
                    && !observation.player.dead
                    && player.entity_state != EntityState::Dead
                    && !entered_after_source_callback
                    && !exchange_run_issued_before_navigation;
                runtime.exchange_callback(now_ms, &observation.player);
                due
            } else {
                false
            }
        } else {
            false
        };
        if !exchange_decision_due {
            return Ok(());
        }
        let (script, mut response) = {
            let mut port = assistant_cast::SessionPort {
                account,
                revision,
                player,
                world,
                storage_url,
                map_rx,
                visibility,
                response: Out::new(),
            };
            let script = assistant_exchange::tick(&mut port, now_ms).await?;
            (script, port.response)
        };
        crate::session::outgoing::push_batch(writer, &mut response);
        if let Some(script_id) = script {
            Box::pin(handle_authenticated_input(
                AuthenticatedInput::AssistantExchangeScript(script_id),
                account,
                revision,
                player,
                world,
                storage_url,
                writer,
                map_rx,
                visibility,
            ))
            .await?;
            tracing::debug!(
                player = %player.name,
                script = script_id,
                now_ms,
                "assistant exchange source script completed"
            );
        }
        return Ok(());
    }

    let intents = world_job::run(world, player, |w, job_player| {
        world_job::with_player(w, job_player, |w, player| {
            let observation = assistant_pickup::observe(player, &w, visibility);
            let mut runtime = w
                .assistant_runtimes
                .remove(&player.name)
                .unwrap_or_default();
            if runtime.pending_action_id.is_some()
                && player.pending_skill_cast.is_none()
                && player.pending_resource_action.is_none()
            {
                let action_id = runtime.pending_action_id.expect("checked pending action");
                runtime.action_resolved(action_id, true, true, now_ms);
            }
            let intents = runtime.main_loop_tick(
                now_ms,
                &observation.player,
                &observation.targets,
                &observation.skills,
            );
            w.assistant_runtimes.insert(player.name.clone(), runtime);
            intents
        })
    })
    .await;

    let mut intents: std::collections::VecDeque<_> = intents.into();
    while let Some(intent) = intents.pop_front() {
        #[cfg(test)]
        assistant_scenarios::observe_intent(&player.name, &intent);
        match intent {
            crate::assistant::Intent::Protection { token } => {
                let (followups, mut response) = {
                    let mut port = assistant_cast::SessionPort {
                        account,
                        revision,
                        player,
                        world,
                        storage_url,
                        map_rx,
                        visibility,
                        response: Out::new(),
                    };
                    let followups =
                        assistant_protection::execute(&mut port, &token, now_ms).await?;
                    (followups, port.response)
                };
                crate::session::outgoing::push_batch(writer, &mut response);
                intents.extend(followups);
            }
            crate::assistant::Intent::CoordinateCompanions { token } => {
                assistant_companions::apply(&mut *world.lock().await, player, &token);
            }
            crate::assistant::Intent::ReleaseCompanions { token } => {
                assistant_companions::release(&mut *world.lock().await, player, &token);
            }
            crate::assistant::Intent::OpenPackage {
                run_id,
                revision: runtime_revision,
                selection,
            } => {
                assistant_auto_open::execute(
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    writer,
                    map_rx,
                    visibility,
                    run_id,
                    runtime_revision,
                    selection,
                )
                .await?;
            }
            crate::assistant::Intent::UseEfficiencyCharm {
                run_id,
                revision: runtime_revision,
                selection,
            } => {
                assistant_efficiency::execute(
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    writer,
                    map_rx,
                    visibility,
                    now_ms,
                    run_id,
                    runtime_revision,
                    selection,
                )
                .await?;
            }
            crate::assistant::Intent::StateChanged { reason, .. } => {
                let w = world.lock().await;
                if let Some(runtime) = w.assistant_runtimes.get(&player.name) {
                    let reason = match reason {
                        Some(crate::assistant::StopReason::UserRequested) => {
                            xlqy3_shared::models::AssistantRuntimeStopReason::UserRequested
                        }
                        Some(crate::assistant::StopReason::ManualOverride) => {
                            xlqy3_shared::models::AssistantRuntimeStopReason::ManualOverride
                        }
                        Some(crate::assistant::StopReason::Dead) => {
                            xlqy3_shared::models::AssistantRuntimeStopReason::Dead
                        }
                        Some(crate::assistant::StopReason::ExclusiveActivity) => {
                            xlqy3_shared::models::AssistantRuntimeStopReason::ExclusiveActivity
                        }
                        None => xlqy3_shared::models::AssistantRuntimeStopReason::None,
                    };
                    send!(
                        writer,
                        crate::assistant::state_changed(
                            runtime,
                            &player.assistant_profile,
                            reason,
                            now_ms,
                        )
                    );
                }
            }
            ref navigation @ crate::assistant::Intent::NavigateToEntity { .. } => {
                let mut port = assistant_cast::SessionPort {
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    map_rx,
                    visibility,
                    response: Out::new(),
                };
                assistant_motion::chase(&mut port, navigation, now_ms).await?;
                crate::session::outgoing::push_batch(writer, &mut port.response);
            }
            ref navigation @ crate::assistant::Intent::NavigateToRoam { .. } => {
                let mut port = assistant_cast::SessionPort {
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    map_rx,
                    visibility,
                    response: Out::new(),
                };
                assistant_motion::roam(&mut port, navigation, now_ms).await?;
                crate::session::outgoing::push_batch(writer, &mut port.response);
            }
            crate::assistant::Intent::CancelNavigation { navigation_id, .. } => {
                let stopped = world_job::run(world, player, |w, job_player| {
                    world_job::with_player(w, job_player, |w, player| {
                        assistant_motion::cancel_navigation(player, &mut *w, navigation_id, now_ms)
                    })
                })
                .await;
                if let Some(stopped) = stopped {
                    send!(writer, stopped);
                }
            }
            crate::assistant::Intent::StandForResourceCounterattack {
                run_id,
                revision: runtime_revision,
            } => {
                let owned = world
                    .lock()
                    .await
                    .assistant_runtimes
                    .get(&player.name)
                    .is_some_and(|runtime| {
                        runtime.run_id == run_id
                            && runtime.revision == runtime_revision
                            && runtime.phase != crate::assistant::Phase::Idle
                    });
                if !owned {
                    continue;
                }
                // Source AutoGet/AutoDig/AutoPeel call DoStand before queueing
                // Magic. The following NavigateToEntity must therefore plan
                // from a fresh NPC_STAND state, not reuse an existing Run.
                let mut response = handle_assistant_command(
                    xlqy3_shared::models::C2sMsg::Stand {
                        x: player.x,
                        y: player.y,
                        direction: player.move_direction,
                        appearance_action: 0,
                        contact_name: String::new(),
                    },
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    map_rx,
                    visibility,
                )
                .await?;
                crate::session::outgoing::push_batch(writer, &mut response);
            }
            crate::assistant::Intent::CancelResourceAction { .. } => {
                let mut response = handle_assistant_command(
                    xlqy3_shared::models::C2sMsg::Stand {
                        x: player.x,
                        y: player.y,
                        direction: player.move_direction,
                        appearance_action: 0,
                        contact_name: String::new(),
                    },
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    map_rx,
                    visibility,
                )
                .await?;
                crate::session::outgoing::push_batch(writer, &mut response);
            }
            crate::assistant::Intent::PrepareCombat { token } => {
                let (followups, mut response) = {
                    let mut port = assistant_cast::SessionPort {
                        account,
                        revision,
                        player,
                        world,
                        storage_url,
                        map_rx,
                        visibility,
                        response: Out::new(),
                    };
                    let followups =
                        assistant_cast::prepare_combat(&mut port, world, &token).await?;
                    (followups, port.response)
                };
                crate::session::outgoing::push_batch(writer, &mut response);
                intents.extend(followups);
            }
            crate::assistant::Intent::UseSkill {
                action_id,
                target_entity_id,
                skill_id,
                ..
            } => {
                let (ready, mut preparation_response) = {
                    let mut port = assistant_cast::SessionPort {
                        account,
                        revision,
                        player,
                        world,
                        storage_url,
                        map_rx,
                        visibility,
                        response: Out::new(),
                    };
                    let ready = assistant_cast::prepare(&mut port).await?;
                    (ready, port.response)
                };
                crate::session::outgoing::push_batch(writer, &mut preparation_response);
                if !ready {
                    let mut w = world.lock().await;
                    let observation = assistant_pickup::observe(player, &w, visibility);
                    if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                        if let Some(followups) = runtime.support_preparation_failed(
                            action_id,
                            &target_entity_id,
                            now_ms,
                            &observation.player,
                            &observation.targets,
                            &observation.skills,
                        ) {
                            intents.extend(followups);
                        } else {
                            runtime.action_resolved(action_id, false, false, now_ms);
                        }
                    }
                    continue;
                }
                let (target_x, target_y, target_type) = {
                    let w = world.lock().await;
                    w.maps
                        .get(&player.map)
                        .and_then(|map| map.find_npc(&target_entity_id))
                        .map(|npc| (npc.x, npc.y, 1))
                        .unwrap_or((player.x, player.y, 0))
                };
                let mut response = handle_assistant_command(
                    xlqy3_shared::models::C2sMsg::UseSkill {
                        skill_id,
                        skill_name: String::new(),
                        target_type,
                        target_id: target_entity_id,
                        target_x,
                        target_y,
                        client_action_id: action_id,
                    },
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    map_rx,
                    visibility,
                )
                .await?;
                let accepted = assistant_action_was_accepted(&response, action_id);
                crate::session::outgoing::push_batch(writer, &mut response);
                let completed = accepted && player.pending_skill_cast.is_none();
                let mut w = world.lock().await;
                if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                    runtime.action_resolved(action_id, accepted, completed, now_ms);
                }
            }
            crate::assistant::Intent::ResourceAction {
                action_id,
                activity,
                target_entity_id,
                ..
            } => {
                let interaction = match activity {
                    crate::assistant::ActivityKind::Gather => Some(EntityInteraction::Gather),
                    crate::assistant::ActivityKind::Mine => Some(EntityInteraction::Dig),
                    crate::assistant::ActivityKind::Skin => Some(EntityInteraction::Item),
                    crate::assistant::ActivityKind::Pickup
                    | crate::assistant::ActivityKind::Combat => None,
                };
                let accepted = if let Some(interaction) = interaction {
                    // Source AutoGet/AutoDig/AutoPeel all call GetDownMount
                    // before dispatching the ordinary resource command. Reuse
                    // the same authoritative Stand + SetMount preparation as
                    // assistant skill casting so roaming cannot leave the
                    // assistant in an endless mounted invalid-state loop.
                    let (ready, mut preparation_response) = {
                        let mut port = assistant_cast::SessionPort {
                            account,
                            revision,
                            player,
                            world,
                            storage_url,
                            map_rx,
                            visibility,
                            response: Out::new(),
                        };
                        let ready = assistant_cast::prepare(&mut port).await?;
                        (ready, port.response)
                    };
                    crate::session::outgoing::push_batch(writer, &mut preparation_response);
                    if !ready {
                        let mut w = world.lock().await;
                        if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                            runtime.action_resolved(action_id, false, false, now_ms);
                        }
                        continue;
                    }
                    let mut response = handle_assistant_command(
                        xlqy3_shared::models::C2sMsg::ResourceAction {
                            npc_id: target_entity_id,
                            interaction,
                        },
                        account,
                        revision,
                        player,
                        world,
                        storage_url,
                        map_rx,
                        visibility,
                    )
                    .await?;
                    let accepted = assistant_action_was_accepted(&response, action_id);
                    crate::session::outgoing::push_batch(writer, &mut response);
                    accepted
                } else {
                    false
                };
                let completed = accepted && player.pending_resource_action.is_none();
                let mut w = world.lock().await;
                if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                    runtime.action_resolved(action_id, accepted, completed, now_ms);
                }
            }
            crate::assistant::Intent::PickupItem {
                action_id, drop_id, ..
            } => {
                let mut response = handle_assistant_command(
                    xlqy3_shared::models::C2sMsg::Pickup { drop_id },
                    account,
                    revision,
                    player,
                    world,
                    storage_url,
                    map_rx,
                    visibility,
                )
                .await?;
                let accepted = assistant_action_was_accepted(&response, action_id);
                crate::session::outgoing::push_batch(writer, &mut response);
                let mut w = world.lock().await;
                if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                    runtime.action_resolved(action_id, accepted, accepted, now_ms);
                }
            }
        }
    }

    let (receipts, snapshot) = {
        let mut w = world.lock().await;
        let receipts = assistant_statistics::drain_receipts(player, &mut w);
        if receipts.statistics_changed {
            w.snapshot_player_nonblocking(account, revision, player);
        }
        let snapshot = w
            .assistant_runtimes
            .get(&player.name)
            .map(|runtime| crate::assistant::snapshot(runtime, &player.assistant_profile));
        (receipts, snapshot)
    };
    receipts.deliver(writer).await?;
    if let Some(snapshot) = snapshot {
        send!(writer, snapshot);
    }
    Ok(())
}

async fn handle_authenticated_input(
    input: AuthenticatedInput,
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    anyhow::ensure!(
        !account.trim().is_empty(),
        "authenticated session has no account"
    );
    if let AuthenticatedInput::Client(command) = &input {
        let friend_command = match command {
            C2sMsg::FriendDecision { requester, accept } => Some(C2sMsg::FriendDecision {
                requester: requester.clone(),
                accept: *accept,
            }),
            C2sMsg::FriendRemove { name } => Some(C2sMsg::FriendRemove { name: name.clone() }),
            _ => None,
        };
        if let Some(friend_command) = friend_command {
            return handle_authoritative_friend_command(
                friend_command,
                account,
                revision,
                player,
                world,
                storage_url,
                writer,
            )
            .await;
        }
    }
    if let AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::TradeCommand {
        command,
        target_id,
        partner_name,
        bag_slot,
        offer_slot,
        gold,
    }) = &input
    {
        return handle_direct_trade_command(
            account,
            revision,
            player,
            world,
            storage_url,
            writer,
            *command,
            target_id.clone(),
            partner_name.clone(),
            *bag_slot,
            *offer_slot,
            *gold,
        )
        .await;
    }
    if let AuthenticatedInput::Client(msg) | AuthenticatedInput::Assistant(msg) = &input {
        let active_trade = world
            .lock()
            .await
            .direct_trade_by_player
            .contains_key(&player.name);
        if active_trade && direct_trade_blocks_client_command(msg) {
            return send_direct_trade_reason(world, writer, &player.name, "", "trade-active").await;
        }
    }
    let input = match input {
        AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::TopTenRequest { category }) => {
            if category == crate::dungeon::TOWER_TOP_TEN_CATEGORY {
                let rows = instance::tower_top_ten(player, world).await;
                send!(writer, S2cMsg::TopTen { category, rows });
                return Ok(());
            }
            if category >= 6 {
                tracing::warn!(
                    character = %player.name,
                    category,
                    "ignoring invalid top-ten category"
                );
                return Ok(());
            }
            if category < 5 {
                // The stored characters come from the storage writer; the
                // page goes out when its result arrives (`StorageResult`).
                let world = world.lock().await;
                let mailbox = world.mailboxes.storage.address(&player.name);
                let storage_url = storage_url.to_owned();
                world.storage_writer.submit(
                    move || db::active_players(&storage_url),
                    move |players| {
                        if let Some(mailbox) = mailbox {
                            let _ = mailbox
                                .send(crate::world::StorageResult::TopTen { category, players });
                        }
                    },
                );
                return Ok(());
            }
            let rows = {
                let world = world.lock().await;
                crate::ranking::guild_rows(&world.guilds)
            };
            send!(writer, S2cMsg::TopTen { category, rows });
            return Ok(());
        }
        AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::BuyVendingItem {
            seller_id,
            slot,
            quantity,
            expected_unit_price,
        }) => {
            return handle_vending_purchase(
                account,
                revision,
                player,
                world,
                storage_url,
                writer,
                seller_id,
                slot,
                quantity,
                expected_unit_price,
            )
            .await;
        }
        other => other,
    };
    let dialogue_requires_character_catalogue = match &input {
        AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::DialogueResponse {
            interaction_id,
            ..
        }) => {
            let world = world.lock().await;
            // The 活动大使 menu never reads the character catalogue.
            let ambassador = world
                .ambassador_dialogues
                .get(&player.name)
                .is_some_and(|dialogue| dialogue.interaction_id == *interaction_id);
            !ambassador
                && world
                    .task_dialogues
                    .get(&player.name)
                    .map(
                        crate::task_ir::TaskDialogueSession::requires_character_catalogue_on_response,
                    )
                    // A missing session will be rejected by the handler. Keep
                    // the fail-closed catalogue behavior for that malformed
                    // command.
                    .unwrap_or(true)
        }
        _ => false,
    };
    let timed_source_continuation_requires_character_catalogue = match &input {
        AuthenticatedInput::SourceSleep
        | AuthenticatedInput::ScreenFadeDeadline
        | AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::ScreenFadeComplete { .. }) => {
            world
                .lock()
                .await
                .task_dialogues
                .get(&player.name)
                .is_some_and(
                    crate::task_ir::TaskDialogueSession::requires_character_catalogue_on_response,
                )
        }
        _ => false,
    };
    let item_use_requires_character_catalogue = match &input {
        AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::UseItem { container, slot })
        | AuthenticatedInput::Assistant(xlqy3_shared::models::C2sMsg::UseItem {
            container,
            slot,
        }) => {
            let world = world.lock().await;
            let slots = match container {
                ItemContainer::Bag => Some(&player.inventory.bag),
                ItemContainer::Quick => Some(&player.inventory.quick),
                _ => None,
            };
            slots
                .and_then(|slots| slots.get(usize::from(*slot)))
                .and_then(Option::as_ref)
                .and_then(|item| world.data.items.definition(&item.name))
                .and_then(|definition| definition.behavior.script_file.as_deref())
                .is_some_and(|script_file| {
                    world
                        .data
                        .task_ir
                        .as_ref()
                        .is_none_or(|ir| ir.script_requires_character_catalogue(script_file))
                })
        }
        _ => false,
    };
    let talk_requires_character_catalogue = match &input {
        AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::TalkToNpc { npc_id }) => {
            if player.dead {
                false
            } else {
                let world = world.lock().await;
                world
                    .validate_entity_target(
                        &player.map,
                        player.x,
                        player.y,
                        npc_id,
                        EntityIntent::Talk,
                    )
                    .ok()
                    .is_some_and(|npc| {
                        let source_script_id =
                            format!("talk/{}/{}.txt", player.map, npc.template.name);
                        world.data.task_ir.as_ref().is_none_or(|catalogue| {
                            catalogue.script_requires_character_catalogue(&source_script_id)
                        })
                    })
            }
        }
        _ => false,
    };
    let assistant_exchange_requires_character_catalogue = match &input {
        AuthenticatedInput::AssistantExchangeScript(script_id) => world
            .lock()
            .await
            .data
            .task_ir
            .as_ref()
            .is_none_or(|catalogue| catalogue.script_requires_character_catalogue(script_id)),
        _ => false,
    };
    let source_task_uses_reward_ledger = match &input {
        AuthenticatedInput::SourceSleep | AuthenticatedInput::ScreenFadeDeadline => true,
        AuthenticatedInput::Assistant(C2sMsg::UseItem { .. }) => true,
        AuthenticatedInput::AssistantExchangeScript(_) => true,
        AuthenticatedInput::Assistant(_) => false,
        AuthenticatedInput::Client(msg) => matches!(
            msg,
            xlqy3_shared::models::C2sMsg::DialogueResponse { .. }
                | xlqy3_shared::models::C2sMsg::ScreenFadeComplete { .. }
                | xlqy3_shared::models::C2sMsg::TalkToNpc { .. }
                | xlqy3_shared::models::C2sMsg::UseItem { .. }
                | xlqy3_shared::models::C2sMsg::TaskCommand {
                    kind: xlqy3_shared::models::TaskCommandKind::Reset
                        | xlqy3_shared::models::TaskCommandKind::Hint,
                    ..
                }
        ),
    };
    let source_reward_guard = if source_task_uses_reward_ledger {
        Some(crate::script_gate::acquire(world, &player.name).await)
    } else {
        None
    };
    let (source_script_before, source_drop_before) = if source_reward_guard.is_some() {
        let world = world.lock().await;
        (
            Some(world.source_death_scripts.snapshot_state()),
            Some(world.source_drops.clone()),
        )
    } else {
        (None, None)
    };
    // The selected reset catalogue and the selected hint script contain none
    // of FindPlayer/RenamePlayer/GetDelName/RestorePlayer. Do not perform two
    // full character-table scans for commands that cannot consume them.
    let needs_character_catalogue = match &input {
        AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::DialogueResponse { .. }) => {
            dialogue_requires_character_catalogue
        }
        AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::UseItem { .. })
        | AuthenticatedInput::Assistant(xlqy3_shared::models::C2sMsg::UseItem { .. }) => {
            item_use_requires_character_catalogue
        }
        AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::TalkToNpc { .. }) => {
            talk_requires_character_catalogue
        }
        AuthenticatedInput::AssistantExchangeScript(_) => {
            assistant_exchange_requires_character_catalogue
        }
        AuthenticatedInput::SourceSleep
        | AuthenticatedInput::ScreenFadeDeadline
        | AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::ScreenFadeComplete { .. }) => {
            timed_source_continuation_requires_character_catalogue
        }
        _ => {
            source_task_uses_reward_ledger
                && !matches!(
                    &input,
                    AuthenticatedInput::Client(xlqy3_shared::models::C2sMsg::TaskCommand {
                        kind: xlqy3_shared::models::TaskCommandKind::Reset
                            | xlqy3_shared::models::TaskCommandKind::Hint,
                        ..
                    })
                )
        }
    };
    let (deleted_character_counts, active_character_names) = if needs_character_catalogue {
        let deleted_character_counts =
            crate::runtime::storage_in_place(|| db::deleted_character_counts(storage_url))?;
        let active_character_names =
            crate::runtime::storage_in_place(|| db::active_character_names(storage_url))?;
        (deleted_character_counts, active_character_names)
    } else {
        (HashMap::new(), HashSet::new())
    };
    let before = player.clone();
    let before_durable = serde_json::to_vec(player)?;
    let task_transition_before = player.task_state.transition_seq;
    let mut response = Out::new();
    let mut publications = Vec::new();
    let mut teleport_publications = Vec::new();
    let mut session_teleport_publications = Vec::new();
    let mut floor_pickup_publications = Vec::new();
    let mut player_state_publications = Vec::new();
    let mut task_dialogue_publications = Vec::new();
    let mut task_world_publications = Vec::new();
    let mut task_database_actions = Vec::new();
    let result = match input {
        AuthenticatedInput::Client(msg) => {
            Box::pin(handle_msg_inner(
                msg,
                CommandOrigin::Client,
                player,
                world,
                &mut response,
                map_rx,
                visibility,
                &mut publications,
                &mut teleport_publications,
                &mut session_teleport_publications,
                &mut floor_pickup_publications,
                &mut player_state_publications,
                &mut task_dialogue_publications,
                &mut task_world_publications,
                &deleted_character_counts,
                &active_character_names,
                &mut task_database_actions,
            ))
            .await
        }
        AuthenticatedInput::Assistant(msg) => {
            Box::pin(handle_msg_inner(
                msg,
                CommandOrigin::Assistant,
                player,
                world,
                &mut response,
                map_rx,
                visibility,
                &mut publications,
                &mut teleport_publications,
                &mut session_teleport_publications,
                &mut floor_pickup_publications,
                &mut player_state_publications,
                &mut task_dialogue_publications,
                &mut task_world_publications,
                &deleted_character_counts,
                &active_character_names,
                &mut task_database_actions,
            ))
            .await
        }
        AuthenticatedInput::AssistantExchangeScript(script_id) => {
            execute_source_detached_client_script(
                script_id,
                "assistant-exchange",
                player,
                world,
                visibility,
                &mut response,
                &mut teleport_publications,
                &mut session_teleport_publications,
                &mut player_state_publications,
                &mut task_dialogue_publications,
                &mut task_world_publications,
                &deleted_character_counts,
                &active_character_names,
                &mut task_database_actions,
            )
            .await
        }
        AuthenticatedInput::SourceSleep => {
            handle_source_sleep_inner(
                player,
                world,
                &mut response,
                visibility,
                &mut teleport_publications,
                &mut session_teleport_publications,
                &mut player_state_publications,
                &mut task_dialogue_publications,
                &mut task_world_publications,
                &deleted_character_counts,
                &active_character_names,
                &mut task_database_actions,
            )
            .await
        }
        AuthenticatedInput::ScreenFadeDeadline => {
            handle_screen_fade_deadline_inner(
                player,
                world,
                &mut response,
                visibility,
                &mut teleport_publications,
                &mut session_teleport_publications,
                &mut player_state_publications,
                &mut task_dialogue_publications,
                &mut task_world_publications,
                &deleted_character_counts,
                &active_character_names,
                &mut task_database_actions,
            )
            .await
        }
    };
    if let Err(error) = result {
        for publication in publications.iter().rev() {
            publication.rollback(world).await;
        }
        for publication in &floor_pickup_publications {
            publication.rollback(world).await;
        }
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            source_script_before.as_ref(),
            source_drop_before.as_ref(),
        )
        .await;
        restore_authenticated_player(player, &before, world).await;
        return Err(error);
    }
    // 活跃度: a finished 循环任务 raised `Day/循环活动` inside this command.
    {
        let world = world.lock().await;
        let today = crate::rewards::session::today(&world);
        crate::rewards::reconcile_cycle(player, world.data.goals.as_deref(), today);
    }

    let (objective_result, party_members) = {
        let world = world.lock().await;
        let result = world
            .data
            .task_objectives
            .materialize_item_requirements(player, &world.data.items)
            .and_then(|_| {
                world
                    .data
                    .task_objectives
                    .materialize_timer_requirements(player)
            });
        let party_members = world
            .parties
            .find_by_member(&player.name)
            .map(|party| party.members.len())
            .unwrap_or(0);
        (result, party_members)
    };
    let objective_result = objective_result
        .and_then(|_| crate::task_objectives::reconcile_item_progress(player))
        .and_then(|_| crate::task_objectives::reconcile_source_kill_counters(player))
        .and_then(|_| crate::task_objectives::reconcile_party_progress(player, party_members));
    if let Err(error) = objective_result {
        for publication in publications.iter().rev() {
            publication.rollback(world).await;
        }
        for publication in &floor_pickup_publications {
            publication.rollback(world).await;
        }
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            source_script_before.as_ref(),
            source_drop_before.as_ref(),
        )
        .await;
        restore_authenticated_player(player, &before, world).await;
        return Err(error);
    }
    let task_data = std::sync::Arc::clone(&world.lock().await.data);
    if let Err(error) = coalesce_buffered_task_snapshot(
        &mut response,
        player,
        &task_data,
        player.task_state.transition_seq != task_transition_before,
    ) {
        for publication in publications.iter().rev() {
            publication.rollback(world).await;
        }
        for publication in &floor_pickup_publications {
            publication.rollback(world).await;
        }
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            source_script_before.as_ref(),
            source_drop_before.as_ref(),
        )
        .await;
        restore_authenticated_player(player, &before, world).await;
        return Err(error);
    }

    // 邮箱: a reward mail arrived during this command (通天塔 floor, 扫荡 or
    // weekly settlement): push the status so the HUD button starts blinking.
    if player.mailbox.next_id != before.mailbox.next_id {
        response.push(Outgoing::Encoded(crate::mailbox::status_frame(
            player,
            xlqy3_shared::mailbox::MailboxResult::Ok,
            String::new(),
        )));
    }

    let mut restore_names = Vec::new();
    let mut rename_targets = Vec::new();
    for action in task_database_actions.drain(..) {
        match action {
            crate::task_ir::TaskDatabaseAction::RestoreCharacter { name } => {
                restore_names.push(name);
            }
            crate::task_ir::TaskDatabaseAction::RenamePlayer { new_name } => {
                rename_targets.push(new_name);
            }
        }
    }
    let identity_target = if rename_targets.len() == 1 {
        Some(rename_targets.remove(0))
    } else {
        None
    };
    let identity_error = if !rename_targets.is_empty() {
        Some(anyhow::anyhow!(
            "one authenticated command staged more than one player rename"
        ))
    } else if identity_target.is_some() && !restore_names.is_empty() {
        Some(anyhow::anyhow!(
            "player rename cannot share a command with character restoration"
        ))
    } else if let Some(new_name) = identity_target.as_deref() {
        if new_name.is_empty()
            || !crate::task_ir::source_valid_task_string_value(new_name)
            || new_name == before.name
            || active_character_names.contains(new_name)
        {
            Some(anyhow::anyhow!(
                "player rename target is invalid, unchanged, or already active"
            ))
        } else {
            None
        }
    } else {
        None
    };
    if let Some(error) = identity_error {
        for publication in publications.iter().rev() {
            publication.rollback(world).await;
        }
        for publication in &floor_pickup_publications {
            publication.rollback(world).await;
        }
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            source_script_before.as_ref(),
            source_drop_before.as_ref(),
        )
        .await;
        restore_authenticated_player(player, &before, world).await;
        return Err(error);
    }
    if let Some(new_name) = identity_target.as_deref() {
        player.name = new_name.to_string();
        // Any ordinary player-state publication still carries the old
        // name-key. The identity publication installs the complete committed
        // state and emits the source remove/append projection instead.
        player_state_publications.clear();
        response.push(Outgoing::Message(S2cMsg::PlayerRenamed {
            old_name: before.name.clone(),
            new_name: new_name.to_string(),
            self_renamed: true,
        }));
    }

    let after_durable = match serde_json::to_vec(player) {
        Ok(after) => after,
        Err(error) => {
            for publication in publications.iter().rev() {
                publication.rollback(world).await;
            }
            for publication in &floor_pickup_publications {
                publication.rollback(world).await;
            }
            for publication in &task_dialogue_publications {
                publication.rollback(world).await;
            }
            rollback_source_script_state(
                world,
                source_script_before.as_ref(),
                source_drop_before.as_ref(),
            )
            .await;
            restore_authenticated_player(player, &before, world).await;
            return Err(error.into());
        }
    };
    let actor_changed = after_durable != before_durable;
    let remote_recall_intents = take_remote_recall_intents(&mut task_world_publications);
    let remote_teammate_mutation_intents =
        take_remote_teammate_mutation_intents(&mut task_world_publications);
    let required_remote_teammate_targets =
        required_remote_teammate_mutation_targets(&remote_teammate_mutation_intents);
    let remote_client_team_variable_intents =
        take_remote_client_team_variable_intents(&mut task_world_publications);
    let global_item_intents = take_global_item_intents(&mut task_world_publications);
    let pre_task_travel_publications =
        take_pre_task_travel_publications(&mut task_world_publications);
    let remote_owner_family_count = usize::from(!remote_recall_intents.is_empty())
        + usize::from(!remote_teammate_mutation_intents.is_empty())
        + usize::from(!remote_client_team_variable_intents.is_empty())
        + usize::from(!global_item_intents.is_empty())
        + usize::from(identity_target.is_some());
    if remote_owner_family_count > 1 {
        for publication in publications.iter().rev() {
            publication.rollback(world).await;
        }
        for publication in &floor_pickup_publications {
            publication.rollback(world).await;
        }
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            source_script_before.as_ref(),
            source_drop_before.as_ref(),
        )
        .await;
        restore_authenticated_player(player, &before, world).await;
        anyhow::bail!("distinct remote-owner action families cannot share one command");
    }
    if remote_owner_family_count != 0 && !restore_names.is_empty() {
        for publication in publications.iter().rev() {
            publication.rollback(world).await;
        }
        for publication in &floor_pickup_publications {
            publication.rollback(world).await;
        }
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            source_script_before.as_ref(),
            source_drop_before.as_ref(),
        )
        .await;
        restore_authenticated_player(player, &before, world).await;
        anyhow::bail!("remote owner mutation cannot share a command with character restoration");
    }
    let prepared_identity_rename = if let Some(new_name) = identity_target.as_deref() {
        match prepare_identity_rename(&before, new_name, world).await {
            Ok(prepared) => prepared,
            Err(error) => {
                for publication in publications.iter().rev() {
                    publication.rollback(world).await;
                }
                for publication in &floor_pickup_publications {
                    publication.rollback(world).await;
                }
                for publication in &task_dialogue_publications {
                    publication.rollback(world).await;
                }
                rollback_source_script_state(
                    world,
                    source_script_before.as_ref(),
                    source_drop_before.as_ref(),
                )
                .await;
                restore_authenticated_player(player, &before, world).await;
                return Err(error);
            }
        }
    } else {
        None
    };
    let prepared_remote_recalls =
        match prepare_remote_recall_intents(player, world, &mut response, remote_recall_intents)
            .await
        {
            Ok(prepared) => prepared,
            Err(error) => {
                for publication in publications.iter().rev() {
                    publication.rollback(world).await;
                }
                for publication in &floor_pickup_publications {
                    publication.rollback(world).await;
                }
                for publication in &task_dialogue_publications {
                    publication.rollback(world).await;
                }
                rollback_source_script_state(
                    world,
                    source_script_before.as_ref(),
                    source_drop_before.as_ref(),
                )
                .await;
                restore_authenticated_player(player, &before, world).await;
                return Err(error);
            }
        };
    let prepared_remote_teammate_mutations = match prepare_remote_teammate_mutation_intents(
        player,
        world,
        remote_teammate_mutation_intents,
    )
    .await
    {
        Ok(prepared) => prepared,
        Err(error) => {
            reject_remote_recall_proposals(prepared_remote_recalls);
            for publication in publications.iter().rev() {
                publication.rollback(world).await;
            }
            for publication in &floor_pickup_publications {
                publication.rollback(world).await;
            }
            for publication in &task_dialogue_publications {
                publication.rollback(world).await;
            }
            rollback_source_script_state(
                world,
                source_script_before.as_ref(),
                source_drop_before.as_ref(),
            )
            .await;
            restore_authenticated_player(player, &before, world).await;
            return Err(error);
        }
    };
    if missing_required_remote_teammate_mutation_target(
        &required_remote_teammate_targets,
        &prepared_remote_teammate_mutations,
    ) {
        // Pair creation is indivisible. A target that vanishes or rejects
        // after the VM snapshot rolls the whole actor command and interpreter
        // state back, but is a source-silent no-op rather than a disconnect.
        reject_remote_recall_proposals(prepared_remote_recalls);
        reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
        for publication in publications.iter().rev() {
            publication.rollback(world).await;
        }
        for publication in &floor_pickup_publications {
            publication.rollback(world).await;
        }
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            source_script_before.as_ref(),
            source_drop_before.as_ref(),
        )
        .await;
        restore_authenticated_player(player, &before, world).await;
        return Ok(());
    }
    resolve_remote_teammate_audits(
        &mut task_world_publications,
        &prepared_remote_teammate_mutations,
    );
    let prepared_remote_client_team_variables = match prepare_remote_client_team_variable_intents(
        player,
        world,
        remote_client_team_variable_intents,
    )
    .await
    {
        Ok(prepared) => prepared,
        Err(error) => {
            reject_remote_recall_proposals(prepared_remote_recalls);
            reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
            for publication in publications.iter().rev() {
                publication.rollback(world).await;
            }
            for publication in &floor_pickup_publications {
                publication.rollback(world).await;
            }
            for publication in &task_dialogue_publications {
                publication.rollback(world).await;
            }
            rollback_source_script_state(
                world,
                source_script_before.as_ref(),
                source_drop_before.as_ref(),
            )
            .await;
            restore_authenticated_player(player, &before, world).await;
            return Err(error);
        }
    };
    let prepared_global_items =
        match prepare_global_item_intents(player, world, &global_item_intents).await {
            Ok(prepared) => prepared,
            Err(error) => {
                reject_remote_recall_proposals(prepared_remote_recalls);
                reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
                reject_remote_client_team_variable_proposals(prepared_remote_client_team_variables);
                for publication in publications.iter().rev() {
                    publication.rollback(world).await;
                }
                for publication in &floor_pickup_publications {
                    publication.rollback(world).await;
                }
                for publication in &task_dialogue_publications {
                    publication.rollback(world).await;
                }
                rollback_source_script_state(
                    world,
                    source_script_before.as_ref(),
                    source_drop_before.as_ref(),
                )
                .await;
                restore_authenticated_player(player, &before, world).await;
                return Err(error);
            }
        };
    let global_item_audits =
        match global_item_audit_actions(&global_item_intents, &prepared_global_items) {
            Ok(actions) => actions,
            Err(error) => {
                reject_remote_recall_proposals(prepared_remote_recalls);
                reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
                reject_remote_client_team_variable_proposals(prepared_remote_client_team_variables);
                reject_global_item_proposals(prepared_global_items);
                for publication in publications.iter().rev() {
                    publication.rollback(world).await;
                }
                for publication in &floor_pickup_publications {
                    publication.rollback(world).await;
                }
                for publication in &task_dialogue_publications {
                    publication.rollback(world).await;
                }
                rollback_source_script_state(
                    world,
                    source_script_before.as_ref(),
                    source_drop_before.as_ref(),
                )
                .await;
                restore_authenticated_player(player, &before, world).await;
                return Err(error);
            }
        };
    if !global_item_audits.is_empty() {
        task_world_publications.push(TaskWorldPublication {
            actions: global_item_audits,
        });
    }
    let mut remote_teammate_player_publications = Vec::new();
    let mut player_identity_publication = None;
    if let Some(new_name) = identity_target.as_deref() {
        reject_remote_recall_proposals(prepared_remote_recalls);
        reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
        reject_remote_client_team_variable_proposals(prepared_remote_client_team_variables);
        reject_global_item_proposals(prepared_global_items);
        if let Err(error) = commit_identity_rename(
            account,
            revision,
            &before.name,
            player,
            storage_url,
            prepared_identity_rename,
        ) {
            for publication in publications.iter().rev() {
                publication.rollback(world).await;
            }
            for publication in &floor_pickup_publications {
                publication.rollback(world).await;
            }
            for publication in &task_dialogue_publications {
                publication.rollback(world).await;
            }
            rollback_source_script_state(
                world,
                source_script_before.as_ref(),
                source_drop_before.as_ref(),
            )
            .await;
            restore_authenticated_player(player, &before, world).await;
            return Err(error);
        }
        player_identity_publication = Some(PlayerIdentityPublication {
            old_name: before.name.clone(),
            new_name: new_name.to_string(),
            player: Box::new(player.clone()),
        });
    } else if !prepared_global_items.is_empty() {
        reject_remote_recall_proposals(prepared_remote_recalls);
        reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
        reject_remote_client_team_variable_proposals(prepared_remote_client_team_variables);
        if let Err(error) = commit_global_item_proposals(
            account,
            revision,
            player,
            actor_changed,
            storage_url,
            prepared_global_items,
        ) {
            for publication in publications.iter().rev() {
                publication.rollback(world).await;
            }
            for publication in &floor_pickup_publications {
                publication.rollback(world).await;
            }
            for publication in &task_dialogue_publications {
                publication.rollback(world).await;
            }
            rollback_source_script_state(
                world,
                source_script_before.as_ref(),
                source_drop_before.as_ref(),
            )
            .await;
            restore_authenticated_player(player, &before, world).await;
            return Err(error);
        }
    } else if !prepared_remote_recalls.is_empty() {
        reject_remote_client_team_variable_proposals(prepared_remote_client_team_variables);
        if let Err(error) = commit_remote_recall_proposals(
            account,
            revision,
            player,
            actor_changed,
            storage_url,
            prepared_remote_recalls,
        ) {
            for publication in publications.iter().rev() {
                publication.rollback(world).await;
            }
            for publication in &floor_pickup_publications {
                publication.rollback(world).await;
            }
            for publication in &task_dialogue_publications {
                publication.rollback(world).await;
            }
            rollback_source_script_state(
                world,
                source_script_before.as_ref(),
                source_drop_before.as_ref(),
            )
            .await;
            restore_authenticated_player(player, &before, world).await;
            return Err(error);
        }
    } else if !prepared_remote_teammate_mutations.is_empty() {
        reject_remote_client_team_variable_proposals(prepared_remote_client_team_variables);
        match commit_remote_teammate_mutation_proposals(
            account,
            revision,
            player,
            actor_changed,
            storage_url,
            prepared_remote_teammate_mutations,
        ) {
            Ok(publications) => remote_teammate_player_publications = publications,
            Err(error) => {
                for publication in publications.iter().rev() {
                    publication.rollback(world).await;
                }
                for publication in &floor_pickup_publications {
                    publication.rollback(world).await;
                }
                for publication in &task_dialogue_publications {
                    publication.rollback(world).await;
                }
                rollback_source_script_state(
                    world,
                    source_script_before.as_ref(),
                    source_drop_before.as_ref(),
                )
                .await;
                restore_authenticated_player(player, &before, world).await;
                return Err(error);
            }
        }
    } else if !prepared_remote_client_team_variables.is_empty() {
        if let Err(error) = commit_remote_client_team_variable_proposals(
            account,
            revision,
            player,
            actor_changed,
            storage_url,
            prepared_remote_client_team_variables,
        ) {
            for publication in publications.iter().rev() {
                publication.rollback(world).await;
            }
            for publication in &floor_pickup_publications {
                publication.rollback(world).await;
            }
            for publication in &task_dialogue_publications {
                publication.rollback(world).await;
            }
            rollback_source_script_state(
                world,
                source_script_before.as_ref(),
                source_drop_before.as_ref(),
            )
            .await;
            restore_authenticated_player(player, &before, world).await;
            return Err(error);
        }
    } else if actor_changed || !restore_names.is_empty() {
        if actor_changed && restore_names.is_empty() {
            world
                .lock()
                .await
                .snapshot_player_nonblocking(account, revision, player);
        } else {
            let save_result = crate::runtime::storage_in_place(|| -> Result<()> {
                if actor_changed {
                    *revision = db::save_player_and_enqueue_restores_if_revision(
                        storage_url,
                        account,
                        *revision,
                        player,
                        &restore_names,
                    )?;
                } else {
                    db::enqueue_restores(storage_url, &restore_names)?;
                }
                if !restore_names.is_empty() {
                    match db::drain_character_commands(storage_url) {
                        Ok(report) if report.ambiguous > 0 => tracing::warn!(
                            ambiguous = report.ambiguous,
                            "character restoration command is pending because its name is ambiguous"
                        ),
                        Ok(_) => {}
                        Err(error) => tracing::warn!(
                            %error,
                            "character restoration command remains pending for retry"
                        ),
                    }
                }
                Ok(())
            });
            if let Err(error) = save_result {
                for publication in publications.iter().rev() {
                    publication.rollback(world).await;
                }
                for publication in &floor_pickup_publications {
                    publication.rollback(world).await;
                }
                for publication in &task_dialogue_publications {
                    publication.rollback(world).await;
                }
                rollback_source_script_state(
                    world,
                    source_script_before.as_ref(),
                    source_drop_before.as_ref(),
                )
                .await;
                restore_authenticated_player(player, &before, world).await;
                return Err(error);
            }
        }
    }
    if let Some(publication) = player_identity_publication.as_ref() {
        visibility.rename_viewer(&publication.old_name, &publication.new_name);
    }
    // RunTask can update PlayerState after the dialogue VM produced its
    // connection-local variable snapshot. Merge the committed durable values
    // into that publication before it replaces the live table. Continuing
    // client VMs receive the same NM_TASK_VAR-equivalent overlay.
    for publication in &mut task_dialogue_publications {
        publication.synchronize_durable_variables(player);
    }
    crate::session::outgoing::push_batch(writer, &mut response);
    for publication in session_teleport_publications {
        publication.publish(map_rx, visibility);
    }
    for publication in publications {
        publication.publish(world).await;
    }
    for publication in pre_task_travel_publications {
        publication.publish(world).await;
    }
    for publication in teleport_publications {
        publication.publish(world).await;
    }
    for publication in floor_pickup_publications {
        publication.publish(world).await;
    }
    for publication in player_state_publications {
        publication.publish(&before, world).await;
    }
    for publication in remote_teammate_player_publications {
        publication.publish(world).await;
    }
    for publication in task_dialogue_publications {
        publication.publish(world).await;
    }
    for publication in task_world_publications {
        publication.publish(world).await;
    }
    if let Some(publication) = player_identity_publication {
        publication.publish(world).await;
    }
    // Transactions and their publications are committed now. Counting earlier
    // would include rolled-back grants; writing later could miss a disconnect.
    let receipts = world_job::run(world, player, |w, job_player| {
        world_job::with_player(w, job_player, |w, player| {
            let receipts = assistant_statistics::drain_receipts(player, &mut *w);
            if receipts.statistics_changed {
                w.snapshot_player_nonblocking(account, revision, player);
            }
            receipts
        })
    })
    .await;
    let write_result = receipts.deliver(writer).await;
    // The command committed: its 福利 grants become ledger rows.
    crate::rewards::session::flush_pending_grants(player, world).await;
    drop(source_reward_guard);
    write_result?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn handle_source_sleep_inner(
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    visibility: &SessionVisibility,
    teleport_publications: &mut Vec<TeleportPublication>,
    session_teleport_publications: &mut Vec<SessionTeleportPublication>,
    player_state_publications: &mut Vec<PlayerStatePublication>,
    task_dialogue_publications: &mut Vec<TaskDialoguePublication>,
    task_world_publications: &mut Vec<TaskWorldPublication>,
    deleted_character_counts: &HashMap<String, u32>,
    active_character_names: &HashSet<String>,
    task_database_actions: &mut Vec<crate::task_ir::TaskDatabaseAction>,
) -> Result<()> {
    let Some(mut dialogue) = ({
        let mut world = world.lock().await;
        world.task_dialogues.remove(&player.name)
    }) else {
        return Ok(());
    };
    let Some(deadline) = dialogue.source_sleep_deadline() else {
        world
            .lock()
            .await
            .task_dialogues
            .insert(player.name.clone(), dialogue);
        return Ok(());
    };
    if Instant::now() < deadline {
        world
            .lock()
            .await
            .task_dialogues
            .insert(player.name.clone(), dialogue);
        return Ok(());
    }

    dialogue.set_deleted_character_counts(deleted_character_counts.clone());
    dialogue.set_active_character_names(active_character_names.clone());
    let dialogue_before = dialogue.clone();
    let player_before_sleep = player.clone();
    let interaction_id = dialogue.interaction_id.clone();
    let response = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            let mut online_players = world.source_connection_snapshot();
            online_players.attach_client_visibility(visibility, player);
            let crate::world::World {
                data: game_data,
                maps,
                source_drops,
                source_death_scripts,
                ..
            } = &mut *world;
            let crate::world::GameData {
                task_ir,
                task_objectives,
                items,
                crafting,
                skills,
                source_portals,
                passability,
                source_flowers,
                ..
            } = &**game_data;
            match task_ir.as_ref() {
                Some(ir) => dialogue.resume_source_sleep_with_authoritative_world_runtime(
                    player,
                    task_objectives,
                    items,
                    crafting,
                    skills,
                    ir,
                    &online_players,
                    maps,
                    source_portals,
                    passability,
                    source_drops,
                    source_flowers,
                    source_death_scripts,
                ),
                None => Err(anyhow::anyhow!("task IR catalogue is unavailable")),
            }
        })
    })
    .await;
    let advance = match response {
        Ok(advance) => advance,
        Err(error) => {
            world
                .lock()
                .await
                .task_dialogues
                .insert(player.name.clone(), dialogue);
            return Err(error);
        }
    };

    let complete = advance.complete;
    let travel_changed = advance.effects.travel_changed;
    let enhance_unfinished =
        equipment_enhance::needs_unfinished(&dialogue.npc_id, complete, &advance.effects);
    task_dialogue_publications.push(TaskDialoguePublication {
        player_name: player.name.clone(),
        before: Some(dialogue_before),
        client_variables: dialogue.connection_client_variables().clone(),
        screen_fade: dialogue.connection_screen_fade().clone(),
        compact_selection: dialogue.connection_compact_selection(),
        after: (!complete).then_some(dialogue),
    });
    for message in task_presentation_messages(&advance.effects) {
        send!(writer, message);
    }
    for message in advance.presentation_messages.iter().cloned() {
        send!(writer, message);
    }
    if travel_changed {
        prepare_source_task_teleport(
            &player_before_sleep,
            player,
            &interaction_id,
            world,
            writer,
            teleport_publications,
            session_teleport_publications,
        )
        .await?;
    }
    let task_messages = task_mutation_messages(player, world, &advance.effects).await;
    if advance.mutated && !travel_changed {
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
    }
    if let Some(message) = advance.message {
        send!(writer, message);
    }
    for message in task_messages {
        send!(writer, message);
    }
    if enhance_unfinished {
        send!(writer, equipment_enhance::unfinished(player));
    }
    if advance.mutated {
        send!(writer, task_snapshot(player, world).await);
    }
    if !advance.world_actions.is_empty() {
        task_world_publications.push(TaskWorldPublication {
            actions: advance.world_actions,
        });
    }
    task_database_actions.extend(advance.database_actions);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn handle_screen_fade_deadline_inner(
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    visibility: &SessionVisibility,
    teleport_publications: &mut Vec<TeleportPublication>,
    session_teleport_publications: &mut Vec<SessionTeleportPublication>,
    player_state_publications: &mut Vec<PlayerStatePublication>,
    task_dialogue_publications: &mut Vec<TaskDialoguePublication>,
    task_world_publications: &mut Vec<TaskWorldPublication>,
    deleted_character_counts: &HashMap<String, u32>,
    active_character_names: &HashSet<String>,
    task_database_actions: &mut Vec<crate::task_ir::TaskDatabaseAction>,
) -> Result<()> {
    let Some(mut dialogue) = ({
        let mut world = world.lock().await;
        world.task_dialogues.remove(&player.name)
    }) else {
        return Ok(());
    };
    let Some(deadline) = dialogue.screen_fade_deadline() else {
        world
            .lock()
            .await
            .task_dialogues
            .insert(player.name.clone(), dialogue);
        return Ok(());
    };
    if Instant::now() < deadline {
        world
            .lock()
            .await
            .task_dialogues
            .insert(player.name.clone(), dialogue);
        return Ok(());
    }

    dialogue.set_deleted_character_counts(deleted_character_counts.clone());
    dialogue.set_active_character_names(active_character_names.clone());
    let dialogue_before = dialogue.clone();
    let player_before_fade = player.clone();
    let interaction_id = dialogue.interaction_id.clone();
    let response = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            let mut online_players = world.source_connection_snapshot();
            online_players.attach_client_visibility(visibility, player);
            let crate::world::World {
                data: game_data,
                maps,
                source_drops,
                source_death_scripts,
                ..
            } = &mut *world;
            let crate::world::GameData {
                task_ir,
                task_objectives,
                items,
                crafting,
                skills,
                source_portals,
                passability,
                source_flowers,
                ..
            } = &**game_data;
            match task_ir.as_ref() {
                Some(ir) => dialogue.resume_screen_fade_with_authoritative_world_runtime(
                    player,
                    task_objectives,
                    items,
                    crafting,
                    skills,
                    ir,
                    &online_players,
                    maps,
                    source_portals,
                    passability,
                    source_drops,
                    source_flowers,
                    source_death_scripts,
                ),
                None => Err(anyhow::anyhow!("task IR catalogue is unavailable")),
            }
        })
    })
    .await;
    let advance = match response {
        Ok(advance) => advance,
        Err(error) => {
            world
                .lock()
                .await
                .task_dialogues
                .insert(player.name.clone(), dialogue);
            return Err(error);
        }
    };

    let complete = advance.complete;
    let travel_changed = advance.effects.travel_changed;
    let enhance_unfinished =
        equipment_enhance::needs_unfinished(&dialogue.npc_id, complete, &advance.effects);
    task_dialogue_publications.push(TaskDialoguePublication {
        player_name: player.name.clone(),
        before: Some(dialogue_before),
        client_variables: dialogue.connection_client_variables().clone(),
        screen_fade: dialogue.connection_screen_fade().clone(),
        compact_selection: dialogue.connection_compact_selection(),
        after: (!complete).then_some(dialogue),
    });
    for message in task_presentation_messages(&advance.effects) {
        send!(writer, message);
    }
    for message in advance.presentation_messages.iter().cloned() {
        send!(writer, message);
    }
    if travel_changed {
        prepare_source_task_teleport(
            &player_before_fade,
            player,
            &interaction_id,
            world,
            writer,
            teleport_publications,
            session_teleport_publications,
        )
        .await?;
    }
    let task_messages = task_mutation_messages(player, world, &advance.effects).await;
    if advance.mutated && !travel_changed {
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
    }
    if let Some(message) = advance.message {
        send!(writer, message);
    }
    for message in task_messages {
        send!(writer, message);
    }
    if enhance_unfinished {
        send!(writer, equipment_enhance::unfinished(player));
    }
    if advance.mutated {
        send!(writer, task_snapshot(player, world).await);
    }
    if !advance.world_actions.is_empty() {
        task_world_publications.push(TaskWorldPublication {
            actions: advance.world_actions,
        });
    }
    task_database_actions.extend(advance.database_actions);
    Ok(())
}

fn source_skill_entry_index(
    player: &PlayerState,
    skill_id: &str,
    skill_name: &str,
) -> Option<usize> {
    if !skill_id.is_empty() {
        return player.skills.iter().position(|entry| {
            entry.skill_id == skill_id && (skill_name.is_empty() || entry.name == skill_name)
        });
    }
    let mut matches = player
        .skills
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.name == skill_name);
    let first = matches.next().map(|(index, _)| index)?;
    matches.next().is_none().then_some(first)
}

async fn validate_source_skill_target(
    player: &PlayerState,
    world: &SharedWorld,
    template: &crate::skills::SkillTemplate,
    level: &crate::skills::SkillLevel,
    target_id: &str,
    target_x: u16,
    target_y: u16,
) -> std::result::Result<(String, u16, u16), &'static str> {
    let target_code = template.target_code.parse::<u8>().unwrap_or(0);
    if target_code == 1 && target_id.is_empty() {
        return Err("target-required");
    }
    if target_code == 0 {
        if level.effects.get("move").is_some_and(|value| *value > 0)
            && !crate::skills::source_teleport_in_range(player.x, player.y, target_x, target_y)
        {
            return Err("teleport-out-of-range");
        }
        return Ok((String::new(), target_x, target_y));
    }
    if target_id.is_empty() {
        return Ok((String::new(), target_x, target_y));
    }

    let function = crate::skills::source_skill_function(template);
    let offensive = function.is_some_and(crate::skills::SourceSkillFunction::is_offensive);
    let (resolved_x, resolved_y) = {
        let world = world.lock().await;
        if offensive {
            if target_id.starts_with("entity/summon/") {
                let target = world
                    .validate_summon_attack_target(player, target_id)
                    .map_err(entity_target_reason)?;
                if !crate::skills::source_magic_target_in_range(
                    player.x, player.y, target.x, target.y,
                ) {
                    return Err("out-of-range");
                }
                (target.x, target.y)
            } else {
                match world.validate_skill_enemy_target(&player.map, player.x, player.y, target_id)
                {
                    Ok(target) => (target.x, target.y),
                    // Source KmSpc::UseSkill / RecvSpcMagic cast a single-target
                    // attack at a talk NPC or another player like at a monster
                    // (cost, cooldown, animation); `combat::can_damage` keeps
                    // every hit off such a target.
                    Err(
                        crate::world::EntityTargetError::WrongKind
                        | crate::world::EntityTargetError::WrongInteraction
                        | crate::world::EntityTargetError::UnknownOrCrossMapEntity,
                    ) => world
                        .validate_skill_harmless_target(
                            &player.map,
                            &player.name,
                            player.x,
                            player.y,
                            target_id,
                        )
                        .map_err(entity_target_reason)?,
                    Err(error) => return Err(entity_target_reason(error)),
                }
            }
        } else if target_id == crate::world::player_entity_id(&player.name) {
            if function == Some(crate::skills::SourceSkillFunction::Relive) || player.dead {
                return Err("invalid-target-state");
            }
            (player.x, player.y)
        } else {
            let target = world
                .validate_skill_player_target(
                    &player.map,
                    player.x,
                    player.y,
                    target_id,
                    function == Some(crate::skills::SourceSkillFunction::Relive),
                )
                .map_err(entity_target_reason)?;
            (target.x, target.y)
        }
    };

    if template.move_code == 30
        && !crate::skills::source_lock_region_in_range(player.x, player.y, resolved_x, resolved_y)
    {
        return Err("out-of-range");
    }
    let locked_destination = matches!(template.move_code, 10..=15 | 30);
    Ok((
        target_id.to_string(),
        if locked_destination {
            resolved_x
        } else {
            target_x
        },
        if locked_destination {
            resolved_y
        } else {
            target_y
        },
    ))
}

#[derive(Debug, Default)]
struct SourceSkillImpactTargets {
    target_ids: Vec<String>,
    /// Monsters inside the object but beyond the 400×300 report range.
    resync_npcs: Vec<xlqy3_shared::models::NpcView>,
    retire_object: bool,
    retire_point: Option<(u16, u16)>,
    explode: bool,
}

async fn source_skill_enemy_impacts(
    player: &mut PlayerState,
    world: &SharedWorld,
    template: &crate::skills::SkillTemplate,
    level: &crate::skills::SkillLevel,
    impact: &PendingSkillImpact,
) -> SourceSkillImpactTargets {
    let world = world.lock().await;
    let Some(map) = world.maps.get(&impact.map_id) else {
        return SourceSkillImpactTargets {
            retire_object: impact.completes_object,
            retire_point: impact
                .completes_object
                .then_some((impact.target_x, impact.target_y)),
            explode: impact.completes_object,
            ..Default::default()
        };
    };
    let locked = matches!(template.move_code, 10..=15 | 30);
    let projectile = crate::skills::source_is_projectile(template.move_code);
    let frame_projectile =
        projectile && impact.projectile_end > 0 && matches!(template.move_code, 1..=5 | 10 | 11);
    let selected_summon = impact.target_id.starts_with("entity/summon/");
    let aoe_range = level.timing.aoe_range.max(8);
    let tracking_destination = if matches!(template.move_code, 10 | 11) {
        map.npcs
            .iter()
            .find(|npc| npc.id == impact.target_id && npc.is_alive())
            .map(|npc| (npc.x, npc.y))
            .unwrap_or((impact.target_x, impact.target_y))
    } else {
        (impact.target_x, impact.target_y)
    };
    let blow_victim = match template.move_code {
        0 => map
            .npcs
            .iter()
            .find(|npc| npc.id == impact.target_id)
            .map(|npc| (npc.x, npc.y)),
        12 | 13 | 30 if !impact.target_id.is_empty() => Some((impact.target_x, impact.target_y)),
        _ => None,
    };
    let completed_point = crate::skills::source_blow_point(
        template.move_code,
        template.direction,
        template.position,
        level.timing.projectile_speed,
        impact.geometry_phase,
        impact.actor_x,
        impact.actor_y,
        impact.target_x,
        impact.target_y,
        impact.direction,
        impact.geometry_seed,
        blow_victim,
    );
    // A flying object blows only where `CheckObst` stops it; one that meets
    // nothing on its last step is retired below without a blow.
    let blows_on_completion = impact.completes_object && !frame_projectile;
    let mut outcome = SourceSkillImpactTargets {
        retire_object: impact.completes_object,
        retire_point: blows_on_completion.then_some(completed_point),
        explode: blows_on_completion,
        ..Default::default()
    };
    // The projectile's first collision: (distance along the flight, NPC,
    // hit point, damageable).
    let mut first_block: Option<(
        u32,
        &xlqy3_shared::models::NpcInstance,
        Option<(u16, u16)>,
        bool,
    )> = None;
    for npc in &map.npcs {
        let damageable =
            (crate::combat::can_damage(player, crate::combat::SkillDamageTarget::Npc(npc))
                || (selected_summon
                    && npc.entity_kind == EntityKind::Summon
                    && npc.id == impact.target_id))
                && npc.is_alive();
        // `KmMagic::CheckObst` (blade2 KmMagic.cpp:611-660) stops a player's
        // flying object on the first live `m_NpcList` entry inside its
        // rectangle (`GetInRect`, KmNpcList.cpp:122-132, no 行为 filter), so
        // a talk NPC or task object 接住 the skill and the object blows on
        // it; only `OnMagic`/`RecvNpcBeMagic` decide damage.
        let blocks = projectile && (damageable || source_projectile_blocker(npc));
        if !damageable && !blocks {
            continue;
        }
        if locked && npc.id != impact.target_id {
            continue;
        }
        let projectile_hit = if frame_projectile {
            crate::skills::source_projectile_step_hit_point(
                template.move_code,
                impact.geometry_phase,
                impact.projectile_begin,
                impact.projectile_end,
                impact.actor_x,
                impact.actor_y,
                tracking_destination.0,
                tracking_destination.1,
                level.timing.projectile_speed,
                aoe_range,
                npc.x,
                npc.y,
            )
        } else {
            None
        };
        let inside_object = if frame_projectile {
            projectile_hit.is_some()
        } else if locked {
            true
        } else {
            crate::skills::source_movement_phase_contains(
                template.move_code,
                impact.geometry_phase,
                impact.actor_x,
                impact.actor_y,
                impact.target_x,
                impact.target_y,
                impact.direction,
                impact.geometry_seed,
                aoe_range,
                level.timing.max_distance,
                npc.x,
                npc.y,
            )
        };
        if !inside_object {
            continue;
        }
        if projectile {
            // CheckObst walks the flight one unit at a time, so the entity
            // met first along the path wins; list order only breaks ties.
            let distance = projectile_hit.map_or(0, |(x, y)| {
                u32::from(x.abs_diff(impact.actor_x)) + u32::from(y.abs_diff(impact.actor_y))
            });
            if first_block
                .as_ref()
                .is_none_or(|(best, ..)| distance < *best)
            {
                first_block = Some((distance, npc, projectile_hit, damageable));
            }
            if !frame_projectile {
                break;
            }
            continue;
        }
        report_source_magic_hit(player, &world, impact, npc, false, &mut outcome);
    }
    if let Some((_, npc, projectile_hit, damageable)) = first_block {
        // `KmMagic::CheckObst` destroys a flying object on its first
        // entity rectangle even if the selected server later rejects the
        // damage report. Do not let the same object pass through that
        // entity and strike another one on a later frame.
        outcome.retire_object = true;
        outcome.retire_point = projectile_hit.or(Some((npc.x, npc.y)));
        outcome.explode = true;
        // A talk NPC is never reported (`KmNpcList::OnMagic` skips it), so
        // it spends no `RecvNpcBeMagic` allowance either.
        if damageable {
            report_source_magic_hit(player, &world, impact, npc, true, &mut outcome);
        }
        return outcome;
    }

    // Nothing caught the object on this step (a dead victim is no longer in
    // `GetInRect`, so later objects fly past its corpse).
    if frame_projectile {
        let blocked_point = crate::skills::source_projectile_step_first_point_where(
            template.move_code,
            impact.geometry_phase,
            impact.projectile_begin,
            impact.projectile_end,
            impact.actor_x,
            impact.actor_y,
            tracking_destination.0,
            tracking_destination.1,
            level.timing.projectile_speed,
            |x, y| {
                world.data.passability.collision_at(&impact.map_id, x, y)
                    == crate::passability::CollisionClass::MapObstacle
            },
        );
        let end = crate::skills::source_projectile_step_endpoint(
            template.move_code,
            impact.geometry_phase,
            impact.projectile_end,
            impact.actor_x,
            impact.actor_y,
            tracking_destination.0,
            tracking_destination.1,
            level.timing.projectile_speed,
        );
        if let Some(blocked_point) = blocked_point {
            outcome.retire_object = true;
            outcome.retire_point = Some(blocked_point);
            outcome.explode = true;
        } else if impact.completes_object {
            // `KmMagic::OnMove` (blade2 KmMagic.cpp:342-365) deletes an
            // object that reached 距离 without hitting anything; only
            // CheckObst hits call MagicBlow.
            outcome.retire_point = end.or(Some(completed_point));
            outcome.explode = false;
        }
    }
    outcome
}

/// A live `m_NpcList` entry that `KmMagic::CheckObst` collides with
/// (`GetInRect` skips only `NPC_DIE`): monsters, talk NPCs and task objects.
/// Pets and summons belong to their owner's list, not `m_NpcList`.
fn source_projectile_blocker(npc: &xlqy3_shared::models::NpcInstance) -> bool {
    npc.state != EntityState::Dead
        && npc.relive_timer == 0
        && match npc.entity_kind {
            EntityKind::Enemy => npc.is_alive(),
            EntityKind::FriendlyNpc | EntityKind::TaskObject => true,
            _ => false,
        }
}

/// One `NM_NPC_BEMAGIC` report for `npc` (GameMain.cpp:4396-4438).
fn report_source_magic_hit(
    player: &mut PlayerState,
    world: &crate::world::World,
    impact: &PendingSkillImpact,
    npc: &xlqy3_shared::models::NpcInstance,
    projectile: bool,
    outcome: &mut SourceSkillImpactTargets,
) {
    let actor_in_range =
        crate::skills::source_magic_target_in_range(player.x, player.y, npc.x, npc.y);
    let destination_in_range = crate::skills::source_magic_destination_contains(
        impact.target_x,
        impact.target_y,
        npc.x,
        npc.y,
    );
    let path_clear = !projectile
        || world.data.passability.is_segment_passable(
            &impact.map_id,
            impact.actor_x,
            impact.actor_y,
            npc.x,
            npc.y,
            false,
        );
    // `RecvNpcBeMagic` spends the report allowance before it validates
    // the target (GameMain.cpp:4405-4416), so geometry rejections below
    // still consume `m_Check[3]`/`m_Check[4]`.
    if reserve_source_skill_hit(player, &npc.id) {
        match source_magic_report(actor_in_range, destination_in_range, path_clear) {
            SourceMagicReport::Dropped => {}
            SourceMagicReport::Resync => {
                outcome.resync_npcs.push(crate::world::npc_view(npc));
            }
            SourceMagicReport::Hit => outcome.target_ids.push(npc.id.clone()),
        }
    }
}

fn begin_source_skill_impact(
    player: &mut PlayerState,
    cast_token: u64,
    geometry_phase: u16,
) -> Option<bool> {
    let Some(budget) = player
        .pending_skill_impact_budgets
        .iter_mut()
        .find(|budget| budget.cast_token == cast_token)
    else {
        return None;
    };
    budget.remaining_impacts = budget.remaining_impacts.saturating_sub(1);
    Some(!budget.retired_objects.contains(&geometry_phase))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SourceMagicReport {
    Dropped,
    Resync,
    Hit,
}

/// `RecvNpcBeMagic` target checks after the allowance (GameMain.cpp:
/// 4428-4438): a monster beyond 260×160 of the cast destination (or behind an
/// obstacle for a projectile) only bumps `m_CheckMagic`; one beyond 400×300
/// of the caster gets `SendNpcRun(Npc, Spc)`, a private position resync of
/// the stale monster (19152-19163), instead of damage.
pub(crate) fn source_magic_report(
    actor_in_range: bool,
    destination_in_range: bool,
    path_clear: bool,
) -> SourceMagicReport {
    if !destination_in_range || !path_clear {
        SourceMagicReport::Dropped
    } else if !actor_in_range {
        SourceMagicReport::Resync
    } else {
        SourceMagicReport::Hit
    }
}

/// `RecvNpcBeMagic` report allowance (GameMain.cpp:4405-4416). The shared
/// pool `m_Check[3]` and the release window `m_Check[6]` gate every report;
/// the report spends one pool hit even when it is refused afterwards. Once
/// the cast's `伤害次数` (`m_Check[4]`) is used, only a repeat on the last
/// recorded target is refused; a different target is accepted without
/// becoming the recorded one.
pub(crate) fn reserve_source_skill_hit(player: &mut PlayerState, target_id: &str) -> bool {
    if player.source_magic_hit_pool <= 0 || player.source_magic_window_secs <= 0 {
        return false;
    }
    player.source_magic_hit_pool -= 1;
    if player.source_magic_repeat_hits <= 0 {
        return player.source_magic_last_target != target_id;
    }
    player.source_magic_repeat_hits -= 1;
    player.source_magic_last_target = target_id.to_string();
    true
}

/// `RecvSpcMagic` (GameMain.cpp:1973-1978): every accepted cast adds its
/// `伤害上限` to the shared report pool, capped at `最大法攻次数` = 10, and
/// reloads the repeat allowance with its `伤害次数`.
pub(crate) fn charge_source_magic_hit_pool(
    player: &mut PlayerState,
    damage_cap: i32,
    damage_hits: i32,
) {
    player.source_magic_hit_pool = player
        .source_magic_hit_pool
        .saturating_add(damage_cap)
        .min(SOURCE_MAX_MAGIC_HITS);
    player.source_magic_repeat_hits = damage_hits;
}

/// `最大法攻次数` / `法术有效时间` defaults (GameMain.cpp:211, 218).
const SOURCE_MAX_MAGIC_HITS: i32 = 10;
pub(crate) const SOURCE_MAGIC_WINDOW_SECS: i32 = 3;

fn finish_source_skill_impact(player: &mut PlayerState, cast_token: u64) {
    player
        .pending_skill_impact_budgets
        .retain(|budget| budget.cast_token != cast_token || budget.remaining_impacts > 0);
}

fn retire_source_skill_object(player: &mut PlayerState, cast_token: u64, geometry_phase: u16) {
    if let Some(budget) = player
        .pending_skill_impact_budgets
        .iter_mut()
        .find(|budget| budget.cast_token == cast_token)
    {
        budget.retired_objects.insert(geometry_phase);
    }
}

struct SourceCatchResolution {
    publication: Option<CatchPublication>,
    messages: Vec<S2cMsg>,
    inventory_changed: bool,
    skill_changed: bool,
}

impl SourceCatchResolution {
    fn rejected(text: &str) -> Self {
        Self {
            publication: None,
            messages: vec![S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text: text.to_string(),
            }],
            inventory_changed: false,
            skill_changed: false,
        }
    }
}

/// INTENTIONAL USER-REQUESTED DIVERGENCE (2026-11-15): "remove 捕捉概率".
///
/// The original `TMainForm::CatchPetNpc` (GameServer GameMain.cpp) rejected
/// targets above half HP ("怪物血高于一半时无法捕捉") and then succeeded only
/// when `GmRandom(1, 5 + m_Class * 20) == 1`. By user decision both the HP
/// gate and the random chance are removed: once a target passes every other
/// source rule (capturable pet item, caster level, skill level) the catch
/// always succeeds, even at full HP. Bag-full, cost, and cooldown rules are
/// unchanged.
fn source_catch_succeeds_for_eligible_target(_target: &xlqy3_shared::models::NpcInstance) -> bool {
    true
}

async fn process_source_catch_with_rng<R: Rng>(
    target_id: &str,
    skill_index: usize,
    player: &mut PlayerState,
    world: &SharedWorld,
    rng: &mut R,
) -> Result<SourceCatchResolution> {
    let mut world = world.lock().await;
    let Some(map) = world.maps.get(&player.map) else {
        return Ok(SourceCatchResolution::rejected(xlqy3_shared::tr!("当前地图无法捕捉宠物")));
    };
    let Some(index) = map.npcs.iter().position(|npc| {
        npc.id == target_id && npc.entity_kind == EntityKind::Enemy && npc.is_alive()
    }) else {
        return Ok(SourceCatchResolution::rejected(xlqy3_shared::tr!("此动物/怪物无法捕捉")));
    };
    let before = map.npcs[index].clone();
    let Some(definition) = world.data.items.definition(&before.template.name) else {
        return Ok(SourceCatchResolution::rejected(xlqy3_shared::tr!(
            "此动物/怪物无法捕捉"
        )));
    };
    if definition.kind.source_id != 8 {
        return Ok(SourceCatchResolution::rejected(xlqy3_shared::tr!("此动物/怪物无法捕捉")));
    }
    if player.level < before.template.level {
        return Ok(SourceCatchResolution::rejected(
            xlqy3_shared::tr!("不能捕捉比自己等级高的动物"),
        ));
    }
    let learned_level = player.skills[skill_index].level;
    if i32::from(learned_level) < i32::from(before.template.level) / 10 {
        return Ok(SourceCatchResolution::rejected(
            xlqy3_shared::tr!("技能等级不够无法捕捉此动物"),
        ));
    }
    if !source_catch_succeeds_for_eligible_target(&before) {
        // Original failed-roll behavior: the untargeted NPC aggroes the
        // caster. Kept for structure; the override never fails.
        return Ok(SourceCatchResolution {
            publication: Some(CatchPublication::FailureAggro {
                map_id: player.map.clone(),
                target_id: target_id.to_string(),
                player_name: player.name.clone(),
            }),
            messages: Vec::new(),
            inventory_changed: false,
            skill_changed: false,
        });
    }

    let item = world
        .data
        .items
        .new_source_slot_with_rng(&before.template.name, 1, rng)?;
    if crate::inventory::receive_source_item_to_bag(&mut player.inventory, &world.data.items, item)
        .is_err()
    {
        return Ok(SourceCatchResolution::rejected(
            xlqy3_shared::tr!("背包已满，无法获得捕捉到的宠物"),
        ));
    }
    let position = world
        .data
        .passability
        .random_source_npc_position(&player.map, rng)
        .with_context(|| format!("catch could not relocate NPC on '{}'", player.map))?;
    let mut after = before.clone();
    after.x = position.x;
    after.y = position.y;
    after.home_x = position.x;
    after.home_y = position.y;
    after.direction = position.direction;
    after.hp = after.template.life_max;
    after.state = EntityState::Stand;
    after.active_ai = false;

    let skill_before = player.skills[skill_index].clone();
    if i32::from(learned_level) - i32::from(before.template.level) / 10 < 3 {
        crate::crafting::add_live_exp(
            &mut player.skills[skill_index],
            i32::from(learned_level) + 1,
        );
    }
    let map = world
        .maps
        .get_mut(&player.map)
        .expect("catch map disappeared under its world lock");
    let removed = map.npcs.remove(index);
    debug_assert_eq!(removed.id, before.id);
    Ok(SourceCatchResolution {
        publication: Some(CatchPublication::Success {
            map_id: player.map.clone(),
            index,
            before,
            after,
        }),
        messages: Vec::new(),
        inventory_changed: true,
        skill_changed: player.skills[skill_index] != skill_before,
    })
}

async fn apply_source_skill_impact(
    impact: PendingSkillImpact,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    publications: &mut Vec<WorldMutationPublication>,
) -> Result<()> {
    let Some(active_object) =
        begin_source_skill_impact(player, impact.cast_token, impact.geometry_phase)
    else {
        return Ok(());
    };
    if !active_object {
        finish_source_skill_impact(player, impact.cast_token);
        return Ok(());
    }
    let cast_token = impact.cast_token;
    if player.dead || player.map != impact.map_id {
        finish_source_skill_impact(player, cast_token);
        return Ok(());
    }
    let Some(skill_index) = player
        .skills
        .iter()
        .position(|entry| entry.skill_id == impact.skill_id)
    else {
        finish_source_skill_impact(player, cast_token);
        return Ok(());
    };
    let entry = player.skills[skill_index].clone();
    if entry.level != impact.learned_level {
        finish_source_skill_impact(player, cast_token);
        return Ok(());
    }
    let Some((template, level)) = ({
        let world = world.lock().await;
        world
            .data
            .skills
            .get_by_id(&impact.skill_id)
            .cloned()
            .and_then(|template| {
                crate::skills::runtime_level_for_entry(&template, &entry)
                    .map(|level| (template, level))
            })
    }) else {
        finish_source_skill_impact(player, cast_token);
        return Ok(());
    };
    let Some(function) = crate::skills::source_skill_function(&template) else {
        finish_source_skill_impact(player, cast_token);
        return Ok(());
    };
    if !function.is_offensive() {
        finish_source_skill_impact(player, cast_token);
        return Ok(());
    }

    let targets = source_skill_enemy_impacts(player, world, &template, &level, &impact).await;
    for npc in &targets.resync_npcs {
        send!(writer, S2cMsg::NpcChanged { npc: npc.clone() });
    }
    if targets.retire_object {
        retire_source_skill_object(player, cast_token, impact.geometry_phase);
        let (retire_x, retire_y) = targets
            .retire_point
            .unwrap_or((impact.target_x, impact.target_y));
        let presentation =
            retired_skill_presentation(player, &impact, retire_x, retire_y, targets.explode);
        send!(writer, presentation.clone());
        publications.push(WorldMutationPublication::MapEvent(MapEventPublication {
            map_id: impact.map_id.clone(),
            event: presentation,
        }));
    }
    let deterministic_catch_seed = {
        let mut world = world.lock().await;
        world.debug_random_seed.map(|seed| {
            let counter = world.debug_random_counter;
            world.debug_random_counter = counter.wrapping_add(1);
            seed.wrapping_add(counter)
        })
    };
    let mut catch_rng = deterministic_catch_seed.map_or_else(
        rand::rngs::SmallRng::from_entropy,
        rand::rngs::SmallRng::seed_from_u64,
    );
    for target_id in targets.target_ids {
        if function == crate::skills::SourceSkillFunction::Catch {
            let resolution = process_source_catch_with_rng(
                &target_id,
                skill_index,
                player,
                world,
                &mut catch_rng,
            )
            .await?;
            for message in resolution.messages {
                send!(writer, message);
            }
            if resolution.inventory_changed {
                send!(writer, inventory_update(player));
                // Source task item progress is inventory-backed. Catching a
                // live pet therefore changes the visible objective in the
                // same committed command even though it is not a kill drop.
                send!(writer, task_snapshot(player, world).await);
            }
            if resolution.skill_changed {
                send!(
                    writer,
                    S2cMsg::SkillList {
                        skills: player.skills.clone(),
                        quick_skill_ids: player.quick_skill_ids.to_vec(),
                    }
                );
            }
            if let Some(publication) = resolution.publication {
                publications.push(WorldMutationPublication::Catch(publication));
            }
            continue;
        }
        let result = if target_id.starts_with("entity/summon/") {
            process_summon_target_attack(&target_id, player, world, ActionKind::Skill, &entry.name)
                .await?
        } else {
            process_attack(&target_id, player, world, ActionKind::Skill, &entry.name).await?
        };
        let Some(mut result) = result else {
            continue;
        };
        let moon_box_recheck = if result.killed {
            run_moon_box_kill_recheck(player, world, &result.npc_name).await?
        } else {
            None
        };
        correlate_skill_action_in_place(
            &mut result.action_result,
            &impact.skill_id,
            impact.client_action_id,
        );
        if let Some(publication) = result.publication.as_mut() {
            publication.correlate_skill_action(&impact.skill_id, impact.client_action_id);
            if let Some(advance) = &moon_box_recheck {
                for message in moon_box_recheck_public_messages(advance) {
                    publication.push_public_event(message);
                }
            }
        }
        send!(writer, result.action_result.clone());
        for event in result.direct_events.drain(..) {
            send!(writer, event);
        }
        if let Some(advance) = &moon_box_recheck {
            let task_data = std::sync::Arc::clone(&world.lock().await.data);
            for message in moon_box_recheck_direct_messages(player, &task_data, advance) {
                send!(writer, message);
            }
        }
        if result.killed {
            send!(writer, attr_update(player, world).await);
        }
        if result.killed && result.leveled_up {
            send!(
                writer,
                S2cMsg::LevelUp {
                    level: result.new_level,
                    base_pts: player.base_pts,
                }
            );
            send!(
                writer,
                crate::session::level_effect::publish_player_level_effect(player, world).await
            );
        }
        if let Some(publication) = result.publication.take() {
            publications.push(publication.into());
        }
    }
    finish_source_skill_impact(player, cast_token);
    Ok(())
}

fn source_skill_level_effect(level: &crate::skills::SkillLevel, key: &str) -> i32 {
    level.effects.get(key).copied().unwrap_or(0)
}

fn apply_source_enhance_relocation_with_rng(
    player: &mut PlayerState,
    passability: &passability::PassabilityMap,
    level: &crate::skills::SkillLevel,
    learned_level: u8,
    destination_x: u16,
    destination_y: u16,
    rng: &mut impl Rng,
) -> bool {
    let before = (player.x, player.y);
    let move_chance = source_skill_level_effect(level, "move");
    if move_chance > 0
        && rng.gen_range(1..=100) < move_chance
        && passability.collision_at(&player.map, destination_x, destination_y)
            == passability::CollisionClass::Passable
        && player.x.abs_diff(destination_x) < 1_280
        && player.y.abs_diff(destination_y) < 960
    {
        let snapped_x = u32::from(destination_x - destination_x % passability::CELL_WIDTH)
            + u32::from(passability::CELL_WIDTH / 2);
        let snapped_y = u32::from(destination_y - destination_y % passability::CELL_HEIGHT)
            + u32::from(passability::CELL_HEIGHT / 2);
        if let (Ok(x), Ok(y)) = (u16::try_from(snapped_x), u16::try_from(snapped_y)) {
            player.x = x;
            player.y = y;
        }
    }

    if source_skill_level_effect(level, "random") > 0 {
        if let Some((x, y)) = passability.random_source_skill_position(
            &player.map,
            player.x,
            player.y,
            learned_level,
            rng,
        ) {
            player.x = x;
            player.y = y;
        }
    }
    (player.x, player.y) != before
}

async fn prepare_source_skill_visibility_refresh(
    player: &PlayerState,
    visibility: &SessionVisibility,
    world: &SharedWorld,
    writer: &mut Out,
    publications: &mut Vec<SessionTeleportPublication>,
) -> Result<()> {
    let (view, npcs, items, map_rx) = {
        let world = world.lock().await;
        let map = world
            .maps
            .get(&player.map)
            .ok_or_else(|| anyhow::anyhow!("skill relocation map is not loaded"))?;
        (
            world.client_view(&player.map, player.x, player.y),
            world.visible_entities_at(&player.map, player.x, player.y, &player.name),
            world.visible_floor_items_at(&player.map, player.x, player.y),
            Some(map.subscribe()),
        )
    };
    // A same-map source-skill relocation refreshes the nearby list; it does
    // not re-enter the map. Preserve client-local AutoPickItem deletions in
    // both the wire snapshot and the visibility state published after commit.
    let mut next_visibility = visibility.clone();
    let snapshot =
        next_visibility.replace_with_items(&player.map, view, &npcs, &items);
    npc_motion::write_projection(world, &player.map, writer, snapshot).await?;
    publications.push(SessionTeleportPublication {
        map_rx,
        visibility: next_visibility,
    });
    Ok(())
}

async fn release_source_skill(
    cast: PendingSkillCast,
    now: Instant,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    publications: &mut Vec<WorldMutationPublication>,
    player_state_publications: &mut Vec<PlayerStatePublication>,
) -> Result<()> {
    let Some(skill_index) = player
        .skills
        .iter()
        .position(|entry| entry.skill_id == cast.skill_id)
    else {
        return Ok(());
    };
    let entry = player.skills[skill_index].clone();
    let Some((template, level)) = ({
        let world = world.lock().await;
        world
            .data
            .skills
            .get_by_id(&cast.skill_id)
            .cloned()
            .and_then(|template| {
                crate::skills::runtime_level_for_entry(&template, &entry)
                    .map(|level| (template, level))
            })
    }) else {
        return Ok(());
    };
    if player.dead
        || player.map != cast.map_id
        || player.entity_state != EntityState::Magic
        || entry.level != cast.learned_level
    {
        if player.entity_state == EntityState::Magic {
            movement::stand(player, player.move_direction);
            player.entity_state = EntityState::Stand;
        }
        return Ok(());
    }
    let Some(function) = crate::skills::source_skill_function(&template) else {
        movement::stand(player, player.move_direction);
        player.entity_state = EntityState::Stand;
        send!(
            writer,
            rejected_player_action(
                player,
                ActionKind::Skill,
                &cast.target_id,
                &entry.name,
                "unsupported-skill-function",
            )
        );
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
        return Ok(());
    };
    if let Some(reason) = function.active_cast_rejection() {
        movement::stand(player, player.move_direction);
        player.entity_state = EntityState::Stand;
        send!(
            writer,
            rejected_player_action(
                player,
                ActionKind::Skill,
                &cast.target_id,
                &entry.name,
                reason,
            )
        );
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
        return Ok(());
    }
    if !crate::inventory::has_skill_cast_item(player, &level.req_item) {
        movement::stand(player, player.move_direction);
        player.entity_state = EntityState::Stand;
        send!(
            writer,
            rejected_player_action(
                player,
                ActionKind::Skill,
                &cast.target_id,
                &entry.name,
                "cast-item-missing-at-release",
            )
        );
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
        return Ok(());
    }

    let consumed_item = crate::inventory::consume_skill_cast_item(player, &level.req_item)
        .map_err(|error| anyhow::anyhow!(error.0))?;
    let maxima = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            let stats = crate::effects::effective_player_stats(player, &world.data.skills);
            [
                stats.life_max,
                stats.thew_max,
                stats.mana_max,
                stats.dander_max,
            ]
        })
    })
    .await;
    crate::skills::consume_source_cast_resources_with_maxima(player, &level, maxima);
    // Source GameMain.cpp:1914 zeroes m_Timer for 下个技能无冷却, but the same
    // cast then sets it back to m_Interval (1923 / 11869): no effect.
    player.skills[skill_index].cooldown_ticks = level.timing.cooldown;
    player.pending_item_use = None;
    movement::stand(player, player.move_direction);
    skill_release::begin(player, now);
    // `法术有效时间` opens when the magic is released (GameMain.cpp:1925,
    // 11871); later object reports are refused once it has elapsed.
    player.source_magic_window_secs = SOURCE_MAGIC_WINDOW_SECS;

    for presentation in released_skill_presentations(player, &cast, template.move_code) {
        send!(writer, presentation.clone());
        publications.push(WorldMutationPublication::MapEvent(MapEventPublication {
            map_id: cast.map_id.clone(),
            event: presentation,
        }));
    }

    // `RecvSpcMagic`「防止PK无敌作弊」(GameMain.cpp:1968-1972): ATTACK and
    // LOWER casts queue `SpcPkMpc` hurts on players the gate allows.
    if matches!(
        function,
        crate::skills::SourceSkillFunction::Attack | crate::skills::SourceSkillFunction::Lower
    ) {
        publications.push(WorldMutationPublication::PvpSkill(
            crate::world::pvp_skill::PvpSkillCast {
                caster_name: player.name.clone(),
                map_id: cast.map_id.clone(),
                skill_id: template.id.clone(),
                caster_x: cast.actor_x,
                caster_y: cast.actor_y,
                dest_x: cast.target_x,
                dest_y: cast.target_y,
                target_player: cast
                    .target_id
                    .strip_prefix("entity/player/")
                    .unwrap_or_default()
                    .to_string(),
            },
        ));
    }
    if function.is_offensive() && template.damage_cap > 0 {
        let schedule = crate::skills::source_impact_schedule(
            template.move_code,
            cast.learned_level,
            &level,
            &template.anim_timing,
            cast.actor_x,
            cast.actor_y,
            cast.target_x,
            cast.target_y,
        );
        if !schedule.is_empty() {
            let cast_token = cast.geometry_seed;
            player
                .pending_skill_impact_budgets
                .push(PendingSkillImpactBudget {
                    cast_token,
                    remaining_impacts: u16::try_from(schedule.len()).unwrap_or(u16::MAX),
                    retired_objects: HashSet::new(),
                });
            for scheduled in schedule {
                let impact = PendingSkillImpact {
                    cast_token,
                    skill_id: cast.skill_id.clone(),
                    client_action_id: cast.client_action_id,
                    learned_level: cast.learned_level,
                    target_type: cast.target_type,
                    target_id: cast.target_id.clone(),
                    target_x: cast.target_x,
                    target_y: cast.target_y,
                    map_id: cast.map_id.clone(),
                    actor_x: cast.actor_x,
                    actor_y: cast.actor_y,
                    direction: cast.direction,
                    geometry_seed: cast.geometry_seed,
                    geometry_phase: scheduled.geometry_phase,
                    geometry_step: scheduled.geometry_step,
                    projectile_begin: scheduled.projectile_begin,
                    projectile_end: scheduled.projectile_end,
                    timer_carry: scheduled.timer_carry,
                    completes_object: scheduled.completes_object,
                    impact_at: now + scheduled.delay,
                };
                if scheduled.delay.is_zero() {
                    apply_source_skill_impact(impact, player, world, writer, publications).await?;
                } else {
                    player.pending_skill_impacts.push(impact);
                }
            }
        }
    } else if function == crate::skills::SourceSkillFunction::Summon {
        let intent = crate::summons::resolve_player_skill_intent(
            &player.name,
            player.level,
            &cast.map_id,
            cast.actor_x,
            cast.actor_y,
            cast.direction,
            &template,
            &level,
            cast.learned_level,
        )?;
        publications.push(WorldMutationPublication::SummonReplace(intent));
    } else if !cast.target_id.is_empty()
        && matches!(
            function,
            crate::skills::SourceSkillFunction::Enhance
                | crate::skills::SourceSkillFunction::Recover
                | crate::skills::SourceSkillFunction::Relive
                | crate::skills::SourceSkillFunction::Turn
        )
    {
        let target_player = cast
            .target_id
            .strip_prefix("entity/player/")
            .filter(|name| !name.is_empty())
            .ok_or_else(|| anyhow::anyhow!("validated player skill target lost its identity"))?;
        // `SetSpcStateEffect` sets the caster-owned KsSkill active even when
        // IsBeMagic redirects the shared effect slots to another player.
        if function == crate::skills::SourceSkillFunction::Enhance {
            crate::effects::activate_owned_skill(
                &mut player.effects,
                &template.id,
                i32::from(level.timing.duration),
            );
            crate::effects::age_owned_skill_from_cast_start(
                &mut player.effects,
                &template.id,
                i32::from(level.timing.duration),
                i32::from(level.timing.cast_delay),
            );
        }
        publications.push(WorldMutationPublication::PlayerSkillEffect(
            crate::world::PlayerSkillEffect {
                target_player: target_player.to_string(),
                caster_name: player.name.clone(),
                map_id: cast.map_id.clone(),
                skill_id: template.id.clone(),
                learned_level: cast.learned_level,
            },
        ));
    } else if cast.target_id.is_empty()
        && (matches!(
            function,
            crate::skills::SourceSkillFunction::Enhance
                | crate::skills::SourceSkillFunction::Recover
                | crate::skills::SourceSkillFunction::Rebound
                | crate::skills::SourceSkillFunction::Immunity
                | crate::skills::SourceSkillFunction::Turn
                | crate::skills::SourceSkillFunction::Append
        ) || (function == crate::skills::SourceSkillFunction::Lower
            && template.damage_cap == 0
            && template.target == "SELF_OR_CASTER_AREA"))
    {
        let sacrifices_summon = level
            .effects
            .get("summon_life")
            .is_some_and(|value| *value > 0);
        if sacrifices_summon {
            if let Some(publication) = reserve_owned_summon_sacrifice(player, world).await {
                let maximum = world_job::run(world, player, |world, job_player| {
                    world_job::with_player(world, job_player, |world, player| {
                        crate::effects::effective_player_stats(player, &world.data.skills).life_max
                    })
                })
                .await;
                player.life = crate::effects::source_add_resource(
                    player.life,
                    level.stat_bonus.bonus_life,
                    maximum,
                );
                publications.push(WorldMutationPublication::SummonSacrifice(publication));
            }
        }
        let world = world.lock().await;
        let relocated = if function == crate::skills::SourceSkillFunction::Enhance {
            let mut rng = rand::rngs::SmallRng::from_entropy();
            apply_source_enhance_relocation_with_rng(
                player,
                &world.data.passability,
                &level,
                cast.learned_level,
                cast.target_x,
                cast.target_y,
                &mut rng,
            )
        } else {
            false
        };
        crate::effects::apply_player_skill(player, &world.data.skills, &template, &level);
        crate::effects::age_owned_skill_from_cast_start(
            &mut player.effects,
            &template.id,
            i32::from(level.timing.duration),
            i32::from(level.timing.cast_delay),
        );
        drop(world);
        if relocated {
            // `SendSpcStateEffect` carries the one-shot EFFECT_MOVE
            // coordinates and immediately clears the source slot. MoveResult
            // is the web protocol's authoritative local-position correction.
            player.effects.values[crate::effects::VALUE_MOVE] = 1;
            send!(
                writer,
                S2cMsg::MoveResult {
                    x: player.x,
                    y: player.y,
                    accepted: true,
                }
            );
            player.effects.values[crate::effects::VALUE_MOVE] = 0;
            publications.push(WorldMutationPublication::SkillRelocation(
                SkillRelocationPublication {
                    player: player.clone(),
                },
            ));
        }
    }

    send!(writer, state_update(player, world).await);
    send!(
        writer,
        S2cMsg::SkillList {
            skills: player.skills.clone(),
            quick_skill_ids: player.quick_skill_ids.to_vec(),
        }
    );
    if consumed_item.is_some() {
        send!(writer, inventory_update(player));
    }
    player_state_publications.push(PlayerStatePublication {
        player: player.clone(),
    });
    Ok(())
}

async fn preflight_source_task_reset(
    player: &PlayerState,
    world: &SharedWorld,
    task_id: &str,
    expected_revision: u64,
) -> Result<crate::task_ir::IrScript> {
    let world = world.lock().await;
    let ir = world
        .data
        .task_ir
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?;
    let (_, script) = ir
        .reset_script_for_task(task_id)
        .ok_or_else(|| anyhow::anyhow!("task has no exact reset capability"))?;
    let completion_steps = world
        .data
        .task_objectives
        .completion_steps(task_id)
        .ok_or_else(|| anyhow::anyhow!("task reset has no selected definition"))?;
    crate::task_state::validate_source_reset(player, task_id, expected_revision, completion_steps)?;
    Ok(script.clone())
}

#[allow(clippy::too_many_arguments)]
async fn execute_source_task_reset(
    player: &mut PlayerState,
    world: &SharedWorld,
    visibility: &SessionVisibility,
    task_id: &str,
    script: &crate::task_ir::IrScript,
    writer: &mut Out,
    player_state_publications: &mut Vec<PlayerStatePublication>,
    task_world_publications: &mut Vec<TaskWorldPublication>,
    deleted_character_counts: &HashMap<String, u32>,
    active_character_names: &HashSet<String>,
    task_database_actions: &mut Vec<crate::task_ir::TaskDatabaseAction>,
) -> Result<()> {
    let source_log_order_before = player.task_state.source_log_order.clone();
    let mut dialogue = crate::task_ir::TaskDialogueSession::new_detached_script(
        script,
        format!("task-reset/{task_id}"),
        player,
    )?;
    dialogue.set_deleted_character_counts(deleted_character_counts.clone());
    dialogue.set_active_character_names(active_character_names.clone());
    let advance = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| -> anyhow::Result<_> {
            Ok({
                let mut online_players = world.source_connection_snapshot();
                online_players.attach_client_visibility(visibility, player);
                let crate::world::World {
                    data: game_data,
                    maps,
                    source_drops,
                    source_death_scripts,
                    ..
                } = &mut *world;
                let crate::world::GameData {
                    task_ir,
                    task_objectives,
                    items,
                    crafting,
                    skills,
                    source_portals,
                    passability,
                    source_flowers,
                    ..
                } = &**game_data;
                let ir = task_ir
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?;
                dialogue.start_with_authoritative_world_runtime(
                    player,
                    task_objectives,
                    items,
                    crafting,
                    skills,
                    ir,
                    &online_players,
                    maps,
                    source_portals,
                    passability,
                    source_drops,
                    source_flowers,
                    source_death_scripts,
                )?
            })
        })
    })
    .await?;
    anyhow::ensure!(
        advance.complete,
        "task reset script attempted to yield an interactive or delayed capability"
    );
    anyhow::ensure!(
        !advance.effects.travel_changed,
        "task reset script attempted an unsupported travel transition"
    );
    let removed =
        crate::task_state::finalize_source_reset(player, task_id, &source_log_order_before)?;

    for message in task_presentation_messages(&advance.effects) {
        send!(writer, message);
    }
    for message in advance.presentation_messages.iter().cloned() {
        send!(writer, message);
    }
    let mutation_messages = task_mutation_messages(player, world, &advance.effects).await;
    for message in mutation_messages {
        send!(writer, message);
    }
    if advance.mutated || !removed.is_empty() {
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
    }
    send!(writer, task_snapshot(player, world).await);
    if !advance.world_actions.is_empty() {
        task_world_publications.push(TaskWorldPublication {
            actions: advance.world_actions,
        });
    }
    task_database_actions.extend(advance.database_actions);
    Ok(())
}

const SOURCE_TASK_HINT_SCRIPT_ID: &str = "talk\\主角\\系统提示.txt";
const SOURCE_CASH_SHOP_MENU_SCRIPT_ID: &str = "talk\\主角\\藏珍阁.txt";

fn assistant_learning_script(
    skill_id: &str,
    discipline: u8,
) -> std::result::Result<&'static str, &'static str> {
    if !skill_id.is_empty() {
        return Err("invalid-assistant-learning-payload");
    }
    match discipline {
        0 => Ok(xlqy3_shared::tr!("talk\\杭州城\\释家传功长老.txt")),
        1 => Ok(xlqy3_shared::tr!("talk\\杭州城\\儒家传功长老.txt")),
        2 => Ok(xlqy3_shared::tr!("talk\\杭州城\\道家传功长老.txt")),
        3 => Ok(xlqy3_shared::tr!("talk\\杭州城\\生活技能指导员.txt")),
        _ => Err("invalid-assistant-learning-discipline"),
    }
}

#[cfg(test)]
#[test]
fn assistant_learning_uses_only_the_four_source_allowlisted_scripts() {
    // Arrange / Act / Assert
    assert_eq!(
        assistant_learning_script("", 0),
        Ok("talk\\杭州城\\释家传功长老.txt")
    );
    assert_eq!(
        assistant_learning_script("", 1),
        Ok("talk\\杭州城\\儒家传功长老.txt")
    );
    assert_eq!(
        assistant_learning_script("", 2),
        Ok("talk\\杭州城\\道家传功长老.txt")
    );
    assert_eq!(
        assistant_learning_script("", 3),
        Ok("talk\\杭州城\\生活技能指导员.txt")
    );
    assert_eq!(
        assistant_learning_script("talk\\anything.txt", 0),
        Err("invalid-assistant-learning-payload")
    );
    assert_eq!(
        assistant_learning_script("", 4),
        Err("invalid-assistant-learning-discipline")
    );
}

#[allow(clippy::too_many_arguments)]
async fn execute_source_detached_client_script(
    script_id: &str,
    interaction_id: &str,
    player: &mut PlayerState,
    world: &SharedWorld,
    visibility: &SessionVisibility,
    writer: &mut Out,
    teleport_publications: &mut Vec<TeleportPublication>,
    session_teleport_publications: &mut Vec<SessionTeleportPublication>,
    player_state_publications: &mut Vec<PlayerStatePublication>,
    task_dialogue_publications: &mut Vec<TaskDialoguePublication>,
    task_world_publications: &mut Vec<TaskWorldPublication>,
    deleted_character_counts: &HashMap<String, u32>,
    active_character_names: &HashSet<String>,
    task_database_actions: &mut Vec<crate::task_ir::TaskDatabaseAction>,
) -> Result<()> {
    let (script, client_variables, screen_fade, compact_selection) = {
        let world = world.lock().await;
        anyhow::ensure!(
            !world.task_dialogues.contains_key(&player.name),
            "a source dialogue is already active"
        );
        let script = world
            .data
            .task_ir
            .as_ref()
            .and_then(|catalogue| catalogue.script(script_id))
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("source client script is unavailable: {script_id}"))?;
        (
            script,
            world.client_script_variables.get(&player.name).cloned(),
            world
                .character_sessions
                .get(&player.name)
                .map(|active| active.screen_fade.clone()),
            world
                .character_sessions
                .get(&player.name)
                .map(|active| active.dialogue_selection),
        )
    };

    let player_before_hint = player.clone();
    let mut dialogue = crate::task_ir::TaskDialogueSession::new_detached_script(
        &script,
        interaction_id.into(),
        player,
    )?;
    dialogue.set_deleted_character_counts(deleted_character_counts.clone());
    dialogue.set_active_character_names(active_character_names.clone());
    if let Some(client_variables) = client_variables {
        dialogue.apply_connection_client_variables(&client_variables);
    }
    if let Some(screen_fade) = screen_fade {
        dialogue.apply_connection_screen_fade(&screen_fade);
    }
    if let Some(compact_selection) = compact_selection {
        dialogue.apply_connection_compact_selection(compact_selection);
    }

    let advance = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| -> anyhow::Result<_> {
            Ok({
                let mut online_players = world.source_connection_snapshot();
                online_players.attach_client_visibility(visibility, player);
                let crate::world::World {
                    data: game_data,
                    maps,
                    source_drops,
                    source_death_scripts,
                    ..
                } = &mut *world;
                let crate::world::GameData {
                    task_ir,
                    task_objectives,
                    items,
                    crafting,
                    skills,
                    source_portals,
                    passability,
                    source_flowers,
                    ..
                } = &**game_data;
                dialogue.start_with_authoritative_world_runtime(
                    player,
                    task_objectives,
                    items,
                    crafting,
                    skills,
                    task_ir
                        .as_ref()
                        .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?,
                    &online_players,
                    maps,
                    source_portals,
                    passability,
                    source_drops,
                    source_flowers,
                    source_death_scripts,
                )?
            })
        })
    })
    .await?;

    let complete = advance.complete;
    // The 强化 OK script now runs without its Sleep(75), so a gate that stops
    // it (一次只能强化一件物品, …) ends the started 强化 here, not on resume.
    let enhance_unfinished =
        equipment_enhance::needs_unfinished(interaction_id, complete, &advance.effects);
    let travel_changed = advance.effects.travel_changed;
    task_dialogue_publications.push(TaskDialoguePublication {
        player_name: player.name.clone(),
        before: None,
        client_variables: dialogue.connection_client_variables().clone(),
        screen_fade: dialogue.connection_screen_fade().clone(),
        compact_selection: dialogue.connection_compact_selection(),
        after: (!complete).then_some(dialogue),
    });
    for message in task_presentation_messages(&advance.effects) {
        send!(writer, message);
    }
    for message in advance.presentation_messages.iter().cloned() {
        send!(writer, message);
    }
    if travel_changed {
        prepare_source_task_teleport(
            &player_before_hint,
            player,
            &script.virtual_path,
            world,
            writer,
            teleport_publications,
            session_teleport_publications,
        )
        .await?;
    }
    let task_messages = task_mutation_messages(player, world, &advance.effects).await;
    if advance.mutated && !travel_changed {
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
    }
    if let Some(message) = advance.message {
        send!(writer, message);
    }
    for message in task_messages {
        send!(writer, message);
    }
    if advance.mutated {
        send!(writer, task_snapshot(player, world).await);
    }
    if !advance.world_actions.is_empty() {
        task_world_publications.push(TaskWorldPublication {
            actions: advance.world_actions,
        });
    }
    task_database_actions.extend(advance.database_actions);
    if enhance_unfinished {
        send!(writer, equipment_enhance::unfinished(player));
    }
    Ok(())
}

/// Run one selected source task script (an NPC talk script or a trap
/// script) as a task dialogue for `player`: the shared body of source
/// `KsScript::Load` for talk (`NM_NPC_TALK`) and `NM_RUN_SCRIPT` traps.
#[allow(clippy::too_many_arguments)]
async fn run_selected_source_script(
    source_script: crate::task_ir::IrScript,
    npc_id: String,
    npc_name: &str,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    visibility: &mut SessionVisibility,
    teleport_publications: &mut Vec<TeleportPublication>,
    session_teleport_publications: &mut Vec<SessionTeleportPublication>,
    player_state_publications: &mut Vec<PlayerStatePublication>,
    task_dialogue_publications: &mut Vec<TaskDialoguePublication>,
    task_world_publications: &mut Vec<TaskWorldPublication>,
    deleted_character_counts: &HashMap<String, u32>,
    active_character_names: &HashSet<String>,
) -> Result<()> {
    let player_before_source = player.clone();
    let previous_dialogue = world.lock().await.task_dialogues.remove(&player.name);
    let source_dialogue =
        match crate::task_ir::TaskDialogueSession::new(&source_script, npc_id.clone(), player) {
            Ok(mut dialogue) => {
                dialogue.set_deleted_character_counts(deleted_character_counts.clone());
                dialogue.set_active_character_names(active_character_names.clone());
                let advance = world_job::run(world, player, |world, job_player| {
                    world_job::with_player(world, job_player, |world, player| {
                        dialogue.apply_source_unix_ms(world.simulation_clock.unix_time_ms());
                        dialogue.apply_always_open_time_window_scripts(
                            world.always_open_entry_scripts(),
                        );
                        let mut online_players = world.source_connection_snapshot();
                        online_players.attach_client_visibility(visibility, player);
                        if let Some(client_variables) =
                            world.client_script_variables.get(&player.name).cloned()
                        {
                            dialogue.apply_connection_client_variables(&client_variables);
                        }
                        if let Some(screen_fade) = world
                            .character_sessions
                            .get(&player.name)
                            .map(|active| active.screen_fade.clone())
                        {
                            dialogue.apply_connection_screen_fade(&screen_fade);
                        }
                        if let Some(selection) = world
                            .character_sessions
                            .get(&player.name)
                            .map(|active| active.dialogue_selection)
                        {
                            dialogue.apply_connection_compact_selection(selection);
                        }
                        let crate::world::World {
                            data: game_data,
                            maps,
                            source_drops,
                            source_death_scripts,
                            ..
                        } = &mut *world;
                        let crate::world::GameData {
                            task_ir,
                            task_objectives,
                            items,
                            crafting,
                            skills,
                            source_portals,
                            passability,
                            source_flowers,
                            ..
                        } = &**game_data;
                        match task_ir.as_ref() {
                            Some(ir) => dialogue.start_with_authoritative_world_runtime(
                                player,
                                task_objectives,
                                items,
                                crafting,
                                skills,
                                ir,
                                &online_players,
                                maps,
                                source_portals,
                                passability,
                                source_drops,
                                source_flowers,
                                source_death_scripts,
                            ),
                            None => Err(anyhow::anyhow!("task IR catalogue is unavailable")),
                        }
                    })
                })
                .await;
                advance.map(|advance| (dialogue, advance))
            }
            Err(error) => Err(error),
        };
    match source_dialogue {
        Ok((dialogue, advance)) => {
            let complete = advance.complete;
            let travel_changed = advance.effects.travel_changed;
            task_dialogue_publications.push(TaskDialoguePublication {
                player_name: player.name.clone(),
                before: previous_dialogue,
                client_variables: dialogue.connection_client_variables().clone(),
                screen_fade: dialogue.connection_screen_fade().clone(),
                compact_selection: dialogue.connection_compact_selection(),
                after: (!complete).then_some(dialogue),
            });
            for message in task_presentation_messages(&advance.effects) {
                send!(writer, message);
            }
            for message in advance.presentation_messages.iter().cloned() {
                send!(writer, message);
            }
            if travel_changed {
                prepare_source_task_teleport(
                    &player_before_source,
                    player,
                    &source_script.virtual_path,
                    world,
                    writer,
                    teleport_publications,
                    session_teleport_publications,
                )
                .await?;
            }
            let task_messages = task_mutation_messages(player, world, &advance.effects).await;
            if advance.mutated && !travel_changed {
                player_state_publications.push(PlayerStatePublication {
                    player: player.clone(),
                });
            }
            if let Some(message) = advance.message {
                send!(writer, message);
            }
            for message in task_messages {
                send!(writer, message);
            }
            if advance.mutated {
                send!(writer, task_snapshot(player, world).await);
            }
            if !advance.world_actions.is_empty() {
                task_world_publications.push(TaskWorldPublication {
                    actions: advance.world_actions,
                });
            }
            return Ok(());
        }
        Err(error) => {
            if let Some(previous_dialogue) = previous_dialogue {
                world
                    .lock()
                    .await
                    .task_dialogues
                    .insert(player.name.clone(), previous_dialogue);
            }
            tracing::warn!(
                player = %player.name,
                npc = %npc_name,
                %error,
                "source dialogue execution failed closed"
            );
            return Err(error).with_context(|| {
                format!(
                    "selected source dialogue failed for map {:?}, NPC {:?}",
                    player.map, npc_name
                )
            });
        }
    }
}

async fn handle_msg_inner(
    msg: xlqy3_shared::models::C2sMsg,
    origin: CommandOrigin,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
    publications: &mut Vec<WorldMutationPublication>,
    teleport_publications: &mut Vec<TeleportPublication>,
    session_teleport_publications: &mut Vec<SessionTeleportPublication>,
    floor_pickup_publications: &mut Vec<FloorPickupPublication>,
    player_state_publications: &mut Vec<PlayerStatePublication>,
    task_dialogue_publications: &mut Vec<TaskDialoguePublication>,
    task_world_publications: &mut Vec<TaskWorldPublication>,
    deleted_character_counts: &HashMap<String, u32>,
    active_character_names: &HashSet<String>,
    task_database_actions: &mut Vec<crate::task_ir::TaskDatabaseAction>,
) -> Result<()> {
    use xlqy3_shared::models::C2sMsg;
    let simulation_clock = world.lock().await.simulation_clock.clone();

    // A trade that ended any way other than completion (cancel, decline,
    // partner disconnect, failed commit) leaves staged offers in m_TradeItem:
    // return them to the bag on the owner's next action (source
    // RecvTradeCancel, GameMain.cpp:4214-4231, keeps them in the list for the
    // player to drag back). Items that do not fit stay retrievable there.
    if origin == CommandOrigin::Client {
        restore_idle_staged_trade_offers(player, world, writer).await?;
        // 自动回收: equipment received since the last action is decomposed
        // before this one runs, so the bag the command sees is settled.
        for message in equipment_recycle::auto_recycle(player, world).await {
            send!(writer, message);
        }
    }

    let now_ms = simulation_clock.unix_time_ms();
    // Earlier committed receipts drained by the assistant controls below.
    let mut drained_item_lines = Vec::new();
    let statistics_messages = if origin == CommandOrigin::Client
        && matches!(
            &msg,
            C2sMsg::AssistantStatisticsRefresh { .. }
                | C2sMsg::AssistantStatisticsClear { .. }
                | C2sMsg::AssistantStatisticsImport { .. }
        ) {
        let mut w = world.lock().await;
        drained_item_lines
            .extend(assistant_statistics::drain_receipts(player, &mut w).item_lines);
        let mut runtime = w
            .assistant_runtimes
            .remove(&player.name)
            .unwrap_or_else(|| {
                let mut runtime = crate::assistant::Runtime::default();
                runtime.restore_statistics(&player.assistant_profile.statistics.counters);
                runtime
            });
        let messages = assistant_statistics::handle(&msg, player, &mut runtime);
        w.assistant_runtimes.insert(player.name.clone(), runtime);
        if let Some(online) = w.online.get_mut(&player.name) {
            online.assistant_profile = player.assistant_profile.clone();
        }
        messages
    } else {
        None
    };
    for line in std::mem::take(&mut drained_item_lines) {
        send!(writer, line);
    }
    if let Some(messages) = statistics_messages {
        for message in messages {
            send!(writer, message);
        }
        return Ok(());
    }
    let assistant_messages = if origin == CommandOrigin::Client {
        let mut world = world.lock().await;
        drained_item_lines
            .extend(assistant_statistics::drain_receipts(player, &mut world).item_lines);
        let mut runtime = world
            .assistant_runtimes
            .remove(&player.name)
            .unwrap_or_else(|| {
                let mut runtime = crate::assistant::Runtime::default();
                runtime.restore_statistics(&player.assistant_profile.statistics.counters);
                runtime
            });
        let previous_run_id = runtime.run_id;
        let switching_idle_origin_exchange = matches!(&msg, C2sMsg::AssistantStart { .. })
            && runtime.phase == crate::assistant::Phase::Exchanging
            && !runtime.run_checkbox_checked;
        let messages = assistant_control::dead_reply(&msg, player, &runtime).or_else(|| {
            crate::assistant::handle_control_command(
                &msg,
                &mut player.assistant_profile,
                &mut runtime,
                &mut world.next_assistant_run_id,
                now_ms,
            )
        });
        if matches!(&msg, C2sMsg::AssistantStart { .. })
            && (runtime.run_id != previous_run_id
                || (switching_idle_origin_exchange
                    && runtime.phase == crate::assistant::Phase::Searching))
        {
            // Source Run() updates SpcExp/SpcNumen on every checked edge,
            // including emSwapItem -> emNormal, without resetting m_Timer or
            // the existing run's accumulated statistics.
            runtime.reset_statistics_baseline(player.exp, i64::from(player.numen));
        }
        world
            .assistant_runtimes
            .insert(player.name.clone(), runtime);
        if messages.is_some() {
            if let Some(online) = world.online.get_mut(&player.name) {
                online.assistant_profile = player.assistant_profile.clone();
            }
        }
        messages
    } else {
        None
    };
    for line in std::mem::take(&mut drained_item_lines) {
        send!(writer, line);
    }
    if let Some(messages) = assistant_messages {
        let started_normal = matches!(&msg, C2sMsg::AssistantStart { .. })
            && messages.iter().any(|message| {
                matches!(
                    message,
                    S2cMsg::AssistantStateChanged {
                        phase: xlqy3_shared::models::AssistantRuntimePhase::Searching,
                        ..
                    }
                )
            });
        let stopped_exchange = matches!(&msg, C2sMsg::AssistantStop { .. })
            && messages.iter().any(|message| {
                matches!(
                    message,
                    S2cMsg::AssistantStateChanged {
                        phase: xlqy3_shared::models::AssistantRuntimePhase::Idle,
                        reason: xlqy3_shared::models::AssistantRuntimeStopReason::UserRequested,
                        ..
                    }
                )
            });
        for message in messages {
            send!(writer, message);
        }
        if stopped_exchange || started_normal {
            world.lock().await.assistant_exchanges.remove(&player.name);
        }
        let cancelled_navigation = world_job::run(world, player, |world, job_player| {
            world_job::with_player(world, job_player, |world, player| {
                let still_navigating = world
                    .assistant_runtimes
                    .get(&player.name)
                    .and_then(|runtime| runtime.pending_navigation_id)
                    .is_some();
                if still_navigating {
                    None
                } else {
                    world.assistant_navigations.remove(&player.name)
                }
            })
        })
        .await;
        if let Some(navigation) = cancelled_navigation {
            movement::retain_stopped_route_checkpoint(
                player,
                &navigation.map_id,
                navigation.last_accepted_checkpoint,
            );
            send!(
                writer,
                crate::assistant::motion_stopped(
                    &navigation,
                    player,
                    now_ms,
                    xlqy3_shared::models::MotionStopReason::Replanned,
                )
            );
        }
        return Ok(());
    }

    let detached_dead_dialogue_target = if origin == CommandOrigin::Client
        && player.dead
        && matches!(msg, C2sMsg::DialogueResponse { .. })
    {
        world
            .lock()
            .await
            .task_dialogues
            .get(&player.name)
            .map(|dialogue| dialogue.requires_entity_target())
    } else {
        None
    };
    let preserves_assistant = preserves_assistant_for_dead_detached_dialogue(
        player.dead,
        detached_dead_dialogue_target,
        &msg,
    );
    if origin == CommandOrigin::Client
        && !preserves_assistant
        && crate::assistant::is_manual_override_command(&msg)
    {
        let (stopped, navigation) = {
            let mut world = world.lock().await;
            world.assistant_exchanges.remove(&player.name);
            let stopped = world
                .assistant_runtimes
                .get_mut(&player.name)
                .and_then(|runtime| {
                    crate::assistant::manual_override(runtime, &player.assistant_profile, now_ms)
                });
            let navigation = world.assistant_navigations.remove(&player.name);
            (stopped, navigation)
        };
        if let Some(message) = stopped {
            // This state change is deliberately queued before the direct
            // command result: the action arbiter has already revoked the
            // assistant run before manual gameplay is evaluated.
            send!(writer, message);
        }
        if let Some(navigation) = navigation {
            movement::retain_stopped_route_checkpoint(
                player,
                &navigation.map_id,
                navigation.last_accepted_checkpoint,
            );
            send!(
                writer,
                crate::assistant::motion_stopped(
                    &navigation,
                    player,
                    now_ms,
                    xlqy3_shared::models::MotionStopReason::ManualOverride,
                )
            );
        }
    }

    match msg {
        C2sMsg::AssistantExchange { kind, running } => {
            tracing::debug!(
                player = %player.name,
                ?kind,
                running,
                "received assistant exchange command"
            );
            let messages = assistant_exchange::command(player, world, kind, running, now_ms).await;
            for message in messages {
                send!(writer, message);
            }
        }
        C2sMsg::Run {
            x,
            y,
            dest_x,
            dest_y,
            speed,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    // A finished release tail must not keep blocking movement.
                    let _ = skill_release::finish_due(player, simulation_clock.now());
                    let run_start = if player.dead {
                        None
                    } else {
                        Some(movement::begin_run(player, speed))
                    };
                    if run_start != Some(movement::RunStart::Started) {
                        // Source RecvSpcRun: dead and stall owners are ignored; a
                        // wrong speed gets the `速度` correction (the authoritative
                        // speed, carried here by StateUpdate). The server position is
                        // not rolled back.
                        tracing::info!(
                            player = %player.name,
                            map = %player.map,
                            claimed_x = x,
                            claimed_y = y,
                            dest_x,
                            dest_y,
                            claimed_speed = speed,
                            authoritative_speed = movement::authoritative_speed(player),
                            alive = !player.dead,
                            ?run_start,
                            "Refused movement run",
                        );
                        match run_start {
                            Some(movement::RunStart::WrongSpeed) => {
                                send!(writer, state_update_with(player, &job_world.data));
                                // The browser walker predicts a fresh Run at once. A
                                // standing server never entered Run, so every following
                                // checkpoint is silently ignored and the actor would
                                // rubber-band at the next correction. Resync the owner
                                // once to the server position (its walker stands and
                                // stops re-sending this route); the StateUpdate above
                                // already gave it the speed its next Run must claim.
                                // A refused retarget of a live manual or Assistant run
                                // keeps following that run's path, so it needs none.
                                let route_active = player.move_running
                                    || job_world.assistant_navigations.contains_key(&player.name);
                                if !route_active {
                                    send!(
                                        writer,
                                        S2cMsg::MoveResult {
                                            x: player.x,
                                            y: player.y,
                                            accepted: false,
                                        }
                                    );
                                }
                            }
                            Some(movement::RunStart::Casting) => {
                                // Keep the client standing where the server is.
                                send!(
                                    writer,
                                    S2cMsg::MoveResult {
                                        x: player.x,
                                        y: player.y,
                                        accepted: false,
                                    }
                                );
                            }
                            _ => {}
                        }
                    } else {
                        clear_basic_attack(player);
                        cancel_pending_skill_cast(player);
                        let interrupted_resource =
                            interrupt_pending_resource_action(player, "interrupted-by-movement");
                        // Source RecvSpcRun clears the delayed "准备使用" item timer
                        // on every accepted Run, including the first manual/assistant
                        // packet. Rejected movement must leave that timer untouched.
                        player.pending_item_use = None;
                        player.entity_state = EntityState::Run;
                        player.appearance_action = 0;
                        let w = &mut *job_world;
                        // A source ground click during an Assistant route is still a
                        // RecvSpcRun. Its rollback origin is the last server-accepted
                        // Pos, not this Web actor's between-waypoint frame position.
                        if origin == CommandOrigin::Client {
                            if let Some((x, y)) = assistant_motion::defer_client_run(
                                player,
                                &mut *w,
                                (dest_x, dest_y),
                            ) {
                                player.move_run_start_x = x;
                                player.move_run_start_y = y;
                            }
                        }
                        if let Some(online) = w.online.get_mut(&player.name) {
                            online.move_running = true;
                            online.move_run_start_x = player.move_run_start_x;
                            online.move_run_start_y = player.move_run_start_y;
                            online.entity_state = player.entity_state;
                            online.appearance_action = 0;
                            online.pending_resource_action = None;
                            online.pending_item_use = None;
                        }
                        // A source ground click during an assistant-owned run changes
                        // only m_Dest; the old path and Assistant state survive until
                        // the natural callback or a nonterminal waypoint boundary.
                        if origin == CommandOrigin::Client {
                            assistant_motion::publish_legacy_player_run(
                                &w,
                                player,
                                (x, y),
                                (dest_x, dest_y),
                            );
                        }
                        if let Some(interrupted) = interrupted_resource {
                            send!(writer, interrupted);
                        }
                        tracing::trace!(
                            player = %player.name,
                            map = %player.map,
                            authoritative_x = player.x,
                            authoritative_y = player.y,
                            claimed_x = x,
                            claimed_y = y,
                            dest_x,
                            dest_y,
                            speed,
                            "Accepted movement run",
                        );
                    }
                    Ok(())
                })
            })
            .await;
            result?;
        }
        C2sMsg::Stand {
            x,
            y,
            direction,
            appearance_action,
            contact_name,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    let source_expression = appearance_action != 0;
                    let throttled = source_expression
                        && player.last_appearance_action.is_some_and(|last| {
                            simulation_clock.now().duration_since(last) < Duration::from_secs(1)
                        });
                    let cancelling_expression = source_expression && player.appearance_action != 0;
                    let effective_action = if cancelling_expression {
                        0
                    } else {
                        appearance_action
                    };
                    let rejection = if throttled {
                        Some("appearance-action-throttled")
                    } else if cancelling_expression {
                        None
                    } else {
                        source_expression
                            .then(|| appearance_action_rejection(player, appearance_action))
                            .flatten()
                    };
                    if let Some(reason) = rejection {
                        send!(
                            writer,
                            rejected_player_action(
                                player,
                                ActionKind::Interact,
                                &crate::world::player_entity_id(&player.name),
                                appearance_action_name(appearance_action)
                                    .unwrap_or(xlqy3_shared::tr!("表情")),
                                reason,
                            )
                        );
                    } else if !player.dead {
                        // The map excludes the owner from its own action broadcasts.
                        // A server-driven assistant has no local DoStand prediction,
                        // so return the correlated cancellation as well as broadcasting it.
                        let interrupted_resource =
                            interrupt_pending_resource_action(player, "interrupted-by-action");
                        enter_stand_state_in(player, job_world, direction);
                        player.appearance_action = effective_action;
                        if source_expression {
                            player.last_appearance_action = Some(simulation_clock.now());
                        }
                        let world = &mut *job_world;
                        let stopped_motion = (origin == CommandOrigin::Client)
                            .then(|| {
                                assistant_motion::retire_client_stand(player, &mut *world, now_ms)
                            })
                            .flatten();
                        if let Some(online) = world.online.get_mut(&player.name) {
                            online.appearance_action = effective_action;
                            online.last_appearance_action = player.last_appearance_action;
                        }
                        if let Some(map) = world.maps.get(&player.map) {
                            if let Some(interrupted) = &interrupted_resource {
                                map.broadcast(interrupted.clone());
                            }
                            map.broadcast(S2cMsg::PlayerStand {
                                id: crate::world::player_entity_id(&player.name),
                                x,
                                y,
                                direction: player.move_direction,
                                appearance_action: effective_action,
                                contact_name: contact_name.clone(),
                            });
                        }
                        if let Some(interrupted) = interrupted_resource {
                            send!(writer, interrupted);
                        }
                        if let Some(stopped) = stopped_motion {
                            send!(writer, stopped);
                        }
                        if cancelling_expression {
                            send!(
                                writer,
                                S2cMsg::PlayerStand {
                                    id: crate::world::player_entity_id(&player.name),
                                    x: player.x,
                                    y: player.y,
                                    direction: player.move_direction,
                                    appearance_action: 0,
                                    contact_name: String::new(),
                                }
                            );
                        } else if let Some(name) = appearance_action_name(appearance_action) {
                            send!(
                                writer,
                                player_action_result(
                                    player,
                                    ActionKind::Interact,
                                    ActionResultKind::Accepted,
                                    &crate::world::player_entity_id(&player.name),
                                    name,
                                    player.x,
                                    player.y,
                                    "",
                                    0,
                                    &player.map,
                                    "",
                                )
                            );
                        }
                        tracing::trace!(
                            player = %player.name,
                            map = %player.map,
                            authoritative_x = player.x,
                            authoritative_y = player.y,
                            claimed_x = x,
                            claimed_y = y,
                            direction = player.move_direction,
                            appearance_action = effective_action,
                            contact_name,
                            "Accepted movement stand",
                        );
                    }
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::Sit => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    // RecvSpcSit itself trusts the selected client after the same
                    // death guard as the Windows server. DoSit owns mount, costume,
                    // faint, and prior-Stand validation on the browser side.
                    if !player.dead {
                        clear_basic_attack(player);
                        cancel_pending_skill_cast(player);
                        player.pending_resource_action = None;
                        movement::stand(player, player.move_direction);
                        player.entity_state = EntityState::Sit;
                        player.appearance_action = 0;
                        // RecvSpcSit clears the source item preparation timer and
                        // ends the magic report pool and window (GameMain.cpp:1994-1995).
                        player.pending_item_use = None;
                        player.source_magic_hit_pool = 0;
                        player.source_magic_window_secs = 0;
                        let world = &mut *job_world;
                        if let Some(online) = world.online.get_mut(&player.name) {
                            online.move_running = false;
                            online.entity_state = EntityState::Sit;
                            online.appearance_action = 0;
                            online.pending_item_use = None;
                            online.pending_resource_action = None;
                        }
                        if let Some(map) = world.maps.get(&player.map) {
                            map.broadcast(S2cMsg::PlayerSit {
                                id: crate::world::player_entity_id(&player.name),
                            });
                        }
                    }
                    Ok(())
                })
            })
            .await;
            result?;
        }
        C2sMsg::Revive { method } => {
            if !player.dead {
                send!(
                    writer,
                    rejected_player_action(
                        player,
                        ActionKind::Revive,
                        &crate::world::player_entity_id(&player.name),
                        "复活",
                        "not-dead",
                    )
                );
                return Ok(());
            }

            let mut enter_map = None;
            let mut scripted_messages = None;
            let result = if method == crate::death::REVIVE_PILL {
                let advance = run_source_revival_pill_script(player, world, visibility).await?;
                if player.dead {
                    Err(crate::death::ReviveFailure::MissingPill)
                } else {
                    anyhow::ensure!(
                        advance.mutated
                            && advance.effects.inventory_changed
                            && advance.effects.state_changed,
                        "source revival pill completed without its item/state mutation"
                    );
                    anyhow::ensure!(
                        advance.world_actions.iter().all(|action| matches!(
                            action,
                            crate::task_ir::TaskWorldAction::ActorEffect(_)
                        )),
                        "source revival pill attempted an unsupported world action"
                    );
                    let world_actions = advance.world_actions;
                    let mut messages = task_presentation_messages(&advance.effects);
                    messages.extend(task_mutation_messages(player, world, &advance.effects).await);
                    scripted_messages = Some(messages);
                    player_state_publications.push(PlayerStatePublication {
                        player: player.clone(),
                    });
                    if !world_actions.is_empty() {
                        task_world_publications.push(TaskWorldPublication {
                            actions: world_actions,
                        });
                    }
                    Ok(crate::death::ReviveSuccess {
                        method,
                        gold_spent: 0,
                        consumed_pill: true,
                    })
                }
            } else if method == crate::death::REVIVE_RETURN_CITY {
                let (return_map, return_x, return_y) = {
                    let world = world.lock().await;
                    source_return_destination(&world, player)
                };
                let life_max = world_job::run(world, player, |world, job_player| {
                    world_job::with_player(world, job_player, |world, player| {
                        crate::effects::effective_player_stats(player, &world.data.skills).life_max
                    })
                })
                .await;
                player.map = return_map;
                player.x = return_x;
                player.y = return_y;
                crate::death::revive_returning_to_city(player, life_max);
                movement::reset_run(player);
                clear_basic_attack(player);
                let view;
                let (npcs, items, pk_mode, receiver) = {
                    let world = world.lock().await;
                    relocate_blocked_player(&world, player);
                    view = world.client_view(&player.map, player.x, player.y);
                    match world.maps.get(&player.map) {
                        Some(map) => (
                            world.visible_entities_at(
                                &player.map,
                                player.x,
                                player.y,
                                &player.name,
                            ),
                            world.visible_floor_items_at(&player.map, player.x, player.y),
                            map.pk_mode,
                            Some(map.subscribe()),
                        ),
                        None => (Vec::new(), Vec::new(), 1, None),
                    }
                };
                *map_rx = receiver;
                visibility.reset_with_items(&player.map, view, &npcs, &items);
                // Owned before the statement: a guard temporary would live through it.
                let portals = world
                    .lock()
                    .await
                    .data
                    .source_portals
                    .portal_markers(&player.map);
                enter_map = Some(S2cMsg::EnterMap {
                    map_id: player.map.clone(),
                    x: player.x,
                    y: player.y,
                    direction: Some(player.move_direction),
                    npcs,
                    items,
                    pk_mode,
                    portals,
                });
                Ok(crate::death::ReviveSuccess {
                    method,
                    gold_spent: 0,
                    consumed_pill: false,
                })
            } else {
                let (pk_mode, life_max) = {
                    let world = world.lock().await;
                    (
                        world.maps.get(&player.map).map_or(1, |map| map.pk_mode),
                        crate::effects::effective_player_stats(player, &world.data.skills).life_max,
                    )
                };
                crate::death::revive_on_site_with_life_max(player, method, pk_mode, false, life_max)
            };

            let success = match result {
                Ok(success) => success,
                Err(failure) => {
                    let (reason, text) = match failure {
                        crate::death::ReviveFailure::NotDead => {
                            ("not-dead", xlqy3_shared::tr!("当前状态不能复活"))
                        }
                        crate::death::ReviveFailure::NotEnoughGold => {
                            ("not-enough-gold", xlqy3_shared::tr!("金钱不足"))
                        }
                        crate::death::ReviveFailure::MissingPill => {
                            ("missing-pill", xlqy3_shared::tr!("身上好像没有带还魂丹"))
                        }
                        crate::death::ReviveFailure::ArenaLimit => {
                            ("arena-limit", xlqy3_shared::tr!("比武时最多原地复活3次"))
                        }
                        crate::death::ReviveFailure::OtherPlayerOnly => (
                            "other-player-only",
                            xlqy3_shared::tr!("只能由其他玩家施放复活"),
                        ),
                        crate::death::ReviveFailure::InvalidMethod => {
                            ("invalid-method", xlqy3_shared::tr!("无效的复活方式"))
                        }
                    };
                    send!(
                        writer,
                        rejected_player_action(
                            player,
                            ActionKind::Revive,
                            &crate::world::player_entity_id(&player.name),
                            "复活",
                            reason,
                        )
                    );
                    send!(
                        writer,
                        S2cMsg::Chat {
                            channel: xlqy3_shared::chat_channel::SYSTEM,
                            from: String::new(),
                            to: String::new(),
                            text: text.into(),
                        }
                    );
                    // GameMain.cpp:20535-20573 `SpcRelive`: the arena limit and
                    // both 金钱不足 branches re-send `\Talk\主角\主角死亡.txt`,
                    // so the dead player always gets the revive menu back.
                    if matches!(
                        failure,
                        crate::death::ReviveFailure::NotEnoughGold
                            | crate::death::ReviveFailure::ArenaLimit
                    ) && player.dead
                    {
                        let (mut publication, advance) =
                            begin_source_player_death_dialogue(player, world)
                                .await
                                .context("selected source revive-menu resend failed")?;
                        let task_messages =
                            task_mutation_messages(player, world, &advance.effects).await;
                        publication.synchronize_durable_variables(player);
                        publication.publish(world).await;
                        for message in advance.presentation_messages {
                            send!(writer, message);
                        }
                        if let Some(message) = advance.message {
                            send!(writer, message);
                        }
                        for message in task_messages {
                            send!(writer, message);
                        }
                    }
                    return Ok(());
                }
            };

            let active_dialogue = { world.lock().await.task_dialogues.get(&player.name).cloned() };
            if let Some(mut dialogue) = active_dialogue {
                let dialogue_before = dialogue.clone();
                let ended = dialogue.abort_for_authoritative_lifecycle()?;
                task_dialogue_publications.push(TaskDialoguePublication {
                    player_name: player.name.clone(),
                    before: Some(dialogue_before),
                    client_variables: dialogue.connection_client_variables().clone(),
                    screen_fade: dialogue.connection_screen_fade().clone(),
                    compact_selection: dialogue.connection_compact_selection(),
                    after: None,
                });
                for message in ended.presentation_messages {
                    send!(writer, message);
                }
                if let Some(message) = ended.message {
                    send!(writer, message);
                }
            }

            movement::reset_run(player);
            clear_basic_attack(player);
            if method != crate::death::REVIVE_RETURN_CITY && method != crate::death::REVIVE_PILL {
                player_state_publications.push(PlayerStatePublication {
                    player: player.clone(),
                });
            }
            send!(
                writer,
                player_action_result(
                    player,
                    ActionKind::Revive,
                    ActionResultKind::Accepted,
                    &crate::world::player_entity_id(&player.name),
                    "复活",
                    player.x,
                    player.y,
                    if success.consumed_pill {
                        crate::death::REVIVAL_PILL
                    } else {
                        ""
                    },
                    u32::from(success.method),
                    &player.map,
                    "",
                )
            );
            if let Some(enter_map) = enter_map {
                npc_motion::write_projection(world, &player.map, writer, enter_map).await?;
            }
            if let Some(messages) = scripted_messages {
                for message in messages {
                    send!(writer, message);
                }
            } else {
                send!(writer, state_update(player, world).await);
                send!(writer, inventory_update(player));
            }
        }
        C2sMsg::SetMount { mounted } => {
            let now = simulation_clock.now();
            let had_equipped_item = player.has_mount_equipped();
            let known_mount = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| {
                    w.data.mounts.synchronize_player(player)
                })
            })
            .await;
            let (map_pk_mode, arena_name, ground_obstructed) = {
                let w = world.lock().await;
                (
                    w.maps.get(&player.map).map_or(1, |map| map.pk_mode),
                    player.map.contains("比武场"),
                    !w.data
                        .passability
                        .is_passable(&player.map, player.x, player.y, false),
                )
            };
            let currently_mounted = player.is_mounted();
            let mut state_changed = false;
            let reason = if currently_mounted == mounted {
                None
            } else if player
                .last_mount_toggle
                .is_some_and(|last| now.duration_since(last) < Duration::from_secs(1))
            {
                Some(xlqy3_shared::tr!("上下坐骑过于频繁"))
            } else if player.dead {
                Some(xlqy3_shared::tr!("死亡状态不能上下坐骑"))
            } else if mounted && !had_equipped_item {
                Some(xlqy3_shared::tr!("你还没有装备坐骑"))
            } else if mounted && !known_mount {
                Some(xlqy3_shared::tr!("装备的坐骑数据无效"))
            } else if mounted && player.pk != 0 {
                Some(xlqy3_shared::tr!("PK时不能上坐骑"))
            } else if mounted && arena_name {
                Some(xlqy3_shared::tr!("比武场不能上坐骑"))
            } else if mounted && map_pk_mode >= 3 {
                Some(xlqy3_shared::tr!("比武地图不能上坐骑"))
            } else if player.on_sale {
                Some(xlqy3_shared::tr!("摆摊时不能上坐骑"))
            } else if player.is_body_transformed() {
                Some(xlqy3_shared::tr!("该状态不能上坐骑"))
            } else if ground_obstructed {
                // GameMain::GetDownMount checks the ground before NPC_STAND,
                // including an attempt to mount rather than dismount.
                Some(xlqy3_shared::tr!("不能在这里下坐骑"))
            } else if !matches!(
                player.entity_state,
                EntityState::Stand | EntityState::MountedStand
            ) || player.move_running
                || player.basic_attack_phase != BASIC_ATTACK_IDLE
            {
                Some(xlqy3_shared::tr!("只能在站立状态上下坐骑"))
            } else if player.effects.timers[crate::effects::TIMER_SPEED_TIME] > 0 {
                Some(xlqy3_shared::tr!("变速时不能上下坐骑"))
            } else {
                None
            };

            if let Some(reason) = reason {
                send!(
                    writer,
                    S2cMsg::Chat {
                        channel: xlqy3_shared::chat_channel::SYSTEM,
                        from: String::new(),
                        to: String::new(),
                        text: reason.into(),
                    }
                );
            } else if currently_mounted != mounted {
                enter_current_stand_state(player, world).await;
                player.mount_active = mounted;
                player.last_mount_toggle = Some(now);
                state_changed = true;
            }
            let mut w = world.lock().await;
            w.data.mounts.synchronize_player(player);
            if let Some(online) = w.online.get_mut(&player.name) {
                online.mount_active = player.mount_active;
                online.mount_id = player.mount_id;
                online.speed = player.speed;
                online.last_mount_toggle = player.last_mount_toggle;
            }
            if state_changed {
                if let Some(map) = w.maps.get(&player.map) {
                    map.broadcast(S2cMsg::NpcChanged {
                        npc: crate::world::player_view(player, &w.data),
                    });
                }
            }
            drop(w);
            send!(writer, mount_appearance(player, &world.lock().await.data));
            send!(writer, state_update(player, world).await);
        }
        C2sMsg::SetPkMode { mode } => {
            // A world job (stage 3a): it runs on the world's copy of the
            // player (`session::world_job`).
            let now = simulation_clock.now();
            let replies = world_job::run(world, player, |world, name| {
                world_job::set_pk_mode(world, name, mode, now)
            })
            .await;
            for reply in replies {
                send!(writer, reply);
            }
        }
        C2sMsg::Jump {
            x,
            y,
            dest_x,
            dest_y,
        } => {
            let now = simulation_clock.now();
            // Boxed: keeps the large dispatch future's size unchanged.
            Box::pin(jump::handle_request(
                player,
                world,
                writer,
                (x, y),
                (dest_x, dest_y),
                now,
            ))
            .await?;
        }
        C2sMsg::Move { dest_x, dest_y } => {
            if player.entity_state == EntityState::Jump {
                let now = simulation_clock.now();
                if let Err(rejection) = jump::accept_checkpoint(player, (dest_x, dest_y), now) {
                    let point = (dest_x, dest_y);
                    return Box::pin(jump::reject_checkpoint(
                        player, world, writer, point, rejection,
                    ))
                    .await;
                }
            }
            // RecvSpcPos first checks source Run/Jump state, then single-packet
            // distance, then the Run-only global-second speed budget. Keep the
            // existing stricter static map check after those source guards.
            let before_position = (player.x, player.y);
            movement::refresh_checkpoint_window(player, simulation_clock.now());
            let checkpoint_origin = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| {
                    assistant_motion::owned_checkpoint_origin(player, &w)
                })
            })
            .await;
            let decision = if let Some(origin) = checkpoint_origin {
                movement::source_checkpoint_decision_from(player, origin, dest_x, dest_y)
            } else {
                movement::source_checkpoint_decision(player, dest_x, dest_y)
            };
            if decision == movement::SourceCheckpointDecision::Ignored {
                // The Windows server silently discards a position packet while
                // standing, dead, or in another non-movement state.
                return Ok(());
            }
            let (vx, vy, accepted) = match decision {
                movement::SourceCheckpointDecision::Accepted => {
                    // Source RecvSpcPos never checks map obstacles: only the
                    // 128x64 jump and per-second count checks above apply
                    // (GameServer.inc leaves 检测地图障碍 at 0, so even
                    // RecvSpcStand skips IsSpcPosValid). Only server-owned
                    // Assistant routes keep the passability guard.
                    let passable = checkpoint_origin.is_none() || {
                        let w = world.lock().await;
                        w.data.passability.is_passable(
                            &player.map,
                            dest_x,
                            dest_y,
                            player.is_mounted(),
                        )
                    };
                    if passable {
                        (dest_x, dest_y, true)
                    } else {
                        tracing::info!(
                            player = %player.name,
                            map = %player.map,
                            from_x = player.x,
                            from_y = player.y,
                            dest_x,
                            dest_y,
                            mounted = player.is_mounted(),
                            "Rejected impassable client position",
                        );
                        let (x, y) = checkpoint_origin.unwrap_or((player.x, player.y));
                        (x, y, false)
                    }
                }
                movement::SourceCheckpointDecision::RollbackTooFar
                | movement::SourceCheckpointDecision::RollbackTooFast => {
                    let (x, y) = movement::rollback_to_run_start(player);
                    tracing::info!(
                        player = %player.name,
                        map = %player.map,
                        dest_x,
                        dest_y,
                        rollback_x = x,
                        rollback_y = y,
                        ?decision,
                        "Rejected source movement checkpoint",
                    );
                    (x, y, false)
                }
                movement::SourceCheckpointDecision::Ignored => unreachable!(),
            };
            if accepted {
                player.x = vx;
                player.y = vy;
                movement::record_checkpoint(player);
            } else if checkpoint_origin.is_some() {
                // The source client DoStands after SendSpcPos correction. The
                // browser's rejected MoveResult stops prediction but cannot
                // retire an independently versioned Assistant motion plan.
                player.x = vx;
                player.y = vy;
                enter_stand_state(player, world, player.move_direction).await;
                player.pending_item_use = None;
            }
            // Both accepted positions and source rollback are authoritative for
            // combat/visibility. Keep the online mirror's timer in lockstep.
            let stopped_motion = {
                let mut w = world.lock().await;
                if accepted {
                    assistant_motion::accept_client_checkpoint(player, &mut w, (vx, vy));
                }
                let stopped = if !accepted && checkpoint_origin.is_some() {
                    w.assistant_navigations.remove(&player.name).map(|route| {
                        if let Some(runtime) = w.assistant_runtimes.get_mut(&player.name) {
                            if runtime.run_id == route.run_id
                                && runtime.revision == route.runtime_revision
                            {
                                runtime.navigation_stopped(route.navigation_id);
                            }
                        }
                        let stopped = assistant_motion::publish_stopped_route(
                            player,
                            &w,
                            &route,
                            now_ms,
                            xlqy3_shared::models::MotionStopReason::ActorStateChanged,
                        );
                        if let Some(map) = w.maps.get(&player.map) {
                            map.broadcast(S2cMsg::PlayerStand {
                                id: crate::world::player_entity_id(&player.name),
                                x: vx,
                                y: vy,
                                direction: player.move_direction,
                                appearance_action: 0,
                                contact_name: String::new(),
                            });
                        }
                        stopped
                    })
                } else {
                    None
                };
                if let Some(ps) = w.online.get_mut(&player.name) {
                    ps.x = vx;
                    ps.y = vy;
                    ps.move_running = player.move_running;
                    ps.move_direction = player.move_direction;
                    ps.entity_state = player.entity_state;
                    ps.appearance_action = player.appearance_action;
                    ps.pending_item_use = player.pending_item_use.clone();
                    ps.move_run_start_x = player.move_run_start_x;
                    ps.move_run_start_y = player.move_run_start_y;
                    ps.move_window_started = player.move_window_started;
                    ps.move_checkpoints = player.move_checkpoints;
                }
                stopped
            };
            send!(
                writer,
                S2cMsg::MoveResult {
                    x: vx,
                    y: vy,
                    accepted,
                }
            );
            if let Some(stopped) = stopped_motion {
                send!(writer, stopped);
            }
            if (accepted || before_position != (vx, vy))
                && visibility.needs_refresh(&player.map, player.x, player.y)
            {
                let (view, npcs, items) = {
                    let w = world.lock().await;
                    let view = w.client_view(&player.map, player.x, player.y);
                    let entities = w.visible_entities_in(&player.map, &view, &player.name);
                    let items = w.visible_floor_items_at(&player.map, player.x, player.y);
                    if let Some(map) = w.maps.get(&player.map) {
                        map.broadcast(S2cMsg::NpcChanged {
                            npc: crate::world::player_view(player, &w.data),
                        });
                    }
                    (view, entities, items)
                };
                let snapshot =
                    visibility.replace_with_items(&player.map, view, &npcs, &items);
                npc_motion::write_projection(world, &player.map, writer, snapshot).await?;
            }
            // Source KmNpc::OnRun: on reaching a path point inside a map trap
            // the client sends NM_RUN_SCRIPT for the trap and stands. The web
            // client has no trap quads, so the server detects the same point.
            if accepted && checkpoint_origin.is_none() && origin == CommandOrigin::Client {
                let (trap, script_running) = {
                    let w = world.lock().await;
                    (
                        w.data
                            .passability
                            .client_trap_script_at(&player.map, vx, vy)
                            .map(|script| {
                                w.data.source_portals.client_trap_action(
                                    &player.map,
                                    vx,
                                    vy,
                                    script,
                                )
                            }),
                        w.task_dialogues.contains_key(&player.name),
                    )
                };
                if let Some(trap) = trap.filter(|_| !script_running) {
                    tracing::info!(player = %player.name, map = %player.map, trap = %trap.id, "Entered map trap");
                    // DoStand: the rejected-position reply makes the client
                    // stand here and send its Stand, which is broadcast.
                    send!(
                        writer,
                        S2cMsg::MoveResult {
                            x: vx,
                            y: vy,
                            accepted: false,
                        }
                    );
                    if trap.transition {
                        return Box::pin(handle_msg_inner(
                            C2sMsg::UsePortal { portal_id: trap.id },
                            origin,
                            player,
                            world,
                            writer,
                            map_rx,
                            visibility,
                            publications,
                            teleport_publications,
                            session_teleport_publications,
                            floor_pickup_publications,
                            player_state_publications,
                            task_dialogue_publications,
                            task_world_publications,
                            deleted_character_counts,
                            active_character_names,
                            task_database_actions,
                        ))
                        .await;
                    }
                    let script = if trap.script.is_empty() {
                        None
                    } else {
                        let w = world.lock().await;
                        w.data
                            .task_ir
                            .as_ref()
                            .and_then(|ir| ir.script(&trap.script))
                            .cloned()
                    };
                    match script {
                        Some(script) => {
                            return Box::pin(run_selected_source_script(
                                script,
                                trap.id.clone(),
                                &trap.id,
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
                            .await;
                        }
                        None => tracing::warn!(
                            player = %player.name,
                            trap = %trap.id,
                            script = %trap.script,
                            "Map trap has no selected source script",
                        ),
                    }
                }
            }
        }
        C2sMsg::DebugActorBars {
            template_id,
            pet_combat,
            lethal_preview,
            engage_existing_actor,
            expected_actor_id,
            expected_actor_x,
            expected_actor_y,
        } => {
            let (view, npcs, items) = {
                let mut w = world.lock().await;
                anyhow::ensure!(
                    w.debug_simulation,
                    "debug actor-bar setup is disabled on this server"
                );
                if engage_existing_actor {
                    anyhow::ensure!(
                        template_id.is_empty() && !pet_combat && !lethal_preview,
                        "existing-actor engagement cannot replace or reset the actor"
                    );
                    debug_fixture::engage_existing_showcase_pet_combat(
                        &mut w,
                        player,
                        &expected_actor_id,
                        expected_actor_x,
                        expected_actor_y,
                    )?;
                    return Ok(());
                }
                anyhow::ensure!(
                    expected_actor_id.is_empty() && expected_actor_x == 0 && expected_actor_y == 0,
                    "expected actor coordinates require existing-actor engagement"
                );
                let retired_local_target = clear_npc_target_references(player, |target| {
                    target.starts_with("entity/npc-spawn/debug-preview/")
                });
                if retired_local_target {
                    if let Some(online) = w.online.get_mut(&player.name) {
                        *online = player.clone();
                    }
                }
                if template_id.is_empty() {
                    for (name, slot, x, y) in [
                        // Blue-grade map monster: explicitly not a BOSS. Keep
                        // it inside the selected client's 128-unit
                        // MAGIC_LOCK_REGION boundary so melee skill scenarios
                        // use the production range gate and the original rich
                        // snapshot can retain its sprite declaration.
                        (
                            "七彩锦鸡",
                            "bar-monster",
                            player.x.saturating_sub(96),
                            player.y.saturating_add(16),
                        ),
                        // Current explicit BOSS candidate used by the bar matrix.
                        (
                            "九尾狐妖",
                            "bar-boss",
                            player.x.saturating_add(160),
                            player.y.saturating_add(48),
                        ),
                    ] {
                        let template_id = crate::world::template_id_for_name(name);
                        w.replace_debug_actor_preview(&player.map, &template_id, slot, x, y)?;
                    }
                } else {
                    let (preview_x, preview_y) = if pet_combat {
                        debug_fixture::pet_combat_preview_position(
                            &w.data.passability,
                            &player.map,
                            player.x,
                            player.y,
                        )
                        .context("debug pet combat has no reachable preview position")?
                    } else if lethal_preview {
                        debug_fixture::lethal_preview_position(
                            &w.data.passability,
                            &player.map,
                            player.x,
                            player.y,
                        )
                        .context("debug lethal preview has no clear melee position")?
                    } else {
                        let (offset_x, offset_y) =
                            debug_fixture::actor_preview_offset(false, lethal_preview);
                        (
                            player.x.saturating_add(offset_x),
                            player.y.saturating_add(offset_y),
                        )
                    };
                    w.replace_debug_actor_preview(
                        &player.map,
                        &template_id,
                        "actor",
                        preview_x,
                        preview_y,
                    )?;
                }
                // Keep the typed single-target fixture deterministic. Map
                // backgrounds, scene sprites, resource actors, and friendly
                // NPCs remain visible, while ordinary source enemies are
                // removed so an area skill cannot spend its first/only hit on
                // a nearby population spawn instead of the selected preview
                // monster. Every requested enemy is installed as that preview
                // in its own matrix case below.
                if let Some(map) = w.maps.get_mut(&player.map) {
                    map.npcs.retain(|npc| {
                        let is_preview = npc.id.starts_with("entity/npc-spawn/debug-preview/");
                        let is_owned_actor = npc.owner_name == player.name
                            && matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon);
                        npc.entity_kind != EntityKind::Enemy || is_preview || is_owned_actor
                    });
                    if lethal_preview {
                        let preview = map
                            .npcs
                            .iter_mut()
                            .find(|npc| npc.id == "entity/npc-spawn/debug-preview/actor")
                            .context("debug lethal preview actor missing")?;
                        preview.hp = 1;
                        preview.contributions.clear();
                        preview.clear_target();
                    }
                }
                if pet_combat {
                    let pet_id = w
                        .maps
                        .get(&player.map)
                        .and_then(|map| {
                            map.npcs
                                .iter()
                                .find(|npc| {
                                    npc.entity_kind == EntityKind::Pet
                                        && npc.owner_name == player.name
                                        && npc.is_alive()
                                })
                                .map(|npc| npc.id.clone())
                        })
                        .context("debug pet combat requires a living equipped pet")?;
                    let target_id = "entity/npc-spawn/debug-preview/actor";
                    let map = w.maps.get_mut(&player.map).context("debug map missing")?;
                    let target_index = map
                        .npcs
                        .iter()
                        .position(|npc| npc.id == target_id)
                        .context("debug pet combat target missing")?;
                    let pet_index = map
                        .npcs
                        .iter()
                        .position(|npc| npc.id == pet_id)
                        .context("debug equipped pet missing")?;
                    // The test-build starter pet is intentionally much
                    // stronger than early source NPCs. Keep this one preview
                    // alive long enough to expose its own ordinary AI attack;
                    // pet damage still travels through the normal resolver.
                    debug_fixture::protect_pet_combat_preview(&mut map.npcs[target_index].effects);
                    anyhow::ensure!(
                        map.reset_debug_owned_actor_position(&pet_id, player.x, player.y),
                        "debug equipped pet could not be reset"
                    );
                    map.npcs[pet_index].owned_target_id = target_id.into();
                    map.npcs[target_index]
                        .target_player
                        .clone_from(&player.name);
                    map.npcs[target_index].target_kind = NpcTargetKind::Pet;
                    map.npcs[target_index].active_ai = true;
                } else if let Some(map) = w.maps.get_mut(&player.map) {
                    // `previewpetcombat` deliberately leaves both actors
                    // engaged so their ordinary AI can prove outgoing and
                    // incoming pet damage. A later single-skill fixture must
                    // explicitly end that engagement; otherwise the pet can
                    // overwrite the one-slot authoritative action outcome
                    // between 100 ms samples and make the matrix flaky.
                    for npc in &mut map.npcs {
                        if npc.owner_name == player.name
                            && matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon)
                        {
                            npc.owned_target_id.clear();
                        }
                        if npc.id.starts_with("entity/npc-spawn/debug-preview/") {
                            npc.clear_target();
                        }
                    }
                }
                if lethal_preview {
                    let preview = w
                        .maps
                        .get_mut(&player.map)
                        .and_then(|map| {
                            map.npcs
                                .iter_mut()
                                .find(|npc| npc.id == "entity/npc-spawn/debug-preview/actor")
                        })
                        .context("debug lethal preview actor missing after target reset")?;
                    // A source idle pass heals one third of an untargeted
                    // monster every ten seconds. Keep this debug-only lethal
                    // fixture attached to the player but with AI disabled so
                    // long reward matrices cannot heal or move the 1-HP target
                    // before an ordinary attack wind-up resolves.
                    preview.target_player.clone_from(&player.name);
                    preview.target_kind = NpcTargetKind::Player;
                    preview.active_ai = false;
                }
                let npcs = w.visible_entities_at(&player.map, player.x, player.y, &player.name);
                let items = w.visible_floor_items_at(&player.map, player.x, player.y);
                (w.client_view(&player.map, player.x, player.y), npcs, items)
            };
            let snapshot =
                visibility.replace_with_items(&player.map, view, &npcs, &items);
            npc_motion::write_projection(world, &player.map, writer, snapshot).await?;
        }
        C2sMsg::DebugSkillFixture {
            skill_id,
            level,
            player_dead,
            player_level,
            learned,
        } => {
            let (template, required_item) =
                {
                    let w = world.lock().await;
                    anyhow::ensure!(
                        w.debug_simulation,
                        "debug skill fixture is disabled on this server"
                    );
                    let template =
                        w.data.skills.get_by_id(&skill_id).cloned().ok_or_else(|| {
                            anyhow::anyhow!("unknown debug skill fixture {skill_id}")
                        })?;
                    let runtime_level = level.clamp(1, template.max_level.max(1));
                    let required_item = template
                        .levels
                        .get(usize::from(runtime_level.saturating_sub(1)))
                        .map(|level| level.req_item.clone())
                        .unwrap_or_default();
                    let item = if !learned || required_item.is_empty() {
                        None
                    } else {
                        Some(w.data.items.new_slot(&required_item, 20)?)
                    };
                    (template, item)
                };

            player.profession = match template.req_profession.as_str() {
                "释家" => Profession::Buddhist,
                "道家" => Profession::Taoist,
                "儒家" => Profession::Scholar,
                _ => player.profession,
            };
            // Every visual fixture is profession-correct and 三飞; callers may
            // lower the character level explicitly to exercise source gates.
            // Do not let one persistent avatar accumulate cross-profession state.
            player.asc_class = xlqy3_shared::models::AscClass::Third;
            let fixture_player_level = player_level.clamp(1, 90);
            player.level = fixture_player_level;
            player.strength = 10_000;
            player.celerity = 10_000;
            player.body = 10_000;
            player.soul = 10_000;
            player.numen = i32::MAX / 4;
            player.fight_pts = i32::MAX / 4;
            player.live_pts = i32::MAX / 4;
            player.dead = false;
            player.mount_id = 0;
            player.entity_state = EntityState::Stand;
            player.pending_skill_cast = None;
            player.pending_item_use = None;
            player.effects = Default::default();
            player.skill_cast_attempts_this_second = 0;
            player.skills.retain(|entry| {
                entry.skill_id.starts_with("生活/")
                    || entry
                        .skill_id
                        .starts_with(&format!("{}/", template.req_profession))
            });
            player.inventory.equip.fill(None);
            {
                let w = world.lock().await;
                let profession = i32::from(player.profession as u8);
                let gender = match player.gender {
                    xlqy3_shared::models::Gender::Male => 1,
                    xlqy3_shared::models::Gender::Female => 2,
                };
                for equip_slot in 0_u8..=7 {
                    let Some(kind) = crate::equipment::expected_kind(equip_slot) else {
                        continue;
                    };
                    let best = w
                        .data
                        .items
                        .definitions()
                        .filter(|definition| {
                            definition.kind.source_id == kind
                                && definition.requirements.level <= i32::from(fixture_player_level)
                                && (definition.requirements.profession == 0
                                    || definition.requirements.profession == profession)
                                && (definition.requirements.gender == 0
                                    || definition.requirements.gender == gender)
                        })
                        .max_by_key(|definition| {
                            let combat = definition.stats.attack.iter().sum::<i32>()
                                + definition.stats.defend.iter().sum::<i32>()
                                + definition.stats.life
                                + definition.stats.thew
                                + definition.stats.mana;
                            (definition.requirements.level, combat)
                        });
                    if let Some(definition) = best {
                        let mut item = w.data.items.new_slot(&definition.name, 1)?;
                        item.item_class = 4;
                        item.quality = 4;
                        player.inventory.equip[usize::from(equip_slot)] = Some(item);
                    }
                }
                crate::equipment::recalculate_player(
                    player,
                    &w.data.items,
                    crate::inventory::source_local_day(),
                );
            }
            let runtime_level = level.clamp(1, template.max_level.max(1));
            if learned {
                if let Some(entry) = player
                    .skills
                    .iter_mut()
                    .find(|entry| entry.skill_id == template.id)
                {
                    entry.name.clone_from(&template.name);
                    entry.level = runtime_level;
                    entry.cooldown_ticks = 0;
                } else {
                    player.skills.push(SkillEntry {
                        skill_id: template.id.clone(),
                        name: template.name.clone(),
                        level: runtime_level,
                        exp: 0,
                        cooldown_ticks: 0,
                    });
                }
            } else {
                player.skills.retain(|entry| entry.skill_id != template.id);
            }
            player.quick_skill_ids.fill(String::new());
            if learned {
                player.quick_skill_ids[0] = debug_fixture::quick_skill_id(&template).to_owned();
            }
            if let Some(item) = required_item {
                let _ = player.inventory.add_to_bag(item);
            }
            let maxima = world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| {
                    crate::effects::effective_player_stats(player, &w.data.skills)
                })
            })
            .await;
            player.life = maxima.life_max;
            player.mana = maxima.mana_max;
            player.thew = maxima.thew_max;
            player.dander = maxima.dander_max;
            if let Some(skill_level) = learned
                .then(|| {
                    template
                        .levels
                        .get(usize::from(runtime_level.saturating_sub(1)))
                })
                .flatten()
            {
                // Some source ultimates spend more dander than a fresh
                // character's nominal maximum. The production resource gate
                // remains unchanged; the debug fixture merely primes every
                // required pool so a visual review reaches the real cast.
                player.life = player.life.max(skill_level.costs.life);
                player.mana = player.mana.max(skill_level.costs.mana);
                player.thew = player.thew.max(skill_level.costs.thew);
                player.dander = player.dander.max(skill_level.costs.dander);
            }
            if player_dead {
                player.dead = true;
                player.life = 0;
                player.entity_state = EntityState::Dead;
            }
            // Debug fixtures mutate the same authoritative in-memory player
            // that production commands do. Keep the online registry coherent
            // so the next periodic projection cannot restore the pre-fixture
            // life/state over the selected client.
            {
                let mut w = world.lock().await;
                if w.online.contains_key(&player.name) {
                    w.online.insert(player.name.clone(), player.clone());
                }
                let view = crate::world::player_view(player, &w.data);
                if let Some(map) = w.maps.get(&player.map) {
                    map.broadcast(S2cMsg::NpcChanged { npc: view });
                }
            }

            let debug_target_visibility = if crate::skills::source_skill_function(&template)
                == Some(crate::skills::SourceSkillFunction::Catch)
            {
                let mut w = world.lock().await;
                let template_id = xlqy3_shared::tr!("npc-template/npc-list/红蝴蝶");
                w.replace_debug_actor_preview(
                    &player.map,
                    template_id,
                    "skill-target",
                    player.x.saturating_add(96),
                    player.y.saturating_add(32),
                )?;
                if let Some(map) = w.maps.get_mut(&player.map) {
                    if let Some(target) = map
                        .npcs
                        .iter_mut()
                        .find(|npc| npc.spawn_id == "npc-spawn/debug-preview/skill-target")
                    {
                        target.hp = (target.template.life_max / 2).max(1);
                    }
                }
                let npcs = w.visible_entities_at(&player.map, player.x, player.y, &player.name);
                let items = w.visible_floor_items_at(&player.map, player.x, player.y);
                Some((w.client_view(&player.map, player.x, player.y), npcs, items))
            } else if crate::skills::source_skill_function(&template)
                == Some(crate::skills::SourceSkillFunction::Relive)
            {
                // A review fixture must not depend on a second browser's
                // persisted/random spawn point. Keep a deterministic dead
                // player beside the caster so the real RELIVE validation and
                // presentation path can be sampled repeatably.
                let mut w = world.lock().await;
                let mut target = PlayerState::default();
                target.name = xlqy3_shared::tr!("回魂测试目标").into();
                target.map.clone_from(&player.map);
                target.x = player.x.saturating_add(96);
                target.y = player.y.saturating_add(32);
                target.life = 0;
                target.dead = true;
                target.entity_state = EntityState::Dead;
                w.online.insert(target.name.clone(), target);
                let npcs = w.visible_entities_at(&player.map, player.x, player.y, &player.name);
                let items = w.visible_floor_items_at(&player.map, player.x, player.y);
                Some((w.client_view(&player.map, player.x, player.y), npcs, items))
            } else if crate::skills::source_skill_function(&template)
                == Some(crate::skills::SourceSkillFunction::Recover)
                && template.target_code == "1"
            {
                let mut w = world.lock().await;
                let mut target = PlayerState::default();
                target.name = xlqy3_shared::tr!("恢复测试目标").into();
                target.map.clone_from(&player.map);
                target.x = player.x.saturating_add(96);
                target.y = player.y.saturating_add(32);
                target.life = 25;
                target.life_max = 100;
                target.entity_state = EntityState::Stand;
                w.online.insert(target.name.clone(), target);
                let npcs = w.visible_entities_at(&player.map, player.x, player.y, &player.name);
                let items = w.visible_floor_items_at(&player.map, player.x, player.y);
                Some((w.client_view(&player.map, player.x, player.y), npcs, items))
            } else if crate::skills::source_skill_function(&template)
                .is_some_and(crate::skills::SourceSkillFunction::is_offensive)
                && (template.target == "SELF_OR_CASTER_AREA" || template.move_code == 30)
            {
                // Caster-area skills use their source AoE around the player,
                // not around the selected entity. Source move 30 is the
                // close-range physical lock and must also remain inside its
                // 128x64 lock region. Keep the preview monster visible but
                // place it inside the relevant source geometry so this
                // controlled fixture proves a real impact.
                let mut w = world.lock().await;
                let aoe_range = template
                    .levels
                    .get(usize::from(runtime_level.saturating_sub(1)))
                    .map(|skill_level| skill_level.timing.aoe_range)
                    .unwrap_or(0)
                    .max(8);
                let offset = if template.move_code == 30 {
                    96
                } else {
                    u16::try_from(aoe_range.saturating_sub(2).clamp(4, 64)).unwrap_or(4)
                };
                if let Some(map) = w.maps.get_mut(&player.map) {
                    if let Some(target) = map
                        .npcs
                        .iter_mut()
                        .find(|npc| npc.id == "entity/npc-spawn/debug-preview/actor")
                    {
                        target.x = player.x.saturating_add(offset);
                        target.y = player.y;
                        target.home_x = target.x;
                        target.home_y = target.y;
                    }
                }
                let npcs = w.visible_entities_at(&player.map, player.x, player.y, &player.name);
                let items = w.visible_floor_items_at(&player.map, player.x, player.y);
                Some((w.client_view(&player.map, player.x, player.y), npcs, items))
            } else {
                None
            };

            send!(writer, attr_update(player, world).await);
            send!(writer, state_update(player, world).await);
            send!(
                writer,
                S2cMsg::SkillList {
                    skills: player.skills.clone(),
                    quick_skill_ids: player.quick_skill_ids.to_vec(),
                }
            );
            send!(writer, inventory_update(player));
            if let Some((view, npcs, items)) = debug_target_visibility {
                let snapshot =
                    visibility.replace_with_items(&player.map, view, &npcs, &items);
                npc_motion::write_projection(world, &player.map, writer, snapshot).await?;
            }
        }
        C2sMsg::CompanionAttack { map_id, target_id } => {
            companion_control::handle(
                player,
                world,
                &map_id,
                crate::world::companion_control::Order::Attack(&target_id),
                simulation_clock.now(),
                writer,
            )
            .await?;
        }
        C2sMsg::CombatObject { map_id, target_id } => {
            companion_control::select_combat_object(player, world, &map_id, &target_id).await;
        }
        C2sMsg::CompanionMove { map_id, x, y } => {
            companion_control::handle(
                player,
                world,
                &map_id,
                crate::world::companion_control::Order::Move(x, y),
                simulation_clock.now(),
                writer,
            )
            .await?;
        }
        C2sMsg::Attack { target_id } => {
            let _ = begin_basic_attack_cycle(
                &target_id,
                false,
                simulation_clock.now(),
                player,
                world,
                writer,
            )
            .await?;
        }
        C2sMsg::ForcedAttack { x, y } => {
            let _ =
                begin_forced_attack(x, y, simulation_clock.now(), player, world, writer).await?;
        }
        C2sMsg::UseSkill {
            skill_id,
            skill_name,
            target_type,
            target_id,
            target_x,
            target_y,
            client_action_id,
        } => {
            let ability = if skill_name.is_empty() {
                skill_id.as_str()
            } else {
                skill_name.as_str()
            };
            if player.dead
                || player.is_body_transformed()
                || player.is_mounted()
                || player.entity_state == EntityState::Sit
                || (player.entity_state == EntityState::Magic
                    && player.skill_release_tail.is_some())
                || player.effects.timers[crate::effects::TIMER_FAINT] > 0
                || player.effects.timers[crate::effects::TIMER_IMMUNITY] > 0
            {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        ability,
                        &skill_id,
                        client_action_id,
                        if player.is_mounted() {
                            "mounted"
                        } else if player.is_body_transformed() {
                            "transformed"
                        } else {
                            "invalid-state"
                        },
                    )
                );
                if player.is_mounted() {
                    send!(
                        writer,
                        S2cMsg::Chat {
                            channel: xlqy3_shared::chat_channel::SYSTEM,
                            from: String::new(),
                            to: String::new(),
                            text: xlqy3_shared::tr!("坐骑状态不能施法").into(),
                        }
                    );
                }
                return Ok(());
            }
            player.skill_cast_attempts_this_second =
                player.skill_cast_attempts_this_second.saturating_add(1);
            if player.skill_cast_attempts_this_second > crate::skills::SOURCE_MAGIC_CASTS_PER_SECOND
            {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        ability,
                        &skill_id,
                        client_action_id,
                        "cast-rate-limited",
                    )
                );
                return Ok(());
            }
            let Some(skill_index) = source_skill_entry_index(player, &skill_id, &skill_name) else {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        ability,
                        &skill_id,
                        client_action_id,
                        "unknown-or-ambiguous-skill",
                    )
                );
                return Ok(());
            };
            let entry = player.skills[skill_index].clone();
            if origin == CommandOrigin::Client
                && !player
                    .quick_skill_ids
                    .iter()
                    .any(|quick_skill_id| quick_skill_id == &entry.skill_id)
            {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        "skill-not-in-quick-bar",
                    )
                );
                return Ok(());
            }
            let Some((skill_template, skill_level)) = ({
                let world = world.lock().await;
                world
                    .data
                    .skills
                    .template_for_entry(&entry)
                    .cloned()
                    .and_then(|template| {
                        crate::skills::runtime_level_for_entry(&template, &entry)
                            .map(|level| (template, level))
                    })
            }) else {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        "unknown-skill-definition",
                    )
                );
                return Ok(());
            };
            let Some(skill_function) = crate::skills::source_skill_function(&skill_template) else {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        "unsupported-skill-function",
                    )
                );
                return Ok(());
            };
            if let Some(reason) = skill_function.active_cast_rejection() {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        reason,
                    )
                );
                return Ok(());
            }

            if player.pending_skill_cast.is_some() {
                let same_skill = player
                    .pending_skill_cast
                    .as_ref()
                    .is_some_and(|pending| pending.skill_id == entry.skill_id);
                if same_skill {
                    let pending = player
                        .pending_skill_cast
                        .as_mut()
                        .expect("checked pending skill cast");
                    pending.ready_at = simulation_clock.now()
                        + Duration::from_secs(u64::from(skill_level.timing.cast_delay));
                }
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        if same_skill {
                            "preparation-reset"
                        } else {
                            "already-casting"
                        },
                    )
                );
                return Ok(());
            }

            if player.skills[skill_index].cooldown_ticks > 0 {
                // GameServer RecvSpcMagic restarts the timer here, but the
                // original client (KmSpc::UseSkill) never sends a cast while
                // m_Timer > 0, so players never hit that path. Our client can,
                // and restarting would keep a skill cooling forever; reject
                // without touching the remaining time.
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        "cooldown",
                    )
                );
                send!(
                    writer,
                    S2cMsg::SkillList {
                        skills: player.skills.clone(),
                        quick_skill_ids: player.quick_skill_ids.to_vec(),
                    }
                );
                player_state_publications.push(PlayerStatePublication {
                    player: player.clone(),
                });
                return Ok(());
            }
            if !crate::skills::source_profession_matches(player, &skill_template) {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        "wrong-profession",
                    )
                );
                return Ok(());
            }
            if !crate::skills::source_cast_resources_available(player, &skill_level) {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        "insufficient-resources",
                    )
                );
                return Ok(());
            }
            if !crate::inventory::has_skill_cast_item(player, &skill_level.req_item) {
                send!(
                    writer,
                    rejected_skill_action(
                        player,
                        &target_id,
                        &entry.name,
                        &entry.skill_id,
                        client_action_id,
                        "cast-item-missing",
                    )
                );
                return Ok(());
            }

            let (target_id, target_x, target_y) = match validate_source_skill_target(
                player,
                world,
                &skill_template,
                &skill_level,
                &target_id,
                target_x,
                target_y,
            )
            .await
            {
                Ok(target) => target,
                Err(reason) => {
                    send!(
                        writer,
                        rejected_skill_action(
                            player,
                            &target_id,
                            &entry.name,
                            &entry.skill_id,
                            client_action_id,
                            reason,
                        )
                    );
                    return Ok(());
                }
            };
            // A valid active skill owns the next actor action. The quick bar
            // must be usable during the repeating basic-attack cycle instead
            // of waiting for a sub-frame idle gap between recovery and retry.
            interrupt_basic_attack_for_skill(player);
            if target_x != player.x || target_y != player.y {
                player.move_direction = movement::source_direction_from_vector(
                    i32::from(target_x) - i32::from(player.x),
                    i32::from(target_y) - i32::from(player.y),
                );
            }
            clear_basic_attack(player);
            movement::stand(player, player.move_direction);
            player.entity_state = EntityState::Magic;
            player.pending_item_use = None;
            let now = simulation_clock.now();
            // Source random-region skills (move codes 18..=21) scatter their
            // six areas from this seed. A debug-seeded world draws it from the
            // same deterministic counter as catches so its casts reproduce.
            let geometry_seed = {
                let mut world = world.lock().await;
                world.debug_random_seed.map(|seed| {
                    let counter = world.debug_random_counter;
                    world.debug_random_counter = counter.wrapping_add(1);
                    seed.wrapping_add(counter)
                })
            }
            .unwrap_or_else(rand::random);
            let cast = PendingSkillCast {
                skill_id: entry.skill_id.clone(),
                client_action_id,
                learned_level: entry.level,
                target_type,
                target_id: target_id.clone(),
                target_x,
                target_y,
                map_id: player.map.clone(),
                actor_x: player.x,
                actor_y: player.y,
                direction: player.move_direction,
                geometry_seed,
                ready_at: now + Duration::from_secs(u64::from(skill_level.timing.cast_delay)),
            };
            player.pending_skill_cast = Some(cast.clone());
            charge_source_magic_hit_pool(
                player,
                skill_template.damage_cap,
                skill_template.damage_hits,
            );

            let action = correlate_skill_action(
                player_action_result(
                    player,
                    ActionKind::Skill,
                    ActionResultKind::Accepted,
                    &target_id,
                    &entry.name,
                    target_x,
                    target_y,
                    "",
                    0,
                    &player.map,
                    if skill_level.timing.cast_delay > 0 {
                        "preparing"
                    } else {
                        ""
                    },
                ),
                &entry.skill_id,
                client_action_id,
            );
            send!(writer, action.clone());
            publications.push(WorldMutationPublication::MapEvent(MapEventPublication {
                map_id: player.map.clone(),
                event: action,
            }));
            // A delayed preparation remains in Magic until its timer fires,
            // so observers need that intermediate state. An immediate cast
            // already publishes Magic with its Released state in the same
            // transaction; the actor returns to Stand only after the source
            // tail deadline. Avoid duplicating the pre-release snapshot here.
            if skill_level.timing.cast_delay > 0 {
                let duration_ms = u32::from(skill_level.timing.cast_delay) * 1_000;
                let preparation = preparing_skill_presentation(player, &cast, duration_ms);
                send!(writer, preparation.clone());
                publications.push(WorldMutationPublication::MapEvent(MapEventPublication {
                    map_id: player.map.clone(),
                    event: preparation,
                }));
                player_state_publications.push(PlayerStatePublication {
                    player: player.clone(),
                });
            }

            if skill_level.timing.cast_delay == 0 {
                player.pending_skill_cast = None;
                let position_before_release = (player.x, player.y);
                release_source_skill(
                    cast,
                    now,
                    player,
                    world,
                    writer,
                    publications,
                    player_state_publications,
                )
                .await?;
                if (player.x, player.y) != position_before_release
                    && visibility.needs_refresh(&player.map, player.x, player.y)
                {
                    prepare_source_skill_visibility_refresh(
                        player,
                        visibility,
                        world,
                        writer,
                        session_teleport_publications,
                    )
                    .await?;
                }
            }
        }
        C2sMsg::SkillCommand {
            kind,
            skill_id,
            slot,
        } => {
            if kind == xlqy3_shared::models::SkillCommandKind::AssistantLearning {
                let script_id = match assistant_learning_script(&skill_id, slot) {
                    Ok(script_id) if !player.dead => script_id,
                    Ok(_) => {
                        send!(
                            writer,
                            rejected_player_action(player, ActionKind::Skill, "", "", "actor-dead",)
                        );
                        return Ok(());
                    }
                    Err(reason) => {
                        send!(
                            writer,
                            rejected_player_action(player, ActionKind::Skill, "", "", reason,)
                        );
                        return Ok(());
                    }
                };
                let active_node = world
                    .lock()
                    .await
                    .task_dialogues
                    .get(&player.name)
                    .and_then(crate::task_ir::TaskDialogueSession::pending_message);
                if let Some(active_node) = active_node {
                    send!(
                        writer,
                        S2cMsg::Chat {
                            channel: xlqy3_shared::chat_channel::SYSTEM,
                            from: String::new(),
                            to: String::new(),
                            text: xlqy3_shared::tr!("请先完成当前对话").into(),
                        }
                    );
                    send!(writer, active_node);
                    return Ok(());
                }
                if let Err(error) = execute_source_detached_client_script(
                    script_id,
                    "assistant-learning",
                    player,
                    world,
                    visibility,
                    writer,
                    teleport_publications,
                    session_teleport_publications,
                    player_state_publications,
                    task_dialogue_publications,
                    task_world_publications,
                    deleted_character_counts,
                    active_character_names,
                    task_database_actions,
                )
                .await
                {
                    tracing::warn!(
                        player = %player.name,
                        script = script_id,
                        %error,
                        "assistant learning source script failed"
                    );
                    send!(
                        writer,
                        rejected_player_action(
                            player,
                            ActionKind::Skill,
                            "",
                            "",
                            "assistant-learning-script-failed",
                        )
                    );
                }
                return Ok(());
            }
            let mut attributes_changed = false;
            let outcome = match kind {
                xlqy3_shared::models::SkillCommandKind::Upgrade => {
                    if player.pending_skill_cast.is_some() {
                        Err("Cannot upgrade while casting".to_string())
                    } else {
                        let world = world.lock().await;
                        match world.data.skills.get_by_id(&skill_id).cloned() {
                            Some(template) => {
                                crate::skills::upgrade_skill(player, &world.data.skills, &template)
                                    .map(|_| {
                                        attributes_changed = true;
                                    })
                            }
                            None => Err("Unknown skill identity".into()),
                        }
                    }
                }
                xlqy3_shared::models::SkillCommandKind::AssignQuick => {
                    let world = world.lock().await;
                    crate::skills::assign_quick_skill(player, &world.data.skills, &skill_id, slot)
                        .map(|_| ())
                }
                xlqy3_shared::models::SkillCommandKind::ClearQuick => {
                    crate::skills::clear_quick_skill(player, &skill_id).map(|_| ())
                }
                xlqy3_shared::models::SkillCommandKind::AssistantLearning => unreachable!(),
                xlqy3_shared::models::SkillCommandKind::Unspecified => {
                    Err("Invalid skill command".to_string())
                }
            };
            match outcome {
                Ok(_) => {
                    let skill_name = player
                        .skills
                        .iter()
                        .find(|skill| skill.skill_id == skill_id)
                        .map_or("", |skill| skill.name.as_str());
                    send!(
                        writer,
                        correlate_skill_action(
                            player_action_result(
                                player,
                                ActionKind::Skill,
                                ActionResultKind::Accepted,
                                "",
                                skill_name,
                                player.x,
                                player.y,
                                "",
                                0,
                                &player.map,
                                "",
                            ),
                            &skill_id,
                            0,
                        )
                    );
                    if attributes_changed {
                        send!(writer, attr_update(player, world).await);
                    }
                    send!(
                        writer,
                        S2cMsg::SkillList {
                            skills: player.skills.clone(),
                            quick_skill_ids: player.quick_skill_ids.to_vec(),
                        }
                    );
                    if attributes_changed {
                        player_state_publications.push(PlayerStatePublication {
                            player: player.clone(),
                        });
                    }
                }
                Err(reason) => {
                    send!(
                        writer,
                        correlate_skill_action(
                            player_action_result(
                                player,
                                ActionKind::Skill,
                                ActionResultKind::Rejected,
                                "",
                                "",
                                player.x,
                                player.y,
                                "",
                                0,
                                &player.map,
                                &reason,
                            ),
                            &skill_id,
                            0,
                        )
                    );
                }
            }
        }
        C2sMsg::Chat { channel, text, to } => {
            // TmNetChat carries Text[80]/To[20]; the source server cuts both
            // before any command, admission or delivery (GameMain.cpp:3402).
            let text =
                crate::world_chat::truncate_gbk(&text, crate::world_chat::SOURCE_CHAT_TEXT_BYTES);
            let to =
                crate::world_chat::truncate_gbk(&to, crate::world_chat::SOURCE_CHAT_TARGET_BYTES);
            if instance::handle_tower_chat_command(player, world, writer, &text).await? {
                return Ok(());
            }
            if operations::handle_chat_command(player, world, writer, &text).await? {
                return Ok(());
            }
            // Any other `/…` line is an unrecognised command. The source hid
            // such lines from every chat log ("防止发错系统命令被玩家看到",
            // GameClient ChatLog.cpp:309-313); the server drops them before
            // admission so they are never relayed nor charged as world chat.
            if is_unknown_chat_command(&text) {
                return Ok(());
            }
            // Source RecvWorldChat/RecvMapChat admission runs after the
            // FLAG_FORBID silent drop, which deliver_source_chat owns.
            let admitted = if crate::source_flags::active(player, crate::source_flags::FORBID_CHAT)
            {
                Ok(())
            } else {
                let gold_before = player.gold;
                let admitted = crate::world_chat::admit(player, channel, &text);
                if player.gold != gold_before {
                    send!(
                        writer,
                        S2cMsg::GoldUpdate {
                            gold: player.gold,
                            store_gold: player.store_gold
                        }
                    );
                }
                admitted
            };
            match admitted {
                Ok(()) => deliver_source_chat(player, world, writer, channel, text, to).await?,
                Err(reason) => write_private_system_text(writer, &reason).await?,
            }
        }
        C2sMsg::UseItem { container, slot } => {
            // Resolve correlation identity from the authoritative slot before
            // any early return.  ItemUse is a slot-based wire command, so a
            // rejection still needs to name the server-selected item; clients
            // must not infer it from an earlier or later bag snapshot.
            let selected_item_name = match container {
                ItemContainer::Bag => Some(&player.inventory.bag),
                ItemContainer::Quick => Some(&player.inventory.quick),
                _ => None,
            }
            .and_then(|slots| slots.get(usize::from(slot)))
            .and_then(Option::as_ref)
            .map(|item| item.name.clone())
            .unwrap_or_default();
            if world.lock().await.task_dialogues.contains_key(&player.name) {
                send!(
                    writer,
                    player_action_result(
                        player,
                        ActionKind::ItemUse,
                        ActionResultKind::Rejected,
                        "",
                        "",
                        0,
                        0,
                        &selected_item_name,
                        0,
                        &player.map,
                        "script-running",
                    )
                );
                return Ok(());
            }
            let outcome = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    crate::inventory::use_item(
                        player,
                        &world.data.items,
                        container,
                        slot,
                        crate::inventory::source_local_day(),
                    )
                })
            })
            .await;
            match outcome {
                Ok(mut outcome) => {
                    if let Some(intent) = outcome.script.take() {
                        if intent.delay_ticks > 0 {
                            player.pending_item_use = Some(xlqy3_shared::models::PendingItemUse {
                                container: intent.container,
                                slot: intent.slot,
                                expected_item: intent.selected_item.clone(),
                                script_file: intent.script_file.clone(),
                                ticks_remaining: intent.delay_ticks,
                            });
                            send!(
                                writer,
                                player_action_result(
                                    player,
                                    ActionKind::ItemUse,
                                    ActionResultKind::Accepted,
                                    "",
                                    "",
                                    0,
                                    0,
                                    &intent.selected_item.name,
                                    0,
                                    &player.map,
                                    "item-use-preparing",
                                )
                            );
                        } else {
                            execute_source_item_use(
                                intent,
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
                            )
                            .await?;
                        }
                        return Ok(());
                    }
                    send!(
                        writer,
                        player_action_result(
                            player,
                            ActionKind::ItemUse,
                            ActionResultKind::Accepted,
                            "",
                            "",
                            0,
                            0,
                            &outcome.item.name,
                            u32::from(outcome.item.quantity),
                            &player.map,
                            "",
                        )
                    );
                    send!(
                        writer,
                        S2cMsg::Inventory {
                            inv: player.inventory.clone(),
                            gold: player.gold,
                            store_gold: player.store_gold,
                            item_gold: player.item_gold,
                            cloth_appearance: player.cloth_appearance,
                            weapon_appearance: player.weapon_appearance,
                        }
                    );
                }
                Err(error) => {
                    send!(
                        writer,
                        player_action_result(
                            player,
                            ActionKind::ItemUse,
                            ActionResultKind::Rejected,
                            "",
                            "",
                            0,
                            0,
                            &selected_item_name,
                            0,
                            &player.map,
                            error.0,
                        )
                    );
                }
            }
        }
        C2sMsg::EquipmentUpgrade {
            action,
            target_template_id,
            mode,
        } => {
            let numen_before = player.numen;
            for message in
                equipment_upgrade::handle(player, world, action, &target_template_id, mode).await
            {
                send!(writer, message);
            }
            if player.numen != numen_before {
                send!(writer, state_update(player, world).await);
            }
        }
        C2sMsg::EquipmentRefine { action, lock_mask } => {
            for message in equipment_refine::handle(player, world, action, lock_mask).await {
                send!(writer, message);
            }
        }
        C2sMsg::EquipmentInlay { action, stat } => {
            for message in equipment_inlay::handle(player, world, action, stat).await {
                send!(writer, message);
            }
        }
        C2sMsg::EquipmentRecycle {
            action,
            class_mask,
            auto,
        } => {
            for message in equipment_recycle::handle(player, world, action, class_mask, auto).await {
                send!(writer, message);
            }
        }
        C2sMsg::SortBag => match crate::inventory::sort_bag(&mut player.inventory) {
            Ok(moved) => {
                send!(
                    writer,
                    player_action_result(
                        player,
                        ActionKind::ItemMove,
                        ActionResultKind::Accepted,
                        "",
                        "",
                        0,
                        0,
                        "",
                        moved as u32,
                        &player.map,
                        "",
                    )
                );
                send!(writer, inventory_update(player));
            }
            Err(error) => send!(
                writer,
                rejected_player_action(player, ActionKind::ItemMove, "", "", error.0)
            ),
        },
        C2sMsg::MoveItem {
            from_container,
            from_slot,
            to_container,
            to_slot,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    let equipment_move = from_container == ItemContainer::Equip
                        || to_container == ItemContainer::Equip;
                    let outcome = world_job::run_in(job_world, player, |world, job_player| {
                        world_job::with_player(world, job_player, |world, player| {
                            if equipment_move {
                                crate::equipment::move_item(
                                    player,
                                    &world.data.items,
                                    from_container,
                                    from_slot,
                                    to_container,
                                    to_slot,
                                    crate::inventory::source_local_day(),
                                )
                                .map_err(|error| error.0)
                            } else {
                                crate::inventory::move_item(
                                    &mut player.inventory,
                                    &world.data.items,
                                    from_container,
                                    from_slot,
                                    to_container,
                                    to_slot,
                                )
                                .map_err(|error| error.0)
                            }
                        })
                    });
                    match outcome {
                        Ok(change) => {
                            if equipment_move {
                                let world = &mut *job_world;
                                crate::effects::clamp_player_resources(player, &world.data.skills);
                                world.data.mounts.synchronize_player(player);
                                if !player.is_mounted() {
                                    movement::reset_run(player);
                                    clear_basic_attack(player);
                                }
                                player_state_publications.push(PlayerStatePublication {
                                    player: player.clone(),
                                });
                            } else if from_container == ItemContainer::Sale
                                || to_container == ItemContainer::Sale
                            {
                                player_state_publications.push(PlayerStatePublication {
                                    player: player.clone(),
                                });
                            }
                            send!(
                                writer,
                                player_action_result(
                                    player,
                                    ActionKind::ItemMove,
                                    ActionResultKind::Accepted,
                                    "",
                                    "",
                                    0,
                                    0,
                                    &change.name,
                                    u32::from(change.quantity),
                                    &player.map,
                                    "",
                                )
                            );
                            send!(writer, inventory_update(player));
                            if equipment_move {
                                send!(writer, mount_appearance(player, &job_world.data));
                                send!(writer, attr_update_with(player, &job_world.data));
                                send!(writer, state_update_with(player, &job_world.data));
                            }
                        }
                        Err(error) => send!(
                            writer,
                            rejected_player_action(player, ActionKind::ItemMove, "", "", error)
                        ),
                    }
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::Equip { bag_slot } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    let selected_item_name = player
                        .inventory
                        .bag
                        .get(usize::from(bag_slot))
                        .and_then(Option::as_ref)
                        .map(|item| item.name.clone())
                        .unwrap_or_default();
                    let outcome = world_job::run_in(job_world, player, |world, job_player| {
                        world_job::with_player(world, job_player, |world, player| {
                            let outcome = crate::equipment::equip_from_bag(
                                player,
                                &world.data.items,
                                bag_slot,
                                crate::inventory::source_local_day(),
                            );
                            if outcome.is_ok() {
                                crate::effects::clamp_player_resources(player, &world.data.skills);
                                world.data.mounts.synchronize_player(player);
                            }
                            outcome
                        })
                    });
                    match outcome {
                        Ok(change) => {
                            player_state_publications.push(PlayerStatePublication {
                                player: player.clone(),
                            });
                            send!(
                                writer,
                                player_action_result(
                                    player,
                                    ActionKind::Equip,
                                    ActionResultKind::Accepted,
                                    "",
                                    "",
                                    0,
                                    0,
                                    &change.name,
                                    u32::from(change.quantity),
                                    &player.map,
                                    "",
                                )
                            );
                            send!(writer, inventory_update(player));
                            send!(writer, mount_appearance(player, &job_world.data));
                            send!(writer, attr_update_with(player, &job_world.data));
                            send!(writer, state_update_with(player, &job_world.data));
                        }
                        Err(error) => send!(
                            writer,
                            player_action_result(
                                player,
                                ActionKind::Equip,
                                ActionResultKind::Rejected,
                                "",
                                "",
                                0,
                                0,
                                &selected_item_name,
                                0,
                                &player.map,
                                error.0,
                            )
                        ),
                    }
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::Unequip { equip_slot } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    let outcome = world_job::run_in(job_world, player, |world, job_player| {
                        world_job::with_player(world, job_player, |world, player| {
                            let outcome = crate::equipment::unequip_to_bag(
                                player,
                                &world.data.items,
                                equip_slot,
                                crate::inventory::source_local_day(),
                            );
                            if outcome.is_ok() {
                                crate::effects::clamp_player_resources(player, &world.data.skills);
                                world.data.mounts.synchronize_player(player);
                            }
                            outcome
                        })
                    });
                    match outcome {
                        Ok(change) => {
                            if !player.is_mounted() {
                                movement::reset_run(player);
                                clear_basic_attack(player);
                            }
                            player_state_publications.push(PlayerStatePublication {
                                player: player.clone(),
                            });
                            send!(
                                writer,
                                player_action_result(
                                    player,
                                    ActionKind::Unequip,
                                    ActionResultKind::Accepted,
                                    "",
                                    "",
                                    0,
                                    0,
                                    &change.name,
                                    u32::from(change.quantity),
                                    &player.map,
                                    "",
                                )
                            );
                            send!(writer, inventory_update(player));
                            send!(writer, mount_appearance(player, &job_world.data));
                            send!(writer, attr_update_with(player, &job_world.data));
                            send!(writer, state_update_with(player, &job_world.data));
                        }
                        Err(error) => send!(
                            writer,
                            rejected_player_action(player, ActionKind::Unequip, "", "", error.0)
                        ),
                    }
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::SplitItem {
            from_slot,
            quantity,
            to_slot,
        } => {
            let outcome = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    crate::inventory::split_item(
                        &mut player.inventory,
                        &world.data.items,
                        from_slot,
                        quantity,
                        to_slot,
                    )
                })
            })
            .await;
            match outcome {
                Ok(change) => {
                    send!(
                        writer,
                        player_action_result(
                            player,
                            ActionKind::ItemSplit,
                            ActionResultKind::Accepted,
                            "",
                            "",
                            0,
                            0,
                            &change.name,
                            u32::from(change.quantity),
                            &player.map,
                            "",
                        )
                    );
                    send!(writer, inventory_update(player));
                }
                Err(error) => send!(
                    writer,
                    rejected_player_action(player, ActionKind::ItemSplit, "", "", error.0)
                ),
            }
        }
        C2sMsg::DropItem { bag_slot, quantity } => {
            let outcome = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    crate::inventory::discard_item(
                        player,
                        &world.data.items,
                        bag_slot,
                        quantity,
                        crate::inventory::source_local_day(),
                    )
                })
            })
            .await;
            match outcome {
                Ok(change) => {
                    send!(
                        writer,
                        player_action_result(
                            player,
                            ActionKind::ItemDiscard,
                            ActionResultKind::Accepted,
                            "",
                            "",
                            0,
                            0,
                            &change.name,
                            u32::from(change.quantity),
                            &player.map,
                            "",
                        )
                    );
                    send!(writer, inventory_update(player));
                }
                Err(error) => send!(
                    writer,
                    rejected_player_action(player, ActionKind::ItemDiscard, "", "", error.0)
                ),
            }
        }
        C2sMsg::OpenShop {
            shop_id,
            npc_id,
            cash_menu,
        } => {
            if cash_menu {
                if !shop_id.is_empty() || !npc_id.is_empty() || player.dead {
                    send!(
                        writer,
                        rejected_shop_result(player, "invalid-cash-menu-request", &shop_id, "", 0)
                    );
                    return Ok(());
                }
                let active_node = world
                    .lock()
                    .await
                    .task_dialogues
                    .get(&player.name)
                    .and_then(crate::task_ir::TaskDialogueSession::pending_message);
                if let Some(active_node) = active_node {
                    send!(
                        writer,
                        S2cMsg::Chat {
                            channel: xlqy3_shared::chat_channel::SYSTEM,
                            from: String::new(),
                            to: String::new(),
                            text: xlqy3_shared::tr!("请先完成当前对话").into(),
                        }
                    );
                    send!(writer, active_node);
                    return Ok(());
                }
                execute_source_detached_client_script(
                    SOURCE_CASH_SHOP_MENU_SCRIPT_ID,
                    "cash-shop-menu",
                    player,
                    world,
                    visibility,
                    writer,
                    teleport_publications,
                    session_teleport_publications,
                    player_state_publications,
                    task_dialogue_publications,
                    task_world_publications,
                    deleted_character_counts,
                    active_character_names,
                    task_database_actions,
                )
                .await?;
                return Ok(());
            }
            let outcome = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    // Original assistant loads the shop list locally, including in
                    // the field. Buying/selling still reauthorizes against the map.
                    let catalogue = if npc_id.is_empty()
                        && world
                            .data
                            .shops
                            .shop(&shop_id)
                            .is_some_and(|shop| shop.kind == ShopKind::Normal)
                    {
                        crate::shop::assistant_catalogue(&world.data.shops, &shop_id)
                            .map(|shop| (shop.clone(), String::new()))
                            .map_err(|error| error.0)
                    } else {
                        authorize_shop(&world, player, &shop_id, &npc_id)
                    };
                    catalogue.map(|(shop, npc_name)| {
                        let items = world.data.shops.list(
                            &shop,
                            &world.data.items,
                            crate::inventory::source_local_day(),
                        );
                        (shop, npc_name, items)
                    })
                })
            })
            .await;
            match outcome {
                Ok((shop, npc_name, items)) => send!(
                    writer,
                    S2cMsg::ShopList {
                        shop_id,
                        kind: shop.kind,
                        npc_id,
                        npc_name,
                        items,
                    }
                ),
                Err(reason) => send!(
                    writer,
                    rejected_shop_result(player, reason, &shop_id, "", 0)
                ),
            }
        }
        C2sMsg::BuyItem {
            shop_id,
            npc_id,
            item_name,
            quantity,
        } => {
            let outcome = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    match authorize_shop(&world, player, &shop_id, &npc_id) {
                        Ok((shop, _)) => {
                            let mut rng = rand::rngs::SmallRng::from_entropy();
                            world
                                .data
                                .shops
                                .buy(
                                    player,
                                    &shop,
                                    &item_name,
                                    quantity,
                                    &world.data.items,
                                    crate::inventory::source_local_day(),
                                    &mut rng,
                                )
                                .map_err(|error| error.0)
                        }
                        Err(reason) => Err(reason),
                    }
                })
            })
            .await;
            match outcome {
                Ok(transaction) => {
                    record_shop_log(player, &transaction, true);
                    let cash_reward = transaction.currency == ShopCurrency::ItemGold;
                    if cash_reward {
                        // RecvBuyShopItem stores the spent premium currency in
                        // m_KillNum before loading the dated reward script.
                        // The selected script contains BuyItemAward(100,10,0).
                        player.source_cash_award_units =
                            i32::try_from(transaction.total_price).unwrap_or(i32::MAX);
                        crate::task_ir::apply_source_buy_item_award(player, 100, 10, 0);
                    }
                    send!(writer, accepted_shop_result(transaction));
                    send!(writer, inventory_update(player));
                    if cash_reward {
                        send!(writer, attr_update(player, world).await);
                        send!(writer, state_update(player, world).await);
                    }
                }
                Err(reason) => send!(
                    writer,
                    rejected_shop_result(player, reason, &shop_id, &item_name, quantity)
                ),
            }
        }
        C2sMsg::SellItem {
            shop_id,
            npc_id,
            bag_slot,
            quantity,
        } => {
            let outcome = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    if shop_id.is_empty() && npc_id.is_empty() {
                        let map_pk_mode = world.maps.get(&player.map).map(|map| map.pk_mode);
                        crate::shop::sell_inventory(
                            player,
                            map_pk_mode,
                            bag_slot,
                            quantity,
                            &world.data.items,
                        )
                        .map_err(|error| error.0)
                    } else {
                        match authorize_shop(&world, player, &shop_id, &npc_id) {
                            Ok((shop, _)) if shop.kind == ShopKind::Normal => {
                                crate::shop::sell(player, bag_slot, quantity, &world.data.items)
                                    .map(|mut transaction| {
                                        transaction.shop_id = shop.id;
                                        transaction
                                    })
                                    .map_err(|error| error.0)
                            }
                            Ok(_) => Err("normal-shop-required"),
                            Err(reason) => Err(reason),
                        }
                    }
                })
            })
            .await;
            match outcome {
                Ok(transaction) => {
                    record_shop_log(player, &transaction, false);
                    send!(writer, accepted_shop_result(transaction));
                    send!(writer, inventory_update(player));
                }
                Err(reason) => send!(
                    writer,
                    rejected_shop_result(player, reason, &shop_id, "", quantity)
                ),
            }
        }
        C2sMsg::TransferStoreGold { amount } => {
            match crate::shop::transfer_store_gold(player, amount) {
                Ok(transaction) => {
                    send!(
                        writer,
                        currency_shop_result(player, "store-gold", transaction.transferred)
                    );
                    send!(writer, inventory_update(player));
                }
                Err(error) => send!(
                    writer,
                    rejected_shop_result(player, error.0, "", "store-gold", 0)
                ),
            }
        }
        C2sMsg::DiscardGold { amount } => match crate::shop::discard_gold(player, amount) {
            Ok(transaction) => {
                send!(
                    writer,
                    currency_shop_result(player, "discard-gold", transaction.transferred)
                );
                send!(writer, inventory_update(player));
            }
            Err(error) => send!(
                writer,
                rejected_shop_result(player, error.0, "", "discard-gold", 0)
            ),
        },
        C2sMsg::ItemService {
            service,
            container,
            slot,
            all_items,
            shop_id: _,
            npc_id: _,
        } => {
            let kind = match service {
                ItemService::Identify => ActionKind::Identify,
                ItemService::Repair => ActionKind::Repair,
                ItemService::Unspecified => ActionKind::Unspecified,
            };
            // Original CheckUpItem/RepairItem commands act on this player's
            // owned inventory, not a shop catalogue or NPC. Shop::Show can be
            // empty, and these services have no city-only restriction.
            let outcome = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    crate::item_services::apply(
                        player,
                        &world.data.items,
                        service,
                        container,
                        slot,
                        all_items,
                        crate::inventory::source_local_day(),
                    )
                })
            })
            .await;
            match outcome {
                Ok(outcome) => {
                    if outcome.equipment_changed {
                        player_state_publications.push(PlayerStatePublication {
                            player: player.clone(),
                        });
                    }
                    send!(
                        writer,
                        player_action_result(
                            player,
                            kind,
                            ActionResultKind::Accepted,
                            "",
                            "",
                            0,
                            0,
                            &outcome.item_name,
                            u32::from(outcome.changed),
                            &player.map,
                            "",
                        )
                    );
                    send!(writer, inventory_update(player));
                    if outcome.equipment_changed {
                        send!(writer, attr_update(player, world).await);
                        send!(writer, state_update(player, world).await);
                    }
                }
                Err(reason) => send!(writer, rejected_player_action(player, kind, "", "", reason)),
            }
        }
        C2sMsg::ItemCommand {
            command,
            container,
            slot,
            value,
        } => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let kind = match command {
                        ItemCommand::Bind => ActionKind::ItemBind,
                        ItemCommand::RenamePet => ActionKind::PetRename,
                        ItemCommand::ReleasePet => ActionKind::PetRelease,
                        ItemCommand::Lock | ItemCommand::Unlock => ActionKind::ItemLock,
                        ItemCommand::Destroy => ActionKind::ItemDiscard,
                        ItemCommand::Unspecified => ActionKind::Unspecified,
                    };
                    let mut destroyed_quantity = None;
                    let mut lock_removed = false;
                    let outcome = match command {
                        ItemCommand::Bind => {
                            let world = &mut *job_world;
                            crate::item_commands::bind_item(
                                player,
                                &world.data.items,
                                container,
                                slot,
                            )
                            .map(|item_name| (item_name, true, false))
                        }
                        ItemCommand::RenamePet => {
                            let world = &mut *job_world;
                            crate::item_commands::rename_pet(
                                player,
                                &world.data.items,
                                container,
                                slot,
                                &value,
                            )
                            .map(|item_name| (item_name, true, false))
                        }
                        ItemCommand::ReleasePet => {
                            let world = &mut *job_world;
                            crate::item_commands::release_pet(
                                player,
                                &world.data.items,
                                container,
                                slot,
                            )
                            .map(|item_name| (item_name, true, false))
                        }
                        // RecvLockItem: an empty password removes the lock for good.
                        ItemCommand::Lock if value.is_empty() => {
                            crate::item_commands::remove_lock_permanently(player).map(|()| {
                                lock_removed = true;
                                (String::new(), false, true)
                            })
                        }
                        ItemCommand::Lock => crate::item_commands::set_lock(player, true, &value)
                            .map(|()| (String::new(), false, true)),
                        ItemCommand::Destroy => {
                            let world = &mut *job_world;
                            crate::item_commands::destroy_from_menu(
                                player,
                                &world.data.items,
                                container,
                                slot,
                                crate::inventory::source_local_day(),
                            )
                            .map(|(item_name, quantity)| {
                                destroyed_quantity = Some(quantity);
                                (item_name, true, false)
                            })
                        }
                        ItemCommand::Unlock => {
                            crate::item_commands::set_lock(player, false, &value)
                                .map(|()| (String::new(), false, true))
                        }
                        ItemCommand::Unspecified => Err("invalid-item-command"),
                    };
                    match outcome {
                        Ok((item_name, inventory_changed, lock_changed)) => {
                            send!(
                                writer,
                                player_action_result(
                                    player,
                                    kind,
                                    ActionResultKind::Accepted,
                                    "",
                                    "",
                                    0,
                                    0,
                                    &item_name,
                                    destroyed_quantity.map_or(u32::from(slot), u32::from),
                                    &player.map,
                                    "",
                                )
                            );
                            if inventory_changed {
                                send!(writer, inventory_update(player));
                            }
                            if matches!(command, ItemCommand::Bind) {
                                let effect =
                                    crate::item_commands::bind_effect_message(player, slot);
                                let world_guard = &mut *job_world;
                                if let Some(map) = world_guard.maps.get(&player.map) {
                                    map.broadcast(effect);
                                }
                            }
                            if lock_changed {
                                send!(writer, state_update_with(player, &job_world.data));
                            }
                            if lock_removed {
                                send!(
                                    writer,
                                    S2cMsg::Chat {
                                        channel: xlqy3_shared::chat_channel::SYSTEM,
                                        from: String::new(),
                                        to: String::new(),
                                        text: xlqy3_shared::tr!("装备锁定已经永久解除").into(),
                                    }
                                );
                            }
                        }
                        Err(reason) => {
                            send!(writer, rejected_player_action(player, kind, "", "", reason))
                        }
                    }
                    Ok(())
                })
            })
            .await;
            result?;
        }
        C2sMsg::VendingCommand {
            command,
            target_id,
            slot,
            unit_price,
            advertisement,
        } => match command {
            VendingCommand::SetAdvertisement => {
                let outcome = crate::vending::set_advertisement(player, &advertisement);
                match outcome {
                    Ok(()) => {
                        player_state_publications.push(PlayerStatePublication {
                            player: player.clone(),
                        });
                        send!(
                            writer,
                            vending_result(
                                player,
                                command,
                                true,
                                "",
                                &crate::world::player_entity_id(&player.name),
                                slot,
                                "",
                                0,
                                0,
                                0,
                            )
                        );
                    }
                    Err(error) => send!(
                        writer,
                        vending_result(
                            player,
                            command,
                            false,
                            error.0,
                            &crate::world::player_entity_id(&player.name),
                            slot,
                            "",
                            0,
                            0,
                            0,
                        )
                    ),
                }
            }
            VendingCommand::Start => {
                let proximity = world_job::run(world, player, |world, job_player| {
                    world_job::with_player(world, job_player, |world, player| {
                        let near_npc = world.maps.get(&player.map).is_some_and(|map| {
                            map.npcs.iter().any(|npc| {
                                npc.x.abs_diff(player.x) <= crate::vending::SOURCE_NEAR_NPC_X
                                    && npc.y.abs_diff(player.y) <= crate::vending::SOURCE_NEAR_NPC_Y
                            })
                        });
                        let near_player = world.online.values().any(|other| {
                            other.name != player.name
                                && other.map == player.map
                                && other.x.abs_diff(player.x) <= crate::vending::SOURCE_NEAR_NPC_X
                                && other.y.abs_diff(player.y) <= crate::vending::SOURCE_NEAR_NPC_Y
                        });
                        crate::vending::StartProximity {
                            near_npc,
                            near_player,
                        }
                    })
                })
                .await;
                match crate::vending::start(player, proximity, crate::inventory::source_local_day())
                {
                    Ok(()) => {
                        clear_basic_attack(player);
                        player_state_publications.push(PlayerStatePublication {
                            player: player.clone(),
                        });
                        send!(
                            writer,
                            vending_result(
                                player,
                                command,
                                true,
                                "",
                                &crate::world::player_entity_id(&player.name),
                                0,
                                "",
                                0,
                                0,
                                0,
                            )
                        );
                        send!(writer, state_update(player, world).await);
                    }
                    Err(error) => send!(
                        writer,
                        vending_result(
                            player,
                            command,
                            false,
                            error.0,
                            &crate::world::player_entity_id(&player.name),
                            0,
                            "",
                            0,
                            0,
                            0,
                        )
                    ),
                }
            }
            VendingCommand::Stop => {
                crate::vending::stop(player);
                player_state_publications.push(PlayerStatePublication {
                    player: player.clone(),
                });
                send!(
                    writer,
                    vending_result(
                        player,
                        command,
                        true,
                        "",
                        &crate::world::player_entity_id(&player.name),
                        0,
                        "",
                        0,
                        0,
                        0,
                    )
                );
                send!(writer, state_update(player, world).await);
            }
            VendingCommand::SetPrice => {
                let outcome = world_job::run(world, player, |world, job_player| {
                    world_job::with_player(world, job_player, |world, player| {
                        crate::vending::set_price(player, slot, unit_price, &world.data.items)
                    })
                })
                .await;
                match outcome {
                    Ok(item_name) => {
                        player_state_publications.push(PlayerStatePublication {
                            player: player.clone(),
                        });
                        send!(
                            writer,
                            vending_result(
                                player,
                                command,
                                true,
                                "",
                                &crate::world::player_entity_id(&player.name),
                                slot,
                                &item_name,
                                0,
                                unit_price,
                                0,
                            )
                        );
                        send!(writer, inventory_update(player));
                    }
                    Err(error) => send!(
                        writer,
                        vending_result(
                            player,
                            command,
                            false,
                            error.0,
                            &crate::world::player_entity_id(&player.name),
                            slot,
                            "",
                            0,
                            unit_price,
                            0,
                        )
                    ),
                }
            }
            VendingCommand::View => {
                let view = world_job::run(world, player, |world, job_player| {
                    world_job::with_player(world, job_player, |world, player| {
                        world
                            .online
                            .values()
                            .find(|seller| {
                                crate::world::player_entity_id(&seller.name) == target_id
                                    && seller.name != player.name
                                    && seller.map == player.map
                                    && seller.x.abs_diff(player.x)
                                        < crate::vending::SOURCE_VIEW_WIDTH
                                    && seller.y.abs_diff(player.y)
                                        < crate::vending::SOURCE_VIEW_HEIGHT
                            })
                            .and_then(|seller| {
                                crate::vending::listings(
                                    seller,
                                    &world.data.items,
                                    crate::inventory::source_local_day(),
                                )
                                .ok()
                                .map(|listings| {
                                    (seller.name.clone(), seller.sale_ad.clone(), listings)
                                })
                            })
                    })
                })
                .await;
                if let Some((seller_name, advertisement, listings)) = view {
                    send!(
                        writer,
                        S2cMsg::VendingView {
                            seller_id: target_id,
                            seller_name,
                            advertisement,
                            listings,
                        }
                    );
                } else {
                    send!(
                        writer,
                        vending_result(
                            player,
                            command,
                            false,
                            "seller-unavailable",
                            &target_id,
                            0,
                            "",
                            0,
                            0,
                            0,
                        )
                    );
                }
            }
            VendingCommand::ViewWords | VendingCommand::PostWord | VendingCommand::DeleteWord => {
                let outcome = execute_vending_words_command(
                    player,
                    world,
                    command,
                    &target_id,
                    slot,
                    &advertisement,
                )
                .await;
                match outcome {
                    Ok((seller_id, seller_name, words, local_changed)) => {
                        if local_changed {
                            player_state_publications.push(PlayerStatePublication {
                                player: player.clone(),
                            });
                        }
                        send!(
                            writer,
                            S2cMsg::VendingWords {
                                seller_id,
                                seller_name,
                                words,
                            }
                        );
                    }
                    Err(error) => send!(
                        writer,
                        vending_result(
                            player, command, false, error.0, &target_id, slot, "", 0, 0, 0,
                        )
                    ),
                }
            }
            VendingCommand::Buy | VendingCommand::Unspecified => send!(
                writer,
                vending_result(
                    player,
                    command,
                    false,
                    "invalid-vending-command",
                    &target_id,
                    slot,
                    "",
                    0,
                    unit_price,
                    0,
                )
            ),
        },
        C2sMsg::CraftPrompt { action } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    let (ok, sentence) = if player.item_lock {
                        (
                            false,
                            xlqy3_shared::tr!("物品已经加锁，无法使用生活技能。").to_string(),
                        )
                    } else {
                        let world = &mut *job_world;
                        match world
                            .data
                            .crafting
                            .cost_prompt(action, player, &world.data.items)
                        {
                            Some(crate::crafting::CostPrompt::Confirm(sentence)) => {
                                (true, sentence)
                            }
                            Some(crate::crafting::CostPrompt::Refuse(text)) => (false, text),
                            None => (false, String::new()),
                        }
                    };
                    send!(
                        writer,
                        S2cMsg::CraftResult {
                            phase: CraftPhase::Confirm,
                            ok,
                            action,
                            operation: CraftOperation::from_u8(action)
                                .map(CraftOperation::source_name)
                                .unwrap_or_default()
                                .to_string(),
                            recipe: String::new(),
                            output: String::new(),
                            quantity: 0,
                            consumed: Vec::new(),
                            reason: sentence,
                            delay_seconds: 0,
                            gold: player.gold,
                            numen: player.numen,
                            skill_name: String::new(),
                            skill_level: 0,
                            skill_exp: 0,
                            remaining: 0,
                        }
                    );
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::Craft { action, .. }
            if action == crate::crafting::ENHANCE_ACTION && player.item_lock =>
        {
            // CombItem refuses every life skill on a locked inventory (ITEM-05).
            send!(writer, equipment_enhance::refused(player, "item-lock-life-skill"));
        }
        C2sMsg::Craft { action, .. } if action == crate::crafting::ENHANCE_ACTION => {
            let active_dialogue = world
                .lock()
                .await
                .task_dialogues
                .get(&player.name)
                .map(|dialogue| dialogue.npc_id.clone());
            match equipment_enhance::decide(player, active_dialogue.as_deref()) {
                equipment_enhance::Start::Busy => send!(writer, equipment_enhance::busy(player)),
                equipment_enhance::Start::StillPending => {
                    send!(writer, equipment_enhance::pending(player, "craft-busy"))
                }
                equipment_enhance::Start::Run => {
                    send!(writer, equipment_enhance::pending(player, "craft-pending"));
                    execute_source_detached_client_script(
                        crate::task_ir::ENHANCE_CONFIRM_SCRIPT,
                        crate::crafting::ENHANCE_INTERACTION,
                        player,
                        world,
                        visibility,
                        writer,
                        teleport_publications,
                        session_teleport_publications,
                        player_state_publications,
                        task_dialogue_publications,
                        task_world_publications,
                        deleted_character_counts,
                        active_character_names,
                        task_database_actions,
                    )
                    .await?;
                }
            }
        }
        C2sMsg::Craft {
            action,
            recipe,
            quantity,
        } => {
            let operation = CraftOperation::from_u8(action);
            let invalid_name = recipe.chars().count() > 18;
            let invalid_quantity =
                !(1..=99).contains(&quantity) || (quantity > 1 && !(5..=8).contains(&action));
            let result = if operation.is_none() || invalid_name || invalid_quantity {
                S2cMsg::CraftResult {
                    phase: CraftPhase::Completed,
                    ok: false,
                    action,
                    operation: operation
                        .map(CraftOperation::source_name)
                        .unwrap_or_default()
                        .to_string(),
                    recipe,
                    output: String::new(),
                    quantity: 0,
                    consumed: Vec::new(),
                    reason: if invalid_name {
                        "craft-recipe-name-too-long".into()
                    } else if invalid_quantity {
                        "invalid-craft-quantity".into()
                    } else {
                        "invalid-craft-operation".into()
                    },
                    delay_seconds: 0,
                    gold: player.gold,
                    numen: player.numen,
                    skill_name: String::new(),
                    skill_level: 0,
                    skill_exp: 0,
                    remaining: 0,
                }
            } else if player.item_lock {
                // CombItem (Combined.cpp:309-314): 物品已经加锁，无法使用生活技能。
                S2cMsg::CraftResult {
                    phase: CraftPhase::Completed,
                    ok: false,
                    action,
                    operation: operation
                        .map(CraftOperation::source_name)
                        .unwrap_or_default()
                        .to_string(),
                    recipe,
                    output: String::new(),
                    quantity: 0,
                    consumed: Vec::new(),
                    reason: "item-lock-life-skill".into(),
                    delay_seconds: 0,
                    gold: player.gold,
                    numen: player.numen,
                    skill_name: String::new(),
                    skill_level: 0,
                    skill_exp: 0,
                    remaining: 0,
                }
            } else if player.pending_craft.is_some() {
                let pending = player
                    .pending_craft
                    .as_ref()
                    .expect("checked pending craft");
                S2cMsg::CraftResult {
                    phase: CraftPhase::Pending,
                    ok: false,
                    action: pending.action,
                    operation: CraftOperation::from_u8(pending.action)
                        .expect("stored validated operation")
                        .source_name()
                        .to_string(),
                    recipe: pending.recipe.clone(),
                    output: String::new(),
                    quantity: 0,
                    consumed: Vec::new(),
                    reason: "craft-busy".into(),
                    delay_seconds: pending.ticks_remaining,
                    gold: player.gold,
                    numen: player.numen,
                    skill_name: String::new(),
                    skill_level: 0,
                    skill_exp: 0,
                    remaining: pending.quantity_remaining,
                }
            } else {
                player.pending_craft = Some(PendingCraft {
                    action,
                    recipe: recipe.clone(),
                    ticks_remaining: crate::crafting::SOURCE_CRAFT_DELAY_SECONDS,
                    quantity_remaining: quantity,
                });
                S2cMsg::CraftResult {
                    phase: CraftPhase::Pending,
                    ok: true,
                    action,
                    operation: operation
                        .expect("validated operation")
                        .source_name()
                        .to_string(),
                    recipe,
                    output: String::new(),
                    quantity: 0,
                    consumed: Vec::new(),
                    reason: "craft-pending".into(),
                    delay_seconds: crate::crafting::SOURCE_CRAFT_DELAY_SECONDS,
                    gold: player.gold,
                    numen: player.numen,
                    skill_name: String::new(),
                    skill_level: 0,
                    skill_exp: 0,
                    remaining: quantity,
                }
            };
            send!(writer, result);
        }
        C2sMsg::Pickup { drop_id } => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    // AutoPickItem sends only NM_PICK_ITEM; the original server does
                    // not change the actor's action when it processes that packet.
                    if origin == CommandOrigin::Client {
                        enter_current_stand_state_in(player, job_world);
                    }
                    if player.dead {
                        send!(
                            writer,
                            rejected_player_action(
                                player,
                                ActionKind::Pickup,
                                &drop_id,
                                "",
                                "invalid-state",
                            )
                        );
                        return Ok(());
                    }
                    let reservation = world_job::run_in(job_world, player, |w, job_player| {
                        world_job::with_player(w, job_player, |w, player| {
                            let free_party_owner = w
                                .parties
                                .find_by_member(&player.name)
                                .filter(|party| {
                                    party.item_mode == crate::party::PartyItemMode::Free
                                })
                                .map(|party| party.id.clone());
                            w.maps
                                .get_mut(&player.map)
                                .ok_or("pickup-not-found")
                                .and_then(|m| {
                                    m.pickup_item(
                                        &drop_id,
                                        player.x,
                                        player.y,
                                        &player.name,
                                        free_party_owner.as_deref(),
                                    )
                                })
                        })
                    });
                    if let Ok(reservation) = reservation {
                        let fi = &reservation.item;
                        let added = world_job::run_in(job_world, player, |world, job_player| {
                            world_job::with_player(world, job_player, |world, player| {
                                world
                                    .data
                                    .items
                                    .validate_slot(&fi.item)
                                    .map_err(|_| "invalid-source-item")
                                    .and_then(|_| {
                                        // Source PickUpItem: a full bag puts the item
                                        // on the cursor (m_PickItem) instead of refusing.
                                        crate::inventory::receive_source_item(
                                            &mut player.inventory,
                                            &world.data.items,
                                            fi.item.clone(),
                                        )
                                        .map(|_| ())
                                        .map_err(|error| error.0)
                                    })
                            })
                        });
                        if let Err(reason) = added {
                            let w = &mut *job_world;
                            if let Some(map) = w.maps.get_mut(&player.map) {
                                map.floor_items.insert(
                                    reservation.index.min(map.floor_items.len()),
                                    reservation.item,
                                );
                            }
                            send!(
                                writer,
                                rejected_player_action(
                                    player,
                                    ActionKind::Pickup,
                                    &drop_id,
                                    "",
                                    reason,
                                )
                            );
                            return Ok(());
                        }
                        crate::player_log::pickup(player, &fi.item.name, fi.item.quantity);
                        let action = player_action_result(
                            player,
                            ActionKind::Pickup,
                            ActionResultKind::Accepted,
                            &fi.id,
                            "",
                            fi.x,
                            fi.y,
                            &fi.item.name,
                            u32::from(fi.item.quantity),
                            &player.map,
                            "",
                        );
                        send!(writer, action.clone());
                        floor_pickup_publications.push(FloorPickupPublication {
                            map_id: player.map.clone(),
                            item: fi.clone(),
                            index: reservation.index,
                            action,
                        });
                        // GetItem → SendSpcGetItem (GameServer GameMain.cpp:2933):
                        // `receive_source_item` recorded the receipt whose
                        // RecvSpcGetItem line the command-end drain prints.
                        writer.push(Outgoing::Message(S2cMsg::Inventory {
                            inv: player.inventory.clone(),
                            gold: player.gold,
                            store_gold: player.store_gold,
                            item_gold: player.item_gold,
                            cloth_appearance: player.cloth_appearance,
                            weapon_appearance: player.weapon_appearance,
                        }));
                    } else if let Err(reason) = reservation {
                        send!(
                            writer,
                            rejected_player_action(
                                player,
                                ActionKind::Pickup,
                                &drop_id,
                                "",
                                reason
                            )
                        );
                    }
                    Ok(())
                })
            })
            .await;
            result?;
        }
        C2sMsg::AllocStat { stat, points } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    if player.base_pts < points || points <= 0 {
                        writer.push(Outgoing::Message(S2cMsg::Chat {
                            channel: xlqy3_shared::chat_channel::SYSTEM,
                            from: String::new(),
                            to: String::new(),
                            text: xlqy3_shared::tr!("没有足够的潜能点 (有 {})", player.base_pts),
                        }));
                    } else {
                        player.base_pts -= points;
                        let ok = match stat.as_str() {
                            "strength" => {
                                player.strength += points;
                                true
                            }
                            "celerity" => {
                                player.celerity += points;
                                true
                            }
                            "body" => {
                                player.body += points;
                                true
                            }
                            "soul" => {
                                player.soul += points;
                                true
                            }
                            other => {
                                player.base_pts += points;
                                writer.push(Outgoing::Message(S2cMsg::Chat {
                                    channel: xlqy3_shared::chat_channel::SYSTEM,
                                    from: String::new(),
                                    to: String::new(),
                                    text: xlqy3_shared::tr!("未知属性: {}", other),
                                }));
                                false
                            }
                        };
                        if ok {
                            let w = &mut *job_world;
                            crate::equipment::recalculate_player(
                                player,
                                &w.data.items,
                                crate::inventory::source_local_day(),
                            );
                            crate::effects::clamp_player_resources(player, &w.data.skills);
                            w.data.mounts.synchronize_player(player);
                            player_state_publications.push(PlayerStatePublication {
                                player: player.clone(),
                            });
                            writer
                                .push(Outgoing::Message(attr_update_with(player, &job_world.data)));
                        }
                    }
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::UsePortal { portal_id } => {
            // A world job (stage 3a, `session::world_job`).
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let writer = &mut job_out;
                    let (authorized, source_failure_message) = {
                        let w = &mut *job_world;
                        let loaded_maps = w.maps.keys().map(String::as_str).collect::<HashSet<_>>();
                        let current_npcs = w
                            .maps
                            .get(&player.map)
                            .map(|map| map.npcs.as_slice())
                            .unwrap_or(&[]);
                        (
                            w.data.source_portals.authorize(
                                player,
                                &portal_id,
                                current_npcs,
                                &loaded_maps,
                            ),
                            w.data
                                .source_portals
                                .failure_message(&portal_id)
                                .to_string(),
                        )
                    };
                    let authorized = match authorized {
                        Ok(authorized) => authorized,
                        Err(error) => {
                            send!(
                                writer,
                                rejected_player_action(
                                    player,
                                    ActionKind::Teleport,
                                    &portal_id,
                                    "",
                                    error.reason(),
                                )
                            );
                            if !source_failure_message.is_empty() {
                                send!(
                                    writer,
                                    S2cMsg::Chat {
                                        channel: xlqy3_shared::chat_channel::SYSTEM,
                                        from: String::new(),
                                        to: String::new(),
                                        text: source_failure_message,
                                    }
                                );
                            }
                            return Ok(());
                        }
                    };
                    let old_player = player.clone();
                    let old_map = old_player.map.clone();
                    let action = player_action_result(
                        player,
                        ActionKind::Teleport,
                        ActionResultKind::Accepted,
                        &authorized.id,
                        "",
                        authorized.destination_x,
                        authorized.destination_y,
                        "",
                        0,
                        &authorized.destination_map,
                        "",
                    );
                    // The map receiver is replaced below, so the initiating session
                    // cannot consume its old-map broadcast. Deliver the same accepted
                    // result directly before EnterMap.
                    send!(writer, action.clone());
                    player.gold -= authorized.cost_gold;
                    if authorized.cost_gold > 0 {
                        send!(
                            writer,
                            S2cMsg::GoldUpdate {
                                gold: player.gold,
                                store_gold: player.store_gold,
                            }
                        );
                    }
                    player.map = authorized.destination_map;
                    player.x = authorized.destination_x;
                    player.y = authorized.destination_y;
                    player.move_direction = authorized.direction;
                    stand_after_enter_map(player);
                    cancel_pending_skill_cast(player);
                    crate::task_objectives::advance(
                        player,
                        xlqy3_shared::models::TaskObjectiveKind::Interact,
                        &portal_id,
                        1,
                    )?;
                    let destination_map = player.map.clone();
                    crate::task_objectives::advance(
                        player,
                        xlqy3_shared::models::TaskObjectiveKind::Travel,
                        &destination_map,
                        1,
                    )?;
                    let (view, npcs, items, pk_mode, new_map_rx) = {
                        let w = &mut *job_world;
                        let view = w.client_view(&player.map, player.x, player.y);
                        let map_state = match w.maps.get(&player.map) {
                            Some(map) => {
                                let entities =
                                    w.visible_entities_in(&player.map, &view, &player.name);
                                (
                                    view,
                                    entities,
                                    w.visible_floor_items_at(&player.map, player.x, player.y),
                                    map.pk_mode,
                                    Some(map.subscribe()),
                                )
                            }
                            None => (view, vec![], vec![], 1, None),
                        };
                        map_state
                    };
                    session_teleport_publications.push(SessionTeleportPublication {
                        map_rx: new_map_rx,
                        visibility: SessionVisibility::new_with_items(
                            &player.name,
                            &player.map,
                            view,
                            &npcs,
                            &items,
                        ),
                    });
                    // Owned before the statement: a guard temporary would live through it.
                    let portals = job_world.data.source_portals.portal_markers(&player.map);
                    npc_motion::write_projection_in(
                        job_world,
                        &player.map,
                        writer,
                        S2cMsg::EnterMap {
                            map_id: player.map.clone(),
                            x: player.x,
                            y: player.y,
                            direction: Some(player.move_direction),
                            npcs,
                            items,
                            pk_mode,
                            portals,
                        },
                    )?;
                    teleport_publications.push(TeleportPublication {
                        old_map,
                        old_player,
                        player: player.clone(),
                        action,
                    });
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::SetPortrait { portrait } => {
            // State.cpp wraps its two arrows across the selected 000..050
            // portraits before sending this source command. The Windows
            // server simply stores the supplied value and emits no reply.
            player.portrait = portrait;
        }
        C2sMsg::TeamInvite { target } => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| -> Result<()> {
                    let target = target.trim().to_string();
                    let (success, target_sender, reason) = {
                        let w = &mut *job_world;
                        let blocked_by_target =
                            w.online.get(&target).is_some_and(|target_player| {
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
                        } else if own_party.is_none() {
                            Some(xlqy3_shared::tr!("你还没有创建队伍").to_string())
                        } else if own_party.is_some_and(|party| party.leader != player.name) {
                            Some(xlqy3_shared::tr!("你不是队长").to_string())
                        } else if own_party.is_some_and(crate::party::Party::is_full) {
                            Some(xlqy3_shared::tr!("队伍人数已满").to_string())
                        } else if !target_on_map {
                            Some(xlqy3_shared::tr!("目标玩家不在同一地图").to_string())
                        } else if w.parties.find_by_member(&target).is_some() {
                            Some(xlqy3_shared::tr!("对方已经组队了").to_string())
                        } else {
                            None
                        };
                        if reason.is_none()
                            && !team_request::allow(player, &target, w.simulation_clock.now())
                        {
                            reason =
                                Some(xlqy3_shared::tr!("短时间内不能重复邀请组队").to_string());
                        }
                        if reason.is_none() && !blocked_by_target {
                            w.pending_party_invites
                                .insert(target.clone(), player.name.clone());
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
                            S2cMsg::Chat {
                                channel: xlqy3_shared::chat_channel::SYSTEM,
                                from: String::new(),
                                to: String::new(),
                                text: xlqy3_shared::tr!("已向{}发送组队邀请", target),
                            }
                        );
                    } else {
                        send!(
                            writer,
                            S2cMsg::Chat {
                                channel: xlqy3_shared::chat_channel::SYSTEM,
                                from: String::new(),
                                to: String::new(),
                                text:
                                    reason.unwrap_or_else(
                                        || xlqy3_shared::tr!("无法发送组队邀请").into()
                                    ),
                            }
                        );
                    }
                    Ok(())
                })
            })
            .await;
            result?;
        }
        C2sMsg::TeamAccept { leader } => {
            match assistant_team::accept(player, world, &leader).await {
                Ok(messages) => {
                    let messages = reconcile_private_session_messages_with_visibility(
                        player, world, visibility, messages,
                    )
                    .await;
                    write_s2c_messages(writer, &messages)?;
                }
                Err(refusal) => {
                    if let Some(reason) = refusal.reason {
                        send!(writer, xlqy3_shared::chat_channel::system_text(reason));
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
        }
        C2sMsg::TeamLeave => {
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
                        None => (crate::party::Party::dissolved_msg(), vec![]),
                    };
                    let w = &mut *job_world;
                    w.online.insert(player.name.clone(), player.clone());
                    let leader = match &remaining_msg {
                        S2cMsg::TeamUpdate { leader, .. } => leader.as_str(),
                        _ => "",
                    };
                    sync_party_online_projection(&mut *w, &member_names, leader);
                    publish_private_team_update(&w, &member_names, &player.name, &remaining_msg);
                    let dissolved = crate::party::Party::dissolved_msg();
                    visibility.observe_private_event(&dissolved);
                    writer.push(Outgoing::Message(dissolved));
                    Ok(())
                })
            })
            .await;
            writer.append(&mut job_out);
            result?;
        }
        C2sMsg::TeamKick { target } => {
            // A world job (stage 3a, `session::world_job`).
            let result = world_job::run(world, player, |job_world, job_player| {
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
                            xlqy3_shared::chat_channel::system_text(xlqy3_shared::tr!(
                                "你不是队长"
                            ))
                        );
                    } else if is_leader && target != player.name {
                        let result = world_job::run_in(job_world, player, |w, job_player| {
                            world_job::with_player(w, job_player, |w, player| {
                                // KickTeamMember (GameMain.cpp:10734): the whole team,
                                // the kicked member included, reads the line first.
                                let roster = w
                                    .parties
                                    .find_by_leader(&player.name)
                                    .filter(|party| party.contains(&target))
                                    .map(crate::party::Party::member_names);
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
                                .post(&target, crate::party::Party::dissolved_msg());
                            visibility.observe_private_event(&msg);
                            writer.push(Outgoing::Message(msg));
                        }
                    }
                    Ok(())
                })
            })
            .await;
            result?;
        }
        C2sMsg::TeamControl { kind, target, mode } => match kind {
            TeamControlKind::Create => {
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
                        xlqy3_shared::chat_channel::system_text(xlqy3_shared::tr!("你已经组队了"))
                    );
                }
            }
            TeamControlKind::RejectInvite => {
                let target = target.trim();
                let inviter_sender = world_job::run(world, player, |w, job_player| {
                    world_job::with_player(w, job_player, |w, player| {
                        let invited = w
                            .pending_party_invites
                            .get(&player.name)
                            .is_some_and(|inviter| inviter == target);
                        if !invited {
                            None
                        } else {
                            w.pending_party_invites.remove(&player.name);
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
                    let _ = sender.send(S2cMsg::Chat {
                        channel: xlqy3_shared::chat_channel::SYSTEM,
                        from: String::new(),
                        to: String::new(),
                        text: xlqy3_shared::tr!("对方拒绝了你的组队邀请").into(),
                    });
                }
                writer.push(Outgoing::Message(S2cMsg::TeamInvitation {
                    leader: target.to_string(),
                    active: false,
                }));
            }
            TeamControlKind::Apply => {
                let leader = target.trim().to_string();
                let (leader_sender, reason) = {
                    let mut w = world.lock().await;
                    let mut reason = if leader.is_empty() {
                        Some(xlqy3_shared::tr!("队伍目标不能为空").to_string())
                    } else if leader == player.name {
                        Some(xlqy3_shared::tr!("不能申请加入自己的队伍").to_string())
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
                        .is_some_and(crate::party::Party::is_full)
                    {
                        Some(xlqy3_shared::tr!("队伍人数已满").to_string())
                    } else {
                        None
                    };
                    if reason.is_none()
                        && !team_request::allow(player, &leader, w.simulation_clock.now())
                    {
                        reason = Some(xlqy3_shared::tr!("短时间内不能重复申请组队").to_string());
                    }
                    if reason.is_none() {
                        w.pending_party_applications
                            .insert(leader.clone(), player.name.clone());
                    }
                    let sender = reason
                        .is_none()
                        .then(|| w.mailboxes.messages.address(&leader))
                        .flatten();
                    (sender, reason)
                };
                if let Some(sender) = leader_sender {
                    let _ = sender.send(S2cMsg::TeamApplication {
                        applicant: player.name.clone(),
                        active: true,
                    });
                } else if let Some(reason) = reason {
                    writer.push(Outgoing::Message(S2cMsg::Chat {
                        channel: xlqy3_shared::chat_channel::SYSTEM,
                        from: String::new(),
                        to: String::new(),
                        text: reason,
                    }));
                }
            }
            TeamControlKind::AcceptApplication => {
                match assistant_team::accept_application(player, world, &target).await {
                    Ok(messages) => {
                        let messages = reconcile_private_session_messages_with_visibility(
                            player, world, visibility, messages,
                        )
                        .await;
                        write_s2c_messages(writer, &messages)?;
                    }
                    Err(refusal) => {
                        if let Some(reason) = refusal.reason {
                            send!(writer, xlqy3_shared::chat_channel::system_text(reason));
                        }
                    }
                }
            }
            TeamControlKind::RejectApplication => {
                let applicant = target.trim().to_string();
                let applicant_sender = world_job::run(world, player, |w, job_player| {
                    world_job::with_player(w, job_player, |w, player| {
                        let pending = w
                            .pending_party_applications
                            .get(&player.name)
                            .is_some_and(|pending| pending == &applicant);
                        if pending {
                            w.pending_party_applications.remove(&player.name);
                            w.mailboxes.messages.address(&applicant)
                        } else {
                            None
                        }
                    })
                })
                .await;
                if let Some(sender) = applicant_sender {
                    let _ = sender.send(S2cMsg::Chat {
                        channel: xlqy3_shared::chat_channel::SYSTEM,
                        from: String::new(),
                        to: String::new(),
                        text: xlqy3_shared::tr!("对方拒绝了你的组队申请").into(),
                    });
                }
                writer.push(Outgoing::Message(S2cMsg::TeamApplication {
                    applicant,
                    active: false,
                }));
            }
            TeamControlKind::TransferLeader => {
                let target = target.trim().to_string();
                let (result, not_leader) = {
                    let mut w = world.lock().await;
                    let not_leader = non_leader_team_member(&w, &player.name);
                    if not_leader || !w.online.contains_key(&target) {
                        (None, not_leader)
                    } else {
                        let result = w.parties.transfer_leader(&player.name, &target);
                        if let Some((team_msg, members)) = &result {
                            sync_party_online_projection(&mut w, members, &target);
                            publish_private_team_update(&w, members, &player.name, team_msg);
                            // TransferTeamHeader (GameMain.cpp:10752-10770).
                            social_notices::publish_team_notice(
                                &w,
                                members,
                                xlqy3_shared::tr!("{}把队长移交给了{}", player.name, target),
                            );
                        }
                        (result, false)
                    }
                };
                if not_leader {
                    send!(
                        writer,
                        xlqy3_shared::chat_channel::system_text(xlqy3_shared::tr!("你不是队长"))
                    );
                }
                if let Some((team_msg, _)) = result {
                    player.party_leader = target;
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
                    let mut w = world.lock().await;
                    let not_leader = non_leader_team_member(&w, &player.name);
                    let result = w.parties.set_exp_mode(&player.name, mode);
                    if let Some((team_msg, members)) = &result {
                        publish_private_team_update(&w, members, &player.name, team_msg);
                    }
                    (result, not_leader)
                } else {
                    (None, false)
                };
                if not_leader {
                    send!(
                        writer,
                        xlqy3_shared::chat_channel::system_text(xlqy3_shared::tr!("你不是队长"))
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
                    let mut w = world.lock().await;
                    let not_leader = non_leader_team_member(&w, &player.name);
                    let result = w.parties.set_item_mode(&player.name, mode);
                    if let Some((team_msg, members)) = &result {
                        publish_private_team_update(&w, members, &player.name, team_msg);
                    }
                    (result, not_leader)
                } else {
                    (None, false)
                };
                if not_leader {
                    send!(
                        writer,
                        xlqy3_shared::chat_channel::system_text(xlqy3_shared::tr!("你不是队长"))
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
                    let w = world.lock().await;
                    (|| {
                        if target.is_empty() || target == player.name {
                            return None;
                        }
                        // Source SeeState/SeeEquip (GameServer GameMain.cpp:
                        // 9483-9505) show any player on the viewer's map; only
                        // 查看座标 is a teammate-only view.
                        let party = w.parties.find_by_member(&player.name);
                        if kind == TeamControlKind::InspectCoordinates
                            && !party.is_some_and(|party| party.contains(target))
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
                            crate::party::Party::dissolved_msg,
                            crate::party::Party::team_update_msg,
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
        },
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
                        } else {
                            if !blocked_by_target {
                                w.pending_friend_invites
                                    .insert(name.clone(), player.name.clone());
                            }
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
                        let valid = w
                            .pending_friend_invites
                            .get(&player.name)
                            .is_some_and(|value| value == &requester);
                        if !valid {
                            (None, None, None, false)
                        } else {
                            w.pending_friend_invites.remove(&player.name);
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
                        let _ = sender.send(xlqy3_shared::chat_channel::system_text(if accepted {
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
                                list.push(name);
                            }
                        } else {
                            list.retain(|entry| entry != &name);
                        }
                        let w = &mut *job_world;
                        w.online.insert(player.name.clone(), player.clone());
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
            let mut dialogue = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    world.task_dialogues.remove(&player.name)
                })
            })
            .await;
            let Some(mut dialogue) = dialogue.take() else {
                let duplicate = world
                    .lock()
                    .await
                    .character_sessions
                    .get(&player.name)
                    .is_some_and(|active| {
                        active
                            .screen_fade
                            .is_completed_capability(&interaction_id, &fade_id)
                    });
                if !duplicate {
                    send!(
                        writer,
                        S2cMsg::Chat {
                            channel: xlqy3_shared::chat_channel::SYSTEM,
                            from: String::new(),
                            to: String::new(),
                            text: xlqy3_shared::tr!("当前没有待完成的画面渐变").into(),
                        }
                    );
                }
                return Ok(());
            };
            dialogue.set_deleted_character_counts(deleted_character_counts.clone());
            dialogue.set_active_character_names(active_character_names.clone());
            let dialogue_before = dialogue.clone();
            let player_before_fade = player.clone();
            let response = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    let mut online_players = world.source_connection_snapshot();
                    online_players.attach_client_visibility(visibility, player);
                    let crate::world::World {
                        data: game_data,
                        maps,
                        source_drops,
                        source_death_scripts,
                        ..
                    } = &mut *world;
                    let crate::world::GameData {
                        task_ir,
                        task_objectives,
                        items,
                        crafting,
                        skills,
                        source_portals,
                        passability,
                        source_flowers,
                        ..
                    } = &**game_data;
                    match task_ir.as_ref() {
                        Some(ir) => dialogue
                            .acknowledge_screen_fade_with_authoritative_world_runtime(
                                &interaction_id,
                                &fade_id,
                                player,
                                task_objectives,
                                items,
                                crafting,
                                skills,
                                ir,
                                &online_players,
                                maps,
                                source_portals,
                                passability,
                                source_drops,
                                source_flowers,
                                source_death_scripts,
                            ),
                        None => Err(anyhow::anyhow!("task IR catalogue is unavailable")),
                    }
                })
            })
            .await;
            match response {
                Ok(
                    crate::task_ir::ScreenFadeCompletion::Waiting
                    | crate::task_ir::ScreenFadeCompletion::Duplicate,
                ) => {
                    task_dialogue_publications.push(TaskDialoguePublication {
                        player_name: player.name.clone(),
                        before: Some(dialogue_before),
                        client_variables: dialogue.connection_client_variables().clone(),
                        screen_fade: dialogue.connection_screen_fade().clone(),
                        compact_selection: dialogue.connection_compact_selection(),
                        after: Some(dialogue),
                    });
                }
                Ok(crate::task_ir::ScreenFadeCompletion::Advanced(advance)) => {
                    let complete = advance.complete;
                    let travel_changed = advance.effects.travel_changed;
                    task_dialogue_publications.push(TaskDialoguePublication {
                        player_name: player.name.clone(),
                        before: Some(dialogue_before),
                        client_variables: dialogue.connection_client_variables().clone(),
                        screen_fade: dialogue.connection_screen_fade().clone(),
                        compact_selection: dialogue.connection_compact_selection(),
                        after: (!complete).then_some(dialogue),
                    });
                    for message in task_presentation_messages(&advance.effects) {
                        send!(writer, message);
                    }
                    for message in advance.presentation_messages.iter().cloned() {
                        send!(writer, message);
                    }
                    if travel_changed {
                        prepare_source_task_teleport(
                            &player_before_fade,
                            player,
                            &interaction_id,
                            world,
                            writer,
                            teleport_publications,
                            session_teleport_publications,
                        )
                        .await?;
                    }
                    let task_messages =
                        task_mutation_messages(player, world, &advance.effects).await;
                    if advance.mutated && !travel_changed {
                        player_state_publications.push(PlayerStatePublication {
                            player: player.clone(),
                        });
                    }
                    if let Some(message) = advance.message {
                        send!(writer, message);
                    }
                    for message in task_messages {
                        send!(writer, message);
                    }
                    if advance.mutated {
                        send!(writer, task_snapshot(player, world).await);
                    }
                    if !advance.world_actions.is_empty() {
                        task_world_publications.push(TaskWorldPublication {
                            actions: advance.world_actions,
                        });
                    }
                    task_database_actions.extend(advance.database_actions);
                }
                Err(error) => {
                    tracing::debug!(
                        player = %player.name,
                        %error,
                        "rejected source screen-fade completion"
                    );
                    let retry = dialogue.pending_screen_fade_message();
                    world
                        .lock()
                        .await
                        .task_dialogues
                        .insert(player.name.clone(), dialogue);
                    send!(
                        writer,
                        S2cMsg::Chat {
                            channel: xlqy3_shared::chat_channel::SYSTEM,
                            from: String::new(),
                            to: String::new(),
                            text: xlqy3_shared::tr!("画面渐变响应无效").into(),
                        }
                    );
                    if let Some(retry) = retry {
                        send!(writer, retry);
                    }
                }
            }
        }
        C2sMsg::DialogueResponse {
            interaction_id,
            node_id,
            kind,
            choice_id,
            input_value,
        } => {
            if crate::rewards::session::owns_interaction(player, world, &interaction_id).await {
                // Weekly 通天塔 rollover/settlement first, so the menu shows
                // this week's floor.
                let settled = instance::refresh_tower_progress(player, world).await?;
                write_s2c_messages(writer, &settled)?;
                let mut outcome =
                    crate::rewards::session::respond(player, world, &node_id, kind, &choice_id)
                        .await;
                let tower = outcome.tower.take();
                write_welfare_outcome(player, world, writer, outcome).await?;
                if let Some(action) = tower {
                    instance::ambassador_tower_action(player, world, writer, action).await?;
                }
                return Ok(());
            }
            let mut dialogue = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    world.task_dialogues.remove(&player.name)
                })
            })
            .await;
            let Some(mut dialogue) = dialogue.take() else {
                send!(
                    writer,
                    S2cMsg::Chat {
                        channel: xlqy3_shared::chat_channel::SYSTEM,
                        from: String::new(),
                        to: String::new(),
                        text: xlqy3_shared::tr!("当前没有可继续的对话").into(),
                    }
                );
                return Ok(());
            };
            dialogue.set_deleted_character_counts(deleted_character_counts.clone());
            dialogue.set_active_character_names(active_character_names.clone());
            let dialogue_before = dialogue.clone();
            let target_valid = match prevalidate_dialogue_response_target(
                player.dead,
                dialogue.requires_entity_target(),
            ) {
                Some(valid) => valid,
                None => {
                    let world = world.lock().await;
                    world
                        .validate_entity_target(
                            &player.map,
                            player.x,
                            player.y,
                            &dialogue.npc_id,
                            EntityIntent::Talk,
                        )
                        .is_ok()
                }
            };
            if !target_valid {
                let ended = dialogue.abort_for_authoritative_lifecycle();
                if let Ok(advance) = ended {
                    for message in advance.presentation_messages {
                        send!(writer, message);
                    }
                    if let Some(message) = advance.message {
                        send!(writer, message);
                    }
                }
                task_dialogue_publications.push(TaskDialoguePublication {
                    player_name: player.name.clone(),
                    before: Some(dialogue_before),
                    client_variables: dialogue.connection_client_variables().clone(),
                    screen_fade: dialogue.connection_screen_fade().clone(),
                    compact_selection: dialogue.connection_compact_selection(),
                    after: None,
                });
                return Ok(());
            }

            let player_before_response = player.clone();
            let response = world_job::run(world, player, |world, job_player| {
                world_job::with_player(world, job_player, |world, player| {
                    let mut online_players = world.source_connection_snapshot();
                    online_players.attach_client_visibility(visibility, player);
                    let crate::world::World {
                        data: game_data,
                        maps,
                        source_drops,
                        source_death_scripts,
                        ..
                    } = &mut *world;
                    let crate::world::GameData {
                        task_ir,
                        task_objectives,
                        items,
                        crafting,
                        skills,
                        source_portals,
                        passability,
                        source_flowers,
                        ..
                    } = &**game_data;
                    match task_ir.as_ref() {
                        Some(ir) => dialogue.respond_with_authoritative_world_runtime_input(
                            &interaction_id,
                            &node_id,
                            kind,
                            &choice_id,
                            &input_value,
                            player,
                            task_objectives,
                            items,
                            crafting,
                            skills,
                            ir,
                            &online_players,
                            maps,
                            source_portals,
                            passability,
                            source_drops,
                            source_flowers,
                            source_death_scripts,
                        ),
                        None => Err(anyhow::anyhow!("task IR catalogue is unavailable")),
                    }
                })
            })
            .await;
            match response {
                Ok(advance) => {
                    let mutated = advance.mutated;
                    let complete = advance.complete;
                    let travel_changed = advance.effects.travel_changed;
                    task_dialogue_publications.push(TaskDialoguePublication {
                        player_name: player.name.clone(),
                        before: Some(dialogue_before),
                        client_variables: dialogue.connection_client_variables().clone(),
                        screen_fade: dialogue.connection_screen_fade().clone(),
                        compact_selection: dialogue.connection_compact_selection(),
                        after: (!complete).then_some(dialogue),
                    });
                    for message in task_presentation_messages(&advance.effects) {
                        send!(writer, message);
                    }
                    for message in advance.presentation_messages.iter().cloned() {
                        send!(writer, message);
                    }
                    if travel_changed {
                        prepare_source_task_teleport(
                            &player_before_response,
                            player,
                            &interaction_id,
                            world,
                            writer,
                            teleport_publications,
                            session_teleport_publications,
                        )
                        .await?;
                    }
                    let task_messages =
                        task_mutation_messages(player, world, &advance.effects).await;
                    if mutated && !travel_changed {
                        player_state_publications.push(PlayerStatePublication {
                            player: player.clone(),
                        });
                    }
                    if let Some(message) = advance.message {
                        send!(writer, message);
                    }
                    for message in task_messages {
                        send!(writer, message);
                    }
                    if mutated {
                        send!(writer, task_snapshot(player, world).await);
                    }
                    if !advance.world_actions.is_empty() {
                        task_world_publications.push(TaskWorldPublication {
                            actions: advance.world_actions,
                        });
                    }
                    task_database_actions.extend(advance.database_actions);
                }
                Err(error) => {
                    tracing::debug!(
                        player = %player.name,
                        %error,
                        "rejected source dialogue response"
                    );
                    let retry_node = dialogue.pending_message();
                    world
                        .lock()
                        .await
                        .task_dialogues
                        .insert(player.name.clone(), dialogue);
                    send!(
                        writer,
                        S2cMsg::Chat {
                            channel: xlqy3_shared::chat_channel::SYSTEM,
                            from: String::new(),
                            to: String::new(),
                            text: if format!("{error:#}").contains("inventory-full") {
                                xlqy3_shared::tr!("背包已满，请整理背包后再来")
                            } else {
                                xlqy3_shared::tr!("对话响应无效，请使用当前显示的选项")
                            }
                            .into(),
                        }
                    );
                    if let Some(retry_node) = retry_node {
                        send!(writer, retry_node);
                    }
                }
            }
        }
        C2sMsg::TaskCommand {
            task_id,
            kind,
            expected_revision,
        } => {
            if crate::afk::activity::is_activity_id(&task_id) {
                // 活动任务: 放弃 (and the desktop 重置 button) abandons it.
                let abandon = matches!(
                    kind,
                    xlqy3_shared::models::TaskCommandKind::Abandon
                        | xlqy3_shared::models::TaskCommandKind::Reset
                );
                let abandon_data = std::sync::Arc::clone(&world.lock().await.data);
                let text = match abandon.then(|| {
                    crate::afk::activity::abandon(
                        player,
                        abandon_data.afk_display.as_deref(),
                        &task_id,
                        expected_revision,
                    )
                }) {
                    Some(Ok(title)) => {
                        player_state_publications.push(PlayerStatePublication {
                            player: player.clone(),
                        });
                        xlqy3_shared::tr!("已放弃活动任务「{}」，可以在活动大使处重新接取。", title)
                    }
                    _ => xlqy3_shared::tr!("任务状态已变化，请使用最新任务列表").to_owned(),
                };
                send!(
                    writer,
                    S2cMsg::Chat {
                        channel: xlqy3_shared::chat_channel::SYSTEM,
                        from: String::new(),
                        to: String::new(),
                        text,
                    }
                );
                send!(writer, task_snapshot(player, world).await);
                return Ok(());
            }
            if kind == xlqy3_shared::models::TaskCommandKind::Hint {
                if !task_id.is_empty() || expected_revision != 0 || player.dead {
                    tracing::debug!(
                        player = %player.name,
                        task = %task_id,
                        expected_revision,
                        dead = player.dead,
                        "rejected malformed source task Hint command"
                    );
                    send!(
                        writer,
                        S2cMsg::Chat {
                            channel: xlqy3_shared::chat_channel::SYSTEM,
                            from: String::new(),
                            to: String::new(),
                            text: xlqy3_shared::tr!("当前状态无法查看任务提示").into(),
                        }
                    );
                    return Ok(());
                }
                let active_node = world
                    .lock()
                    .await
                    .task_dialogues
                    .get(&player.name)
                    .and_then(crate::task_ir::TaskDialogueSession::pending_message);
                if let Some(active_node) = active_node {
                    send!(
                        writer,
                        S2cMsg::Chat {
                            channel: xlqy3_shared::chat_channel::SYSTEM,
                            from: String::new(),
                            to: String::new(),
                            text: xlqy3_shared::tr!("请先完成当前对话").into(),
                        }
                    );
                    send!(writer, active_node);
                    return Ok(());
                }
                execute_source_detached_client_script(
                    SOURCE_TASK_HINT_SCRIPT_ID,
                    "task-hint",
                    player,
                    world,
                    visibility,
                    writer,
                    teleport_publications,
                    session_teleport_publications,
                    player_state_publications,
                    task_dialogue_publications,
                    task_world_publications,
                    deleted_character_counts,
                    active_character_names,
                    task_database_actions,
                )
                .await?;
            } else if kind == xlqy3_shared::models::TaskCommandKind::Reset {
                match preflight_source_task_reset(player, world, &task_id, expected_revision).await
                {
                    Ok(script) => {
                        execute_source_task_reset(
                            player,
                            world,
                            visibility,
                            &task_id,
                            &script,
                            writer,
                            player_state_publications,
                            task_world_publications,
                            deleted_character_counts,
                            active_character_names,
                            task_database_actions,
                        )
                        .await?;
                    }
                    Err(error) => {
                        tracing::debug!(
                            player = %player.name,
                            task = %task_id,
                            %error,
                            "rejected source task reset"
                        );
                        send!(
                            writer,
                            S2cMsg::Chat {
                                channel: xlqy3_shared::chat_channel::SYSTEM,
                                from: String::new(),
                                to: String::new(),
                                text: xlqy3_shared::tr!("任务无法重置，请使用最新任务列表").into(),
                            }
                        );
                        send!(writer, task_snapshot(player, world).await);
                    }
                }
            } else {
                match crate::task_state::apply_command(player, &task_id, kind, expected_revision) {
                    Ok(()) => {
                        player_state_publications.push(PlayerStatePublication {
                            player: player.clone(),
                        });
                        send!(writer, task_snapshot(player, world).await);
                    }
                    Err(error) => {
                        tracing::debug!(player = %player.name, task = %task_id, %error, "rejected task lifecycle command");
                        send!(
                            writer,
                            S2cMsg::Chat {
                                channel: xlqy3_shared::chat_channel::SYSTEM,
                                from: String::new(),
                                to: String::new(),
                                text: xlqy3_shared::tr!("任务状态已变化，请使用最新任务列表").into(),
                            }
                        );
                        send!(writer, task_snapshot(player, world).await);
                    }
                }
            }
        }
        C2sMsg::QuestAction { .. } => {
            // Pre-TASK-003 clients carried unrevisioned free-form actions in a
            // JSON chat envelope. Keep decoding compatibility, but never let
            // that legacy path mutate durable task state.
            send!(
                writer,
                S2cMsg::Chat {
                    channel: xlqy3_shared::chat_channel::SYSTEM,
                    from: String::new(),
                    to: String::new(),
                    text: xlqy3_shared::tr!("旧版任务指令已停用，请刷新任务列表后重试").into(),
                }
            );
            send!(writer, task_snapshot(player, world).await);
        }
        C2sMsg::ResourceAction {
            npc_id,
            interaction,
        } => {
            if interaction == EntityInteraction::Item
                && treasure::try_begin(player, world, &npc_id, writer).await?
            {
                return Ok(());
            }
            let intent = match interaction {
                EntityInteraction::Item => Some(EntityIntent::Item),
                EntityInteraction::Dig => Some(EntityIntent::Dig),
                EntityInteraction::Gather => Some(EntityIntent::Gather),
                _ => None,
            };
            let expected_state = match interaction {
                EntityInteraction::Item => EntityState::Gather,
                EntityInteraction::Dig => EntityState::Dig,
                EntityInteraction::Gather => EntityState::Gather,
                _ => EntityState::Unspecified,
            };
            let idle = player.entity_state == EntityState::Stand
                && !player.move_running
                && player.pending_craft.is_none()
                && player.pending_item_use.is_none()
                && player.pending_resource_action.is_none()
                && player.pending_skill_cast.is_none()
                && player.basic_attack_phase == 0;
            let target = if intent.is_none() {
                Err("invalid-resource-interaction")
            } else if player.dead
                || player.is_mounted()
                || player.is_body_transformed()
                || player.on_sale
                || !idle
            {
                Err("invalid-state")
            } else {
                let w = world.lock().await;
                w.validate_entity_target(
                    &player.map,
                    player.x,
                    player.y,
                    &npc_id,
                    intent.expect("validated resource intent"),
                )
                .map_err(|_| "invalid-target-or-range")
                .and_then(|npc| {
                    if interaction == EntityInteraction::Item
                        && (npc.state != EntityState::Dead || npc.hp > 0)
                    {
                        return Err("peeling-target-not-dead");
                    }
                    if interaction != EntityInteraction::Item && npc.hp <= 0 {
                        return Err("resource-depleted");
                    }
                    if !crate::gathering::source_client_resource_in_range(
                        player.x, player.y, npc.x, npc.y,
                    ) {
                        return Err("resource-too-far");
                    }
                    let rule = w
                        .source_gathering
                        .rule(interaction, &npc.template.name)
                        .ok_or("unknown-resource-table")?;
                    Ok((rule, npc.template.name.clone(), npc.x, npc.y))
                })
            };
            let (rule, resource_name, target_x, target_y) = match target {
                Ok(target) => target,
                Err(reason) => {
                    send!(
                        writer,
                        rejected_player_action(player, ActionKind::Interact, &npc_id, "", reason,)
                    );
                    return Ok(());
                }
            };
            let learned = player
                .skills
                .iter()
                .find(|skill| skill.skill_id == rule.skill_id);
            let Some(learned) = learned else {
                send!(
                    writer,
                    correlate_skill_action(
                        rejected_player_action(
                            player,
                            ActionKind::Interact,
                            &npc_id,
                            &rule.skill_display_name,
                            "life-skill-not-learned",
                        ),
                        &rule.skill_id,
                        0,
                    )
                );
                return Ok(());
            };
            if interaction != EntityInteraction::Item
                && player.level < rule.required_level.saturating_mul(10)
            {
                send!(
                    writer,
                    correlate_skill_action(
                        rejected_player_action(
                            player,
                            ActionKind::Interact,
                            &npc_id,
                            &rule.skill_display_name,
                            // The original server names the required character
                            // level: "在这里采集挖矿需要角色达到%d级"
                            // (GameServer GameMain.cpp SendSpcExploreItem).
                            &format!(
                                "player-level-too-low:{}",
                                rule.required_level.saturating_mul(10)
                            ),
                        ),
                        &rule.skill_id,
                        0,
                    )
                );
                return Ok(());
            }
            if learned.level < rule.required_level {
                send!(
                    writer,
                    correlate_skill_action(
                        rejected_player_action(
                            player,
                            ActionKind::Interact,
                            &npc_id,
                            &rule.skill_display_name,
                            "life-skill-level-too-low",
                        ),
                        &rule.skill_id,
                        0,
                    )
                );
                return Ok(());
            }

            let direction = movement::source_direction_from_vector(
                i32::from(target_x) - i32::from(player.x),
                i32::from(target_y) - i32::from(player.y),
            );
            clear_basic_attack(player);
            cancel_pending_skill_cast(player);
            movement::stand(player, direction);
            player.entity_state = expected_state;
            player.pending_resource_action = Some(PendingResourceAction {
                treasure: false,
                interaction,
                npc_id: npc_id.clone(),
                map_id: player.map.clone(),
                resource_name,
                skill_id: rule.skill_id.clone(),
                target_x,
                target_y,
                ticks_remaining: rule.ready_seconds,
            });
            let action = correlate_skill_action(
                player_action_result(
                    player,
                    ActionKind::Interact,
                    ActionResultKind::Accepted,
                    &npc_id,
                    &rule.server_command,
                    target_x,
                    target_y,
                    "",
                    0,
                    &player.map,
                    "preparing",
                ),
                &rule.skill_id,
                0,
            );
            {
                let mut w = world.lock().await;
                if w.online.contains_key(&player.name) {
                    w.online.insert(player.name.clone(), player.clone());
                }
                let view = crate::world::player_view(player, &w.data);
                if let Some(map) = w.maps.get(&player.map) {
                    map.broadcast(S2cMsg::NpcChanged { npc: view });
                    map.broadcast(action.clone());
                }
            }
            send!(writer, action);
        }
        C2sMsg::TalkToNpc { npc_id } => {
            enter_current_stand_state(player, world).await;
            // Commands identify the runtime entity. Quest data may still use
            // legacy display names internally, so resolve that server-side.
            let target = if !player.dead {
                let w = world.lock().await;
                w.validate_entity_target(
                    &player.map,
                    player.x,
                    player.y,
                    &npc_id,
                    EntityIntent::Talk,
                )
                .map(|npc| (npc.template.name.clone(), npc.x, npc.y))
            } else {
                Err(crate::world::EntityTargetError::InvalidState)
            };
            let (npc_name, npc_x, npc_y) = match target {
                Ok(target) => target,
                Err(reason) => {
                    tracing::debug!(
                        player = %player.name,
                        map = %player.map,
                        target = %npc_id,
                        ?reason,
                        "rejected NPC interaction"
                    );
                    send!(
                        writer,
                        rejected_player_action(
                            player,
                            ActionKind::Interact,
                            &npc_id,
                            "",
                            "invalid-target-or-state",
                        )
                    );
                    writer.push(Outgoing::Message(S2cMsg::Chat {
                        channel: xlqy3_shared::chat_channel::SYSTEM,
                        from: String::new(),
                        to: String::new(),
                        text: xlqy3_shared::tr!("交互目标无效、距离过远或不在当前地图").into(),
                    }));
                    return Ok(());
                }
            };
            crate::task_objectives::advance(
                player,
                xlqy3_shared::models::TaskObjectiveKind::Talk,
                &npc_name,
                1,
            )?;

            let direction = movement::source_direction_from_vector(
                i32::from(npc_x) - i32::from(player.x),
                i32::from(npc_y) - i32::from(player.y),
            );
            enter_stand_state(player, world, direction).await;
            let action = player_action_result(
                player,
                ActionKind::Interact,
                ActionResultKind::Accepted,
                &npc_id,
                "",
                npc_x,
                npc_y,
                "",
                0,
                &player.map,
                "",
            );
            send!(writer, action.clone());
            world_job::run(world, player, |w, job_player| {
                world_job::with_player(w, job_player, |w, player| {
                    if let Some(map) = w.maps.get(&player.map) {
                        map.broadcast(action);
                    }
                })
            })
            .await;
            if instance::handle_tower_portal_talk(player, world, writer, &npc_id).await? {
                return Ok(());
            }

            // 活动大使 (formerly 游戏推广员): a server-generated menu replaces
            // every source option (design §6.1, decision 12).
            if crate::rewards::ambassador::is_ambassador(&player.map, &npc_name) {
                let settled = instance::refresh_tower_progress(player, world).await?;
                write_s2c_messages(writer, &settled)?;
                let outcome = crate::rewards::session::talk(player, world, &npc_id).await;
                return write_welfare_outcome(player, world, writer, outcome).await;
            }

            // Prefer the selected-client map/NPC talk script for every
            // authoritative source identity. The runtime entity supplies both
            // components, so the browser never selects a script path.
            let source_script = {
                let source_script_id = format!("talk/{}/{npc_name}.txt", player.map);
                let world = world.lock().await;
                world
                    .data
                    .task_ir
                    .as_ref()
                    .and_then(|catalogue| catalogue.script(&source_script_id))
                    .cloned()
            };
            if let Some(source_script) = source_script {
                return Box::pin(run_selected_source_script(
                    source_script,
                    npc_id.clone(),
                    &npc_name,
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
                .await;
            }

            // Source: an NPC with no talk script does nothing.
        }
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
                            )
                        );
                    } else {
                        replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Inspect,
                                false,
                                xlqy3_shared::tr!("找不到帮派"),
                                w.guild_revision(),
                            )
                        );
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
                    if let Some(reason) = guild_revision_error(expected_revision, current_revision) {
                        replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Create,
                                false,
                                reason,
                                current_revision,
                            )
                        );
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
                            let announcement = xlqy3_shared::tr!("恭喜帮派『{name}』成立了，帮主：{}", player.name);
                            for map in w.maps.values() {
                                map.broadcast(S2cMsg::Chat {
                                    channel: xlqy3_shared::chat_channel::SYSTEM,
                                    from: String::new(),
                                    to: String::new(),
                                    text: announcement.clone(),
                                });
                            }
                            replies.push(inventory_update(player));
                            replies.push(guild_command_result(
                                    client_request_id,
                                    xlqy3_shared::models::GuildOperation::Create,
                                    true,
                                    "",
                                    w.guild_revision(),
                                )
                            );
                            replies.push(message);
                        }
                        Err(reason) => {
                            replies.push(guild_command_result(
                                    client_request_id,
                                    xlqy3_shared::models::GuildOperation::Create,
                                    false,
                                    reason,
                                    w.guild_revision(),
                                )
                            );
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
                    if let Some(reason) = guild_revision_error(expected_revision, current_revision) {
                        replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::DecideInvitation,
                                false,
                                reason,
                                current_revision,
                            )
                        );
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
                            )
                        );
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
                            )
                        );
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
                                )
                            );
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
                                )
                            );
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
                    if let Some(reason) = guild_revision_error(expected_revision, current_revision) {
                        replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Leave,
                                false,
                                reason,
                                current_revision,
                            )
                        );
                        return Ok(());
                    }
                    let guild_name = player.guild_name.clone();
                    match w.guilds.leave(player, &reason) {
                        Ok(_) => {
                            // LeaveGroup (GameMain.cpp:9837): the remaining members.
                            social_notices::publish_guild_notice(
                                &w,
                                &guild_name,
                                xlqy3_shared::tr!("{}因为{}离开了『{}』", player.name, reason, guild_name),
                            );
                            w.snapshot_guilds_nonblocking();
                            w.publish_guild_info(&guild_name);
                            replies.push(empty_guild_info());
                            replies.push(S2cMsg::GoldUpdate {
                                    gold: player.gold,
                                    store_gold: player.store_gold
                                }
                            );
                            replies.push(guild_command_result(
                                    client_request_id,
                                    xlqy3_shared::models::GuildOperation::Leave,
                                    true,
                                    "",
                                    w.guild_revision(),
                                )
                            );
                        }
                        Err(reason) => {
                            replies.push(guild_command_result(
                                    client_request_id,
                                    xlqy3_shared::models::GuildOperation::Leave,
                                    false,
                                    reason,
                                    w.guild_revision(),
                                )
                            );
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
                    if let Some(reason) = guild_revision_error(expected_revision, current_revision) {
                        replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Kick,
                                false,
                                reason,
                                current_revision,
                            )
                        );
                        return Ok(());
                    }
                    let guild_name = player.guild_name.clone();
                    match w.guilds.kick(player, &target, &reason) {
                        Ok(_) => {
                            // KickMember (GameMain.cpp:9880): the remaining members.
                            social_notices::publish_guild_notice(
                                &w,
                                &guild_name,
                                xlqy3_shared::tr!("{}因为{}被『{}』开除了", target, reason, guild_name),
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
                                )
                            );
                        }
                        Err(reason) => {
                            replies.push(guild_command_result(
                                    client_request_id,
                                    xlqy3_shared::models::GuildOperation::Kick,
                                    false,
                                    reason,
                                    w.guild_revision(),
                                )
                            );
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
                    if let Some(reason) = guild_revision_error(expected_revision, current_revision) {
                        replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Donate,
                                false,
                                reason,
                                current_revision,
                            )
                        );
                        return Ok(());
                    }
                    match w.guilds.donate(player, gold) {
                        Ok(_) => {
                            let guild_name = player.guild_name.clone();
                            w.snapshot_guilds_nonblocking();
                            w.publish_guild_info_except(&guild_name, &player.name);
                            if let Some(message) = w.guild_info_message(&guild_name) {
                                replies.push(message);
                            }
                            replies.push(S2cMsg::GoldUpdate {
                                    gold: player.gold,
                                    store_gold: player.store_gold
                                }
                            );
                            replies.push(guild_command_result(
                                    client_request_id,
                                    xlqy3_shared::models::GuildOperation::Donate,
                                    true,
                                    "",
                                    w.guild_revision(),
                                )
                            );
                        }
                        Err(reason) => {
                            replies.push(guild_command_result(
                                    client_request_id,
                                    xlqy3_shared::models::GuildOperation::Donate,
                                    false,
                                    reason,
                                    w.guild_revision(),
                                )
                            );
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
                    if let Some(reason) = guild_revision_error(expected_revision, current_revision) {
                        replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Invite,
                                false,
                                reason,
                                current_revision,
                            )
                        );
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
                            )
                        );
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
                            )
                        );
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
                                )
                            );
                        }
                        Err(reason) => replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Invite,
                                false,
                                reason,
                                w.guild_revision(),
                            )
                        ),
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
                    let result =
                        if let Some(reason) = guild_revision_error(expected_revision, current_revision) {
                            Err(reason)
                        } else {
                            let target = w
                                .online
                                .get(&officer)
                                .cloned()
                                .ok_or_else(|| xlqy3_shared::tr!("找不到该角色").to_string());
                            match target {
                                Ok(target) if target.map != player.map => Err("对方不在当前地图".into()),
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
                                )
                            );
                        }
                        Err(reason) => replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Apply,
                                false,
                                reason,
                                w.guild_revision(),
                            )
                        ),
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
                    if let Some(reason) = guild_revision_error(expected_revision, current_revision) {
                        replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::DecideApplication,
                                false,
                                reason,
                                current_revision,
                            )
                        );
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
                            )
                        );
                        return Ok(());
                    }
                    let Some(mut applicant_state) = w.online.get(&applicant).cloned() else {
                        replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::DecideApplication,
                                false,
                                xlqy3_shared::tr!("申请人不在线"),
                                w.guild_revision(),
                            )
                        );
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
                                )
                            );
                        }
                        Err(reason) => replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::DecideApplication,
                                false,
                                reason,
                                w.guild_revision(),
                            )
                        ),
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
                                    w.guild_revision()
                                )
                            );
                        }
                        Err(reason) => replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::PublishNotice,
                                false,
                                reason,
                                w.guild_revision()
                            )
                        ),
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
                                    w.guild_revision()
                                )
                            );
                        }
                        Err(reason) => replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::DeleteNotice,
                                false,
                                reason,
                                w.guild_revision()
                            )
                        ),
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
                                    w.guild_revision()
                                )
                            );
                        }
                        Err(reason) => replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::AssignRank,
                                false,
                                reason,
                                w.guild_revision()
                            )
                        ),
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
                                    w.guild_revision()
                                )
                            );
                        }
                        Err(reason) => replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::AssignTitle,
                                false,
                                reason,
                                w.guild_revision()
                            )
                        ),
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
                    if let Some(reason) = guild_revision_error(expected_revision, current_revision) {
                        replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::TransferMaster,
                                false,
                                reason,
                                current_revision
                            )
                        );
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
                                current_revision
                            )
                        );
                        return Ok(());
                    }
                    let Some(mut target_state) = w.online.get(&target).cloned() else {
                        replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::TransferMaster,
                                false,
                                xlqy3_shared::tr!("你要传位的人不在身边"),
                                current_revision
                            )
                        );
                        return Ok(());
                    };
                    if target_state.map != player.map {
                        replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::TransferMaster,
                                false,
                                xlqy3_shared::tr!("你要传位的人不在身边"),
                                current_revision
                            )
                        );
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
                                    w.guild_revision()
                                )
                            );
                        }
                        Err(reason) => replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::TransferMaster,
                                false,
                                reason,
                                w.guild_revision()
                            )
                        ),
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
                    if let Some(reason) = guild_revision_error(expected_revision, current_revision) {
                        replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Dissolve,
                                false,
                                reason,
                                current_revision
                            )
                        );
                        return Ok(());
                    }
                    let dissolved_guild = player.guild_name.clone();
                    match w.guilds.dissolve(player, &reason) {
                        Ok(members) => {
                            // DismissGroup (GameMain.cpp:9951) SendMsgToWorld.
                            pvp::announce_to_world(
                                &mut *w,
                                xlqy3_shared::tr!("帮主{}因为{}把{}解散了", player.name, reason, dissolved_guild),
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
                                    w.guild_revision()
                                )
                            );
                        }
                        Err(reason) => replies.push(guild_command_result(
                                client_request_id,
                                xlqy3_shared::models::GuildOperation::Dissolve,
                                false,
                                reason,
                                w.guild_revision()
                            )
                        ),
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
            let mut outcome = crate::rewards::session::open_remote(player, world, &key).await;
            let tower = outcome.tower.take();
            write_welfare_outcome(player, world, writer, outcome).await?;
            if let Some(action) = tower {
                instance::ambassador_tower_action(player, world, writer, action).await?;
            }
        }
        C2sMsg::WelfareRequest { action, tier, key } => {
            let outcome =
                crate::rewards::session::welfare_request(player, world, action, tier, &key).await;
            write_welfare_outcome(player, world, writer, outcome).await?;
        }
        C2sMsg::AfkRequest { request } => {
            afk_requests::request(player, world, writer, request).await?;
        }
        C2sMsg::MailboxRequest { action, mail_id } => {
            let outcome = crate::mailbox::request(player, world, action, mail_id).await;
            write_welfare_outcome(player, world, writer, outcome).await?;
        }

        C2sMsg::Quit => return Err(engine_net::disconnect::ClientQuit.into()),
        _ => {}
    }
    Ok(())
}

/// Write a 福利 outcome; a granted claim also refreshes the bag, gold and
/// the 元神/元宝 state like every other reward path.
async fn write_welfare_outcome(
    player: &PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    outcome: crate::rewards::session::Outcome,
) -> Result<()> {
    write_welfare_outcome_in(player, &mut *world.lock().await, writer, outcome)
}

/// [`write_welfare_outcome`] on the world itself (inside a world job).
fn write_welfare_outcome_in(
    player: &PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
    outcome: crate::rewards::session::Outcome,
) -> Result<()> {
    for frame in outcome.frames {
        writer.push(Outgoing::Encoded(frame));
    }
    if outcome.granted {
        send!(writer, inventory_update(player));
        send!(
            writer,
            S2cMsg::GoldUpdate {
                gold: player.gold,
                store_gold: player.store_gold,
            }
        );
        send!(writer, state_update_with(player, &world.data));
    }
    Ok(())
}

#[cfg(test)]
async fn handle_msg(
    msg: xlqy3_shared::models::C2sMsg,
    player: &mut PlayerState,
    world: &SharedWorld,
    _storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    let before = player.clone();
    let mut publications = Vec::new();
    let mut teleport_publications = Vec::new();
    let mut session_teleport_publications = Vec::new();
    let mut floor_pickup_publications = Vec::new();
    let mut player_state_publications = Vec::new();
    let mut task_dialogue_publications = Vec::new();
    let mut task_world_publications = Vec::new();
    let deleted_character_counts = HashMap::new();
    let active_character_names = HashSet::new();
    let mut task_database_actions = Vec::new();
    let result = Box::pin(handle_msg_inner(
        msg,
        CommandOrigin::Client,
        player,
        world,
        writer,
        map_rx,
        visibility,
        &mut publications,
        &mut teleport_publications,
        &mut session_teleport_publications,
        &mut floor_pickup_publications,
        &mut player_state_publications,
        &mut task_dialogue_publications,
        &mut task_world_publications,
        &deleted_character_counts,
        &active_character_names,
        &mut task_database_actions,
    ))
    .await;
    if result.is_ok() {
        let pre_task_travel_publications =
            take_pre_task_travel_publications(&mut task_world_publications);
        for publication in session_teleport_publications {
            publication.publish(map_rx, visibility);
        }
        for publication in publications {
            publication.publish(world).await;
        }
        for publication in pre_task_travel_publications {
            publication.publish(world).await;
        }
        for publication in teleport_publications {
            publication.publish(world).await;
        }
        for publication in floor_pickup_publications {
            publication.publish(world).await;
        }
        for publication in player_state_publications {
            publication.publish(&before, world).await;
        }
        for publication in task_dialogue_publications {
            publication.publish(world).await;
        }
        for publication in task_world_publications {
            publication.publish(world).await;
        }
    } else {
        for publication in publications.iter().rev() {
            publication.rollback(world).await;
        }
        for publication in &floor_pickup_publications {
            publication.rollback(world).await;
        }
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
    }
    result
}

fn sync_party_online_projection(
    world: &mut crate::world::World,
    member_names: &[String],
    leader: &str,
) {
    for member_name in member_names {
        if let Some(member) = world.online.get_mut(member_name) {
            member.party_leader = if member_name == leader {
                String::new()
            } else {
                leader.to_string()
            };
        }
    }
}

/// A chat line that starts with `/` after the server commands have had
/// their turn (source `m_ChatBox.m_Text[0] == '/'`).
fn is_unknown_chat_command(text: &str) -> bool {
    text.starts_with('/')
}

/// Source `SendMsgToSpc` to a player found with `Map->m_SpcList.FindName`:
/// nothing is sent when the player is offline or on another map.
fn notify_same_map_player(world: &crate::world::World, name: &str, map: &str, text: &str) {
    if !world.online.get(name).is_some_and(|target| target.map == map) {
        return;
    }
    world
        .mailboxes
        .messages
        .post(name, xlqy3_shared::chat_channel::system_text(text));
}

/// Team.cpp's leader-only buttons: a member who is not the leader reads
/// 你不是队长; a player without a team gets nothing.
fn non_leader_team_member(world: &crate::world::World, name: &str) -> bool {
    world
        .parties
        .find_by_member(name)
        .is_some_and(|party| party.leader != name)
}

fn publish_private_team_update(
    world: &crate::world::World,
    members: &[String],
    exclude: &str,
    message: &S2cMsg,
) {
    for member in members {
        if member == exclude {
            continue;
        }
        world.mailboxes.messages.post(member, message.clone());
    }
}

pub(crate) fn publish_private_team_message(
    world: &crate::world::World,
    exclude: &str,
    message: &S2cMsg,
) -> bool {
    let S2cMsg::TeamUpdate { members, .. } = message else {
        return false;
    };
    let recipients = members
        .iter()
        .map(|member| member.name.clone())
        .collect::<Vec<_>>();
    publish_private_team_update(world, &recipients, exclude, message);
    true
}

async fn execute_source_item_use(
    intent: crate::inventory::ItemScriptUse,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    visibility: &SessionVisibility,
    teleport_publications: &mut Vec<TeleportPublication>,
    session_teleport_publications: &mut Vec<SessionTeleportPublication>,
    player_state_publications: &mut Vec<PlayerStatePublication>,
    task_dialogue_publications: &mut Vec<TaskDialoguePublication>,
    task_world_publications: &mut Vec<TaskWorldPublication>,
    deleted_character_counts: &HashMap<String, u32>,
    active_character_names: &HashSet<String>,
    task_database_actions: &mut Vec<crate::task_ir::TaskDatabaseAction>,
) -> Result<()> {
    if crate::starter_pack::opens(&intent) {
        return open_starter_pack(&intent, player, world, writer, player_state_publications).await;
    }
    if crate::task_ir::exp_pill::refused_at_cap(player, &intent) {
        send!(
            writer,
            player_action_result(
                player,
                ActionKind::ItemUse,
                ActionResultKind::Rejected,
                "",
                "",
                0,
                0,
                &intent.selected_item.name,
                0,
                &player.map,
                crate::task_ir::exp_pill::AT_CAP_REASON,
            )
        );
        send!(
            writer,
            S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text: crate::task_ir::exp_pill::AT_CAP_MESSAGE.into(),
            }
        );
        return Ok(());
    }
    let script = {
        let world = world.lock().await;
        let ir = world
            .data
            .task_ir
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?;
        ir.script(&intent.script_file).cloned()
    };

    let Some(script) = script else {
        // `KsScript::Load` leaves `m_UseItem` intact when the file cannot be
        // opened, so SpcUseItem still consumes the selected item.
        let consumed = crate::inventory::consume_script_item(player, &intent)
            .map_err(|error| anyhow::anyhow!(error.0))?;
        send!(
            writer,
            player_action_result(
                player,
                ActionKind::ItemUse,
                ActionResultKind::Accepted,
                "",
                "",
                0,
                0,
                &consumed.name,
                u32::from(consumed.quantity),
                &player.map,
                "",
            )
        );
        send!(writer, inventory_update(player));
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
        return Ok(());
    };

    let player_before_source = player.clone();
    let mut dialogue =
        crate::task_ir::TaskDialogueSession::new_item_script(&script, player, &intent)?;
    dialogue.set_deleted_character_counts(deleted_character_counts.clone());
    dialogue.set_active_character_names(active_character_names.clone());
    let advance = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| -> anyhow::Result<_> {
            Ok({
                dialogue.apply_always_open_time_window_scripts(world.always_open_entry_scripts());
                let mut online_players = world.source_connection_snapshot();
                online_players.attach_client_visibility(visibility, player);
                if let Some(client_variables) =
                    world.client_script_variables.get(&player.name).cloned()
                {
                    dialogue.apply_connection_client_variables(&client_variables);
                }
                if let Some(screen_fade) = world
                    .character_sessions
                    .get(&player.name)
                    .map(|active| active.screen_fade.clone())
                {
                    dialogue.apply_connection_screen_fade(&screen_fade);
                }
                if let Some(selection) = world
                    .character_sessions
                    .get(&player.name)
                    .map(|active| active.dialogue_selection)
                {
                    dialogue.apply_connection_compact_selection(selection);
                }
                let crate::world::World {
                    data: game_data,
                    maps,
                    source_drops,
                    source_death_scripts,
                    ..
                } = &mut *world;
                let crate::world::GameData {
                    task_ir,
                    task_objectives,
                    items,
                    crafting,
                    skills,
                    source_portals,
                    passability,
                    source_flowers,
                    ..
                } = &**game_data;
                let ir = task_ir
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?;
                dialogue.start_with_authoritative_world_runtime(
                    player,
                    task_objectives,
                    items,
                    crafting,
                    skills,
                    ir,
                    &online_players,
                    maps,
                    source_portals,
                    passability,
                    source_drops,
                    source_flowers,
                    source_death_scripts,
                )
            })
        })
    })
    .await??;
    let consumed = dialogue.item_was_consumed().unwrap_or(false);
    send!(
        writer,
        player_action_result(
            player,
            ActionKind::ItemUse,
            ActionResultKind::Accepted,
            "",
            "",
            0,
            0,
            &intent.selected_item.name,
            u32::from(consumed),
            &player.map,
            if consumed { "" } else { "item-script-retained" },
        )
    );

    let travel_changed = advance.effects.travel_changed;
    for message in task_presentation_messages(&advance.effects) {
        send!(writer, message);
    }
    for message in advance.presentation_messages.iter().cloned() {
        send!(writer, message);
    }
    if travel_changed {
        prepare_source_task_teleport(
            &player_before_source,
            player,
            &script.virtual_path,
            world,
            writer,
            teleport_publications,
            session_teleport_publications,
        )
        .await?;
    }
    if !advance.complete {
        if let Some(message) = advance.message {
            send!(writer, message);
        }
    }
    task_dialogue_publications.push(TaskDialoguePublication {
        player_name: player.name.clone(),
        before: None,
        client_variables: dialogue.connection_client_variables().clone(),
        screen_fade: dialogue.connection_screen_fade().clone(),
        compact_selection: dialogue.connection_compact_selection(),
        after: (!advance.complete).then_some(dialogue),
    });
    for message in task_mutation_messages(player, world, &advance.effects).await {
        send!(writer, message);
    }
    if advance.mutated && !travel_changed {
        player_state_publications.push(PlayerStatePublication {
            player: player.clone(),
        });
    }
    if advance.mutated {
        send!(writer, task_snapshot(player, world).await);
    }
    if !advance.world_actions.is_empty() {
        task_world_publications.push(TaskWorldPublication {
            actions: advance.world_actions,
        });
    }
    task_database_actions.extend(advance.database_actions);
    Ok(())
}

/// User decision 2026-11-18: the 新手大礼包 grants the starter pack
/// (crate::starter_pack) instead of running its source script. All or
/// nothing: a bag without room keeps the pack.
async fn open_starter_pack(
    intent: &crate::inventory::ItemScriptUse,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    player_state_publications: &mut Vec<PlayerStatePublication>,
) -> Result<()> {
    let opened = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| -> anyhow::Result<_> {
            Ok({
                let rules = crate::starter_pack::mount::MountRules::from_world(&world)?;
                crate::starter_pack::open::open(player, &rules, intent, &mut rand::thread_rng())?
            })
        })
    })
    .await?;
    match opened {
        Ok(()) => {
            send!(
                writer,
                player_action_result(
                    player,
                    ActionKind::ItemUse,
                    ActionResultKind::Accepted,
                    "",
                    "",
                    0,
                    0,
                    &intent.selected_item.name,
                    1,
                    &player.map,
                    "",
                )
            );
            send!(writer, inventory_update(player));
            player_state_publications.push(PlayerStatePublication {
                player: player.clone(),
            });
        }
        Err(rejection) => {
            send!(
                writer,
                player_action_result(
                    player,
                    ActionKind::ItemUse,
                    ActionResultKind::Rejected,
                    "",
                    "",
                    0,
                    0,
                    &intent.selected_item.name,
                    0,
                    &player.map,
                    rejection.reason(),
                )
            );
            send!(
                writer,
                S2cMsg::Chat {
                    channel: xlqy3_shared::chat_channel::SYSTEM,
                    from: String::new(),
                    to: String::new(),
                    text: rejection.message().into(),
                }
            );
        }
    }
    Ok(())
}

async fn complete_pending_item_use(
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    let Some(pending) = player.pending_item_use.as_ref() else {
        return Ok(());
    };
    if pending.ticks_remaining != 0 {
        return Ok(());
    }

    let source_reward_guard = crate::script_gate::acquire(world, &player.name).await;
    let (source_script_before, source_drop_before) = {
        let world = world.lock().await;
        (
            world.source_death_scripts.snapshot_state(),
            world.source_drops.clone(),
        )
    };
    let before = player.clone();
    let before_durable = serde_json::to_vec(player)?;
    let task_transition_before = player.task_state.transition_seq;
    let pending = player
        .pending_item_use
        .take()
        .expect("checked pending item use");
    let intent = crate::inventory::ItemScriptUse {
        container: pending.container,
        slot: pending.slot,
        selected_item: pending.expected_item,
        script_file: pending.script_file,
        delay_ticks: 0,
    };
    let mut response = Out::new();
    let mut teleport_publications = Vec::new();
    let mut session_teleport_publications = Vec::new();
    let mut player_state_publications = Vec::new();
    let mut task_dialogue_publications = Vec::new();
    let mut task_world_publications = Vec::new();
    let mut task_database_actions = Vec::new();
    let (deleted_character_counts, active_character_names) = {
        (
            crate::runtime::storage_in_place(|| db::deleted_character_counts(storage_url))?,
            crate::runtime::storage_in_place(|| db::active_character_names(storage_url))?,
        )
    };

    if crate::source_flags::active(player, crate::source_flags::PUNISH) {
        send!(
            &mut response,
            rejected_player_action(player, ActionKind::ItemUse, "", "", "punished",)
        );
        send!(
            &mut response,
            S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text: xlqy3_shared::tr!("被流放过程中无法使用此物品").into(),
            }
        );
    } else {
        let selected_valid = task_item_selection(player, &intent).is_some_and(|item| {
            !crate::inventory::is_expired(item, crate::inventory::source_local_day())
        });
        if !selected_valid {
            send!(
                &mut response,
                rejected_player_action(
                    player,
                    ActionKind::ItemUse,
                    "",
                    "",
                    "item-use-selection-changed",
                )
            );
        } else if let Err(error) = execute_source_item_use(
            intent,
            player,
            world,
            &mut response,
            visibility,
            &mut teleport_publications,
            &mut session_teleport_publications,
            &mut player_state_publications,
            &mut task_dialogue_publications,
            &mut task_world_publications,
            &deleted_character_counts,
            &active_character_names,
            &mut task_database_actions,
        )
        .await
        {
            tracing::warn!(player = %player.name, %error, "delayed source item script rejected");
            rollback_source_script_state(
                world,
                Some(&source_script_before),
                Some(&source_drop_before),
            )
            .await;
            *player = before.clone();
            player.pending_item_use = None;
            response.clear();
            teleport_publications.clear();
            session_teleport_publications.clear();
            player_state_publications.clear();
            task_dialogue_publications.clear();
            task_world_publications.clear();
            task_database_actions.clear();
            send!(
                &mut response,
                rejected_player_action(player, ActionKind::ItemUse, "", "", "item-script-rejected",)
            );
        }
    }

    let (objective_result, party_members) = {
        let world = world.lock().await;
        let result = world
            .data
            .task_objectives
            .materialize_item_requirements(player, &world.data.items)
            .and_then(|_| {
                world
                    .data
                    .task_objectives
                    .materialize_timer_requirements(player)
            });
        let party_members = world
            .parties
            .find_by_member(&player.name)
            .map(|party| party.members.len())
            .unwrap_or(0);
        (result, party_members)
    };
    let objective_result = objective_result
        .and_then(|_| crate::task_objectives::reconcile_item_progress(player))
        .and_then(|_| crate::task_objectives::reconcile_source_kill_counters(player))
        .and_then(|_| crate::task_objectives::reconcile_party_progress(player, party_members));
    if let Err(error) = objective_result {
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            Some(&source_script_before),
            Some(&source_drop_before),
        )
        .await;
        restore_authenticated_player(player, &before, world).await;
        return Err(error);
    }
    let task_data = std::sync::Arc::clone(&world.lock().await.data);
    if let Err(error) = coalesce_buffered_task_snapshot(
        &mut response,
        player,
        &task_data,
        player.task_state.transition_seq != task_transition_before,
    ) {
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            Some(&source_script_before),
            Some(&source_drop_before),
        )
        .await;
        restore_authenticated_player(player, &before, world).await;
        return Err(error);
    }

    let after_durable = match serde_json::to_vec(player) {
        Ok(after) => after,
        Err(error) => {
            for publication in &task_dialogue_publications {
                publication.rollback(world).await;
            }
            rollback_source_script_state(
                world,
                Some(&source_script_before),
                Some(&source_drop_before),
            )
            .await;
            restore_authenticated_player(player, &before, world).await;
            return Err(error.into());
        }
    };
    let actor_changed = after_durable != before_durable;
    if task_database_actions.iter().any(|action| {
        matches!(
            action,
            crate::task_ir::TaskDatabaseAction::RenamePlayer { .. }
        )
    }) {
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            Some(&source_script_before),
            Some(&source_drop_before),
        )
        .await;
        restore_authenticated_player(player, &before, world).await;
        anyhow::bail!("player rename is not reachable from a delayed source item");
    }
    let restore_names: Vec<String> = task_database_actions
        .iter()
        .filter_map(|action| match action {
            crate::task_ir::TaskDatabaseAction::RestoreCharacter { name } => Some(name.clone()),
            crate::task_ir::TaskDatabaseAction::RenamePlayer { .. } => None,
        })
        .collect();
    let remote_recall_intents = take_remote_recall_intents(&mut task_world_publications);
    let remote_teammate_mutation_intents =
        take_remote_teammate_mutation_intents(&mut task_world_publications);
    let required_remote_teammate_targets =
        required_remote_teammate_mutation_targets(&remote_teammate_mutation_intents);
    let remote_client_team_variable_intents =
        take_remote_client_team_variable_intents(&mut task_world_publications);
    let global_item_intents = take_global_item_intents(&mut task_world_publications);
    let pre_task_travel_publications =
        take_pre_task_travel_publications(&mut task_world_publications);
    let remote_owner_family_count = usize::from(!remote_recall_intents.is_empty())
        + usize::from(!remote_teammate_mutation_intents.is_empty())
        + usize::from(!remote_client_team_variable_intents.is_empty())
        + usize::from(!global_item_intents.is_empty());
    if remote_owner_family_count > 1 {
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            Some(&source_script_before),
            Some(&source_drop_before),
        )
        .await;
        restore_authenticated_player(player, &before, world).await;
        anyhow::bail!("distinct remote-owner action families cannot share one command");
    }
    if remote_owner_family_count != 0 && !restore_names.is_empty() {
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            Some(&source_script_before),
            Some(&source_drop_before),
        )
        .await;
        restore_authenticated_player(player, &before, world).await;
        anyhow::bail!("remote owner mutation cannot share a command with character restoration");
    }
    let prepared_remote_recalls =
        match prepare_remote_recall_intents(player, world, &mut response, remote_recall_intents)
            .await
        {
            Ok(prepared) => prepared,
            Err(error) => {
                for publication in &task_dialogue_publications {
                    publication.rollback(world).await;
                }
                rollback_source_script_state(
                    world,
                    Some(&source_script_before),
                    Some(&source_drop_before),
                )
                .await;
                restore_authenticated_player(player, &before, world).await;
                return Err(error);
            }
        };
    let prepared_remote_teammate_mutations = match prepare_remote_teammate_mutation_intents(
        player,
        world,
        remote_teammate_mutation_intents,
    )
    .await
    {
        Ok(prepared) => prepared,
        Err(error) => {
            reject_remote_recall_proposals(prepared_remote_recalls);
            for publication in &task_dialogue_publications {
                publication.rollback(world).await;
            }
            rollback_source_script_state(
                world,
                Some(&source_script_before),
                Some(&source_drop_before),
            )
            .await;
            restore_authenticated_player(player, &before, world).await;
            return Err(error);
        }
    };
    if missing_required_remote_teammate_mutation_target(
        &required_remote_teammate_targets,
        &prepared_remote_teammate_mutations,
    ) {
        reject_remote_recall_proposals(prepared_remote_recalls);
        reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
        for publication in &task_dialogue_publications {
            publication.rollback(world).await;
        }
        rollback_source_script_state(
            world,
            Some(&source_script_before),
            Some(&source_drop_before),
        )
        .await;
        restore_authenticated_player(player, &before, world).await;
        return Ok(());
    }
    resolve_remote_teammate_audits(
        &mut task_world_publications,
        &prepared_remote_teammate_mutations,
    );
    let prepared_remote_client_team_variables = match prepare_remote_client_team_variable_intents(
        player,
        world,
        remote_client_team_variable_intents,
    )
    .await
    {
        Ok(prepared) => prepared,
        Err(error) => {
            reject_remote_recall_proposals(prepared_remote_recalls);
            reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
            for publication in &task_dialogue_publications {
                publication.rollback(world).await;
            }
            rollback_source_script_state(
                world,
                Some(&source_script_before),
                Some(&source_drop_before),
            )
            .await;
            restore_authenticated_player(player, &before, world).await;
            return Err(error);
        }
    };
    let prepared_global_items =
        match prepare_global_item_intents(player, world, &global_item_intents).await {
            Ok(prepared) => prepared,
            Err(error) => {
                reject_remote_recall_proposals(prepared_remote_recalls);
                reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
                reject_remote_client_team_variable_proposals(prepared_remote_client_team_variables);
                for publication in &task_dialogue_publications {
                    publication.rollback(world).await;
                }
                rollback_source_script_state(
                    world,
                    Some(&source_script_before),
                    Some(&source_drop_before),
                )
                .await;
                restore_authenticated_player(player, &before, world).await;
                return Err(error);
            }
        };
    let global_item_audits =
        match global_item_audit_actions(&global_item_intents, &prepared_global_items) {
            Ok(actions) => actions,
            Err(error) => {
                reject_remote_recall_proposals(prepared_remote_recalls);
                reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
                reject_remote_client_team_variable_proposals(prepared_remote_client_team_variables);
                reject_global_item_proposals(prepared_global_items);
                for publication in &task_dialogue_publications {
                    publication.rollback(world).await;
                }
                rollback_source_script_state(
                    world,
                    Some(&source_script_before),
                    Some(&source_drop_before),
                )
                .await;
                restore_authenticated_player(player, &before, world).await;
                return Err(error);
            }
        };
    if !global_item_audits.is_empty() {
        task_world_publications.push(TaskWorldPublication {
            actions: global_item_audits,
        });
    }
    let mut remote_teammate_player_publications = Vec::new();
    if !prepared_global_items.is_empty() {
        reject_remote_recall_proposals(prepared_remote_recalls);
        reject_remote_teammate_mutation_proposals(prepared_remote_teammate_mutations);
        reject_remote_client_team_variable_proposals(prepared_remote_client_team_variables);
        if let Err(error) = commit_global_item_proposals(
            account,
            revision,
            player,
            actor_changed,
            storage_url,
            prepared_global_items,
        ) {
            for publication in &task_dialogue_publications {
                publication.rollback(world).await;
            }
            rollback_source_script_state(
                world,
                Some(&source_script_before),
                Some(&source_drop_before),
            )
            .await;
            restore_authenticated_player(player, &before, world).await;
            return Err(error);
        }
    } else if !prepared_remote_recalls.is_empty() {
        reject_remote_client_team_variable_proposals(prepared_remote_client_team_variables);
        if let Err(error) = commit_remote_recall_proposals(
            account,
            revision,
            player,
            actor_changed,
            storage_url,
            prepared_remote_recalls,
        ) {
            for publication in &task_dialogue_publications {
                publication.rollback(world).await;
            }
            rollback_source_script_state(
                world,
                Some(&source_script_before),
                Some(&source_drop_before),
            )
            .await;
            restore_authenticated_player(player, &before, world).await;
            return Err(error);
        }
    } else if !prepared_remote_teammate_mutations.is_empty() {
        reject_remote_client_team_variable_proposals(prepared_remote_client_team_variables);
        match commit_remote_teammate_mutation_proposals(
            account,
            revision,
            player,
            actor_changed,
            storage_url,
            prepared_remote_teammate_mutations,
        ) {
            Ok(publications) => remote_teammate_player_publications = publications,
            Err(error) => {
                for publication in &task_dialogue_publications {
                    publication.rollback(world).await;
                }
                rollback_source_script_state(
                    world,
                    Some(&source_script_before),
                    Some(&source_drop_before),
                )
                .await;
                restore_authenticated_player(player, &before, world).await;
                return Err(error);
            }
        }
    } else if !prepared_remote_client_team_variables.is_empty() {
        if let Err(error) = commit_remote_client_team_variable_proposals(
            account,
            revision,
            player,
            actor_changed,
            storage_url,
            prepared_remote_client_team_variables,
        ) {
            for publication in &task_dialogue_publications {
                publication.rollback(world).await;
            }
            rollback_source_script_state(
                world,
                Some(&source_script_before),
                Some(&source_drop_before),
            )
            .await;
            restore_authenticated_player(player, &before, world).await;
            return Err(error);
        }
    } else if actor_changed || !restore_names.is_empty() {
        if actor_changed && restore_names.is_empty() {
            world
                .lock()
                .await
                .snapshot_player_nonblocking(account, revision, player);
        } else {
            let save_result = crate::runtime::storage_in_place(|| -> Result<()> {
                if actor_changed {
                    *revision = db::save_player_and_enqueue_restores_if_revision(
                        storage_url,
                        account,
                        *revision,
                        player,
                        &restore_names,
                    )?;
                } else {
                    db::enqueue_restores(storage_url, &restore_names)?;
                }
                match db::drain_character_commands(storage_url) {
                    Ok(report) if report.ambiguous > 0 => tracing::warn!(
                        ambiguous = report.ambiguous,
                        "delayed character restoration command is pending because its name is ambiguous"
                    ),
                    Ok(_) => {}
                    Err(error) => tracing::warn!(
                        %error,
                        "delayed character restoration command remains pending for retry"
                    ),
                }
                Ok(())
            });
            if let Err(error) = save_result {
                for publication in &task_dialogue_publications {
                    publication.rollback(world).await;
                }
                rollback_source_script_state(
                    world,
                    Some(&source_script_before),
                    Some(&source_drop_before),
                )
                .await;
                restore_authenticated_player(player, &before, world).await;
                return Err(error);
            }
        }
    }

    // The server-owned state is committed and its storage snapshot is queued at
    // this point. Publish world and interpreter state even if the connection
    // disappears while releasing the buffered response.
    crate::session::outgoing::push_batch(writer, &mut response);
    for publication in session_teleport_publications {
        publication.publish(map_rx, visibility);
    }
    for publication in pre_task_travel_publications {
        publication.publish(world).await;
    }
    for publication in teleport_publications {
        publication.publish(world).await;
    }
    for publication in player_state_publications {
        publication.publish(&before, world).await;
    }
    for publication in remote_teammate_player_publications {
        publication.publish(world).await;
    }
    for publication in task_dialogue_publications {
        publication.publish(world).await;
    }
    for publication in task_world_publications {
        publication.publish(world).await;
    }
    drop(source_reward_guard);
    Ok(())
}

fn task_item_selection<'a>(
    player: &'a PlayerState,
    intent: &crate::inventory::ItemScriptUse,
) -> Option<&'a xlqy3_shared::models::ItemSlot> {
    let slots = match intent.container {
        ItemContainer::Bag => &player.inventory.bag,
        ItemContainer::Quick => &player.inventory.quick,
        _ => return None,
    };
    slots
        .get(usize::from(intent.slot))?
        .as_ref()
        .filter(|item| *item == &intent.selected_item)
}

async fn prepare_source_task_teleport(
    before: &PlayerState,
    player: &mut PlayerState,
    interaction_id: &str,
    world: &SharedWorld,
    writer: &mut Out,
    teleport_publications: &mut Vec<TeleportPublication>,
    session_teleport_publications: &mut Vec<SessionTeleportPublication>,
) -> Result<()> {
    if before.map != player.map {
        cancel_pending_skill_cast(player);
    }
    // EnterMap below makes the source client DoStand, even within one map.
    stand_after_enter_map(player);
    // A task teleport (even within one map) relocates the 聚气 actor.
    player.pending_item_use = None;
    let destination_map = player.map.clone();
    if before.map != destination_map {
        crate::task_objectives::advance(
            player,
            xlqy3_shared::models::TaskObjectiveKind::Travel,
            &destination_map,
            1,
        )?;
    }

    let (view, npcs, items, pk_mode, map_rx) = {
        let world = world.lock().await;
        let map = world
            .maps
            .get(&player.map)
            .ok_or_else(|| anyhow::anyhow!("source task destination map is not loaded"))?;
        (
            world.client_view(&player.map, player.x, player.y),
            world.visible_entities_at(&player.map, player.x, player.y, &player.name),
            world.visible_floor_items_at(&player.map, player.x, player.y),
            map.pk_mode,
            Some(map.subscribe()),
        )
    };
    let action = player_action_result(
        player,
        ActionKind::Teleport,
        ActionResultKind::Accepted,
        &format!("task-teleport/{interaction_id}"),
        "",
        player.x,
        player.y,
        "",
        0,
        &player.map,
        "",
    );
    send!(writer, action.clone());
    // Owned before the statement: a guard temporary would live through it.
    let portals = world
        .lock()
        .await
        .data
        .source_portals
        .portal_markers(&player.map);
    npc_motion::write_projection(
        world,
        &player.map,
        writer,
        S2cMsg::EnterMap {
            map_id: player.map.clone(),
            x: player.x,
            y: player.y,
            direction: Some(player.move_direction),
            npcs: npcs.clone(),
            items: items.clone(),
            pk_mode,
            portals,
        },
    )
    .await?;
    session_teleport_publications.push(SessionTeleportPublication {
        map_rx,
        visibility: SessionVisibility::new_with_items(
            &player.name,
            &player.map,
            view,
            &npcs,
            &items,
        ),
    });
    teleport_publications.push(TeleportPublication {
        old_map: before.map.clone(),
        old_player: before.clone(),
        player: player.clone(),
        action,
    });
    Ok(())
}

fn task_presentation_messages(effects: &crate::task_ir::TaskMutationEffects) -> Vec<S2cMsg> {
    effects
        .presentations
        .iter()
        .map(|presentation| match presentation {
            crate::task_ir::TaskPresentationEvent::SystemMessage(text) => S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text: text.clone(),
            },
            crate::task_ir::TaskPresentationEvent::ActorEffect(effect) => effect.message(),
            crate::task_ir::TaskPresentationEvent::VisibleTaskLogDeletion(deletion) => {
                deletion.message()
            }
            crate::task_ir::TaskPresentationEvent::Panel {
                kind,
                value,
                npc_id,
            } => S2cMsg::TaskPanel {
                kind: *kind,
                value: value.clone(),
                npc_id: npc_id.clone(),
            },
        })
        .collect()
}

async fn task_mutation_messages(
    player: &mut PlayerState,
    world: &SharedWorld,
    effects: &crate::task_ir::TaskMutationEffects,
) -> Vec<S2cMsg> {
    task_mutation_messages_in(player, &mut *world.lock().await, effects)
}

/// [`task_mutation_messages`] on the world itself (inside a world job).
fn task_mutation_messages_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    effects: &crate::task_ir::TaskMutationEffects,
) -> Vec<S2cMsg> {
    if effects.inventory_changed
        || effects.attributes_changed
        || effects.skills_changed
        || effects.leveled_up
    {
        crate::equipment::recalculate_player(
            player,
            &world.data.items,
            crate::inventory::source_local_day(),
        );
        crate::effects::clamp_player_resources(player, &world.data.skills);
        world.data.mounts.synchronize_player(player);
        if effects.leveled_up {
            crate::effects::refill_player_resources_to_effective_max(player, &world.data.skills);
        }
    }

    let mut messages = Vec::new();
    messages.extend(
        effects
            .system_messages
            .iter()
            .cloned()
            .map(|text| S2cMsg::Chat {
                channel: xlqy3_shared::chat_channel::SYSTEM,
                from: String::new(),
                to: String::new(),
                text,
            }),
    );
    if effects.inventory_changed {
        messages.push(inventory_update(player));
    } else if effects.gold_changed {
        messages.push(S2cMsg::GoldUpdate {
            gold: player.gold,
            store_gold: player.store_gold,
        });
    }
    messages.extend(
        effects
            .craft_results
            .iter()
            .map(|result| S2cMsg::CraftResult {
                phase: xlqy3_shared::models::CraftPhase::Completed,
                ok: result.ok,
                action: u8::MAX,
                operation: result.operation.clone(),
                recipe: String::new(),
                output: result.output.clone(),
                quantity: 1,
                consumed: result.consumed.clone(),
                reason: result.reason.clone(),
                delay_seconds: 0,
                gold: result.gold,
                numen: result.numen,
                skill_name: String::new(),
                skill_level: 0,
                skill_exp: 0,
                remaining: 0,
            }),
    );
    if effects.equipment_upgrade_opened {
        messages.push(equipment_upgrade::opened_in(player, world));
    }
    if let Some(prompt) = effects.enhance_prompt.as_ref() {
        messages.push(equipment_enhance::confirm_prompt(player, prompt.clone()));
    }
    if effects.fame_changed || effects.honor_changed {
        messages.push(S2cMsg::PkUpdate {
            pk: player.pk,
            honor: player.honor,
            fame: player.fame,
        });
    }
    if effects.leveled_up {
        messages.push(S2cMsg::LevelUp {
            level: player.level,
            base_pts: player.base_pts,
        });
        messages.push(crate::session::level_effect::publish_player_level_effect_in(player, world));
    }
    if effects.attributes_changed {
        messages.push(attr_update_with(player, &world.data));
    }
    if effects.skills_changed {
        messages.push(S2cMsg::SkillList {
            skills: player.skills.clone(),
            quick_skill_ids: player.quick_skill_ids.to_vec(),
        });
    }
    if effects.state_changed || effects.attributes_changed || effects.skills_changed {
        messages.push(state_update_with(player, &world.data));
    }
    messages
}

async fn run_source_revival_pill_script(
    player: &mut PlayerState,
    world: &SharedWorld,
    visibility: &SessionVisibility,
) -> Result<crate::task_ir::DialogueAdvance> {
    const SCRIPT_ID: &str = "task/特殊道具/还魂丹.txt";

    let mut world = world.lock().await;
    let script = world
        .data
        .task_ir
        .as_ref()
        .and_then(|catalogue| catalogue.script(SCRIPT_ID))
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("source revival pill script is unavailable"))?;
    let mut dialogue =
        crate::task_ir::TaskDialogueSession::new(&script, xlqy3_shared::tr!("revive/还魂丹").into(), player)?;
    let mut online_players = world.source_connection_snapshot();
    online_players.attach_client_visibility(visibility, player);
    if let Some(client_variables) = world.client_script_variables.get(&player.name).cloned() {
        dialogue.apply_connection_client_variables(&client_variables);
    }
    if let Some(screen_fade) = world
        .character_sessions
        .get(&player.name)
        .map(|active| active.screen_fade.clone())
    {
        dialogue.apply_connection_screen_fade(&screen_fade);
    }
    if let Some(selection) = world
        .character_sessions
        .get(&player.name)
        .map(|active| active.dialogue_selection)
    {
        dialogue.apply_connection_compact_selection(selection);
    }
    let crate::world::World {
        data: game_data,
        maps,
        source_drops,
        source_death_scripts,
        ..
    } = &mut *world;
    let crate::world::GameData {
        task_ir,
        task_objectives,
        items,
        crafting,
        skills,
        source_portals,
        passability,
        source_flowers,
        ..
    } = &**game_data;
    let advance = dialogue.start_with_authoritative_world_runtime(
        player,
        task_objectives,
        items,
        crafting,
        skills,
        task_ir
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?,
        &online_players,
        maps,
        source_portals,
        passability,
        source_drops,
        source_flowers,
        source_death_scripts,
    )?;
    anyhow::ensure!(
        advance.complete,
        "source revival pill yielded an unexpected dialogue node"
    );
    anyhow::ensure!(
        !advance.effects.travel_changed,
        "source revival pill attempted to travel"
    );
    Ok(advance)
}

/// UserData 关系 (GameClient UserDataLog.cpp:181-194): the partner shows
/// 配偶/情侣; every other friend reads `关系` with default "无", a key the
/// source never writes.
fn friend_profile_relation(player: &PlayerState, name: &str) -> String {
    if player.partner == name {
        if player.married {
            xlqy3_shared::tr!("配偶")
        } else {
            xlqy3_shared::tr!("情侣")
        }
    } else {
        xlqy3_shared::tr!("无")
    }
    .to_string()
}
