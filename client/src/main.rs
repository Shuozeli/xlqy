//! 仙侣奇缘 · Bevy/WASM 客户端
//! Bevy owns the app loop and world renderer; egui owns screen-space UI.
//! Network and gameplay state remain typed and renderer-independent.

#![recursion_limit = "256"]

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;

use bevy::asset::AssetMetaCheck;
use bevy::prelude::*;
use serde_json::{json, Value};

mod action_dispatch;
mod action_observation;
mod assistant;
#[path = "platform/assistant_messages/mod.rs"]
mod assistant_messages;
#[path = "platform/assistant_window/mod.rs"]
mod assistant_window;
mod clock;
use clock::RenderTimeline;
mod console_commands;
mod control_state;
mod corpse_peeling;
mod entity_interaction;
mod game_render;
mod game_ui;
mod craft_preparation;
mod item_preparation;
mod mobile_bridge;
mod movement_sync;
mod music;
mod object_selection;
#[path = "platform/engine_plugins/mod.rs"]
mod engine_plugins;
#[path = "platform/package_assets/mod.rs"]
mod package_assets;
#[path = "platform/path_correlation/mod.rs"]
mod path_correlation;
mod player;
mod preparation_lifecycle;
use preparation_lifecycle::{ActiveCastPreparation, CastPreparation};
mod presentation;
#[path = "platform/ranking/mod.rs"]
mod ranking_inbox;
#[cfg(any(target_arch = "wasm32", test))]
#[path = "platform/repeat_run_probe/mod.rs"]
mod repeat_run_probe;
mod resource_presentation;
mod runtime;
mod runtime_config;
mod screen_ui;
#[path = "platform/shop_windows/mod.rs"]
mod shop_windows;
mod source_font;
/// UI architecture: window state machines + cursor-as-container drag.
mod ui;
use entity_interaction::{entity_interaction, world_entity_interaction};

// Crate-root re-exports keep existing `crate::NAME` call sites compiling while
// the shared state and helpers live in their owning modules.
pub(crate) use game_render::scene_order::*;
#[cfg(test)]
pub(crate) use movement_sync::walk_system;
pub(crate) use movement_sync::{
    defer_local_run_destination, interact_or_request_approach, request_walk_path,
    source_direction_vector, MapGrid, Walker,
};
pub(crate) use runtime::inbox::*;
use console_commands::{typed_console_equipment, typed_console_item_use};
pub(crate) use runtime_config::asset_urls::*;
pub(crate) use runtime_config::{page_flags::*, play_mode};

#[derive(Resource, Default)]
struct SessionFlow(xlqy_app::SessionState);

#[derive(Resource, Default)]
struct SessionUiEvents(Vec<xlqy_app::SessionEvent>);

// ── networking layer (WebSocket; wasm real, native no-op) ──────────────
#[cfg(target_arch = "wasm32")]
#[path = "platform/web/mod.rs"]
mod net;

/// One-shot HTML-audio UI sound (character-create voice); skills use vfx::sound.
#[cfg(target_arch = "wasm32")]
fn play_sound(url: &str) {
    let url = &crate::runtime_config::asset_urls::media_url(url);
    if let Ok(audio) = web_sys::HtmlAudioElement::new_with_src(url) {
        audio.set_volume(0.5);
        // Await the play promise: AbortError/NotAllowedError are expected.
        if let Ok(started) = audio.play() {
            wasm_bindgen_futures::spawn_local(async move {
                let _ = wasm_bindgen_futures::JsFuture::from(started).await;
            });
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn play_sound(_url: &str) {}

#[cfg(not(target_arch = "wasm32"))]
#[path = "platform/native/mod.rs"]
mod net;

// ───────────────────────────── resources ──────────────────────────────
enum QueuedAction {
    Routed(String, String, u64),
    Typed(xlqy_app::ClientCommand),
    NavigateTaskNpc(usize),
    NavigateNpc { name: String, x: i32, y: i32 },
    AppearanceAction(u8),
}

/// Commands awaiting the binary FlatBuffers transport. Legacy UI domains
/// still use the routed tuple; newly migrated domains enqueue typed commands.
#[derive(Resource, Default)]
struct Actions(Vec<QueuedAction>);

impl Actions {
    fn push(&mut self, a: &str, arg: &str, idx: u64) {
        self.0.push(QueuedAction::Routed(a.into(), arg.into(), idx));
    }

    fn push_typed(&mut self, command: xlqy_app::ClientCommand) {
        self.0.push(QueuedAction::Typed(command));
    }

    fn push_task_navigation(&mut self, query_index: usize) {
        self.0.push(QueuedAction::NavigateTaskNpc(query_index));
    }

    fn push_npc_navigation(&mut self, name: String, x: i32, y: i32) {
        self.0.push(QueuedAction::NavigateNpc { name, x, y });
    }

    fn push_appearance_action(&mut self, appearance_action: u8) {
        self.0
            .push(QueuedAction::AppearanceAction(appearance_action));
    }

    /// Stop the current attack through the production C2sStand command.
    /// Keeping this on the stand/appearance path preserves the source
    /// position and facing contract instead of inventing a debug-only verb.
    fn push_disengage(&mut self) {
        self.push_appearance_action(0);
    }
}

/// 法术技能 window: background frames (4 tabs) + per-skill grid layout +
/// geometry, from the server skills manifest.
#[derive(Resource, Default)]
struct Skills {
    m: Value,
    have: bool,
}

/// floating `KmHurtEffect` damage/experience numbers
type Combat = game_render::hurt_numbers::HurtNumbers;

/// Visual-only health overrides used by the controlled screenshot harness.
/// They never mutate the typed world or cross the production network boundary.
#[derive(Resource, Default)]
struct ActorOverlayDebug {
    enabled: bool,
    player_percent: Option<i64>,
    entity_percent: HashMap<String, i64>,
}

impl ActorOverlayDebug {
    fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Self::default()
        }
    }

    fn life(&self, id: Option<&str>, actual: i64, maximum: i64) -> i64 {
        let percent = id
            .and_then(|id| self.entity_percent.get(id).copied())
            .or_else(|| id.is_none().then_some(self.player_percent).flatten());
        percent.map_or(actual, |percent| {
            maximum.saturating_mul(percent.clamp(0, 100)) / 100
        })
    }
}

#[derive(Resource, Default)]
struct Vfx {
    machine: xlqy_core::SkillVfxMachine,
    played_sounds: HashSet<String>,
    applied_events: Vec<xlqy_core::SkillPresentation>,
    /// Last 生活技能 operation start (`craft_effect_start` serial) sounded.
    craft_sound_serial: Option<u32>,
}

#[derive(Resource, Default)]
struct RemoteMotions(xlqy_core::remote_presentation::RemotePresentation);

#[derive(Resource, Default)]
struct ServerTimeline(xlqy_core::ServerTimelineAnchor);

fn skill_stage_declaration(value: &Value, stage: &str) -> Option<xlqy_core::SkillStageDeclaration> {
    let stage = &value["stages"][stage];
    let total_frames = stage["frames"].as_array()?.len();
    let frame_count = stage["frames_per_direction"]
        .as_u64()
        .and_then(|count| usize::try_from(count).ok())
        .filter(|count| *count > 0 && *count <= total_frames)
        .unwrap_or(total_frames);
    (frame_count > 0).then(|| xlqy_core::SkillStageDeclaration {
        frame_count,
        frame_ms: stage["frame_ms"].as_u64().unwrap_or(120).max(1),
    })
}

fn skill_visual_declaration(
    skills: &Skills,
    skill_id: &str,
) -> Option<xlqy_core::SkillVisualDeclaration> {
    let value = skills.m["presentations"].get(skill_id)?;
    let function = value["func_name"].as_str().unwrap_or("");
    let move_code = value["move_code"].as_i64().unwrap_or(0);
    let explode = &value["stages"]["explode"];
    Some(xlqy_core::SkillVisualDeclaration {
        skill_id: skill_id.to_string(),
        // CATCH is a fixed-region, explode-only source skill. It has no
        // projectile retirement event, so treating it as offensive leaves
        // its entire clip waiting forever for a Retired message.
        offensive: matches!(function, "ATTACK" | "LOWER"),
        projectile: matches!(move_code, 1..=5 | 8 | 10 | 11 | 14 | 15 | 20 | 21),
        owner_attached: value["move_type"].as_str() == Some("OWNER"),
        follow_owner: value["follow"].as_i64().unwrap_or(1) == 1,
        attached_effect_id: value["attached"].as_str().map(str::to_owned),
        status_bound: matches!(
            function,
            "ENHANCE" | "REBOUND" | "IMMUNITY" | "TURN" | "APPEND"
        ),
        duration_seconds: value["duration"]
            .as_u64()
            .and_then(|duration| u32::try_from(duration).ok())
            .unwrap_or(0),
        // Raw source 速度: falls are modelled per axis (m_Z/m_X -= speed),
        // so no Euclidean slope correction is applied.
        projectile_speed: value["projectile_speed"]
            .as_u64()
            .and_then(|speed| u16::try_from(speed).ok())
            .unwrap_or(0),
        max_distance: value["max_distance"]
            .as_u64()
            .and_then(|distance| u32::try_from(distance).ok())
            .unwrap_or(0),
        move_code: i32::try_from(move_code).unwrap_or(-1),
        ground_offset: value["position"]
            .as_i64()
            .and_then(|position| i32::try_from(position.saturating_mul(16)).ok())
            .unwrap_or(0),
        source_directions: value["direction"]
            .as_u64()
            .and_then(|directions| u8::try_from(directions).ok())
            .unwrap_or(1),
        send_frame_ms: value["send_frame_ms"].as_u64().unwrap_or(120),
        cast: skill_stage_declaration(value, "cast"),
        fly: skill_stage_declaration(value, "fly"),
        explode: skill_stage_declaration(value, "explode"),
        explode_all_frames: explode["frames"]
            .as_array()
            .filter(|frames| !frames.is_empty())
            .map(|frames| xlqy_core::SkillStageDeclaration {
                frame_count: frames.len(),
                frame_ms: explode["frame_ms"].as_u64().unwrap_or(120).max(1),
            }),
    })
}

fn skill_stage_name(stage: xlqy_core::SkillVisualStage) -> &'static str {
    match stage {
        xlqy_core::SkillVisualStage::Cast => "cast",
        xlqy_core::SkillVisualStage::Fly => "fly",
        xlqy_core::SkillVisualStage::Explode => "explode",
    }
}

// ───────────────────────────── main ───────────────────────────────────
// Bevy's AppExit implements Termination. Returning it makes a scenario or
// runtime AppExit::Error visible to the package launcher and OS process.
fn main() -> AppExit {
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(reason) = net::validate_startup() {
        eprintln!("Native XLQY startup refused: {reason}");
        std::process::exit(2);
    }
    runtime::locale_pref::apply_at_startup();
    let mut app = App::new();
    net::register_package_asset_source(&mut app); // `xlqy` source; before AssetPlugin
    #[cfg(not(target_arch = "wasm32"))]
    let screenshot_probe_active =
        net::install_screenshot_probe(&mut app).unwrap_or_else(|reason| {
            eprintln!("Native XLQY startup refused: {reason}");
            std::process::exit(2);
        });
    #[cfg(target_arch = "wasm32")]
    let screenshot_probe_active = false;
    app.add_plugins(engine_plugins::configure(
        DefaultPlugins
            .set(AssetPlugin {
                // Package, registry and generated-frame assets intentionally
                // have no Bevy sidecar metadata.
                meta_check: AssetMetaCheck::Never,
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "仙侣奇缘 · Bevy".into(),
                    canvas: Some("#game".into()),
                    fit_canvas_to_parent: true,
                    prevent_default_event_handling: true,
                    visible: !screenshot_probe_active,
                    ..default()
                }),
                ..default()
            }),
    ))
    .add_plugins(game_render::GameRenderPlugin)
    .add_plugins(game_ui::GameUiPlugin)
    .add_plugins(screen_ui::ScreenUiPlugin)
    .add_plugins(runtime::resource_probe::ResourceProbePlugin)
    .init_resource::<Actions>()
    .init_resource::<Skills>()
    .init_resource::<Vfx>()
    .init_resource::<RemoteMotions>();
    let mut initial_ui = ui::UiRes::default();
    runtime::options_pref::load_into(&mut initial_ui.0);
    app.init_resource::<ServerTimeline>()
    .init_resource::<CastPreparation>()
    .init_resource::<Combat>()
    .init_resource::<music::Music>()
    .insert_resource(initial_ui)
    .init_resource::<SessionFlow>()
    .init_resource::<SessionUiEvents>()
    .insert_resource(ActorOverlayDebug::new(debug_simulation_requested()))
    .insert_resource(RenderTimeline::new(debug_simulation_requested()))
    .insert_resource(ClearColor(Color::srgb(0.05, 0.06, 0.08)));
    app.insert_resource(engine_plugins::upload_budget());
    register_client_systems(&mut app);
    app.run()
}

/// The client's own system registrations (and the movement plugin ordered
/// within them), shared with the schedule-order snapshot test so it pins
/// exactly what `main` runs.
fn register_client_systems(app: &mut App) {
    app.add_plugins(movement_sync::MovementPlugin)
        .add_systems(Startup, setup)
        .add_systems(Update, music::music_system)
        .add_systems(
            PreUpdate,
            (
                advance_render_timeline,
                control_state::observe_control_state,
                resource_presentation::advance_resource_preparation,
                craft_preparation::advance_craft_preparation,
                item_preparation::advance_item_preparation,
                preparation_lifecycle::retire_orphaned_preparation,
            )
                .chain(),
        )
        .add_systems(
            Update,
            (
                session_state_system,
                ws_drain,
                screen_fade_system,
                expire_guild_capabilities,
                console_drain,
                ui_state_system.before(game_render::WorldFrameSet::Movement),
                floater_age.after(game_render::WorldFrameSet::Movement),
                ws_send,
            )
                .chain(),
        );
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "main_process_exit_tests.rs"]
mod native_process_exit_tests;

fn screen_fade_system(
    timeline: Res<RenderTimeline>,
    mut state: ResMut<screen_ui::fade::ScreenFadeState>,
) {
    let now_ms = timeline.now.as_millis().try_into().unwrap_or(u64::MAX);
    for fade in SCREEN_FADE_INBOX.lock().unwrap().drain(..) {
        state.begin(fade, now_ms);
    }
    if let Some((interaction_id, fade_id)) = state.advance(now_ms) {
        net::send_bytes(&xlqy_wire::encode_screen_fade_complete(
            &interaction_id,
            &fade_id,
        ));
    }
}

fn advance_render_timeline(time: Res<Time>, mut timeline: ResMut<RenderTimeline>) {
    let wall_now = time.elapsed();
    for command in CLOCK_COMMANDS.lock().unwrap().drain(..) {
        let result = match command {
            clock::ClockCommand::Pause => timeline.source.pause(wall_now),
            clock::ClockCommand::Resume => timeline.source.resume(wall_now),
            clock::ClockCommand::Advance(delta) => timeline.source.advance(delta),
        };
        if let Err(error) = result {
            eprintln!("render clock command rejected: {error}");
        }
    }
    let before = timeline.now;
    let now = timeline.source.sample(wall_now);
    timeline.now = now;
    timeline.delta = now.saturating_sub(before);
    timeline.paused = timeline.source.is_paused();
}

fn setup(mut skills: ResMut<Skills>, mut session: ResMut<SessionFlow>) {
    let manifests = presentation::embedded_manifests(static_asset_base());
    debug_assert!(manifests.hud.is_object() && manifests.windows.is_object());
    skills.m = manifests.skills;
    skills.have = true;
    net::initialize_browser();
    if let Some((account, password, character)) = net::startup_credentials() {
        session.0 = xlqy_app::SessionState::automatic(&account, &password, &character);
        net::connect(account, password, Some(character));
    } else {
        runtime::reconnect::start_remembered(&mut session.0);
    }
    session.0.play_mode = play_mode::from_page();
}

/// Deadline for the server to save and close the session after a logout.
const LOGOUT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);

fn session_state_system(
    mut session: ResMut<SessionFlow>,
    gameplay_keys: Option<ResMut<game_render::input::GameplayKeys>>,
    mut ui_events: ResMut<SessionUiEvents>,
    time: Res<Time<Real>>,
    mut logout_deadline: Local<Option<std::time::Duration>>,
    mut app_exit: MessageWriter<AppExit>,
) {
    let mut events = runtime::reconnect::poll(time.elapsed(), &session.0, net::close_if_stalled);
    events.append(&mut ui_events.0);
    match (session.0.pending_logout, *logout_deadline) {
        (None, _) => *logout_deadline = None,
        (Some(_), None) => *logout_deadline = Some(time.elapsed() + LOGOUT_TIMEOUT),
        (Some(_), Some(deadline)) if time.elapsed() >= deadline => {
            *logout_deadline = None;
            events.push(xlqy_app::SessionEvent::LogoutTimedOut);
        }
        (Some(_), Some(_)) => {}
    }
    for event in events {
        if matches!(
            event,
            xlqy_app::SessionEvent::ConnectionLost | xlqy_app::SessionEvent::ConnectionInterrupted
                | xlqy_app::SessionEvent::BackToLogin | xlqy_app::SessionEvent::LogoutTimedOut
        ) {
            assistant_window::clear_session(&mut ASSISTANT_SERVER_VIEW.lock().unwrap());
            runtime::send_gate::close();
        }
        if matches!(
            event,
            xlqy_app::SessionEvent::ConnectionLost | xlqy_app::SessionEvent::ConnectionInterrupted
                | xlqy_app::SessionEvent::BackToLogin | xlqy_app::SessionEvent::LogoutTimedOut
                | xlqy_app::SessionEvent::LoginSucceeded(_)
        ) {
            ranking_inbox::reset();
            runtime::inbox::reset_screen_inboxes();
            assistant_window::reset();
        }
        runtime::reconnect::observe_event(&event);
        for effect in xlqy_app::update_session(&mut session.0, event) {
            if let Some(frame) = xlqy_wire::session_link::lobby_frame(&effect) {
                net::send_bytes(&frame);
                continue;
            }
            match effect {
                xlqy_app::SessionEffect::Connect {
                    account, password, remember_account, resume_token,
                } => {
                    ranking_inbox::reset();
                    runtime::inbox::reset_screen_inboxes();
                    assistant_window::reset();
                    assistant_window::clear_session(&mut ASSISTANT_SERVER_VIEW.lock().unwrap());
                    net::set_remembered_account(remember_account.then_some(account.as_str()));
                    runtime::reconnect::connect(&session.0, account, password, resume_token, net::connect);
                }
                xlqy_app::SessionEffect::Disconnect => { runtime::reconnect::cancel_scheduled(); net::disconnect(); }
                xlqy_app::SessionEffect::SwitchPlayMode(mode) => play_mode::switch_play_mode(mode),
                xlqy_app::SessionEffect::CloseApp => {
                    net::disconnect();
                    if !net::close_app_window() {
                        app_exit.write(AppExit::Success);
                    }
                }
                effect => runtime::reconnect::apply(effect, time.elapsed()),
            }
        }
    }
    runtime::send_gate::follow(&session.0);
    if let Some(mut keys) = gameplay_keys {
        keys.0 = session.0.in_game_world();
    }
    if !export_requested(TestExport::SessionState) {
        return;
    }
    *SESSION_STATE.lock().unwrap() = serde_json::json!({
        "screen": format!("{:?}", session.0.screen),
        "account": session.0.account,
        "remember_account": session.0.remember_account,
        "status": session.0.status,
        "page": session.0.page,
        "selected": session.0.selected,
        "new_character_name": session.0.new_character_name,
        "delete_prompt": session.0.delete_prompt,
        "archetype": session.0.archetype.asset_key(),
        "characters": session.0.characters.iter().map(|character| serde_json::json!({
            "name": character.name,
            "level": character.level,
            "profession": character.profession,
            "gender": character.gender,
            "map": character.map,
            "portrait": character.portrait,
            "archetype": character.archetype().map(|value| value.asset_key()).unwrap_or("invalid"),
        })).collect::<Vec<_>>(),
    })
    .to_string();
}

fn expire_guild_capabilities(timeline: Res<RenderTimeline>, server_timeline: Res<ServerTimeline>) {
    let local_now_ms = timeline.now.as_millis().try_into().unwrap_or(u64::MAX);
    runtime::expire_guild_capabilities_at(server_timeline.0.server_time_for(local_now_ms));
}

/// UI state machine driver (no rendering): drain console-dispatched events,
/// `reduce` them into the UiModel, forward any ServerActions, and publish the
/// serialized state for headless inspection. This lets us verify UI STATE
/// (open/close, cursor pick/drop/swap) before any UI is drawn.
fn ui_state_system(
    mut model: ResMut<ui::UiRes>,
    mut actions: ResMut<Actions>,
    mut trade_was_active: Local<bool>,
    mut persisted_options: Local<Option<runtime::options_pref::Prefs>>,
    mut screen_mode: Local<runtime::screen_mode::Synced>,
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
    grid: Res<MapGrid>,
    timeline: Res<RenderTimeline>,
) {
    let model = &mut model.0;
    runtime::screen_mode::sync(model, windows.single_mut().ok(), &mut screen_mode);
    let current_prefs = runtime::options_pref::current(model);
    if persisted_options.as_ref() != Some(&current_prefs) {
        if persisted_options.is_some() {
            runtime::options_pref::save(&current_prefs);
        }
        *persisted_options = Some(current_prefs);
    }
    // UI events, text projection, and the pixel renderer share the same typed FBS
    // snapshot, read in place (never cloned per frame). Local UI state remains
    // in UiModel and is never replaced by a server heartbeat.
    let (authoritative_cursor, enhance_prompt, craft_prompt) = {
        let mut guard = FBS_WORLD.lock().unwrap();
        let enhance_prompt = guard.as_mut().and_then(|world| world.enhance_prompt.take());
        let craft_prompt = guard.as_mut().and_then(|world| world.craft_prompt.take());
        let world = guard.as_ref().unwrap_or(&EMPTY_WORLD);
        let assistant_open = model.is_open(ui::WindowId::Assistant);
        xlqy_core::assistant::tasks::observe_map(
            &mut model.assistant.tasks,
            &world.char.map,
            &grid.loaded_for,
            &grid.npc_placements,
            assistant_open,
        );
        model.pk.sync(world);
        let trade_active = !world.trade.partner.is_empty();
        if trade_active && !*trade_was_active {
            let effects = ui::reduce(model, ui::UiEvent::OpenWindow(ui::WindowId::Trade));
            debug_assert!(effects.is_empty());
        }
        *trade_was_active = trade_active;
        (ui::slot_occupant(world, ui::SlotRef::Cursor), enhance_prompt, craft_prompt)
    };
    if let Some((action, ok, sentence)) = craft_prompt {
        let effects = ui::reduce(model, ui::UiEvent::CraftPrompt { action, ok, sentence });
        debug_assert!(effects.is_empty());
    }
    if let Some(sentence) = enhance_prompt {
        // 欧冶子 EnhanceItem(): open 生活技能 and ask 确定开始强化吗？ once.
        let effects = ui::reduce(model, ui::UiEvent::EnhancePrompt(sentence));
        debug_assert!(effects.is_empty());
    }
    // 自动强化: one normal 强化 step per authoritative result.
    let auto_enhance_step = FBS_WORLD.lock().unwrap().as_mut().is_some_and(|world| {
        let now_ms = (timeline.now_seconds() * 1_000.0).max(0.0) as u64;
        screen_ui::life_skill::auto_enhance_frame::tick(
            world,
            model.is_open(ui::WindowId::LifeSkill),
            now_ms,
        )
    });
    if auto_enhance_step {
        let step = xlqy_core::auto_enhance::AutoEnhanceUiEvent::Step;
        apply_ui_event(model, ui::UiEvent::AutoEnhance(step), &mut actions);
    }
    let cursor_matches = match (&authoritative_cursor, &model.carried) {
        (None, None) => true,
        (None, Some(carried)) => carried.source != ui::SlotRef::Cursor,
        (Some(_), Some(carried)) if carried.source != ui::SlotRef::Cursor => true,
        (Some(item), Some(carried)) => {
            carried.source == ui::SlotRef::Cursor
                && carried.item.name == item.name
                && carried.item.qty == item.qty
        }
        (Some(_), None) => false,
    };
    if !cursor_matches {
        let effects = ui::reduce(model, ui::UiEvent::SyncServerCursor(authoritative_cursor));
        debug_assert!(effects.is_empty());
    }
    let screen_events = shop_windows::drain()
        .into_iter()
        .chain(ranking_inbox::drain())
        .chain(runtime::inbox::player_log::drain())
        .chain(runtime::inbox::afk::drain())
        .chain(runtime::inbox::welfare::drain())
        .chain(runtime::inbox::mailbox::drain())
        .chain(assistant_window::drain());
    for event in screen_events {
        apply_ui_event(model, event, &mut actions);
    }
    let cmds: Vec<String> = {
        let mut q = UI_INBOX.lock().unwrap();
        q.drain(..).collect()
    };
    for c in cmds {
        if let Some(command) = assistant::ui::parse_semantic_command(c.trim()) {
            assistant::ui::apply_semantic_command(command);
            continue;
        }
        let parsed = {
            let guard = FBS_WORLD.lock().unwrap();
            ui::parse_event(c.trim(), guard.as_ref().unwrap_or(&EMPTY_WORLD))
        };
        let Some(ev) = parsed else {
            continue;
        };
        apply_ui_event(model, ev, &mut actions);
    }
    // Test-only exports: built only once a page reads them.
    if export_requested(TestExport::UiState) {
        *UI_STATE.lock().unwrap() = model_state_json(model);
    }
    if export_requested(TestExport::UiText) {
        let guard = FBS_WORLD.lock().unwrap();
        *UI_TEXT.lock().unwrap() = ui::render_text(model, guard.as_ref().unwrap_or(&EMPTY_WORLD));
    }
}

/// The world read before the first snapshot arrives.
static EMPTY_WORLD: std::sync::LazyLock<ui::WorldSnapshot> = std::sync::LazyLock::new(Default::default);

fn apply_ui_event(model: &mut ui::UiModel, event: ui::UiEvent, actions: &mut Actions) {
    let outgoing = if let Ok(mut world) = FBS_WORLD.lock() {
        let world = world.get_or_insert_with(Default::default);
        ui::dispatch_with_world(model, event, world)
    } else {
        ui::reduce(model, event)
    };
    for action in outgoing {
        match action {
            ui::ServerAction::AssistantStatistics(action) => {
                assistant::statistics::dispatch(action)
            }
            ui::ServerAction::AssistantWindow(command) => {
                assistant_window::dispatch(command, model)
            }
            ui::ServerAction::AssistantMedicine(edit) => {
                ASSISTANT_SERVER_VIEW
                    .lock()
                    .unwrap()
                    .config_editor
                    .edit_medicine(edit);
            }
            ui::ServerAction::AssistantProtection(edit) => {
                ASSISTANT_SERVER_VIEW
                    .lock()
                    .unwrap()
                    .config_editor
                    .edit_protection(edit);
            }
            ui::ServerAction::AssistantChat(edit) => edit_config(|e| e.edit_chat(edit)),
            ui::ServerAction::AssistantBasic(edit) => edit_config(|e| e.edit_basic(edit)),
            ui::ServerAction::AssistantFilters(command) => edit_config(|e| e.edit_filters(command)),
            ui::ServerAction::AssistantSkill(edit) => edit_config(|e| e.edit_skill(edit)),
            ui::ServerAction::AssistantActivityEnabled { kind, enabled } => {
                let mut server = ASSISTANT_SERVER_VIEW.lock().unwrap();
                if server.config_editor.editable() && kind <= 4 {
                    server.config_editor.set_activity_enabled(kind, enabled);
                }
            }
            ui::ServerAction::Act { verb, arg, idx } => actions.push(&verb, &arg, idx),
            ui::ServerAction::Sit => {
                let alive = FBS_WORLD
                    .lock()
                    .ok()
                    .and_then(|world| world.as_ref().map(|world| !world.char.dead))
                    .unwrap_or(false);
                if alive {
                    // Source DoSit changes the owning actor immediately; the
                    // typed server event then authoritatively confirms the
                    // same persistent pose for this and nearby clients.
                    *PENDING_ANIM.lock().unwrap() = Some(PendingActorAction {
                        action: "打坐".into(),
                        direction: None,
                    });
                }
                match xlqy_app::ClientCommand::try_from(ui::ServerAction::Sit) {
                    Ok(command) => actions.push_typed(command),
                    Err(error) => eprintln!("rejected typed UI action: {error:?}"),
                }
            }
            action @ (ui::ServerAction::Trade(_)
            | ui::ServerAction::AssistantLearning(_)
            | ui::ServerAction::AssistantExchange(_)
            | ui::ServerAction::Chat { .. }
            | ui::ServerAction::Craft { .. }
            | ui::ServerAction::CraftPrompt { .. }
            | ui::ServerAction::MoveItem { .. }
            | ui::ServerAction::TransferStoreGold { .. }
            | ui::ServerAction::OpenCashShopMenu
            | ui::ServerAction::OpenAssistantShop(_)
            | ui::ServerAction::RequestRanking(_)
            | ui::ServerAction::RequestPlayerLog(_)
            | ui::ServerAction::Afk(_)
            | ui::ServerAction::Welfare(_) | ui::ServerAction::Mailbox(_)
            | ui::ServerAction::BuyItem { .. }
            | ui::ServerAction::SellItem { .. }
            | ui::ServerAction::InventoryItem { .. }
            | ui::ServerAction::ItemService { .. }
            | ui::ServerAction::Vending { .. }
            | ui::ServerAction::BuyVendingItem { .. }
            | ui::ServerAction::EquipmentUpgrade(_)
            | ui::ServerAction::EquipmentRefine(_)
            | ui::ServerAction::EquipmentInlay(_)
            | ui::ServerAction::EquipmentRecycle(_)
            | ui::ServerAction::SetPkMode(_)) => match xlqy_app::ClientCommand::try_from(action) {
                Ok(command) => actions.push_typed(command),
                Err(error) => eprintln!("rejected typed UI action: {error:?}"),
            },
            action @ (ui::ServerAction::Quit | ui::ServerAction::ReturnToLogin | ui::ServerAction::TrustManage) => {
                let kind = match action {
                    ui::ServerAction::Quit => xlqy_app::LogoutKind::Quit,
                    ui::ServerAction::ReturnToLogin => xlqy_app::LogoutKind::ReturnToLogin,
                    _ => xlqy_app::LogoutKind::OfflineTrust,
                };
                match xlqy_app::ClientCommand::try_from(action) {
                    Ok(command) => {
                        actions.push_typed(command);
                        // The server saves and closes the session; that close
                        // must end the session, not start a reconnect.
                        SESSION_INBOX.lock().unwrap().push(xlqy_app::SessionEvent::LogoutRequested(kind));
                    }
                    Err(error) => eprintln!("rejected typed UI action: {error:?}"),
                }
            }
            ui::ServerAction::NavigateTaskNpc { query_index } => {
                actions.push_task_navigation(query_index);
            }
            ui::ServerAction::NavigateNpc { name, x, y } => {
                actions.push_npc_navigation(name, x, y);
            }
            ui::ServerAction::SetLocale(locale) => {
                net::send_set_locale(runtime::locale_pref::choose(locale))
            }
            ui::ServerAction::ToggleMount => {
                let mounted = FBS_WORLD
                    .lock()
                    .ok()
                    .and_then(|world| world.as_ref().map(|world| world.char.mount))
                    .unwrap_or(false);
                actions.push_typed(xlqy_app::ClientCommand::SetMount { mounted: !mounted });
            }
            ui::ServerAction::AppearanceAction(action) => {
                actions.push_appearance_action(action);
            }
            ui::ServerAction::V3(action) => {
                actions.push_typed(xlqy_app::ClientCommand::V3(action));
            }
        }
    }
}

/// One edit of the shared 挂机设置 draft.
fn edit_config(edit: impl FnOnce(&mut xlqy_wire::AssistantConfigEditor)) {
    edit(&mut ASSISTANT_SERVER_VIEW.lock().unwrap().config_editor);
}

/// The UiModel state as JSON (moved out of core; for the `xlqy_ui_state()` hook).
fn model_state_json(m: &ui::UiModel) -> String {
    let mounted = FBS_WORLD
        .lock()
        .ok()
        .and_then(|world| world.as_ref().map(|world| world.char.mount))
        .unwrap_or(false);
    let open: Vec<&str> = m
        .z_order
        .iter()
        .filter(|id| m.is_open(**id))
        .map(|id| id.name())
        .collect();
    let z: Vec<&str> = m.z_order.iter().map(|id| id.name()).collect();
    let carried = m
        .carried
        .as_ref()
        .map(|c| json!({ "source": c.source.name(), "name": c.item.name, "qty": c.item.qty }));
    let modal = m.modal.as_ref().map(|md| match md {
        ui::Modal::Dialogue => "Dialogue".to_string(),
        ui::Modal::Confirm { msg, .. } => format!("Confirm:{msg}"), ui::Modal::Notice { msg, .. } => format!("Notice:{msg}"),
        ui::Modal::Input { prompt, .. } => format!("Input:{prompt}"),
        ui::Modal::TradeGoldInput { prompt, .. } => format!("TradeGoldInput:{prompt}"),
        ui::Modal::CraftQuantityInput { prompt, .. } => {
            format!("CraftQuantityInput:{prompt}")
        }
        ui::Modal::StoreGoldInput { prompt, .. } => format!("StoreGoldInput:{prompt}"),
        ui::Modal::ShopQuantityInput { prompt, .. } => {
            format!("ShopQuantityInput:{prompt}")
        }
        ui::Modal::VendingAdvertisementInput { prompt, .. } => {
            format!("VendingAdvertisementInput:{prompt}")
        }
        ui::Modal::VendingPriceInput { prompt, .. } => {
            format!("VendingPriceInput:{prompt}")
        }
        ui::Modal::VendingQuantityInput { prompt, .. } => {
            format!("VendingQuantityInput:{prompt}")
        }
    });
    let windows = ui::WindowId::ALL.map(|id| {
        let state = m.win(id);
        json!({
            "id": id.name(),
            "open": state.is_some_and(|state| state.open),
            "tab": state.map_or(0, |state| state.tab),
            "selected": state.map_or(0, |state| state.selected),
            "scroll": state.map_or(0.0, |state| state.scroll),
        })
    });
    json!({ "open": open, "z_order": z, "windows": windows,
        "mounted": mounted,
        "carried": carried, "picked_skill": m.picked_skill,
        "current_quick_skill": m.current_quick_skill, "modal": modal,
        "modal_draft": m.modal_draft,
        "chat_channel": m.chat_channel.name(),
        "chat_channel_enabled": m.chat_channel_enabled,
        "chat_channel_menu_open": m.chat_channel_menu_open,
        "chat_focus": format!("{:?}", m.chat_focus),
        "chat_notice": m.chat_notice,
        "chat_target": m.chat_target,
        "chat_player_menu": m.chat_player_menu,
        "chat_player_menu_anchor": m.chat_player_menu_anchor, "player_menu": m.player_menu.as_ref().map(|menu| json!({"name": menu.name, "anchor": menu.anchor, "source": format!("{:?}", menu.source)})),
        "chat_scroll": m.chat_scroll,
        "system_log_scroll": m.system_log_scroll,
        "chat_target_history": m.chat_target_history,
        "chat_draft_history": m.chat_draft_history,
        "chat_history_menu": m.chat_history_menu.map(|kind| format!("{kind:?}")),
        "chat_draft": m.chat_draft,
        "chat_colors": m.chat_colors,
        "chat_color_menu_open": m.chat_color_menu_open,
        "chat_clear_confirmation": m.chat_clear_confirmation,
        "hud_popup": m.hud_popup.map(|popup| format!("{popup:?}")),
        "help_index": m.help_index,
        "pk_mode": m.pk.mode,
        "logout_countdown": m.pk.logout_countdown.map(|countdown| countdown.shown_seconds()),
        "minimap_state": m.minimap_state,
        "pending_alloc": m.pending_alloc,
        "system": {
            "screen_mode": format!("{:?}", m.screen_mode),
            "options": ui::SystemOption::ALL.map(|option| json!({
                "id": format!("{:?}", option),
                "label": option.label(),
                "checked": m.system_options[option.index()],
            })),
        },
        "ranking": {
            "category": m.ranking.selected as u8,
            "loading": m.ranking.view().loading,
            "selected_row": m.ranking.selected_row,
            "category_scroll": m.ranking.category_scroll,
            "row_scroll": m.ranking.row_scroll,
            "columns": m.ranking.view().columns,
            "rows": m.ranking.view().rows.iter().map(|row| &row.cells).collect::<Vec<_>>(),
        },
        "assistant": {
            "window_position": m.assistant.window.position,
            "pending_apply": m.assistant.window.pending_apply,
            "running": m.assistant.runtime.running,
            "selected_tab": m.assistant.runtime.selected_tab.title(),
            "ticks": m.assistant.runtime.ticks,
            "target_id": m.assistant.runtime.target_id,
            "target_name": m.assistant.runtime.target_name,
            "kills": m.assistant.runtime.kills,
            "activity": format!("{:?}", m.assistant.runtime.activity),
            "auto_attack": m.assistant.config.auto_attack,
            "auto_pickup": m.assistant.config.auto_pickup,
            "auto_eat": m.assistant.config.auto_eat,
            "auto_sit": m.assistant.config.auto_sit,
            "auto_gather": m.assistant.config.auto_gather,
            "auto_dig": m.assistant.config.auto_dig,
            "auto_peel": m.assistant.config.auto_peel,
            "auto_escape": m.assistant.config.auto_escape,
            "show_life": m.assistant.config.show_life,
        } })
    .to_string()
}

/// send queued actions (and the due latency ping) over the WebSocket
fn ws_send(
    mut actions: ResMut<Actions>,
    mut walker: ResMut<Walker>,
    mut minimap_search: ResMut<screen_ui::hud::minimap::search::MinimapSearch>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    timeline: Res<RenderTimeline>,
    preparation: Res<CastPreparation>,
    mut model: ResMut<ui::UiRes>,
    screen_capture: Option<Res<screen_ui::ScreenInputCapture>>,
) {
    struct BrowserTransport;
    impl action_dispatch::UiActionTransport for BrowserTransport {
        type Error = std::convert::Infallible;

        fn send_flatbuffer(&mut self, payload: &[u8]) -> Result<(), Self::Error> {
            net::send_bytes(payload);
            Ok(())
        }
    }

    runtime::latency::send_due_ping(net::try_send_bytes);
    // Most frames queue nothing: skip the world copy.
    if actions.0.is_empty() {
        return;
    }
    let mut transport = BrowserTransport;
    let world = FBS_WORLD.lock().unwrap().clone().unwrap_or_default();
    // Source KmGame::UseQuickSkill aims hotkey and skill-bar casts with the
    // object under the mouse, else the mouse world point; on mobile touch HUD,
    // a HUD button tap aims via auto_target instead of the ground under F1-F4.
    let mut cursor = if runtime_config::is_mobile_hud() {
        let hero_pos = if walker.have_pos {
            walker.pos
        } else {
            Vec2::new(world.char.x as f32, world.char.y as f32)
        };
        game_render::input::mobile_skill_cursor(
            windows.single().ok(),
            screen_capture.as_deref(),
            (walker.display_camera(), walker.view),
            hero_pos,
            model.0.locked_target_id.as_deref(),
            &world,
        )
    } else {
        game_render::input::skill_cursor(
            windows.single().ok(),
            (walker.display_camera(), walker.view),
            &world,
        )
    };
    cursor.locked_target_id = model.0.locked_target_id.clone();
    for action in actions.0.drain(..) {
        if control_state::refuses_action(&walker.control, &action) {
            continue;
        }
        match action {
            QueuedAction::Routed(a, _arg, idx) if a == "follownearby" => {
                if let Some(target) = world
                    .entities
                    .iter()
                    .filter(|entity| entity.kind == "player")
                    .nth(idx as usize)
                {
                    walker.pending = None;
                    walker.pending_target = None;
                    request_walk_path(&mut walker, Vec2::new(target.x as f32, target.y as f32));
                }
            }
            QueuedAction::Routed(a, arg, idx) => {
                let routed = (a.as_str(), arg.as_str(), idx);
                if !game_render::local_swing::admit_routed(&mut walker, &world, &preparation, routed, &cursor) {
                    continue;
                }
                // Source GameMain.cpp:2302: hotkey/bar quick-skill cast while hovering
                // an eligible actor also updates the locked skill target (`m_Spc.m_Npc`).
                if matches!(a.as_str(), "quickskill" | "cast") {
                    if let Some(hovered_id) = cursor.hovered_id.as_deref() {
                        let skill_id = if a == "cast" {
                            arg.as_str()
                        } else {
                            world
                                .quick_skill_ids
                                .get(usize::try_from(idx).unwrap_or(usize::MAX))
                                .map(String::as_str)
                                .unwrap_or("")
                        };
                        if let Some(entity) = world.entities.iter().find(|e| e.id == hovered_id) {
                            if xlqy_core::is_skill_lockable_actor(&world, skill_id, entity) {
                                model.0.locked_target_id = Some(entity.id.clone());
                            }
                        }
                    }
                }
                if let Err(error) = action_dispatch::dispatch_ui_action_at(
                    &mut transport,
                    &world,
                    &a,
                    &arg,
                    idx,
                    &cursor,
                ) {
                    eprintln!("rejected UI action before transport: {error:?}");
                } else {
                    game_render::local_swing::predict_routed(&walker, &world, &a, &arg, timeline.now_seconds());
                }
            }
            QueuedAction::Typed(command) => {
                if !game_render::local_swing::admit_typed(
                    &mut walker,
                    &world,
                    &preparation,
                    &command,
                ) {
                    continue;
                }
                if let xlqy_app::ClientCommand::RequestRanking(category) = command {
                    ranking_inbox::send(category, net::try_send_bytes);
                } else {
                    net::send_bytes(&xlqy_wire::encode_client_command(&command));
                }
            }
            QueuedAction::NavigateTaskNpc(query_index) => {
                let destination =
                    screen_ui::tasks::navigation::current_map_destination(&world, query_index);
                let Ok((x, y)) = destination else {
                    eprintln!("task navigation rejected: {:?}", destination.unwrap_err());
                    continue;
                };
                walker.pending = None;
                walker.pending_target = None;
                request_walk_path(&mut walker, Vec2::new(x, y));
                minimap_search.begin(Vec2::new(x, y), &walker.last_map);
            }
            QueuedAction::NavigateNpc { name, x, y } => {
                if x < 0 || y < 0 {
                    eprintln!("NPC navigation rejected: invalid destination for {name}: {x},{y}");
                    continue;
                }
                walker.pending = None;
                walker.pending_target = None;
                request_walk_path(&mut walker, Vec2::new(x as f32, y as f32));
                minimap_search.begin(Vec2::new(x as f32, y as f32), &walker.last_map);
            }
            QueuedAction::AppearanceAction(appearance_action) => {
                let (x, y, direction) = movement_sync::stand_in_place(&mut walker);
                net::send_bytes(&xlqy_wire::encode_stand(
                    x,
                    y,
                    direction,
                    appearance_action,
                    "",
                ));
            }
        }
    }
}

fn floater_age(timeline: Res<RenderTimeline>, mut combat: ResMut<Combat>) {
    combat.0.advance(timeline.delta_seconds());
}

/// Replay movement messages in wire order. In particular, a raw PlayerRun
/// followed by a typed Assistant reaffirmation in the same browser frame must
/// not be reordered into the opposite source DoRun sequence.
fn apply_movement_transport_events(
    world: &xlqy_core::WorldSnapshot,
    placement_revision: u64,
    now_ms: u64,
    events: Vec<MovementTransportEvent>,
    walker: &mut Walker,
    remote_motions: &mut RemoteMotions,
    server_timeline: &ServerTimeline,
    actions: &mut Actions,
) -> Vec<xlqy_core::remote_presentation::ManualPathRequest> {
    // The placement revision gate makes this baseline idempotent when each
    // subsequent typed event calls apply_frame below in the same render frame.
    movement_sync::motion_frame::apply_frame(
        movement_sync::motion_frame::MotionFrame {
            world,
            placement_revision,
            now_ms,
            events: Vec::new(),
        },
        walker,
        remote_motions,
        server_timeline,
        actions,
    );
    let mut path_requests = Vec::new();
    for event in events {
        match event {
            MovementTransportEvent::Typed(typed) => {
                movement_sync::motion_frame::apply_frame(
                    movement_sync::motion_frame::MotionFrame {
                        world,
                        placement_revision,
                        now_ms,
                        events: vec![typed],
                    },
                    walker,
                    remote_motions,
                    server_timeline,
                    actions,
                );
            }
            MovementTransportEvent::PeerManual(manual) => {
                if let Some(request) = movement_sync::peer_manual_path::apply_event(
                    world,
                    remote_motions,
                    manual,
                    now_ms,
                ) {
                    path_requests.push(request);
                }
            }
            MovementTransportEvent::LocalRun { destination } => {
                defer_local_run_destination(walker, destination);
            }
        }
    }
    path_requests.extend(movement_sync::peer_manual_path::apply_frame(
        world,
        remote_motions,
        Vec::new(),
        now_ms,
    ));
    path_requests
}

/// drain WS messages (state / map) into ECS resources
fn ws_drain(
    timeline: Res<RenderTimeline>,
    mut walker: ResMut<Walker>,
    mut actions: ResMut<Actions>,
    mut grid: ResMut<MapGrid>,
    mut remote_motions: ResMut<RemoteMotions>,
    mut server_timeline: ResMut<ServerTimeline>,
) {
    let now_ms = timeline.now.as_millis().try_into().unwrap_or(u64::MAX);
    for server_time_ms in SERVER_TIME_INBOX.lock().unwrap().drain(..) {
        server_timeline.0.observe(server_time_ms, now_ms);
    }
    let (motion_map, peer_path_requests) = {
        let world = FBS_WORLD.lock().unwrap();
        let events = MOVEMENT_TRANSPORT_INBOX.lock().unwrap().drain(..).collect();
        if let Some(world) = world.as_ref() {
            let requests = apply_movement_transport_events(
                world,
                FBS_PLACEMENT_REVISION.load(Ordering::Relaxed),
                now_ms,
                events,
                &mut walker,
                &mut remote_motions,
                &server_timeline,
                &mut actions,
            );
            (Some(world.char.map.clone()), requests)
        } else {
            (None, Vec::new())
        }
    };
    for request in peer_path_requests {
        net::fetch_remote_path(request);
    }
    {
        let mut movement = MOVE_INBOX.lock().unwrap();
        for (x, y, accepted) in movement.drain(..) {
            movement_sync::apply_move_result(&mut walker, (x, y), accepted);
        }
    }
    if let Some(reply) = PATH_INBOX.lock().unwrap().take() {
        // A retry toward another talk-range cell ends this frame's drain.
        if movement_sync::apply_path_reply(&mut walker, &grid, &reply) {
            return;
        }
    }
    // Typed terrain + scene resource fetched as a size-prefixed FBS wrapper.
    if let Some(v) = MAP_INBOX.lock().unwrap().take() {
        let abs = |rel: &str| {
            if rel.is_empty() {
                rel.to_string()
            } else if package_assets_enabled() {
                static_asset_url(rel)
            } else if rel.starts_with("http") {
                rel.to_string()
            } else {
                format!("{}/{rel}", static_asset_base())
            }
        };
        grid.apply_resource(v, abs);
    }
    // Placement is applied by motion_frame before this frame's motion events.
    if let Some(map) = motion_map.filter(|map| !map.is_empty()) {
        if grid.begin_fetch(&map) {
            net::fetch_map(&map);
        }
    }
}

/// Learned skills the player can cast in combat: a level-zero entry cannot
/// enter the quick bar (server `assign_quick_skill`), so it is not one.
fn combat_skill_ids(world: &ui::WorldSnapshot) -> Vec<&str> {
    world
        .skills
        .iter()
        .filter(|skill| {
            skill.level > 0
                && world
                    .skill_defs
                    .iter()
                    .find(|definition| definition.skill_id == skill.skill_id)
                    .is_some_and(|definition| definition.page != 4)
        })
        .map(|skill| skill.skill_id.as_str())
        .collect()
}

/// Apply text-only developer commands pushed via `window.xlqy_cmd(...)`.
/// Production game commands are typed FlatBuffers; JSON command ingress is not
/// accepted even by the debug console.
fn console_drain(
    mut walker: ResMut<Walker>,
    mut actions: ResMut<Actions>,
    mut ui_model: ResMut<ui::UiRes>,
    mut overlay_debug: ResMut<ActorOverlayDebug>,
    timeline: Res<RenderTimeline>,
    mut preparation: ResMut<CastPreparation>,
    mut dialogue_state: ResMut<screen_ui::dialogue::DialogueState>,
) {
    let cmds: Vec<String> = {
        let mut q = CMDS.lock().unwrap();
        q.drain(..).collect()
    };
    if cmds.is_empty() {
        return;
    }
    let world = FBS_WORLD.lock().unwrap().clone().unwrap_or_default();
    for c in cmds {
        let c = c.trim();
        if c.is_empty() {
            continue;
        }
        let parts: Vec<&str> = c.split_whitespace().collect();
        // `use 11` carries a bag index, not a string argument. The generic
        // two-token fallback below routes its second token as `arg` and leaves
        // `idx` at zero, which previously made every E2E item use consume slot
        // zero. Enter the same typed command used by the inventory UI instead.
        if let Some(command) = typed_console_item_use(&parts) {
            actions.push_typed(command);
            continue;
        }
        if let Some(command) = typed_console_equipment(&parts) {
            actions.push_typed(command);
            continue;
        }
        match parts.as_slice() {
            ["preparecast", duration_ms, skill_id] if overlay_debug.enabled => {
                if let Ok(duration_ms) = duration_ms.parse::<u32>() {
                    let skill_name = world
                        .skill_defs
                        .iter()
                        .find(|skill| skill.skill_id == *skill_id)
                        .map(|skill| skill.name.clone())
                        .unwrap_or_else(|| (*skill_id).to_string());
                    preparation.active = Some(ActiveCastPreparation {
                        cast_id: "debug-hud-cast".into(),
                        skill_id: (*skill_id).into(),
                        skill_name,
                        actor_action: "法术".into(),
                        started_at_ms: (timeline.now_seconds() * 1_000.0).round().max(0.0) as u64,
                        duration_ms,
                    });
                }
            }
            ["clearpreparecast"] if overlay_debug.enabled => {
                preparation.active = None;
            }
            ["setupbaractors"] if overlay_debug.enabled => {
                net::send_bytes(&xlqy_wire::encode_debug_actor_bars("", false, false));
            }
            ["previewactor", template_id] if overlay_debug.enabled => {
                net::send_bytes(&xlqy_wire::encode_debug_actor_bars(
                    template_id,
                    false,
                    false,
                ));
            }
            ["previewpetcombat", template_id] if overlay_debug.enabled => {
                net::send_bytes(&xlqy_wire::encode_debug_actor_bars(
                    template_id,
                    true,
                    false,
                ));
            }
            ["engageexistingactor", actor_id, x, y] if overlay_debug.enabled => {
                if let (Ok(x), Ok(y)) = (x.parse::<u16>(), y.parse::<u16>()) {
                    net::send_bytes(&xlqy_wire::encode_debug_engage_existing_actor(
                        actor_id, x, y,
                    ));
                }
            }
            ["previewreward", template_id] if overlay_debug.enabled => {
                net::send_bytes(&xlqy_wire::encode_debug_actor_bars(
                    template_id,
                    false,
                    true,
                ));
            }
            ["barhp", "player", percent] if overlay_debug.enabled => {
                if let Ok(percent) = percent.parse::<i64>() {
                    overlay_debug.player_percent = Some(percent.clamp(0, 100));
                }
            }
            ["barhp", "entity", id, percent] if overlay_debug.enabled => {
                if let Ok(percent) = percent.parse::<i64>() {
                    overlay_debug
                        .entity_percent
                        .insert((*id).to_string(), percent.clamp(0, 100));
                }
            }
            ["barhp", "clear"] if overlay_debug.enabled => {
                overlay_debug.player_percent = None;
                overlay_debug.entity_percent.clear();
            }
            ["walk", x, y] => {
                if let (Ok(x), Ok(y)) = (x.parse::<f32>(), y.parse::<f32>()) {
                    walker.pending = None;
                    walker.pending_target = None;
                    request_walk_path(&mut walker, Vec2::new(x, y));
                }
            }
            ["portal", portal_id] if overlay_debug.enabled => {
                net::send_use_portal(portal_id);
            }
            ["click", name] => {
                if let Some(entity) = world.entities.iter().find(|entity| entity.name == *name) {
                    if let Some(act) = world_entity_interaction(&world, entity) {
                        interact_or_request_approach(
                            &mut walker,
                            &mut actions,
                            act,
                            &entity.id,
                            Vec2::new(entity.x as f32, entity.y as f32),
                        );
                    }
                }
            }
            ["clickid", id] => {
                if let Some(entity) = world.entities.iter().find(|entity| entity.id == *id) {
                    if let Some(act) = world_entity_interaction(&world, entity) {
                        interact_or_request_approach(
                            &mut walker,
                            &mut actions,
                            act,
                            &entity.id,
                            Vec2::new(entity.x as f32, entity.y as f32),
                        );
                    }
                }
            }
            ["attacknow", id] => {
                // Deterministic E2E controllers first verify the selected
                // entity is inside the original 128x64 action rectangle. Send
                // the normal routed basic-attack intent directly so retrying
                // an already-selected in-range target does not depend on the
                // incremental visibility table still retaining that entity.
                // The production server remains authoritative for identity,
                // kind, map, life, path, and range validation.
                //
                // An earlier `clickid` may still be running. The server
                // stands the hero to attack and then silently drops every
                // later Pos (RecvSpcPos ignores a non-running actor), so a
                // Run left going kept the prediction ahead of the server for
                // good: the 0.8.9 prologue stood at predicted 22240,12764
                // against confirmed 22240,12848 while every attack was
                // refused out of range. End the Run at its reported stop
                // point first, as the source client stands before attacking.
                if walker.run_active {
                    let (x, y, direction) = movement_sync::stand_in_place(&mut walker);
                    net::send_bytes(&xlqy_wire::encode_stand(x, y, direction, 0, ""));
                }
                actions.push("attack", id, 0);
            }
            ["talk", id] => {
                if let Some(entity) = world
                    .entities
                    .iter()
                    .find(|entity| entity.id == *id && entity.kind == "npc")
                {
                    walker.pending = Some(("talk".into(), entity.id.clone(), 0));
                    let target = Vec2::new(entity.x as f32, entity.y as f32);
                    walker.pending_target = Some(target);
                    request_walk_path(&mut walker, target);
                } else {
                    // Preserve fail-closed server validation for unknown or
                    // stale runtime identities.
                    actions.push("talk", id, 0);
                }
            }
            ["talknow", id] if overlay_debug.enabled => {
                // Deterministic E2E controllers verify the original strict
                // talk rectangle from typed render state before using this
                // command. Dispatch the normal FlatBuffers TalkToNpc action
                // without starting a second, redundant path request. Consume
                // the matching production auto-approach intent atomically so
                // a later resumed browser frame cannot open a replacement
                // dialogue session with the same NPC.
                if walker
                    .pending
                    .as_ref()
                    .is_some_and(|(action, target_id, _)| action == "talk" && target_id == *id)
                {
                    walker.pending = None;
                    walker.pending_target = None;
                    walker.target = None;
                    walker.waypoints.clear();
                    walker.route_destination = None;
                    walker.path_waiting = false;
                }
                actions.push("talk", id, 0);
            }
            ["cleartalkpending", id] if overlay_debug.enabled => {
                if walker
                    .pending
                    .as_ref()
                    .is_some_and(|(action, target_id, _)| action == "talk" && target_id == *id)
                {
                    walker.pending = None;
                    walker.pending_target = None;
                    walker.target = None;
                    walker.waypoints.clear();
                    walker.route_destination = None;
                    walker.path_waiting = false;
                }
            }
            ["window", name] => {
                let window = match *name {
                    "角色" | "char" => Some(ui::WindowId::Character),
                    "背包" | "bag" => Some(ui::WindowId::Inventory),
                    "技能" | "skill" => Some(ui::WindowId::Skill),
                    "任务" | "quest" => Some(ui::WindowId::Task),
                    "仓库" | "store" => Some(ui::WindowId::Storage),
                    _ => None,
                };
                if let Some(window) = window {
                    apply_ui_event(
                        &mut ui_model.0,
                        ui::UiEvent::OpenWindow(window),
                        &mut actions,
                    );
                }
            }
            ["log"] => {}
            ["assistant"] => {
                apply_ui_event(
                    &mut ui_model.0,
                    ui::UiEvent::ToggleWindow(ui::WindowId::Assistant),
                    &mut actions,
                );
            }
            ["autoplay"] => {
                let view = ASSISTANT_SERVER_VIEW.lock().unwrap().clone();
                let request_id = ASSISTANT_CLIENT_REQUEST_ID.fetch_add(1, Ordering::Relaxed);
                if view.can_stop() {
                    net::send_bytes(&xlqy_wire::encode_assistant_stop(
                        request_id,
                        view.run_id,
                        view.runtime_revision,
                    ));
                } else if view.can_start() {
                    net::send_bytes(&xlqy_wire::encode_assistant_start(
                        request_id,
                        view.runtime_revision,
                        view.config_revision,
                    ));
                }
            }
            ["assistantconfigcombat"] if overlay_debug.enabled => {
                let view = ASSISTANT_SERVER_VIEW.lock().unwrap().clone();
                net::send_bytes(&xlqy_wire::encode_assistant_combat_config(
                    1,
                    view.runtime_revision,
                    view.config_revision,
                ));
            }
            ["assistantconfigdraft"] if overlay_debug.enabled => {
                let mut view = ASSISTANT_SERVER_VIEW.lock().unwrap();
                view.config_editor
                    .set_activity_enabled(assistant::ACTIVITY_GATHER, true);
                view.config_editor
                    .open_filter_popup(assistant::ACTIVITY_COMBAT);
                if let Some(popup) = &mut view.config_editor.filter_popup {
                    popup.include_names_input = "七彩锦鸡，杭州城盗匪".to_string();
                    popup.priority_names_input = "杭州城盗匪，七彩锦鸡".to_string();
                    popup.filter.excluded_monster_grades.push(5);
                    popup.filter.boss_policy = 1;
                }
                view.config_editor.apply_filter_popup();
            }
            ["assistantconfigsave"] if overlay_debug.enabled => {
                let mut view = ASSISTANT_SERVER_VIEW.lock().unwrap();
                let request_id = ASSISTANT_CLIENT_REQUEST_ID.fetch_add(1, Ordering::Relaxed);
                if view.config_editor.begin_save(request_id).is_ok() {
                    let run_id = if view.phase == assistant::AssistantPhase::Idle {
                        0
                    } else {
                        view.run_id
                    };
                    net::send_bytes(&xlqy_wire::encode_assistant_config(
                        request_id,
                        run_id,
                        view.runtime_revision,
                        view.config_editor.base_revision,
                        view.config_editor.config_version.max(1),
                        &view.config_editor.draft,
                    ));
                }
            }
            ["assistantconfigstale"] if overlay_debug.enabled => {
                let mut view = ASSISTANT_SERVER_VIEW.lock().unwrap();
                view.config_editor
                    .set_activity_enabled(assistant::ACTIVITY_MINE, true);
                let request_id = ASSISTANT_CLIENT_REQUEST_ID.fetch_add(1, Ordering::Relaxed);
                if view.config_editor.begin_save(request_id).is_ok() {
                    net::send_bytes(&xlqy_wire::encode_assistant_config(
                        request_id,
                        0,
                        view.runtime_revision,
                        view.config_editor.base_revision.saturating_sub(1),
                        view.config_editor.config_version.max(1),
                        &view.config_editor.draft,
                    ));
                }
            }
            ["assistantconfigreload"] if overlay_debug.enabled => {
                let mut view = ASSISTANT_SERVER_VIEW.lock().unwrap();
                view.config_editor.revert();
                view.last_control_kind = 0;
                view.last_control_reason.clear();
            }
            ["assistantstartserver"] if overlay_debug.enabled => {
                let view = ASSISTANT_SERVER_VIEW.lock().unwrap().clone();
                net::send_bytes(&xlqy_wire::encode_assistant_start(
                    2,
                    view.runtime_revision,
                    view.config_revision,
                ));
            }
            ["assistantstopserver"] if overlay_debug.enabled => {
                let view = ASSISTANT_SERVER_VIEW.lock().unwrap().clone();
                net::send_bytes(&xlqy_wire::encode_assistant_stop(
                    3,
                    view.run_id,
                    view.runtime_revision,
                ));
            }
            ["assistanttabstats"] if overlay_debug.enabled => {
                apply_ui_event(
                    &mut ui_model.0,
                    ui::UiEvent::AssistantTab(xlqy_core::AssistantTab::Statistics),
                    &mut actions,
                );
            }
            ["assistanttabbasic"] if overlay_debug.enabled => {
                apply_ui_event(
                    &mut ui_model.0,
                    ui::UiEvent::AssistantTab(xlqy_core::AssistantTab::Basic),
                    &mut actions,
                );
            }
            ["assistanttabskills"] if overlay_debug.enabled => {
                apply_ui_event(
                    &mut ui_model.0,
                    ui::UiEvent::AssistantTab(xlqy_core::AssistantTab::Skills),
                    &mut actions,
                );
            }
            ["assistanttabfilters"] if overlay_debug.enabled => {
                apply_ui_event(
                    &mut ui_model.0,
                    ui::UiEvent::AssistantTab(xlqy_core::AssistantTab::Filters),
                    &mut actions,
                );
            }
            ["assistantfiltercombat"] if overlay_debug.enabled => {
                ASSISTANT_SERVER_VIEW
                    .lock()
                    .unwrap()
                    .config_editor
                    .open_filter_popup(assistant::ACTIVITY_COMBAT);
            }
            ["assistantskillattack1"] if overlay_debug.enabled => {
                ASSISTANT_SERVER_VIEW
                    .lock()
                    .unwrap()
                    .config_editor
                    .open_skill_picker(false, 0);
            }
            ["assistantpopupcancel"] if overlay_debug.enabled => {
                let mut view = ASSISTANT_SERVER_VIEW.lock().unwrap();
                view.config_editor.cancel_filter_popup();
                view.config_editor.cancel_skill_picker();
            }
            ["skillpage", n] => {
                if let Ok(p) = n.parse::<u8>() {
                    apply_ui_event(
                        &mut ui_model.0,
                        ui::UiEvent::SkillPage(p.saturating_sub(1).min(3)),
                        &mut actions,
                    );
                }
            }
            ["say", n] => {
                if let Ok(choice) = n.parse::<u64>() {
                    actions.push("say", "", choice);
                }
            }
            ["dialoguecontinue"] => {
                if let Some(convo) = world.convo.as_ref() {
                    if dialogue_state.advance(convo) {
                        actions.push("say", "", 0);
                    }
                }
            }
            ["dialogueinputtext", value] if overlay_debug.enabled => {
                dialogue_state.input = (*value).to_string();
            }
            ["close"] => {
                let open = ui_model.0.z_order.clone();
                for window in open {
                    apply_ui_event(
                        &mut ui_model.0,
                        ui::UiEvent::CloseWindow(window),
                        &mut actions,
                    );
                }
            }
            ["disengage"] => {
                actions.push_disengage();
            }
            ["rest"] => {
                // The Z hotkey path (UiEvent::Rest -> typed Sit). A routed
                // "rest" verb has no client command and was refused before
                // transport, so `rest` never sat down.
                apply_ui_event(&mut ui_model.0, ui::UiEvent::Rest, &mut actions);
            }
            [verb] => {
                actions.push(verb, "", 0);
            }
            ["setupskill", skill_id] if overlay_debug.enabled => {
                net::send_bytes(&xlqy_wire::encode_debug_skill_fixture(skill_id, 1, false));
            }
            ["setupskilldead", skill_id] if overlay_debug.enabled => {
                net::send_bytes(&xlqy_wire::encode_debug_skill_fixture(skill_id, 1, true));
            }
            [verb, arg] => {
                actions.push(verb, arg, 0);
            }
            ["assignskill", id, slot] => {
                if let Ok(slot) = slot.parse::<u64>() {
                    actions.push("assignskill", id, slot);
                }
            }
            ["castat", skill_id, target_id] if overlay_debug.enabled => {
                if let Some(target) = world.entities.iter().find(|entity| entity.id == *target_id) {
                    net::send_bytes(&xlqy_wire::encode_use_skill(
                        skill_id,
                        target_id,
                        xlqy_core::source_coordinate(target.x as f32),
                        xlqy_core::source_coordinate(target.y as f32),
                    ));
                }
            }
            ["setupskill", skill_id, level] if overlay_debug.enabled => {
                if let Ok(level) = level.parse::<u8>() {
                    net::send_bytes(&xlqy_wire::encode_debug_skill_fixture(
                        skill_id, level, false,
                    ));
                }
            }
            ["setupskillstate", skill_id, skill_level, player_level, learned]
                if overlay_debug.enabled =>
            {
                if let (Ok(skill_level), Ok(player_level), Ok(learned)) = (
                    skill_level.parse::<u8>(),
                    player_level.parse::<u8>(),
                    learned.parse::<bool>(),
                ) {
                    net::send_bytes(&xlqy_wire::encode_debug_skill_state_fixture(
                        skill_id,
                        skill_level,
                        false,
                        player_level,
                        learned,
                    ));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "main_console_command_tests.rs"]
mod console_command_tests;
