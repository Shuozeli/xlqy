//! session.rs — per-player async task: login → char-select → game loop.
//!
//! Uses FlatBuffers wire framing (C2sWrapper/S2cWrapper unions) via
//! xlqy3_shared::codec + encode. No xlqy2 code.

macro_rules! send {
    ($writer:expr, $msg:expr) => {{
        $writer.push(Outgoing::Message($msg));
    }};
}

pub(crate) mod afk_requests;
mod assistant_auto_open;
mod assistant_cast;
mod assistant_companions;
mod assistant_control;
mod assistant_default_attack;
mod assistant_efficiency;
pub(crate) mod assistant_exchange;
mod assistant_maintenance;
mod assistant_medicine;
mod assistant_meditation;
mod assistant_motion;
mod assistant_pickup;
mod assistant_protection;
pub(crate) mod assistant_statistics;
mod assistant_team;
mod assistant_told;
mod bag_handlers;
pub(crate) mod checkpoint;
mod companion_control;
pub(crate) mod control_timers;
mod craft_handlers;
mod dialogue_handlers;
mod equip_handlers;
mod equipment_enhance;
mod equipment_inlay;
mod equipment_recycle;
mod equipment_refine;
mod equipment_upgrade;
/// Private dungeon instances and 通天塔 (`enter_tower`, `leave_tower`,
/// `refresh_tower_progress`, `tower_ranking_in`) for NPC dialogue hosts.
pub(crate) mod instance;
mod jump;
mod revival_pill;
mod shown_item;
use revival_pill::{friend_profile_relation, run_source_revival_pill_script_in};
pub(crate) mod loop_hooks;
pub(crate) mod operations;
pub(crate) mod outgoing;
pub(crate) mod pk_guards;
mod pickup_stat_handlers;
mod portal_handlers;
pub(crate) mod pvp;
#[cfg(test)]
mod skill_burst_tests;
mod skill_impacts;
mod skill_release;
use skill_impacts::{apply_source_skill_impacts, queue_source_skill_impacts, PreparedSkillImpact};
#[allow(unused_imports)]
pub(crate) use crate::player_targets::clear_basic_attack;
use crate::player_targets::BASIC_ATTACK_IDLE;
use crate::item_ledger::causes;
use crate::player_targets::{cancel_pending_skill_cast, clear_npc_target_references};
use crate::world::open_requests::RequestKind;
use crate::world::social_notices;
#[allow(unused_imports)]
pub(crate) use crate::world::team_projection::publish_private_team_message;
use crate::world::team_projection::{publish_private_team_update, sync_party_online_projection};
#[cfg(test)]
mod guild_session_projection_tests;
pub(crate) mod source_receipt_context;
pub(crate) mod speed_announcement;
pub(crate) mod takeover;
mod team_handlers;
mod team_request;
pub(crate) mod trials;
mod v3;
pub(crate) mod v3_state;
pub(crate) mod saves_gate;
#[cfg(test)]
mod saves_gate_tests;
#[cfg(test)]
mod answer_after_save_tests;
#[allow(unused_imports)]
pub(crate) use saves_gate::handle_authenticated_lobby;
mod vending_purchase;
#[allow(unused_imports)]
pub(crate) use assistant_cast::is_ready as assistant_cast_is_ready;
#[cfg(test)]
mod ambassador_remote_tests;
#[cfg(test)]
mod assistant_pickup_tests;
#[cfg(test)]
mod assistant_resource_tests;
#[cfg(test)]
mod assistant_scenarios;
#[cfg(test)]
mod play_sim;
#[cfg(test)]
mod assistant_tick_tests;
#[cfg(test)]
mod cash_shop_item_gold_tests;
#[cfg(test)]
mod catch_tests;
#[cfg(test)]
mod channel_order_tests;
#[cfg(test)]
mod character_delete_tests;
#[cfg(test)]
mod character_name_tests;
#[cfg(test)]
mod chat_command_tests;
#[cfg(test)]
mod checkpoint_tests;
#[cfg(test)]
mod combat_rule_tests;
#[cfg(test)]
mod death_dialogue_tests;
mod debug_fixture;
#[cfg(test)]
mod disconnect_release_tests;
#[cfg(test)]
mod forced_attack_tests;
#[cfg(test)]
mod friend_favor_tests;
#[cfg(test)]
mod friend_owner_tests;
#[cfg(test)]
mod gathering_drop_spread_tests;
#[cfg(test)]
mod gift_box_tests;
#[cfg(test)]
mod global_experience_owner_tests;
#[cfg(test)]
mod global_item_owner_tests;
#[cfg(test)]
mod harmless_skill_target_tests;
mod item_batch;
#[cfg(test)]
mod item_binding_tests;
mod item_preparation;
mod later_step;
mod level_effect;
pub(crate) mod lifecycle;
#[cfg(test)]
mod main_story_driver_tests;
#[cfg(test)]
mod multi_wave_projectile_tests;
#[cfg(test)]
mod spell_rotation_tests;
pub(crate) mod new_character;
pub(crate) mod npc_motion;
mod left_alone;
mod offline_edits;
pub(crate) mod outside_change;
#[cfg(test)]
mod parity_fix_tests;
mod pet_splash;
#[cfg(test)]
mod player_log_death_tests;
#[cfg(test)]
mod player_log_tests;
#[cfg(test)]
mod point_blank_skill_tests;
mod projection;
mod repeat_swing;
use repeat_swing::SwingFrom;
#[cfg(test)]
mod pvp_duel_vendetta_tests;
#[cfg(test)]
mod remote_recall_owner_tests;
#[cfg(test)]
mod rename_owner_tests;
#[cfg(test)]
mod repeat_attack_tests;
#[cfg(test)]
mod run_speed_tests;
#[cfg(test)]
mod social_notice_tests;
#[cfg(test)]
mod social_parity_tests;
#[cfg(test)]
mod open_requests_tests;
pub(crate) mod spawn_effect;
mod status_strip;
#[cfg(test)]
mod storage_request_tests;
#[cfg(test)]
mod takeover_rebind_tests;
#[cfg(test)]
mod team_invite_tests;
#[cfg(test)]
mod team_variable_owner_tests;
#[cfg(test)]
mod teammate_owner_tests;
#[cfg(test)]
mod tower_e2e_tests;
mod treasure;
#[cfg(test)]
mod trials_e2e_tests;
#[cfg(test)]
mod v3_items_tests;
#[cfg(test)]
mod v3_lost_update_tests;
#[cfg(test)]
mod v3_record_tests;
#[cfg(test)]
mod trade_lock_tests;
mod vending_handlers;
#[cfg(test)]
mod vending_words_tests;
#[cfg(test)]
mod welfare_tests;
pub(crate) mod world_job;

#[allow(unused_imports)]
pub(crate) use lifecycle::{
    player_for_disconnect_save, prepare_connected_disconnect_save, prepare_player_for_session,
};
use lifecycle::{relocate_blocked_player, source_return_destination};
#[allow(unused_imports)]
pub(crate) use projection::attr_update;
pub use projection::state_update;
use projection::{
    attr_update_with, friend_list_message, friend_relations_message, inventory_update,
    mount_appearance, source_team_inspection, state_update_with,
};


mod action_presentation;
mod assistant_tick;
mod attack_cycle;
mod authenticated_input;
mod channels;
mod combat_npc_hits;
mod combat_pvp_summon;
mod combat_rewards;
mod direct_trade;
mod effect_tick;
mod friend_commands;
#[cfg(test)]
mod inline_unit_tests;
mod item_use;
mod lobby_auth;
mod managed_lifecycle;
mod msg_combat_skill;
mod msg_debug;
mod msg_friend_handlers;
mod msg_guild_admin;
mod msg_guild_membership;
mod msg_item_bag;
mod msg_item_shop;
mod msg_movement;
mod msg_movement_state;
mod outgoing_coalesce;
mod publications;
mod remote_global_items;
mod remote_recall;
mod resource_gathering;
mod script_runner;
mod skill_catch_release;
mod skill_targeting;
mod sleep_fade;
mod task_teleport;
mod teammate_mutations;

#[allow(unused_imports)]
use action_presentation::*;
#[allow(unused_imports)]
pub(crate) use action_presentation::{
    knock_off_mount_after_hit_in, stand_after_enter_map, visible_appearance_poses,
};
#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use action_presentation::knock_off_mount_after_hit;

#[allow(unused_imports)]
use assistant_tick::*;
#[allow(unused_imports)]
pub(crate) use assistant_tick::handle_assistant_tick;

#[allow(unused_imports)]
use attack_cycle::*;
#[allow(unused_imports)]
pub(crate) use attack_cycle::{
    advance_basic_attack, next_basic_attack_deadline, next_skill_deadline,
    BASIC_ATTACK_ANIMATION, BASIC_ATTACK_RECOVERY, BASIC_ATTACK_WIND_UP,
};

#[allow(unused_imports)]
use authenticated_input::*;
pub use authenticated_input::handle_authenticated_msg;
#[allow(unused_imports)]
pub(crate) use authenticated_input::{handle_screen_fade_timer, handle_source_sleep_timer};

#[allow(unused_imports)]
use channels::*;
#[allow(unused_imports)]
pub(crate) use channels::{
    deliver_session_channel_event, register_online_player, register_online_player_in,
    take_combat_reward_receiver, take_combat_reward_receiver_in, take_friend_list_receiver,
    take_friend_list_receiver_in, take_gold_update_receiver, take_gold_update_receiver_in,
    take_later_receiver, take_later_receiver_in, take_npc_hit_receiver, take_npc_hit_receiver_in,
    take_remote_recall_receiver, take_remote_recall_receiver_in, take_session_message_receiver,
    take_session_message_receiver_in, ConnectedCharacterOwnership, SessionChannelEvent,
    SessionChannels, MAP_EVENT_BATCH,
};

#[allow(unused_imports)]
use combat_npc_hits::*;
#[allow(unused_imports)]
pub(crate) use combat_npc_hits::{advance_npc_hit, SOURCE_PLAYER_DEATH_SCRIPT_ID};

#[allow(unused_imports)]
use combat_pvp_summon::*;
#[allow(unused_imports)]
pub(crate) use combat_pvp_summon::{advance_combat_event, advance_pvp_hit_in};
#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use combat_pvp_summon::advance_pvp_hit;

#[allow(unused_imports)]
use combat_rewards::*;
#[allow(unused_imports)]
pub(crate) use combat_rewards::advance_combat_reward_in;
#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use combat_rewards::advance_combat_reward;

#[allow(unused_imports)]
use direct_trade::*;

#[allow(unused_imports)]
use effect_tick::*;
#[allow(unused_imports)]
pub(crate) use effect_tick::{
    advance_effect_tick, next_effect_tick_deadline, next_effect_tick_deadline_in,
    wait_for_effect_tick,
};

#[allow(unused_imports)]
use friend_commands::*;
#[allow(unused_imports)]
pub(crate) use friend_commands::{
    friend_list_snapshot, friend_list_snapshot_in, friend_relations_snapshot,
};

#[allow(unused_imports)]
use item_use::*;

#[allow(unused_imports)]
use lobby_auth::*;
#[allow(unused_imports)]
pub(crate) use lobby_auth::{
    create_authenticated_character, delete_authenticated_character, login_step,
    AuthenticatedLobbyResult, LoginStep, RESUME_EXPIRED,
};

#[allow(unused_imports)]
use managed_lifecycle::*;
#[allow(unused_imports)]
pub(crate) use managed_lifecycle::{
    admit_character_session, managed_character_selection_preview,
    managed_character_selection_preview_in, release_detached_characters, release_parked,
    save_and_unregister_online_player, transition_connected_to_managed, unregister_online_player,
    unregister_online_player_in, TAKEOVER_DETACH_GRACE,
};

#[allow(unused_imports)]
use outgoing_coalesce::*;
#[allow(unused_imports)]
pub(crate) use outgoing_coalesce::{
    apply_authoritative_event_to_player_with_stats, apply_private_session_message_to_player,
    authoritative_event_concerns_player, prepare_private_session_messages_in,
    prepare_private_session_messages_with_visibility_in,
    reconcile_private_session_messages_with_visibility_in, write_s2c_messages,
};
#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use outgoing_coalesce::{
    prepare_private_session_messages, prepare_private_session_messages_with_visibility,
};

#[allow(unused_imports)]
use publications::*;

#[allow(unused_imports)]
use remote_global_items::*;

#[allow(unused_imports)]
use remote_recall::*;
#[allow(unused_imports)]
pub(crate) use remote_recall::deliver_remote_recall_event;

#[allow(unused_imports)]
use resource_gathering::*;

#[allow(unused_imports)]
use script_runner::*;

#[allow(unused_imports)]
use skill_catch_release::*;

#[allow(unused_imports)]
use skill_targeting::*;
#[allow(unused_imports)]
pub(crate) use skill_targeting::{
    advance_skill_deadline, charge_source_magic_hit_pool, reserve_source_skill_hit,
    source_magic_report, SourceMagicReport, SOURCE_MAGIC_WINDOW_SECS,
};

#[allow(unused_imports)]
use sleep_fade::*;
#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use sleep_fade::{
    next_screen_fade_deadline, next_screen_fade_deadline_in, next_source_sleep_deadline,
    next_source_sleep_deadline_in,
};

#[allow(unused_imports)]
use task_teleport::*;

#[allow(unused_imports)]
use teammate_mutations::*;
#[allow(unused_imports)]
pub(crate) use teammate_mutations::{
    advance_gold_update_event_in, commit_global_experience_to_all, tick_hooks,
};

use crate::{
    combat::{
        process_attack, process_pvp_basic_attack_in, process_summon_target_attack_in,
        resolve_npc_player_hit,
    },
    db, movement,
    party::{PartyExpMode, PartyItemMode},
    passability,
    world::{EntityIntent, EntityTargetError, NpcAttackKind, SessionVisibility, SharedWorld},
};
use anyhow::{Context, Result};
use engine_clock::SimulationClock;
#[allow(unused_imports)]
pub(crate) use outgoing::{Out, Outgoing};
use rand::{Rng, SeedableRng};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use xlqy3_shared::item_ledger::{self, Cause, Kind};
use xlqy3_shared::{
    encode::{decode_s2c, is_world_snapshot_frame},
    models::{
        ActionKind, ActionResultKind, C2sMsg, CraftOperation, CraftPhase, EntityInteraction,
        EntityKind, EntityState, ItemCommand, ItemContainer, ItemService, NpcTargetKind,
        PendingCraft, PendingResourceAction, PendingSkillCast, PendingSkillImpact,
        PendingSkillImpactBudget, PlayerState, Profession, S2cMsg, ShopCurrency, ShopKind,
        SkillEntry, SkillPresentationKind, TeamControlKind, TeamInspectionKind, VendingCommand,
    },
};


/// How long a purchase waits for the seller's owner to finish a handler
/// (the old proposal round trip's limit).
use self::vending_purchase::handle_vending_purchase;


struct MsgCtx<'a> {
    origin: CommandOrigin,
    now_ms: u64,
    simulation_clock: engine_clock::SharedSimulationClock,
    player: &'a mut PlayerState,
    world: &'a SharedWorld,
    writer: &'a mut Out,
    map_rx: &'a mut Option<crate::world::MapSubscription>,
    visibility: &'a mut SessionVisibility,
    publications: &'a mut Vec<WorldMutationPublication>,
    teleport_publications: &'a mut Vec<TeleportPublication>,
    session_teleport_publications: &'a mut Vec<SessionTeleportPublication>,
    floor_pickup_publications: &'a mut Vec<FloorPickupPublication>,
    player_state_publications: &'a mut Vec<PlayerStatePublication>,
    task_dialogue_publications: &'a mut Vec<TaskDialoguePublication>,
    task_world_publications: &'a mut Vec<TaskWorldPublication>,
    deleted_character_counts: &'a HashMap<String, u32>,
    active_character_names: &'a HashSet<String>,
    task_database_actions: &'a mut Vec<crate::task_ir::TaskDatabaseAction>,
}

async fn handle_msg_inner(
    mut msg: xlqy3_shared::models::C2sMsg,
    origin: CommandOrigin,
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    map_rx: &mut Option<crate::world::MapSubscription>,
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
    let simulation_clock =
        world_job::on_world(world, |job_world| job_world.simulation_clock.clone()).await;

    // A trade that ended any way other than completion (cancel, decline,
    // partner disconnect, failed commit) leaves staged offers in m_TradeItem:
    // return them to the bag on the owner's next action (source
    // RecvTradeCancel, GameMain.cpp:4214-4231, keeps them in the list for the
    // player to drag back). Items that do not fit stay retrievable there.
    if origin == CommandOrigin::Client {
        {
            let mut job_out = Out::new();
            let result = world_job::run(world, player, |job_world, job_player| {
                world_job::with_player(job_world, job_player, |job_world, player| {
                    let writer = &mut job_out;
                    restore_idle_staged_trade_offers_in(player, job_world, writer)
                })
            })
            .await;
            writer.append(&mut job_out);
            result
        }?;
        // 自动回收: equipment received since the last action is decomposed
        // before this one runs, so the bag the command sees is settled.
        for message in world_job::run(world, player, |job_world, job_player| {
            world_job::with_player(job_world, job_player, |job_world, player| {
                equipment_recycle::auto_recycle_in(player, job_world)
            })
        })
        .await
        {
            send!(writer, message);
        }
    }

    let now_ms = simulation_clock.unix_time_ms();

    if msg_movement_state::handle_client_assistant_preamble(
        &mut msg,
        origin,
        now_ms,
        player,
        world,
        writer,
    )
    .await?
    {
        return Ok(());
    }

    let mut ctx = MsgCtx {
        origin,
        now_ms,
        simulation_clock,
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
    };

    match msg {
        C2sMsg::Run { .. }
        | C2sMsg::Stand { .. }
        | C2sMsg::Jump { .. }
        | C2sMsg::Move { .. } => msg_movement::handle(msg, &mut ctx).await?,

        C2sMsg::AssistantExchange { .. }
        | C2sMsg::Sit
        | C2sMsg::Revive { .. }
        | C2sMsg::SetMount { .. }
        | C2sMsg::SetPkMode { .. } => msg_movement_state::handle(msg, &mut ctx).await?,

        C2sMsg::DebugActorBars { .. } | C2sMsg::DebugSkillFixture { .. } => {
            msg_debug::handle(msg, &mut ctx).await?
        }

        C2sMsg::CompanionAttack { .. }
        | C2sMsg::CombatObject { .. }
        | C2sMsg::CompanionMove { .. }
        | C2sMsg::Attack { .. }
        | C2sMsg::ForcedAttack { .. }
        | C2sMsg::UseSkill { .. }
        | C2sMsg::SkillCommand { .. }
        | C2sMsg::Chat { .. } => msg_combat_skill::handle(msg, &mut ctx).await?,

        C2sMsg::UseItem { .. }
        | C2sMsg::UseItemMany { .. }
        | C2sMsg::EquipmentUpgrade { .. }
        | C2sMsg::EquipmentRefine { .. }
        | C2sMsg::EquipmentInlay { .. }
        | C2sMsg::EquipmentRecycle { .. }
        | C2sMsg::StoreBatch { .. }
        | C2sMsg::SortBag
        | C2sMsg::MoveItem { .. }
        | C2sMsg::Equip { .. }
        | C2sMsg::Unequip { .. }
        | C2sMsg::SplitItem { .. }
        | C2sMsg::DropItem { .. }
        | C2sMsg::Pickup { .. }
        | C2sMsg::AllocStat { .. }
        | C2sMsg::UsePortal { .. }
        | C2sMsg::SetPortrait { .. } => msg_item_bag::handle(msg, &mut ctx).await?,

        C2sMsg::OpenShop { .. }
        | C2sMsg::BuyItem { .. }
        | C2sMsg::SellItem { .. }
        | C2sMsg::TransferStoreGold { .. }
        | C2sMsg::DiscardGold { .. }
        | C2sMsg::ItemService { .. }
        | C2sMsg::ItemCommand { .. }
        | C2sMsg::VendingCommand { .. }
        | C2sMsg::CraftPrompt { .. }
        | C2sMsg::Craft { .. } => msg_item_shop::handle(msg, &mut ctx).await?,

        C2sMsg::TeamInvite { .. }
        | C2sMsg::TeamAccept { .. }
        | C2sMsg::TeamLeave
        | C2sMsg::TeamKick { .. }
        | C2sMsg::TeamControl { .. }
        | C2sMsg::FriendAdd { .. }
        | C2sMsg::FriendDecision { .. }
        | C2sMsg::FriendRemove { .. }
        | C2sMsg::FriendRelationSet { .. }
        | C2sMsg::FriendInspect { .. }
        | C2sMsg::QuestionCommand { .. }
        | C2sMsg::ScreenFadeComplete { .. }
        | C2sMsg::DialogueResponse { .. }
        | C2sMsg::TaskCommand { .. }
        | C2sMsg::QuestAction { .. }
        | C2sMsg::ResourceAction { .. }
        | C2sMsg::TalkToNpc { .. }
        | C2sMsg::Marry { .. }
        | C2sMsg::MarryAccept { .. }
        | C2sMsg::Divorce
        | C2sMsg::Ascend { .. }
        | C2sMsg::WelfareRequest { .. }
        | C2sMsg::AfkRequest { .. }
        | C2sMsg::MailboxRequest { .. }
        | C2sMsg::V3Action { .. }
        | C2sMsg::Quit => msg_friend_handlers::handle(msg, &mut ctx).await?,

        C2sMsg::GuildInspect { .. }
        | C2sMsg::GuildCreate { .. }
        | C2sMsg::GuildInvitationDecision { .. }
        | C2sMsg::GuildLeave { .. }
        | C2sMsg::GuildKick { .. }
        | C2sMsg::GuildDonate { .. }
        | C2sMsg::GuildInvite { .. }
        | C2sMsg::GuildApply { .. }
        | C2sMsg::GuildApplicationDecision { .. } => {
            msg_guild_membership::handle(msg, &mut ctx).await?
        }

        C2sMsg::GuildPublishNotice { .. }
        | C2sMsg::GuildDeleteNotice { .. }
        | C2sMsg::GuildAssignRank { .. }
        | C2sMsg::GuildAssignTitle { .. }
        | C2sMsg::GuildTransferMaster { .. }
        | C2sMsg::GuildDissolve { .. } => msg_guild_admin::handle(msg, &mut ctx).await?,

        _ => {}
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
    map_rx: &mut Option<crate::world::MapSubscription>,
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
        for mut publication in player_state_publications {
            publication.adopt_committed(player);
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

