//! Mobile UI command dispatcher.
//!
//! Translates touch intents queued from `window.__xlqyMobile.act(verb, arg, a, b)`
//! into typed `SessionEvent`, `UiEvent`, `Actions`, and `Walker` operations.

use std::sync::atomic::{AtomicU64, Ordering};

use bevy::prelude::Vec2;
use xlqy_movement::{
    auto_target,
    stick::{should_reaim, stick_destination, StickAim, STICK_DEADZONE},
};

use crate::{ui, Actions, MapGrid, Walker};

static NEXT_GUILD_REQ_ID: AtomicU64 = AtomicU64::new(1_000);

fn next_guild_req_id() -> u64 {
    NEXT_GUILD_REQ_ID.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Debug)]
pub struct MobileCmd {
    pub verb: String,
    pub arg: String,
    pub a: i32,
    pub b: i32,
}

#[derive(Default)]
pub struct MobileRuntimeState {
    pub stick_aim: Option<StickAim>,
    pub stick_was_active: bool,
    pub queued_quick_skill: Option<u32>,
    pub pending_autoplay_after_save: bool,
    pub pending_run_after_save: Option<bool>,
    pub pending_stats_action: Option<xlqy_core::assistant::statistics::Action>,
    pub pending_stats_unsent: bool,
    pub pending_stats_retries: u8,
    pub pending_stats_base_seq: u64,
    pub last_auto_stats_refresh_ms: u64,
    pub last_cursor_stash_rev: u64,
    pub last_cursor_stash_ms: u64,
}

fn archetype_from_key(key: &str) -> Option<xlqy_app::SourceArchetype> {
    xlqy_app::SourceArchetype::ALL
        .into_iter()
        .find(|arch| arch.asset_key() == key)
}

fn first_free_bag_slot(world: &ui::WorldSnapshot) -> Option<u32> {
    let used: std::collections::HashSet<i64> = world
        .bag
        .iter()
        .filter(|it| !it.name.is_empty() && it.qty > 0)
        .map(|it| it.i)
        .collect();
    (0..ui::BAG_SLOT_COUNT).find(|idx| !used.contains(&i64::from(*idx)))
}

fn first_free_craft_slot(world: &ui::WorldSnapshot) -> Option<u32> {
    let used: std::collections::HashSet<i64> = world
        .craft
        .iter()
        .filter(|it| !it.name.is_empty() && it.qty > 0)
        .map(|it| it.i)
        .collect();
    (0..32u32).find(|idx| !used.contains(&i64::from(*idx)))
}

fn first_free_storage_slot(world: &ui::WorldSnapshot) -> Option<u32> {
    let used: std::collections::HashSet<i64> = world
        .store
        .iter()
        .filter(|it| !it.name.is_empty() && it.qty > 0)
        .map(|it| it.i)
        .collect();
    (0..64u32).find(|idx| !used.contains(&i64::from(*idx)))
}

fn first_free_sale_slot(world: &ui::WorldSnapshot) -> Option<u32> {
    let used: std::collections::HashSet<i64> = world
        .sale
        .iter()
        .filter(|it| !it.name.is_empty() && it.qty > 0)
        .map(|it| it.i)
        .collect();
    (0..64u32).find(|idx| !used.contains(&i64::from(*idx)))
}

fn first_free_trade_slot(world: &ui::WorldSnapshot) -> Option<u8> {
    let used: std::collections::HashSet<i64> = world
        .trade
        .mine
        .items
        .iter()
        .filter(|it| !it.name.is_empty() && it.qty > 0)
        .map(|it| it.i)
        .collect();
    (0..24u8).find(|idx| !used.contains(&i64::from(*idx)))
}

fn push_move_item(actions: &mut Actions, from: ui::SlotRef, to: ui::SlotRef) {
    if let Ok(cmd) = xlqy_app::ClientCommand::try_from(ui::ServerAction::MoveItem { from, to }) {
        actions.push_typed(cmd);
    }
}

fn snap_eight_way_direction(raw: Vec2) -> Vec2 {
    // Map thumb angle onto the 8 classic XLQY isometric movement directions:
    // E(1,0), SE(2,1), S(0,1), SW(-2,1), W(-1,0), NW(-2,-1), N(0,-1), NE(2,-1).
    // Using exact 2:1 diagonal slope matches `advance_source_ticks(speed*2, speed)`
    // so diagonal movement glides straight with zero zig-zag!
    let sector = (raw.y.atan2(raw.x) / std::f32::consts::FRAC_PI_4).round() as i32;
    match sector.rem_euclid(8) {
        0 => Vec2::new(1.0, 0.0),
        1 => Vec2::new(2.0, 1.0).normalize(),
        2 => Vec2::new(0.0, 1.0),
        3 => Vec2::new(-2.0, 1.0).normalize(),
        4 => Vec2::new(-1.0, 0.0),
        5 => Vec2::new(-2.0, -1.0).normalize(),
        6 => Vec2::new(0.0, -1.0),
        _ => Vec2::new(2.0, -1.0).normalize(),
    }
}

fn resolve_mobile_attack_target<'a>(
    world: &'a ui::WorldSnapshot,
    locked: Option<&str>,
    hero_pos: Vec2,
) -> Option<&'a ui::Entity> {
    if let Some(target) = auto_target(world, locked, hero_pos)
        .entity()
        .filter(|e| crate::world_entity_interaction(world, e) == Some("attack"))
    {
        return Some(target);
    }
    world
        .entities
        .iter()
        .filter(|e| {
            e.state != 8
                && !crate::corpse_peeling::is_dead_enemy(e)
                && xlqy_movement::in_magic_window(e, hero_pos)
                && crate::world_entity_interaction(world, e) == Some("attack")
        })
        .min_by(|a, b| {
            let da = Vec2::new(a.x as f32, a.y as f32).distance(hero_pos);
            let db = Vec2::new(b.x as f32, b.y as f32).distance(hero_pos);
            da.total_cmp(&db)
        })
}

#[allow(clippy::too_many_arguments)]
pub fn execute_commands(
    cmds: Vec<MobileCmd>,
    state: &mut MobileRuntimeState,
    in_game: bool,
    now_seconds: f64,
    session_events: &mut Vec<xlqy_app::SessionEvent>,
    world: &ui::WorldSnapshot,
    model: &mut ui::UiModel,
    walker: &mut Walker,
    grid: &MapGrid,
    actions: &mut Actions,
    ui_events: &mut Vec<ui::UiEvent>,
    dialogue_state: &mut crate::screen_ui::dialogue::DialogueState,
) {
    // Flush a quick-skill queued while running once movement stops.
    if in_game {
        if let Some(queued_slot) = state.queued_quick_skill {
            if !walker.moving && !walker.run_active && walker.jump.is_none() {
                state.queued_quick_skill = None;
                ui_events.push(ui::UiEvent::QuickSkill(queued_slot));
            }
        }
        if state.pending_autoplay_after_save || state.pending_run_after_save.is_some() {
            let (saving, conflict) = {
                let v = crate::runtime::inbox::ASSISTANT_SERVER_VIEW.lock().unwrap();
                (v.config_editor.saving, v.config_editor.conflict)
            };
            if !saving {
                if state.pending_autoplay_after_save {
                    state.pending_autoplay_after_save = false;
                    if !conflict {
                        ui_events.push(ui::UiEvent::Autoplay);
                    }
                }
                if let Some(run) = state.pending_run_after_save.take() {
                    if !conflict {
                        ui_events.push(ui::UiEvent::OpenWindow(ui::WindowId::Assistant));
                        ui_events.push(ui::UiEvent::AssistantWindow(
                            xlqy_core::assistant::window::WindowEvent::Command(
                                xlqy_core::assistant::window::WindowCommand::Run(run),
                            ),
                        ));
                    }
                }
            }
        }
        if let Some(stats_act) = state.pending_stats_action {
            let (ready, pending, cur_seq, stale_err) = {
                let av = crate::runtime::inbox::ASSISTANT_SERVER_VIEW.lock().unwrap();
                let stale_err = !av.statistics_feedback.is_empty()
                    || (av.last_control_kind != 0 && av.last_control_reason.starts_with("stale-"));
                (
                    av.synchronized && av.statistics_ready,
                    av.statistics_pending.is_some(),
                    av.statistics.sequence,
                    stale_err,
                )
            };
            if !pending && ready {
                if state.pending_stats_unsent {
                    state.pending_stats_unsent = false;
                    state.pending_stats_base_seq = cur_seq;
                    ui_events.push(ui::UiEvent::AssistantStatistics(stats_act));
                } else if cur_seq > state.pending_stats_base_seq {
                    state.pending_stats_action = None;
                    state.pending_stats_retries = 0;
                } else if stale_err && state.pending_stats_retries > 0 {
                    state.pending_stats_retries -= 1;
                    state.pending_stats_base_seq = cur_seq;
                    ui_events.push(ui::UiEvent::AssistantStatistics(stats_act));
                } else {
                    state.pending_stats_action = None;
                    state.pending_stats_retries = 0;
                }
            }
        } else {
            let now_ms = (now_seconds * 1_000.0).max(0.0) as u64;
            if now_ms.saturating_sub(state.last_auto_stats_refresh_ms) >= 500 {
                let sheet_is_asst = super::ACTIVE_SHEET
                    .lock()
                    .ok()
                    .is_some_and(|s| s.as_str() == "assistant");
                if sheet_is_asst {
                    let can_poll = {
                        let av = crate::runtime::inbox::ASSISTANT_SERVER_VIEW.lock().unwrap();
                        av.synchronized
                            && av.statistics_ready
                            && av.statistics_pending.is_none()
                    };
                    if can_poll {
                        state.last_auto_stats_refresh_ms = now_ms;
                        ui_events.push(ui::UiEvent::AssistantStatistics(
                            xlqy_core::assistant::statistics::Action::Refresh,
                        ));
                    }
                }
            }
        }
        // Touch-first mobile HUD has no floating mouse cursor; automatically stash
        // server-placed cursor items (e.g. crafted medicine, overflow stacks) into Bag.
        if world
            .cursor
            .as_ref()
            .is_some_and(|it| !it.name.is_empty() && it.qty > 0)
        {
            let world_rev = crate::FBS_WORLD_REVISION.load(Ordering::Relaxed);
            let now_ms = (now_seconds * 1_000.0).max(0.0) as u64;
            if world_rev != state.last_cursor_stash_rev
                || now_ms.saturating_sub(state.last_cursor_stash_ms) >= 500
            {
                if let Some(bag_slot) = first_free_bag_slot(world) {
                    state.last_cursor_stash_rev = world_rev;
                    state.last_cursor_stash_ms = now_ms;
                    push_move_item(actions, ui::SlotRef::Cursor, ui::SlotRef::Bag(bag_slot));
                }
            }
        }
    }

    let mut apply_queued_in_batch = false;
    for cmd in cmds {
        match cmd.verb.as_str() {
            // ── Pre-game Session ──────────────────────────────────────────
            "session_account" => {
                session_events.push(xlqy_app::SessionEvent::EditAccount(cmd.arg));
            }
            "session_password" => {
                session_events.push(xlqy_app::SessionEvent::EditPassword(cmd.arg));
            }
            "session_toggle_remember" => {
                session_events.push(xlqy_app::SessionEvent::ToggleRemember);
            }
            "session_toggle_remember_login" => {
                session_events.push(xlqy_app::SessionEvent::ToggleRememberLogin);
            }
            "session_login" => {
                session_events.push(xlqy_app::SessionEvent::SubmitLogin);
            }
            "session_register" => {
                session_events.push(xlqy_app::SessionEvent::SubmitRegistration);
            }
            "session_clear" => {
                session_events.push(xlqy_app::SessionEvent::ClearCredentials);
            }
            "session_back_login" => {
                session_events.push(xlqy_app::SessionEvent::BackToLogin);
            }
            "session_recheck_version" => {
                super::version_gate::start_probe();
            }
            "session_switch_play_mode" => {
                session_events.push(xlqy_app::SessionEvent::SwitchPlayMode);
            }
            "session_offline_retry" => {
                super::offline::request_retry();
            }
            "session_select_char" => {
                if let Ok(idx) = usize::try_from(cmd.a) {
                    session_events.push(xlqy_app::SessionEvent::SelectCharacter(idx));
                }
            }
            "session_enter_char" => {
                session_events.push(xlqy_app::SessionEvent::SubmitSelectedCharacter);
            }
            "session_open_create" => {
                session_events.push(xlqy_app::SessionEvent::OpenCharacterCreate);
            }
            "session_back_select" => {
                session_events.push(xlqy_app::SessionEvent::BackToCharacterSelect);
            }
            "session_archetype" => {
                if let Some(arch) = archetype_from_key(&cmd.arg) {
                    crate::play_sound(&format!(
                        "assets/ui/character-creation/sound/voice-{:03}.wav",
                        xlqy_app::SourceArchetype::ALL
                            .iter()
                            .position(|a| *a == arch)
                            .unwrap_or(0)
                    ));
                    session_events.push(xlqy_app::SessionEvent::ChooseArchetype(arch));
                }
            }
            "session_hero_voice" => {
                if let Some(arch) = archetype_from_key(&cmd.arg) {
                    crate::play_sound(&format!(
                        "assets/ui/character-creation/sound/voice-{:03}.wav",
                        xlqy_app::SourceArchetype::ALL
                            .iter()
                            .position(|a| *a == arch)
                            .unwrap_or(0)
                    ));
                }
            }
            "session_char_name" => {
                session_events.push(xlqy_app::SessionEvent::EditCharacterName(cmd.arg));
            }
            "session_create_submit" => {
                session_events.push(xlqy_app::SessionEvent::SubmitCharacterCreate);
            }
            "session_open_delete" => {
                session_events.push(xlqy_app::SessionEvent::OpenCharacterDelete);
            }
            "session_delete_name" => {
                session_events.push(xlqy_app::SessionEvent::EditDeleteCharacterName(cmd.arg));
            }
            "session_delete_submit" => {
                session_events.push(xlqy_app::SessionEvent::SubmitCharacterDelete);
            }
            "session_delete_cancel" => {
                session_events.push(xlqy_app::SessionEvent::CancelCharacterDelete);
            }

            _ if !in_game => {}

            // ── Movement & World Interaction (8-Way Directional Pad) ─────
            "stick" => {
                let norm = Vec2::new(cmd.a as f32 / 1_000.0, cmd.b as f32 / 1_000.0);
                if !world.char.dead && norm.length() >= STICK_DEADZONE && walker.have_pos {
                    let dir = snap_eight_way_direction(norm);
                    let now_ms = (now_seconds * 1_000.0).max(0.0) as u64;
                    let turned = state
                        .stick_aim
                        .as_ref()
                        .is_some_and(|prev| prev.direction.dot(dir) < 0.98);
                    if turned || should_reaim(state.stick_aim.as_ref(), dir, walker.pos, now_ms) {
                        const EIGHT_WAY_REACH: f32 = 224.0;
                        let dest = if let Some(obstacles) = grid.obstacles.as_ref() {
                            stick_destination(
                                obstacles,
                                walker.pos,
                                dir,
                                EIGHT_WAY_REACH,
                                world.char.mount,
                            )
                        } else {
                            Some((walker.pos + dir * EIGHT_WAY_REACH).max(Vec2::ZERO))
                        };
                        if let Some(dest) = dest {
                            walker.pending = None;
                            walker.pending_target = None;
                            if turned && walker.run_active && walker.server_motion.is_none() {
                                // Instant 0ms 8-way direction change: end the old segment here
                                // instead of deferring 320px until the previous waypoint finishes!
                                crate::movement_sync::stop_for_action(walker);
                            }
                            crate::request_walk_path(walker, dest);
                            state.stick_aim = Some(StickAim {
                                direction: dir,
                                destination: dest,
                                aimed_ms: now_ms,
                            });
                        }
                    }
                    state.stick_was_active = true;
                }
            }
            "stick_stop" => {
                if state.stick_was_active {
                    state.stick_was_active = false;
                    state.stick_aim = None;
                    if walker.moving || walker.run_active {
                        crate::movement_sync::stop_for_action(walker);
                    }
                }
            }
            "walk_to" => {
                if !world.char.dead && cmd.a >= 0 && cmd.b >= 0 {
                    ui_events.push(ui::UiEvent::MinimapWalk { x: cmd.a, y: cmd.b });
                }
            }
            "attack" => {
                if !world.char.dead {
                    let hero_pos = if walker.have_pos {
                        walker.pos
                    } else {
                        Vec2::new(world.char.x as f32, world.char.y as f32)
                    };
                    if let Some(entity) =
                        resolve_mobile_attack_target(world, model.locked_target_id.as_deref(), hero_pos)
                    {
                        model.locked_target_id = Some(entity.id.clone());
                        crate::world_scene::publish_combat_object(world, entity, actions);
                        crate::interact_or_request_approach(
                            walker,
                            actions,
                            "attack",
                            &entity.id,
                            Vec2::new(entity.x as f32, entity.y as f32),
                        );
                    } else {
                        let aim = hero_pos + walker.facing.normalize_or_zero() * 64.0;
                        crate::movement_sync::stop_for_action(walker);
                        actions.push_typed(xlqy_app::ClientCommand::ForcedAttack {
                            x: aim.x.clamp(0.0, f32::from(u16::MAX)) as u16,
                            y: aim.y.clamp(0.0, f32::from(u16::MAX)) as u16,
                        });
                    }
                }
            }
            "cycle_target" => {
                let hero_pos = if walker.have_pos {
                    walker.pos
                } else {
                    Vec2::new(world.char.x as f32, world.char.y as f32)
                };
                let mut hostiles: Vec<(&ui::Entity, f32)> = world
                    .entities
                    .iter()
                    .filter(|e| {
                        e.state != 8
                            && !crate::corpse_peeling::is_dead_enemy(e)
                            && crate::world_entity_interaction(world, e) == Some("attack")
                    })
                    .map(|e| {
                        let d = Vec2::new(e.x as f32, e.y as f32).distance(hero_pos);
                        (e, d)
                    })
                    .filter(|(_, d)| *d <= 640.0)
                    .collect();
                hostiles.sort_by(|a, b| a.1.total_cmp(&b.1));
                if !hostiles.is_empty() {
                    let cur = model
                        .locked_target_id
                        .as_deref()
                        .and_then(|id| hostiles.iter().position(|(e, _)| e.id == id));
                    let next_idx = cur.map_or(0, |idx| (idx + 1) % hostiles.len());
                    model.locked_target_id = Some(hostiles[next_idx].0.id.clone());
                }
            }
            "interact" => {
                if !world.char.dead {
                    if let Some(ent) = world.entities.iter().find(|e| e.id == cmd.arg) {
                        model.locked_target_id = Some(ent.id.clone());
                        let verb = crate::entity_interaction(ent)
                            .filter(|v| *v == "pickup")
                            .or_else(|| crate::world_entity_interaction(world, ent));
                        if let Some(verb) = verb {
                            if verb == "pickup" {
                                crate::play_sound("assets/ui/items/pick.wav");
                            }
                            crate::interact_or_request_approach(
                                walker,
                                actions,
                                verb,
                                &ent.id,
                                Vec2::new(ent.x as f32, ent.y as f32),
                            );
                        }
                    }
                }
            }
            "mount" => ui_events.push(ui::UiEvent::Mount),
            "autoplay" => {
                let saving = apply_queued_in_batch
                    || crate::runtime::inbox::ASSISTANT_SERVER_VIEW
                        .lock()
                        .unwrap()
                        .config_editor
                        .saving;
                if saving {
                    state.pending_autoplay_after_save = true;
                } else {
                    ui_events.push(ui::UiEvent::Autoplay);
                }
            }
            "rest" => ui_events.push(ui::UiEvent::Rest),
            "revive" => ui_events.push(ui::UiEvent::Revive),

            // ── Skills & Quick Slots ──────────────────────────────────────
            "quick_skill" => {
                if !world.char.dead {
                    let slot = u32::try_from(cmd.a).unwrap_or(0).min(9);
                    let hero_pos = if walker.have_pos {
                        walker.pos
                    } else {
                        Vec2::new(world.char.x as f32, world.char.y as f32)
                    };
                    model.current_quick_skill = slot as u8;
                    if let Some(target) =
                        resolve_mobile_attack_target(world, model.locked_target_id.as_deref(), hero_pos)
                    {
                        model.locked_target_id = Some(target.id.clone());
                    }
                    if walker.moving || walker.run_active {
                        xlqy_movement::cast::stop_at_next_point(walker);
                        state.queued_quick_skill = Some(slot);
                    } else {
                        ui_events.push(ui::UiEvent::QuickSkill(slot));
                    }
                }
            }
            "bind_skill" => {
                let slot = u32::try_from(cmd.a).unwrap_or(0).min(9);
                if !cmd.arg.is_empty() {
                    ui_events.push(ui::UiEvent::PickSkill(cmd.arg));
                    ui_events.push(ui::UiEvent::AssignPickedSkill(slot));
                }
            }
            "clear_quick_skill" => {
                if !cmd.arg.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::ClearQuickSkill {
                        skill_id: cmd.arg,
                    });
                }
            }
            "upgrade_skill" => {
                if !cmd.arg.is_empty() {
                    ui_events.push(ui::UiEvent::UpgradeSkill(cmd.arg));
                }
            }
            "cast_skill" => {
                if !cmd.arg.is_empty() && !world.char.dead {
                    ui_events.push(ui::UiEvent::Cast(cmd.arg));
                }
            }
            "quick_item" => {
                let slot = u32::try_from(cmd.a).unwrap_or(0).min(4);
                crate::play_sound("assets/ui/items/place.wav");
                ui_events.push(ui::UiEvent::QuickItem(slot));
            }

            // ── Bag / Equipment / Storage ─────────────────────────────────
            "use_bag" => {
                if let Ok(slot) = u32::try_from(cmd.a) {
                    crate::play_sound("assets/ui/items/place.wav");
                    ui_events.push(ui::UiEvent::UseSlot(ui::SlotRef::Bag(slot)));
                }
            }
            "equip_bag" => {
                if let Ok(bag_slot) = u8::try_from(cmd.a) {
                    crate::play_sound("assets/ui/items/place.wav");
                    actions.push_typed(xlqy_app::ClientCommand::Equip { bag_slot });
                }
            }
            "unequip" => {
                if let Some(equip_slot) = u32::try_from(cmd.a)
                    .ok()
                    .and_then(ui::EquipSlot::from_idx)
                {
                    crate::play_sound("assets/ui/items/place.wav");
                    actions.push_typed(xlqy_app::ClientCommand::Unequip { equip_slot });
                }
            }
            "drop_bag" => {
                if let Ok(bag_slot) = u8::try_from(cmd.a) {
                    let qty = world
                        .bag
                        .iter()
                        .find(|it| it.i == i64::from(bag_slot))
                        .map(|it| u16::try_from(it.qty.max(1)).unwrap_or(1))
                        .unwrap_or(1);
                    actions.push_typed(xlqy_app::ClientCommand::DropItem {
                        bag_slot,
                        quantity: qty,
                    });
                }
            }
            "split_bag" => {
                if let (Ok(from_slot), Ok(quantity)) = (u8::try_from(cmd.a), u16::try_from(cmd.b)) {
                    if quantity > 0 {
                        if let Some(free_slot) = first_free_bag_slot(world)
                            .and_then(|idx| u8::try_from(idx).ok())
                        {
                            actions.push_typed(xlqy_app::ClientCommand::SplitItem {
                                from_slot,
                                quantity,
                                to_slot: free_slot,
                            });
                        }
                    }
                }
            }
            "bind_quick_item" => {
                if let (Ok(bag_slot), Ok(quick_slot)) =
                    (u32::try_from(cmd.a), u32::try_from(cmd.b))
                {
                    if quick_slot < 5 {
                        push_move_item(
                            actions,
                            ui::SlotRef::Bag(bag_slot),
                            ui::SlotRef::QuickItem(quick_slot),
                        );
                    }
                }
            }
            "unbind_quick_item" => {
                if let Ok(quick_slot) = u32::try_from(cmd.a) {
                    if let Some(free_bag) = first_free_bag_slot(world) {
                        push_move_item(
                            actions,
                            ui::SlotRef::QuickItem(quick_slot),
                            ui::SlotRef::Bag(free_bag),
                        );
                    }
                }
            }
            "sort_bag" => ui_events.push(ui::UiEvent::SortBag),
            "toggle_bag_lock" => {
                ui_events.push(ui::UiEvent::InventoryLockToggle {
                    locked: !world.item_locked,
                });
            }
            "bag_lock" => {
                actions.push_typed(xlqy_app::ClientCommand::ItemCommand {
                    command: 3,
                    container: 0,
                    slot: 0,
                    value: cmd.arg,
                });
            }
            "bag_unlock" => {
                if !cmd.arg.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::ItemCommand {
                        command: 4,
                        container: 0,
                        slot: 0,
                        value: cmd.arg,
                    });
                }
            }
            "bind_item" => {
                if let Ok(slot) = u8::try_from(cmd.a) {
                    actions.push_typed(xlqy_app::ClientCommand::ItemCommand {
                        command: 1,
                        container: u8::try_from(cmd.b.max(0)).unwrap_or(0),
                        slot,
                        value: String::new(),
                    });
                }
            }
            "pet_rename" => {
                let trimmed = cmd.arg.trim().to_string();
                if !trimmed.is_empty() {
                    if let Ok(slot) = u8::try_from(cmd.a) {
                        actions.push_typed(xlqy_app::ClientCommand::ItemCommand {
                            command: 2,
                            container: u8::try_from(cmd.b.max(0)).unwrap_or(0),
                            slot,
                            value: trimmed,
                        });
                    }
                }
            }
            "pet_release" => {
                if let Ok(slot) = u8::try_from(cmd.a) {
                    actions.push_typed(xlqy_app::ClientCommand::ItemCommand {
                        command: 5,
                        container: u8::try_from(cmd.b.max(0)).unwrap_or(0),
                        slot,
                        value: String::new(),
                    });
                }
            }
            "to_storage" => {
                if let Ok(bag_slot) = u32::try_from(cmd.a) {
                    if let Some(store_slot) = first_free_storage_slot(world) {
                        push_move_item(
                            actions,
                            ui::SlotRef::Bag(bag_slot),
                            ui::SlotRef::Storage(store_slot),
                        );
                    }
                }
            }
            "from_storage" => {
                if let Ok(store_slot) = u32::try_from(cmd.a) {
                    if let Some(bag_slot) = first_free_bag_slot(world) {
                        push_move_item(
                            actions,
                            ui::SlotRef::Storage(store_slot),
                            ui::SlotRef::Bag(bag_slot),
                        );
                    }
                }
            }
            "storage_gold" => {
                let amount = i64::from(cmd.b).max(0);
                if amount > 0 {
                    let signed = if cmd.a >= 0 { amount } else { -amount };
                    if let Ok(c) = xlqy_app::ClientCommand::try_from(
                        ui::ServerAction::TransferStoreGold { amount: signed },
                    ) {
                        actions.push_typed(c);
                    }
                }
            }
            "storage_close" => {
                ui_events.push(ui::UiEvent::CloseWindow(ui::WindowId::Storage));
            }

            // ── Character Stats ───────────────────────────────────────────
            "alloc_stat" => {
                let stat = match cmd.arg.as_str() {
                    "Str" => Some(ui::Stat::Str),
                    "Cel" => Some(ui::Stat::Cel),
                    "Body" => Some(ui::Stat::Body),
                    "Soul" => Some(ui::Stat::Soul),
                    _ => None,
                };
                if let Some(stat) = stat {
                    let count = cmd.a.clamp(1, 50);
                    for _ in 0..count {
                        ui_events.push(ui::UiEvent::AllocStat(stat));
                    }
                }
            }
            "confirm_alloc" => ui_events.push(ui::UiEvent::ConfirmAlloc),
            "cancel_alloc" => ui_events.push(ui::UiEvent::CancelAlloc),
            "set_portrait" => ui_events.push(ui::UiEvent::SetPortrait(i64::from(cmd.a))),
            "emote_action" => {
                if let Ok(idx) = u8::try_from(cmd.a) {
                    ui_events.push(ui::UiEvent::SelectHudAction(idx.min(8)));
                }
            }

            // ── Tasks & Map Navigation ────────────────────────────────────
            "task_hint" => {
                if let Ok(idx) = usize::try_from(cmd.a) {
                    ui_events.push(ui::UiEvent::SelectTask(idx));
                }
                ui_events.push(ui::UiEvent::TaskAction(ui::TaskAct::Hint));
            }
            "auto_find_task" => {
                if let Ok(idx) = usize::try_from(cmd.a) {
                    ui_events.push(ui::UiEvent::SelectTask(idx));
                    ui_events.push(ui::UiEvent::AutoFindTask);
                }
            }
            "abandon_task" => {
                if let Ok(idx) = usize::try_from(cmd.a) {
                    ui_events.push(ui::UiEvent::SelectTask(idx));
                    ui_events.push(ui::UiEvent::TaskAction(ui::TaskAct::Reset));
                }
            }
            "request_task_query" => {
                ui_events.push(ui::UiEvent::TaskAction(ui::TaskAct::Query));
            }
            "auto_find_query" => {
                if let Ok(idx) = usize::try_from(cmd.a) {
                    actions.push_task_navigation(idx);
                }
            }
            "auto_find_npc" => {
                if !cmd.arg.is_empty() && cmd.a >= 0 && cmd.b >= 0 {
                    actions.push_npc_navigation(cmd.arg, cmd.a, cmd.b);
                }
            }

            // ── Dialogue ──────────────────────────────────────────────────
            "dialogue_continue" => {
                if let Some(convo) = world.convo.as_ref() {
                    if dialogue_state.advance(convo) {
                        ui_events.push(ui::UiEvent::DialogueContinue);
                    }
                }
            }
            "dialogue_choose" => {
                if let Ok(idx) = u32::try_from(cmd.a) {
                    ui_events.push(ui::UiEvent::DialogueChoose(idx));
                }
            }
            "dialogue_submit" => {
                ui_events.push(ui::UiEvent::DialogueSubmit(cmd.arg));
            }
            "dialogue_close" => {
                if let Some(convo) = world.convo.as_ref() {
                    if convo.allow_cancel {
                        ui_events.push(ui::UiEvent::DialogueCancel);
                    } else if convo.kind == ui::DialogueNodeKind::Line {
                        ui_events.push(ui::UiEvent::DialogueClose);
                    } else if !world.char.dead {
                        let leave_idx = convo.choices.iter().position(|ch| {
                            let label = ch.display_text();
                            label.contains("离开")
                                || label.contains("取消")
                                || label.contains("再见")
                                || label.contains("结束")
                                || label.contains("不了")
                                || label.contains("没什么")
                        });
                        if let Some(idx) = leave_idx {
                            ui_events.push(ui::UiEvent::DialogueChoose(idx as u32));
                        } else {
                            if let Some(live) = crate::FBS_WORLD.lock().unwrap().as_mut() {
                                live.convo = None;
                            }
                            crate::FBS_WORLD_REVISION.fetch_add(1, Ordering::AcqRel);
                        }
                    }
                }
            }

            // ── Craft / Workshop / Recycle ────────────────────────────────
            "craft_op" => {
                if let Ok(op) = u8::try_from(cmd.a) {
                    ui_events.push(ui::UiEvent::SelectCraftOperation(op));
                }
            }
            "craft_recipe" => {
                if let Ok(idx) = usize::try_from(cmd.a) {
                    ui_events.push(ui::UiEvent::SelectCraftRecipe(idx));
                }
            }
            "craft_add_bag" => {
                if let Ok(bag_slot) = u32::try_from(cmd.a) {
                    if let Some(craft_slot) = first_free_craft_slot(world) {
                        push_move_item(
                            actions,
                            ui::SlotRef::Bag(bag_slot),
                            ui::SlotRef::LifeSkill(craft_slot),
                        );
                    }
                }
            }
            "craft_stage_equip" => {
                if let Some(eq_slot) = u32::try_from(cmd.a)
                    .ok()
                    .and_then(ui::EquipSlot::from_idx)
                {
                    push_move_item(
                        actions,
                        ui::SlotRef::Equip(eq_slot),
                        ui::SlotRef::LifeSkill(0),
                    );
                }
            }
            "craft_remove" => {
                if let Ok(craft_slot) = u32::try_from(cmd.a) {
                    if let Some(bag_slot) = first_free_bag_slot(world) {
                        push_move_item(
                            actions,
                            ui::SlotRef::LifeSkill(craft_slot),
                            ui::SlotRef::Bag(bag_slot),
                        );
                    }
                }
            }
            "craft_start" => {
                let op = model.craft_operation.min(20);
                let qty = u8::try_from(cmd.a.clamp(1, 99)).unwrap_or(1);
                let selected_recipe = world
                    .craft_recipes
                    .iter()
                    .filter(|r| r.action == op)
                    .nth(model.craft_recipe);
                if let Some(rec) = selected_recipe {
                    let mut used_craft_slots: Vec<u32> = world
                        .craft
                        .iter()
                        .filter(|it| !it.name.is_empty() && it.qty > 0)
                        .filter_map(|it| u32::try_from(it.i).ok())
                        .collect();
                    let mut used_bag_slots: Vec<i64> = Vec::new();
                    for ing in &rec.ingredients {
                        let in_craft: i64 = world
                            .craft
                            .iter()
                            .filter(|it| it.name == ing.item_name)
                            .map(|it| it.qty)
                            .sum();
                        let needed = i64::from(ing.quantity) * i64::from(qty);
                        if in_craft < needed {
                            if let Some(bag_it) = world.bag.iter().find(|it| {
                                it.name == ing.item_name
                                    && it.qty > 0
                                    && !used_bag_slots.contains(&it.i)
                            }) {
                                if let (Ok(bag_slot), Some(free_slot)) = (
                                    u32::try_from(bag_it.i),
                                    (0..6u32).find(|s| !used_craft_slots.contains(s)),
                                ) {
                                    used_bag_slots.push(bag_it.i);
                                    used_craft_slots.push(free_slot);
                                    push_move_item(
                                        actions,
                                        ui::SlotRef::Bag(bag_slot),
                                        ui::SlotRef::LifeSkill(free_slot),
                                    );
                                }
                            }
                        }
                    }
                    if let Ok(c) = xlqy_app::ClientCommand::try_from(ui::ServerAction::Craft {
                        action: op,
                        recipe: rec.recipe.clone(),
                        quantity: qty,
                    }) {
                        actions.push_typed(c);
                    }
                }
            }
            "workshop_select" => {
                let mut parts = cmd.arg.split(':');
                if let (Some(container), Some(idx_s)) = (parts.next(), parts.next()) {
                    if let Ok(idx) = idx_s.parse::<u32>() {
                        if let Some(slot) = ui::SlotRef::parse(container, idx) {
                            ui_events.push(ui::UiEvent::EquipmentWorkshop(
                                xlqy_core::equipment_workshop::EquipmentWorkshopUiEvent::SelectItem(
                                    slot,
                                ),
                            ));
                        }
                    }
                }
            }
            "workshop_enhance" => {
                if world.equipment_upgrade.open {
                    ui_events.push(ui::UiEvent::EquipmentWorkshop(
                        xlqy_core::equipment_workshop::EquipmentWorkshopUiEvent::EnhanceOnce,
                    ));
                } else if let Ok(c) = xlqy_app::ClientCommand::try_from(ui::ServerAction::Craft {
                    action: 11,
                    recipe: String::new(),
                    quantity: 1,
                }) {
                    actions.push_typed(c);
                }
            }
            "workshop_tab" => {
                use xlqy_core::equipment_workshop::{EquipmentWorkshopUiEvent, WorkshopTab};
                let tab = match cmd.arg.as_str() {
                    "upgrade" => WorkshopTab::Upgrade,
                    "forge" => WorkshopTab::Forge,
                    "refine" => WorkshopTab::Refine,
                    "inlay" => WorkshopTab::Inlay,
                    _ => WorkshopTab::Enhance,
                };
                ui_events.push(ui::UiEvent::EquipmentWorkshop(
                    EquipmentWorkshopUiEvent::SelectTab(tab),
                ));
            }
            "workshop_close" => {
                ui_events.push(ui::UiEvent::EquipmentWorkshop(
                    xlqy_core::equipment_workshop::EquipmentWorkshopUiEvent::Close,
                ));
            }
            "auto_enhance_target" => {
                let star = u8::try_from(cmd.a.clamp(1, 16)).unwrap_or(1);
                ui_events.push(ui::UiEvent::AutoEnhance(
                    xlqy_core::auto_enhance::AutoEnhanceUiEvent::SetTarget(star),
                ));
            }
            "auto_enhance_start" => {
                let star = u8::try_from(cmd.a.clamp(1, 16)).unwrap_or(1);
                if let Some(live) = crate::FBS_WORLD.lock().unwrap().as_mut() {
                    live.auto_enhance.offer(&live.craft);
                    if cmd.a > 0 {
                        live.auto_enhance.target_star = star;
                    }
                    crate::FBS_WORLD_REVISION.fetch_add(1, Ordering::AcqRel);
                }
                if cmd.a > 0 {
                    ui_events.push(ui::UiEvent::AutoEnhance(
                        xlqy_core::auto_enhance::AutoEnhanceUiEvent::SetTarget(star),
                    ));
                }
                ui_events.push(ui::UiEvent::AutoEnhance(
                    xlqy_core::auto_enhance::AutoEnhanceUiEvent::Start,
                ));
            }
            "auto_enhance_stop" => {
                if let Some(live) = crate::FBS_WORLD.lock().unwrap().as_mut() {
                    let _ = live.auto_enhance.stop();
                    crate::FBS_WORLD_REVISION.fetch_add(1, Ordering::AcqRel);
                }
                ui_events.push(ui::UiEvent::AutoEnhance(
                    xlqy_core::auto_enhance::AutoEnhanceUiEvent::Stop,
                ));
            }
            "inlay_open" => {
                ui_events.push(ui::UiEvent::EquipmentInlay(
                    xlqy_core::equipment_inlay::EquipmentInlayUiEvent::Open,
                ));
            }
            "inlay_exec" => {
                if let Some(stat) = u8::try_from(cmd.a)
                    .ok()
                    .and_then(xlqy_core::equipment_progression::InlayStat::from_wire)
                {
                    ui_events.push(ui::UiEvent::EquipmentInlay(
                        xlqy_core::equipment_inlay::EquipmentInlayUiEvent::Inlay(stat),
                    ));
                }
            }
            "inlay_close" => {
                ui_events.push(ui::UiEvent::EquipmentInlay(
                    xlqy_core::equipment_inlay::EquipmentInlayUiEvent::Close,
                ));
            }
            "refine_open" => {
                ui_events.push(ui::UiEvent::EquipmentRefine(
                    xlqy_core::equipment_refine::EquipmentRefineUiEvent::Open,
                ));
            }
            "refine_locks" => {
                if let Ok(mask) = u8::try_from(cmd.a) {
                    ui_events.push(ui::UiEvent::EquipmentRefine(
                        xlqy_core::equipment_refine::EquipmentRefineUiEvent::SetLocks(mask),
                    ));
                }
            }
            "refine_roll" => {
                let mask = u8::try_from(cmd.a).unwrap_or(world.equipment_refine.lock_mask);
                ui_events.push(ui::UiEvent::EquipmentRefine(
                    xlqy_core::equipment_refine::EquipmentRefineUiEvent::Roll(mask),
                ));
            }
            "refine_keep" => {
                ui_events.push(ui::UiEvent::EquipmentRefine(
                    xlqy_core::equipment_refine::EquipmentRefineUiEvent::Keep,
                ));
            }
            "refine_discard" => {
                ui_events.push(ui::UiEvent::EquipmentRefine(
                    xlqy_core::equipment_refine::EquipmentRefineUiEvent::Discard,
                ));
            }
            "refine_close" => {
                ui_events.push(ui::UiEvent::EquipmentRefine(
                    xlqy_core::equipment_refine::EquipmentRefineUiEvent::Close,
                ));
            }
            "recycle_open" => {
                ui_events.push(ui::UiEvent::EquipmentRecycle(
                    xlqy_core::equipment_recycle::EquipmentRecycleUiEvent::Open,
                ));
            }
            "recycle_toggle" => {
                if let Ok(bit) = u8::try_from(cmd.a) {
                    let next_mask = world.equipment_recycle.class_mask ^ (1u8 << bit.min(3));
                    ui_events.push(ui::UiEvent::EquipmentRecycle(
                        xlqy_core::equipment_recycle::EquipmentRecycleUiEvent::SetMask(next_mask),
                    ));
                }
            }
            "recycle_exec" => {
                let mask = world.equipment_recycle.class_mask;
                ui_events.push(ui::UiEvent::EquipmentRecycle(
                    xlqy_core::equipment_recycle::EquipmentRecycleUiEvent::Recycle(mask),
                ));
            }
            "recycle_decompose" => {
                let mask = world.equipment_recycle.class_mask;
                ui_events.push(ui::UiEvent::EquipmentRecycle(
                    xlqy_core::equipment_recycle::EquipmentRecycleUiEvent::Decompose(mask),
                ));
            }
            "recycle_close" => {
                ui_events.push(ui::UiEvent::EquipmentRecycle(
                    xlqy_core::equipment_recycle::EquipmentRecycleUiEvent::Close,
                ));
            }

            // ── Shop ──────────────────────────────────────────────────────
            "open_cash_shop" => ui_events.push(ui::UiEvent::OpenCashShopMenu),
            "shop_buy" => {
                if let Some(shop) = world.shop.as_ref() {
                    if let Some(entry) = shop.items.get(usize::try_from(cmd.a).unwrap_or(usize::MAX))
                    {
                        let qty = u16::try_from(cmd.b.clamp(1, 999)).unwrap_or(1);
                        if let Ok(c) =
                            xlqy_app::ClientCommand::try_from(ui::ServerAction::BuyItem {
                                shop_id: shop.shop_id.clone(),
                                npc_id: shop.npc_id.clone(),
                                item_name: entry.item_name.clone(),
                                quantity: qty,
                            })
                        {
                            actions.push_typed(c);
                        }
                    }
                }
            }
            "shop_sell" => {
                if let Some(shop) = world.shop.as_ref() {
                    if let Ok(bag_slot) = u8::try_from(cmd.a) {
                        let qty = u16::try_from(cmd.b.clamp(1, 999)).unwrap_or(1);
                        ui_events.push(ui::UiEvent::ShopSellRequested {
                            shop_id: shop.shop_id.clone(),
                            npc_id: shop.npc_id.clone(),
                            bag_slot,
                            quantity: qty,
                        });
                    }
                }
            }
            "shop_repair_all" => {
                if let Some(shop) = world.shop.as_ref() {
                    ui_events.push(ui::UiEvent::ApplyShopServiceAll {
                        service: ui::ShopItemService::Repair,
                        shop_id: shop.shop_id.clone(),
                        npc_id: shop.npc_id.clone(),
                    });
                }
            }
            "shop_service_item" => {
                if let Some(shop) = world.shop.as_ref() {
                    let service = if cmd.arg == "identify" {
                        ui::ShopItemService::Identify
                    } else {
                        ui::ShopItemService::Repair
                    };
                    let slot = if cmd.b == 1 {
                        u32::try_from(cmd.a)
                            .ok()
                            .and_then(ui::EquipSlot::from_idx)
                            .map(ui::SlotRef::Equip)
                    } else {
                        u32::try_from(cmd.a).ok().map(ui::SlotRef::Bag)
                    };
                    if let Some(slot) = slot {
                        ui_events.push(ui::UiEvent::ApplyShopService {
                            service,
                            slot,
                            shop_id: shop.shop_id.clone(),
                            npc_id: shop.npc_id.clone(),
                        });
                    }
                }
            }
            "shop_close" => {
                ui_events.push(ui::UiEvent::CloseWindow(ui::WindowId::Shop));
                if let Some(live) = crate::FBS_WORLD.lock().unwrap().as_mut() {
                    live.shop = None;
                    crate::FBS_WORLD_REVISION.fetch_add(1, Ordering::AcqRel);
                }
            }

            // ── Chat ──────────────────────────────────────────────────────
            "chat_send" => {
                let text = cmd.arg.trim().to_string();
                if !text.is_empty() {
                    let ch = match cmd.a {
                        0 => ui::ChatChannel::World,
                        1 => ui::ChatChannel::Map,
                        2 => ui::ChatChannel::Near,
                        3 => ui::ChatChannel::Team,
                        4 => ui::ChatChannel::Guild,
                        5 => ui::ChatChannel::Private,
                        _ => model.chat_channel,
                    };
                    ui_events.push(ui::UiEvent::ChatChannel(ch));
                    ui_events.push(ui::UiEvent::ChatSubmit(text));
                }
            }
            "chat_target" => {
                ui_events.push(ui::UiEvent::ChatTargetChanged(cmd.arg));
            }
            "chat_clear" => {
                ui_events.push(ui::UiEvent::ChatClearConfirmed);
            }

            // ── Social / Team / Friends / Enemies / Blocked / UserData ────
            "team_new" => {
                actions.push_typed(xlqy_app::ClientCommand::Team(xlqy_app::TeamCommand::Create));
            }
            "team_leave" => {
                actions.push_typed(xlqy_app::ClientCommand::Team(xlqy_app::TeamCommand::Leave));
            }
            "team_invite" => {
                let target = cmd.arg.trim().to_string();
                if !target.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::Team(
                        xlqy_app::TeamCommand::Invite { target },
                    ));
                }
            }
            "team_apply" => {
                let leader = cmd.arg.trim().to_string();
                if !leader.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::Team(
                        xlqy_app::TeamCommand::Apply { leader },
                    ));
                }
            }
            "team_kick" => {
                let target = if !cmd.arg.trim().is_empty() {
                    Some(cmd.arg.trim().to_string())
                } else {
                    usize::try_from(cmd.a)
                        .ok()
                        .and_then(|i| world.team.members.get(i))
                        .map(|m| m.name.clone())
                };
                if let Some(target) = target.filter(|s| !s.is_empty()) {
                    actions.push_typed(xlqy_app::ClientCommand::Team(
                        xlqy_app::TeamCommand::Kick { target },
                    ));
                }
            }
            "team_transfer" => {
                let target = if !cmd.arg.trim().is_empty() {
                    Some(cmd.arg.trim().to_string())
                } else {
                    usize::try_from(cmd.a)
                        .ok()
                        .and_then(|i| world.team.members.get(i))
                        .map(|m| m.name.clone())
                };
                if let Some(target) = target.filter(|s| !s.is_empty()) {
                    actions.push_typed(xlqy_app::ClientCommand::Team(
                        xlqy_app::TeamCommand::TransferLeader { target },
                    ));
                }
            }
            "team_exp_mode" => {
                if let Ok(mode) = u8::try_from(cmd.a) {
                    actions.push_typed(xlqy_app::ClientCommand::Team(
                        xlqy_app::TeamCommand::SetExpMode { mode: mode.min(1) },
                    ));
                }
            }
            "team_item_mode" => {
                if let Ok(mode) = u8::try_from(cmd.a) {
                    actions.push_typed(xlqy_app::ClientCommand::Team(
                        xlqy_app::TeamCommand::SetItemMode { mode: mode.min(2) },
                    ));
                }
            }
            "team_locate" => {
                let target = cmd.arg.trim().to_string();
                if !target.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::Team(
                        xlqy_app::TeamCommand::InspectCoordinates { target },
                    ));
                }
            }
            "inspect_player" => {
                let target = cmd.arg.trim().to_string();
                if !target.is_empty() {
                    match cmd.a {
                        1 => actions.push_typed(xlqy_app::ClientCommand::Team(
                            xlqy_app::TeamCommand::InspectAttributes { target },
                        )),
                        2 => actions.push_typed(xlqy_app::ClientCommand::Team(
                            xlqy_app::TeamCommand::InspectEquipment { target },
                        )),
                        _ => actions.push_typed(xlqy_app::ClientCommand::FriendInspect {
                            name: target,
                        }),
                    }
                    ui_events.push(ui::UiEvent::OpenWindow(ui::WindowId::UserData));
                }
            }
            "close_userdata" => {
                ui_events.push(ui::UiEvent::CloseWindow(ui::WindowId::UserData));
                if let Some(live) = crate::FBS_WORLD.lock().unwrap().as_mut() {
                    live.userdata = Default::default();
                    crate::FBS_WORLD_REVISION.fetch_add(1, Ordering::AcqRel);
                }
            }
            "follow_player" => {
                let target = cmd.arg.trim();
                if let Some(ent) = world
                    .entities
                    .iter()
                    .find(|e| e.kind == "player" && (e.name == target || e.id == target))
                {
                    ui_events.push(ui::UiEvent::MinimapWalk {
                        x: ent.x as i32,
                        y: ent.y as i32,
                    });
                }
            }
            "friend_add" => {
                let name = cmd.arg.trim().to_string();
                if !name.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::FriendAdd { name });
                }
            }
            "friend_del" => {
                let name = cmd.arg.trim().to_string();
                if !name.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::FriendRemove { name });
                }
            }
            "enemy_set" => {
                let name = cmd.arg.trim().to_string();
                if !name.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::FriendRelationSet {
                        name,
                        kind: xlqy_app::FriendRelationKind::Enemy,
                        present: cmd.a != 0,
                    });
                }
            }
            "block_set" => {
                let name = cmd.arg.trim().to_string();
                if !name.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::FriendRelationSet {
                        name,
                        kind: xlqy_app::FriendRelationKind::Blocked,
                        present: cmd.a != 0,
                    });
                }
            }

            // ── Guild (`帮派宗门` + `SeeGroup`) ───────────────────────────
            "guild_create" => {
                let name = cmd.arg.trim().to_string();
                if !name.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::GuildCreate {
                        client_request_id: next_guild_req_id(),
                        expected_revision: world.guild.revision,
                        name,
                    });
                }
            }
            "guild_inspect" => {
                let target = cmd.arg.trim().to_string();
                if !target.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::GuildInspect {
                        client_request_id: next_guild_req_id(),
                        target,
                    });
                }
            }
            "guild_close_inspect" => {
                if let Some(live) = crate::FBS_WORLD.lock().unwrap().as_mut() {
                    live.inspected_guild = None;
                    crate::FBS_WORLD_REVISION.fetch_add(1, Ordering::AcqRel);
                }
            }
            "guild_apply" => {
                let officer = cmd.arg.trim().to_string();
                if !officer.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::GuildApply {
                        client_request_id: next_guild_req_id(),
                        expected_revision: world.guild.revision,
                        officer,
                    });
                }
            }
            "guild_invite" => {
                let target = cmd.arg.trim().to_string();
                if !target.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::GuildInvite {
                        client_request_id: next_guild_req_id(),
                        expected_revision: world.guild.revision,
                        target,
                    });
                }
            }
            "guild_donate" => {
                if let Ok(gold) = cmd.arg.trim().parse::<u64>() {
                    if gold > 0 {
                        actions.push_typed(xlqy_app::ClientCommand::GuildDonate {
                            client_request_id: next_guild_req_id(),
                            expected_revision: world.guild.revision,
                            gold,
                        });
                    }
                }
            }
            "guild_notice" => {
                let text = cmd.arg.trim().to_string();
                if !text.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::GuildPublishNotice {
                        client_request_id: next_guild_req_id(),
                        expected_revision: world.guild.revision,
                        text,
                    });
                }
            }
            "guild_notice_del" => {
                let notice_id = usize::try_from(cmd.a)
                    .ok()
                    .and_then(|idx| world.guild.notices.get(idx))
                    .map(|n| n.id)
                    .or_else(|| cmd.arg.trim().parse::<u64>().ok());
                if let Some(notice_id) = notice_id {
                    actions.push_typed(xlqy_app::ClientCommand::GuildDeleteNotice {
                        client_request_id: next_guild_req_id(),
                        expected_revision: world.guild.revision,
                        notice_id,
                    });
                }
            }
            "guild_rank" => {
                let parts: Vec<&str> = cmd.arg.splitn(2, ':').collect();
                if let [target, rank] = parts.as_slice() {
                    if !target.trim().is_empty() && !rank.trim().is_empty() {
                        actions.push_typed(xlqy_app::ClientCommand::GuildAssignRank {
                            client_request_id: next_guild_req_id(),
                            expected_revision: world.guild.revision,
                            target: target.trim().to_string(),
                            rank: rank.trim().to_string(),
                        });
                    }
                }
            }
            "guild_title" => {
                let parts: Vec<&str> = cmd.arg.splitn(2, ':').collect();
                if let [target, title] = parts.as_slice() {
                    if !target.trim().is_empty() && !title.trim().is_empty() {
                        actions.push_typed(xlqy_app::ClientCommand::GuildAssignTitle {
                            client_request_id: next_guild_req_id(),
                            expected_revision: world.guild.revision,
                            target: target.trim().to_string(),
                            title: title.trim().to_string(),
                        });
                    }
                }
            }
            "guild_kick" => {
                let target = cmd.arg.trim().to_string();
                if !target.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::GuildKick {
                        client_request_id: next_guild_req_id(),
                        expected_revision: world.guild.revision,
                        target,
                        reason: "帮主请离".to_string(),
                    });
                }
            }
            "guild_transfer" => {
                let target = cmd.arg.trim().to_string();
                if !target.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::GuildTransferMaster {
                        client_request_id: next_guild_req_id(),
                        expected_revision: world.guild.revision,
                        target,
                        reason: "禅让帮主".to_string(),
                    });
                }
            }
            "guild_leave" => {
                actions.push_typed(xlqy_app::ClientCommand::GuildLeave {
                    client_request_id: next_guild_req_id(),
                    expected_revision: world.guild.revision,
                    reason: "退出帮派".to_string(),
                });
            }
            "guild_dissolve" => {
                actions.push_typed(xlqy_app::ClientCommand::GuildDissolve {
                    client_request_id: next_guild_req_id(),
                    expected_revision: world.guild.revision,
                    reason: "解散帮派".to_string(),
                });
            }

            // ── Face-to-Face Trade (`当面交易`) ───────────────────────────
            "nearby_trade" => {
                let arg = cmd.arg.trim();
                let nearby = ui::nearby_players(world);
                let target_id = if !arg.is_empty() {
                    world
                        .entities
                        .iter()
                        .find(|e| e.kind == "player" && (e.id == arg || e.name == arg))
                        .map(|e| e.id.clone())
                        .or_else(|| {
                            nearby
                                .iter()
                                .find(|p| p.id == arg || p.name == arg)
                                .map(|p| p.id.clone())
                        })
                        .unwrap_or_else(|| arg.to_string())
                } else {
                    usize::try_from(cmd.a)
                        .ok()
                        .and_then(|idx| nearby.get(idx))
                        .and_then(|p| {
                            if !p.id.trim().is_empty() {
                                Some(p.id.clone())
                            } else {
                                world
                                    .entities
                                    .iter()
                                    .find(|e| e.kind == "player" && e.name == p.name)
                                    .map(|e| e.id.clone())
                            }
                        })
                        .unwrap_or_default()
                };
                if !target_id.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::TradeRequest { target_id });
                }
            }
            "trade_add" => {
                if let Ok(bag_slot) = u8::try_from(cmd.a) {
                    let offer_slot = if cmd.b >= 0 {
                        u8::try_from(cmd.b).ok()
                    } else {
                        first_free_trade_slot(world)
                    };
                    if let Some(offer_slot) = offer_slot {
                        actions.push_typed(xlqy_app::ClientCommand::Trade {
                            intent: ui::TradeIntent::AddItem {
                                bag_slot,
                                offer_slot,
                            },
                        });
                    }
                }
            }
            "trade_remove" => {
                if let Ok(offer_slot) = u8::try_from(cmd.a) {
                    actions.push_typed(xlqy_app::ClientCommand::Trade {
                        intent: ui::TradeIntent::RemoveItem { offer_slot },
                    });
                }
            }
            "trade_gold" => {
                let gold = u64::try_from(cmd.a.max(0)).unwrap_or(0);
                actions.push_typed(xlqy_app::ClientCommand::Trade {
                    intent: ui::TradeIntent::SetGold { gold },
                });
            }
            "trade_lock" => ui_events.push(ui::UiEvent::TradeAction(ui::TradeAct::Lock)),
            "trade_unlock" => ui_events.push(ui::UiEvent::TradeAction(ui::TradeAct::Unlock)),
            "trade_confirm" => ui_events.push(ui::UiEvent::TradeAction(ui::TradeAct::Confirm)),
            "trade_cancel" => ui_events.push(ui::UiEvent::TradeAction(ui::TradeAct::Cancel)),

            // ── Player Vending Stall (`摆摊市集`) ─────────────────────────
            "vending_open_seller" => {
                ui_events.push(ui::UiEvent::OpenWindow(ui::WindowId::VendingSeller));
            }
            "vending_stage_bag" => {
                if let Ok(bag_slot) = u32::try_from(cmd.a) {
                    if let Some(sale_slot) = first_free_sale_slot(world) {
                        push_move_item(
                            actions,
                            ui::SlotRef::Bag(bag_slot),
                            ui::SlotRef::Sale(sale_slot),
                        );
                    }
                }
            }
            "vending_unstage" => {
                if let Ok(sale_slot) = u32::try_from(cmd.a) {
                    if let Some(bag_slot) = first_free_bag_slot(world) {
                        push_move_item(
                            actions,
                            ui::SlotRef::Sale(sale_slot),
                            ui::SlotRef::Bag(bag_slot),
                        );
                    }
                }
            }
            "vending_set_price" => {
                if let Ok(slot) = u8::try_from(cmd.a) {
                    let price = u64::try_from(cmd.b.max(1)).unwrap_or(1);
                    actions.push_typed(xlqy_app::ClientCommand::Vending {
                        command: ui::VendingCommand::SetPrice,
                        target_id: String::new(),
                        slot,
                        unit_price: price,
                        advertisement: String::new(),
                    });
                }
            }
            "vending_set_ad" => {
                let ad: String = cmd.arg.trim().chars().take(16).collect();
                if !ad.is_empty() {
                    actions.push_typed(xlqy_app::ClientCommand::Vending {
                        command: ui::VendingCommand::SetAdvertisement,
                        target_id: String::new(),
                        slot: 0,
                        unit_price: 0,
                        advertisement: ad,
                    });
                }
            }
            "vending_toggle" => {
                ui_events.push(ui::UiEvent::VendingToggleRequested {
                    on_sale: world.on_sale,
                });
            }
            "vending_view" => {
                let arg = cmd.arg.trim();
                let target_id = world
                    .entities
                    .iter()
                    .find(|e| e.kind == "player" && (e.id == arg || e.name == arg))
                    .map(|e| e.id.clone())
                    .unwrap_or_else(|| arg.to_string());
                if !target_id.is_empty() {
                    ui_events.push(ui::UiEvent::OpenWindow(ui::WindowId::VendingBuyer));
                    actions.push_typed(xlqy_app::ClientCommand::Vending {
                        command: ui::VendingCommand::View,
                        target_id,
                        slot: 0,
                        unit_price: 0,
                        advertisement: String::new(),
                    });
                }
            }
            "vending_buy" => {
                if let Some(vending) = world.vending.as_ref() {
                    if let Ok(slot) = u8::try_from(cmd.a) {
                        if let Some(listing) = vending.listings.iter().find(|l| l.slot == slot) {
                            let qty = u16::try_from(cmd.b.clamp(1, 999)).unwrap_or(1);
                            actions.push_typed(xlqy_app::ClientCommand::BuyVendingItem {
                                seller_id: vending.seller_id.clone(),
                                slot,
                                quantity: qty,
                                expected_unit_price: listing.unit_price,
                            });
                        }
                    }
                }
            }
            "vending_words_open" => {
                let seller_id = if !cmd.arg.trim().is_empty() {
                    cmd.arg.trim().to_string()
                } else {
                    world
                        .vending
                        .as_ref()
                        .map(|v| v.seller_id.clone())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| format!("entity/player/{}", world.char.name))
                };
                ui_events.push(ui::UiEvent::VendingMessagesRequested { seller_id });
            }
            "vending_word_post" => {
                let parts: Vec<&str> = cmd.arg.splitn(2, ':').collect();
                if let [seller_id, word] = parts.as_slice() {
                    let trimmed = word.trim();
                    if !seller_id.trim().is_empty() && !trimmed.is_empty() {
                        actions.push_typed(xlqy_app::ClientCommand::Vending {
                            command: ui::VendingCommand::PostWord,
                            target_id: seller_id.trim().to_string(),
                            slot: 0,
                            unit_price: 0,
                            advertisement: trimmed.to_string(),
                        });
                    }
                }
            }
            "vending_word_del" => {
                if let Ok(idx) = u8::try_from(cmd.a) {
                    let seller_id = if !cmd.arg.trim().is_empty() {
                        cmd.arg.trim().to_string()
                    } else {
                        world
                            .vending_words
                            .as_ref()
                            .map(|w| w.seller_id.clone())
                            .unwrap_or_default()
                    };
                    actions.push_typed(xlqy_app::ClientCommand::Vending {
                        command: ui::VendingCommand::DeleteWord,
                        target_id: seller_id,
                        slot: idx,
                        unit_price: 0,
                        advertisement: String::new(),
                    });
                }
            }
            "vending_close" => {
                ui_events.push(ui::UiEvent::CloseWindow(ui::WindowId::VendingSeller));
                ui_events.push(ui::UiEvent::CloseWindow(ui::WindowId::VendingBuyer));
                ui_events.push(ui::UiEvent::CloseWindow(ui::WindowId::VendingMessages));
                if let Some(live) = crate::FBS_WORLD.lock().unwrap().as_mut() {
                    live.vending = None;
                    live.vending_words = None;
                    crate::FBS_WORLD_REVISION.fetch_add(1, Ordering::AcqRel);
                }
            }

            // ── Assistant / Mail / Activity / Ranking / Log / Settings ────
            "assistant_run" => {
                let saving = apply_queued_in_batch
                    || crate::runtime::inbox::ASSISTANT_SERVER_VIEW
                        .lock()
                        .unwrap()
                        .config_editor
                        .saving;
                if saving {
                    state.pending_run_after_save = Some(cmd.a != 0);
                } else {
                    ui_events.push(ui::UiEvent::OpenWindow(ui::WindowId::Assistant));
                    ui_events.push(ui::UiEvent::AssistantWindow(
                        xlqy_core::assistant::window::WindowEvent::Command(
                            xlqy_core::assistant::window::WindowCommand::Run(cmd.a != 0),
                        ),
                    ));
                }
            }
            "assistant_opt" => {
                let server = crate::runtime::inbox::ASSISTANT_SERVER_VIEW.lock().unwrap().clone();
                let init = server.config_editor.initialized;
                let mut touched = true;
                match cmd.arg.as_str() {
                    "attack" => {
                        let next = if init { !server.config_editor.activity_enabled(4) } else { !model.assistant.config.auto_attack };
                        ui_events.push(ui::UiEvent::AssistantActivityEnabled { kind: 4, enabled: next });
                        ui_events.push(ui::UiEvent::AssistantSetting(ui::AssistantSetting::AutoAttack));
                    }
                    "pickup" => {
                        let next = if init { !server.config_editor.activity_enabled(0) } else { !model.assistant.config.auto_pickup };
                        ui_events.push(ui::UiEvent::AssistantActivityEnabled { kind: 0, enabled: next });
                        ui_events.push(ui::UiEvent::AssistantSetting(ui::AssistantSetting::AutoPickup));
                    }
                    "gather" => {
                        let next = if init { !server.config_editor.activity_enabled(2) } else { !model.assistant.config.auto_gather };
                        ui_events.push(ui::UiEvent::AssistantActivityEnabled { kind: 2, enabled: next });
                        ui_events.push(ui::UiEvent::AssistantSetting(ui::AssistantSetting::AutoGather));
                    }
                    "dig" => {
                        let next = if init { !server.config_editor.activity_enabled(3) } else { !model.assistant.config.auto_dig };
                        ui_events.push(ui::UiEvent::AssistantActivityEnabled { kind: 3, enabled: next });
                        ui_events.push(ui::UiEvent::AssistantSetting(ui::AssistantSetting::AutoDig));
                    }
                    "peel" => {
                        let next = if init { !server.config_editor.activity_enabled(1) } else { !model.assistant.config.auto_peel };
                        ui_events.push(ui::UiEvent::AssistantActivityEnabled { kind: 1, enabled: next });
                        ui_events.push(ui::UiEvent::AssistantSetting(ui::AssistantSetting::AutoPeel));
                    }
                    "eat" => {
                        let next = if init { !server.config_editor.draft.medicine.enabled } else { !model.assistant.config.auto_eat };
                        ui_events.push(ui::UiEvent::AssistantMedicine(
                            xlqy_core::assistant::medicine::Edit::Master(next),
                        ));
                        ui_events.push(ui::UiEvent::AssistantSetting(ui::AssistantSetting::AutoEat));
                    }
                    "sit" => {
                        let next = if init { !server.config_editor.draft.meditation.enabled } else { !model.assistant.config.auto_sit };
                        ui_events.push(ui::UiEvent::AssistantProtection(
                            xlqy_core::assistant::protection::Edit::MeditationMaster(next),
                        ));
                        ui_events.push(ui::UiEvent::AssistantSetting(ui::AssistantSetting::AutoSit));
                    }
                    "escape" => {
                        let next = if init { !server.config_editor.draft.escape.enabled } else { !model.assistant.config.auto_escape };
                        ui_events.push(ui::UiEvent::AssistantProtection(
                            xlqy_core::assistant::protection::Edit::EscapeMaster(next),
                        ));
                        ui_events.push(ui::UiEvent::AssistantSetting(ui::AssistantSetting::AutoEscape));
                    }
                    "show_life" => {
                        ui_events.push(ui::UiEvent::AssistantSetting(ui::AssistantSetting::ShowLife));
                    }
                    _ => touched = false,
                }
                let _ = touched;
            }
            "assistant_basic" => {
                use xlqy_core::assistant::basic::Edit;
                let enabled = cmd.a != 0;
                let edit = match cmd.arg.as_str() {
                    "team" => Some(Edit::AutoTeam(enabled)),
                    "repair" => Some(Edit::AutoRepair(enabled)),
                    "identify" => Some(Edit::AutoIdentify(enabled)),
                    "package" => Some(Edit::AutoOpenPackage(enabled)),
                    "capture" => Some(Edit::AutoCapture(enabled)),
                    _ => None,
                };
                if let Some(e) = edit {
                    ui_events.push(ui::UiEvent::AssistantBasic(e));
                }
            }
            "assistant_learn" => {
                use xlqy_core::assistant::basic::LearningDiscipline;
                let disc = match cmd.a {
                    0 => Some(LearningDiscipline::Buddhist),
                    1 => Some(LearningDiscipline::Confucian),
                    2 => Some(LearningDiscipline::Taoist),
                    3 => Some(LearningDiscipline::Life),
                    _ => None,
                };
                if let Some(d) = disc {
                    ui_events.push(ui::UiEvent::AssistantLearning(d));
                }
            }
            "assistant_file" => {
                use xlqy_core::assistant::window::{WindowCommand, WindowEvent};
                let wc = match cmd.arg.as_str() {
                    "import" => Some(WindowCommand::ImportFile),
                    "export" => Some(WindowCommand::ExportFile),
                    "reload" => Some(WindowCommand::Reload),
                    _ => None,
                };
                if let Some(w) = wc {
                    ui_events.push(ui::UiEvent::OpenWindow(ui::WindowId::Assistant));
                    ui_events.push(ui::UiEvent::AssistantWindow(WindowEvent::Command(w)));
                }
            }
            "assistant_exchange_select" => {
                use xlqy_core::assistant::basic::ExchangeKind;
                let kind = match cmd.a {
                    1 => ExchangeKind::DemonSoul,
                    2 => ExchangeKind::TrialStone,
                    _ => ExchangeKind::ImmortalDew,
                };
                ui_events.push(ui::UiEvent::AssistantExchangeSelection(kind));
            }
            "assistant_exchange" => {
                use xlqy_core::assistant::basic::{ExchangeCommand, ExchangeKind};
                if cmd.a < 0 {
                    ui_events.push(ui::UiEvent::AssistantExchange(ExchangeCommand::Stop));
                } else {
                    let kind = match cmd.a {
                        1 => ExchangeKind::DemonSoul,
                        2 => ExchangeKind::TrialStone,
                        _ => ExchangeKind::ImmortalDew,
                    };
                    ui_events.push(ui::UiEvent::AssistantExchangeSelection(kind));
                    ui_events.push(ui::UiEvent::AssistantExchange(ExchangeCommand::Start(kind)));
                }
            }
            "assistant_skill_cfg" => {
                let parts: Vec<&str> = cmd.arg.split(':').collect();
                let support = parts.first().is_some_and(|s| *s == "support");
                let op = parts.get(1).copied().unwrap_or("enable");
                let max_idx = if support { 3 } else { 5 };
                let index = usize::try_from(cmd.a.max(0)).unwrap_or(0).min(max_idx);
                match op {
                    "select" => {
                        if let Some(key) = u8::try_from(cmd.b.max(0))
                            .ok()
                            .and_then(xlqy_core::AssistantQuickSlot::from_index)
                        {
                            ui_events.push(ui::UiEvent::AssistantSkill(
                                xlqy_core::assistant::AssistantSkillEdit::Select {
                                    support,
                                    index,
                                    key,
                                },
                            ));
                        }
                    }
                    "interval" => {
                        let seconds = u32::try_from(cmd.b.max(1)).unwrap_or(3);
                        ui_events.push(ui::UiEvent::AssistantSkill(
                            xlqy_core::assistant::AssistantSkillEdit::Interval {
                                support,
                                index,
                                seconds,
                            },
                        ));
                    }
                    _ => {
                        let enabled = cmd.b != 0;
                        ui_events.push(ui::UiEvent::AssistantSkill(
                            xlqy_core::assistant::AssistantSkillEdit::Enabled {
                                support,
                                index,
                                enabled,
                            },
                        ));
                    }
                }
            }
            "assistant_filter_cfg" => {
                use xlqy_core::assistant::filters::{Command, Edit, Kind};
                let mut parts = cmd.arg.splitn(2, ':');
                let kind = match parts.next().unwrap_or("combat") {
                    "pickup" => Kind::Pickup,
                    "gather" => Kind::Gather,
                    "mine" => Kind::Mine,
                    _ => Kind::Combat,
                };
                if cmd.a >= 0 {
                    ui_events.push(ui::UiEvent::AssistantFilters(Command::Edit(
                        Edit::Enabled(kind, cmd.a != 0),
                    )));
                }
                if let Some(lines) = parts.next() {
                    ui_events.push(ui::UiEvent::AssistantFilters(Command::Edit(Edit::Lines(
                        kind,
                        lines.to_string(),
                    ))));
                }
            }
            "assistant_med_cfg" => {
                use xlqy_core::assistant::medicine::{Edit, Resource};
                let mut parts = cmd.arg.splitn(2, ':');
                let res = match parts.next().unwrap_or("life") {
                    "mana" => Resource::Mana,
                    "thew" => Resource::Thew,
                    "pet" => Resource::PetLife,
                    _ => Resource::Life,
                };
                ui_events.push(ui::UiEvent::AssistantMedicine(Edit::Master(true)));
                if let Some(item_name) = parts.next() {
                    if !item_name.is_empty() {
                        ui_events.push(ui::UiEvent::AssistantMedicine(Edit::ItemName(
                            res,
                            item_name.to_string(),
                        )));
                    }
                } else {
                    let pct = u8::try_from(cmd.a.clamp(10, 95)).unwrap_or(70);
                    ui_events.push(ui::UiEvent::AssistantMedicine(Edit::Enabled(
                        res,
                        cmd.b != 0,
                    )));
                    ui_events.push(ui::UiEvent::AssistantMedicine(Edit::Threshold(
                        res,
                        pct.into(),
                    )));
                }
            }
            "assistant_items_op" => {
                use xlqy_core::assistant::items::{ItemContainer, ItemListEvent, ItemOperation};
                let view = xlqy_core::assistant::items::project_items(&model.assistant.items, world);
                match cmd.arg.as_str() {
                    "container" => {
                        if let Some(&c) = usize::try_from(cmd.a.max(0))
                            .ok()
                            .and_then(|i| ItemContainer::ALL.get(i))
                        {
                            ui_events.push(ui::UiEvent::AssistantItems(ItemListEvent::Container(c)));
                        }
                    }
                    "select" => {
                        if let Some(row) = usize::try_from(cmd.a.max(0))
                            .ok()
                            .and_then(|i| view.rows.get(i))
                        {
                            ui_events.push(ui::UiEvent::AssistantItems(ItemListEvent::Select(
                                row.selection.clone(),
                            )));
                        }
                    }
                    "use" | "sell" => {
                        let op = if cmd.arg == "sell" {
                            ItemOperation::Sell
                        } else {
                            ItemOperation::Use
                        };
                        let target_sel = usize::try_from(cmd.a)
                            .ok()
                            .and_then(|i| view.rows.get(i).map(|r| r.selection.clone()))
                            .or(view.selected);
                        if let Some(expected) = target_sel {
                            ui_events.push(ui::UiEvent::AssistantItems(ItemListEvent::Select(
                                expected.clone(),
                            )));
                            ui_events.push(ui::UiEvent::AssistantItems(ItemListEvent::Activate {
                                operation: op,
                                expected,
                            }));
                        }
                    }
                    _ => {}
                }
            }
            "assistant_tasks_op" => {
                use xlqy_core::assistant::tasks::TaskPageEvent;
                let tv = xlqy_core::assistant::tasks::project_tasks(&model.assistant.tasks, world);
                match cmd.arg.as_str() {
                    "refresh" => {
                        ui_events.push(ui::UiEvent::AssistantTasks(TaskPageEvent::Refresh));
                    }
                    _ if cmd.arg.starts_with("select:") => {
                        let name = cmd.arg.trim_start_matches("select:").to_string();
                        ui_events.push(ui::UiEvent::AssistantTasks(TaskPageEvent::Select {
                            map: tv.listed_map,
                            name,
                        }));
                    }
                    _ if cmd.arg.starts_with("nav:") => {
                        let name = cmd.arg.trim_start_matches("nav:").to_string();
                        let target = if name.is_empty() {
                            tv.selected.unwrap_or_default()
                        } else {
                            name
                        };
                        if !target.is_empty() {
                            ui_events.push(ui::UiEvent::AssistantTasks(TaskPageEvent::Navigate {
                                map: tv.listed_map,
                                name: target,
                            }));
                        }
                    }
                    _ => {}
                }
            }
            "assistant_prot_cfg" => {
                use xlqy_core::assistant::protection::{Color, Edit};
                match cmd.arg.as_str() {
                    "escape" => {
                        ui_events.push(ui::UiEvent::AssistantProtection(Edit::EscapeMaster(
                            cmd.a != 0,
                        )));
                    }
                    "green" => {
                        ui_events.push(ui::UiEvent::AssistantProtection(Edit::EscapeColor(
                            Color::Green,
                            cmd.a != 0,
                        )));
                    }
                    "blue" => {
                        ui_events.push(ui::UiEvent::AssistantProtection(Edit::EscapeColor(
                            Color::Blue,
                            cmd.a != 0,
                        )));
                    }
                    "purple" => {
                        ui_events.push(ui::UiEvent::AssistantProtection(Edit::EscapeColor(
                            Color::Purple,
                            cmd.a != 0,
                        )));
                    }
                    "gold" => {
                        ui_events.push(ui::UiEvent::AssistantProtection(Edit::EscapeColor(
                            Color::Gold,
                            cmd.a != 0,
                        )));
                    }
                    "mount" => {
                        ui_events.push(ui::UiEvent::AssistantProtection(Edit::AutoMount(
                            cmd.a != 0,
                        )));
                    }
                    "meditate" => {
                        ui_events.push(ui::UiEvent::AssistantProtection(Edit::MeditationMaster(
                            cmd.a != 0,
                        )));
                    }
                    _ => {}
                }
            }
            "assistant_chat_cfg" => {
                use xlqy_core::assistant::chat::Edit;
                ui_events.push(ui::UiEvent::AssistantChat(Edit::Enabled(cmd.a != 0)));
                if !cmd.arg.trim().is_empty() {
                    ui_events.push(ui::UiEvent::AssistantChat(Edit::Lines(
                        cmd.arg.trim().to_string(),
                    )));
                }
                if cmd.b > 0 {
                    ui_events.push(ui::UiEvent::AssistantChat(Edit::Interval(
                        u32::try_from(cmd.b).unwrap_or(15),
                    )));
                }
            }
            "assistant_stats" => {
                use xlqy_core::assistant::statistics::Action;
                let act_kind = if cmd.arg == "clear" {
                    Action::Clear
                } else {
                    Action::Refresh
                };
                let (busy, cur_seq) = {
                    let av = crate::runtime::inbox::ASSISTANT_SERVER_VIEW.lock().unwrap();
                    (
                        av.statistics_pending.is_some() || !av.synchronized || !av.statistics_ready,
                        av.statistics.sequence,
                    )
                };
                state.pending_stats_action = Some(act_kind);
                state.pending_stats_retries = 8;
                state.pending_stats_base_seq = cur_seq;
                if busy {
                    state.pending_stats_unsent = true;
                } else {
                    state.pending_stats_unsent = false;
                    ui_events.push(ui::UiEvent::AssistantStatistics(act_kind));
                }
            }
            "assistant_apply" => {
                apply_queued_in_batch = true;
                ui_events.push(ui::UiEvent::OpenWindow(ui::WindowId::Assistant));
                ui_events.push(ui::UiEvent::AssistantWindow(
                    xlqy_core::assistant::window::WindowEvent::Command(
                        xlqy_core::assistant::window::WindowCommand::Apply,
                    ),
                ));
            }
            "mail_open" => {
                ui_events.push(ui::UiEvent::OpenWindow(ui::WindowId::Mailbox));
            }
            "mail_select" => {
                if let Ok(id) = cmd.arg.parse::<u64>() {
                    ui_events.push(ui::UiEvent::Mailbox(
                        xlqy_core::mailbox_window::MailboxEvent::Select(id),
                    ));
                }
            }
            "mail_claim" => {
                if let Ok(id) = cmd.arg.parse::<u64>() {
                    ui_events.push(ui::UiEvent::Mailbox(
                        xlqy_core::mailbox_window::MailboxEvent::Claim(id),
                    ));
                }
            }
            "mail_claim_all" => {
                ui_events.push(ui::UiEvent::Mailbox(
                    xlqy_core::mailbox_window::MailboxEvent::ClaimAll,
                ));
            }
            "mail_del_read" => {
                ui_events.push(ui::UiEvent::Mailbox(
                    xlqy_core::mailbox_window::MailboxEvent::DeleteRead,
                ));
            }
            "activity_open" => {
                ui_events.push(ui::UiEvent::ActivityShortcut(
                    xlqy_core::activity_shortcuts::ActivityShortcut::Main,
                ));
            }
            "activity_tab" => {
                use xlqy_core::activity_hub::{ActivityHubEvent, ActivityTab};
                let tab = match cmd.arg.as_str() {
                    "welfare" => ActivityTab::Welfare,
                    "weekly" => ActivityTab::Weekly,
                    "dungeon" => ActivityTab::Dungeon,
                    "calendar" => ActivityTab::Calendar,
                    "guide" => ActivityTab::Guide,
                    _ => ActivityTab::Daily,
                };
                ui_events.push(ui::UiEvent::ActivityHub(ActivityHubEvent::SelectTab(tab)));
            }
            "activity_ambassador" => {
                if !cmd.arg.trim().is_empty() {
                    ui_events.push(ui::UiEvent::ActivityHub(
                        xlqy_core::activity_hub::ActivityHubEvent::OpenAmbassadorPage(
                            cmd.arg.trim().to_string(),
                        ),
                    ));
                }
            }
            "activity_abandon" => {
                if !cmd.arg.trim().is_empty() {
                    let rev = u64::try_from(cmd.a.max(0)).unwrap_or(0);
                    ui_events.push(ui::UiEvent::ActivityHub(
                        xlqy_core::activity_hub::ActivityHubEvent::AbandonActivity {
                            task_id: cmd.arg.trim().to_string(),
                            revision: rev,
                        },
                    ));
                }
            }
            "activity_toggle_offline" => {
                ui_events.push(ui::UiEvent::ActivityHub(
                    xlqy_core::activity_hub::ActivityHubEvent::ToggleOffline,
                ));
            }
            "activity_season_claim_all" => {
                ui_events.push(ui::UiEvent::ActivityHub(
                    xlqy_core::activity_hub::ActivityHubEvent::ClaimSeasonAll,
                ));
            }
            "activity_achievement_claim" => {
                if !cmd.arg.trim().is_empty() {
                    ui_events.push(ui::UiEvent::ActivityHub(
                        xlqy_core::activity_hub::ActivityHubEvent::ClaimAchievement(
                            cmd.arg.trim().to_string(),
                        ),
                    ));
                }
            }
            "activity_trial_diff" => {
                let trial_index = usize::try_from(cmd.a.max(0)).unwrap_or(0).min(1);
                let difficulty = u8::try_from(cmd.b.clamp(0, 2)).unwrap_or(0);
                ui_events.push(ui::UiEvent::ActivityHub(
                    xlqy_core::activity_hub::ActivityHubEvent::SelectTrialDifficulty {
                        trial_index,
                        difficulty,
                    },
                ));
            }
            "activity_trial_enter" => {
                let trial_index = usize::try_from(cmd.a.max(0)).unwrap_or(0).min(1);
                ui_events.push(ui::UiEvent::ActivityHub(
                    xlqy_core::activity_hub::ActivityHubEvent::EnterTrial(trial_index),
                ));
            }
            "activity_guide_select" => {
                let entry = u8::try_from(cmd.a.max(0)).unwrap_or(0);
                ui_events.push(ui::UiEvent::ActivityHub(
                    xlqy_core::activity_hub::ActivityHubEvent::SelectGuideEntry(entry),
                ));
            }
            "welfare_signin" => {
                if let Ok(c) = xlqy_app::ClientCommand::try_from(ui::ServerAction::Welfare(
                    xlqy_core::welfare::WelfareAction::SignIn,
                )) {
                    actions.push_typed(c);
                }
            }
            "welfare_chest" => {
                if let Ok(tier) = u8::try_from(cmd.a) {
                    if let Ok(c) = xlqy_app::ClientCommand::try_from(ui::ServerAction::Welfare(
                        xlqy_core::welfare::WelfareAction::ClaimChest(tier),
                    )) {
                        actions.push_typed(c);
                    }
                }
            }
            "welfare_weekly_chest" => {
                if let Ok(tier) = u8::try_from(cmd.a) {
                    ui_events.push(ui::UiEvent::ActivityHub(
                        xlqy_core::activity_hub::ActivityHubEvent::ClaimWeekly(tier),
                    ));
                }
            }
            "ranking_open" => {
                ui_events.push(ui::UiEvent::OpenWindow(ui::WindowId::TopTen));
                if let Some(cat) = u8::try_from(cmd.a)
                    .ok()
                    .and_then(xlqy_core::ranking::RankingCategory::from_source)
                {
                    ui_events.push(ui::UiEvent::Ranking(
                        xlqy_core::ranking::RankingEvent::SelectCategory(cat),
                    ));
                }
            }
            "log_open" => {
                ui_events.push(ui::UiEvent::OpenWindow(ui::WindowId::PlayerLog));
            }
            "log_filter" => {
                if let Ok(cat_u8) = u8::try_from(cmd.a) {
                    let cat = xlqy_core::player_log::LogCategory::from_wire(cat_u8);
                    ui_events.push(ui::UiEvent::PlayerLog(
                        xlqy_core::player_log::PlayerLogEvent::SelectFilter(cat),
                    ));
                }
            }
            "set_pk" => {
                if let Ok(idx) = u8::try_from(cmd.a) {
                    ui_events.push(ui::UiEvent::Pk(xlqy_core::pk_mode::PkUiEvent::Select(idx)));
                }
            }
            "set_locale" => {
                let locale = if cmd.arg == "en" {
                    xlqy_core::i18n::Locale::En
                } else {
                    xlqy_core::i18n::Locale::ZhCn
                };
                xlqy_core::i18n::set_ui_locale(locale);
                ui_events.push(ui::UiEvent::SetLocale(locale));
            }
            "set_zoom" => {
                use xlqy_core::system_settings::{SystemSettingsEvent, WorldZoom};
                let zoom = match cmd.a {
                    100 => Some(WorldZoom::Full),
                    90 => Some(WorldZoom::Ninety),
                    80 => Some(WorldZoom::Eighty),
                    70 => Some(WorldZoom::Seventy),
                    60 => Some(WorldZoom::Sixty),
                    50 => Some(WorldZoom::Fifty),
                    _ => None,
                };
                if let Some(z) = zoom {
                    ui_events.push(ui::UiEvent::SystemSettings(
                        SystemSettingsEvent::SetWorldZoom(z),
                    ));
                }
            }
            "toggle_opt" => {
                if let Some(opt) = usize::try_from(cmd.a)
                    .ok()
                    .and_then(|idx| ui::SystemOption::ALL.get(idx).copied())
                {
                    ui_events.push(ui::UiEvent::ToggleSystemOption(opt));
                }
            }
            "logout" => {
                let choice = match cmd.arg.as_str() {
                    "trust" => ui::ExitChoice::OfflineTrust,
                    "quit" => ui::ExitChoice::Quit,
                    _ => ui::ExitChoice::ReturnToLogin,
                };
                ui_events.push(ui::UiEvent::ExitChoice(choice));
            }

            // ── Prompts & Modals ──────────────────────────────────────────
            "modal_confirm" => ui_events.push(ui::UiEvent::ModalConfirm),
            "modal_input" => ui_events.push(ui::UiEvent::ModalInput(cmd.arg)),
            "modal_cancel" => ui_events.push(ui::UiEvent::ModalCancel),
            "prompt_decide" => {
                let accept = cmd.a != 0;
                let parts: Vec<&str> = cmd.arg.splitn(2, ':').collect();
                if let [kind, target] = parts.as_slice() {
                    match *kind {
                        "team_invite" => ui_events.push(ui::UiEvent::TeamInvitationDecision {
                            leader: (*target).to_string(),
                            accept,
                        }),
                        "team_apply" => ui_events.push(ui::UiEvent::TeamApplicationDecision {
                            applicant: (*target).to_string(),
                            accept,
                        }),
                        "friend_invite" => ui_events.push(ui::UiEvent::FriendInvitationDecision {
                            requester: (*target).to_string(),
                            accept,
                        }),
                        "trade_invite" => ui_events.push(ui::UiEvent::TradeInvitationDecision {
                            partner_name: (*target).to_string(),
                            accept,
                        }),
                        "guild_invite" => ui_events.push(ui::UiEvent::GuildInvitationDecision {
                            guild_name: (*target).to_string(),
                            accept,
                        }),
                        "guild_apply" => ui_events.push(ui::UiEvent::GuildApplicationDecision {
                            applicant: (*target).to_string(),
                            accept,
                        }),
                        _ => {}
                    }
                }
            }
            "ui_raw" => {
                if let Some(ev) = ui::parse_event(cmd.arg.trim(), world) {
                    ui_events.push(ev);
                }
            }
            _ => {}
        }
    }
}
