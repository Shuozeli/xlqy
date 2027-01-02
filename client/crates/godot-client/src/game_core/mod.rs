//! The game behind the screen: one step per frame.

mod console;
mod inboxes;
mod offline_play;
mod publishing;
mod sending;
mod session;
mod settings;
mod ui_state;
mod walking;

use std::{
    path::PathBuf,
    sync::{atomic::Ordering, Arc},
    time::Duration,
};

use serde_json::Value;
use xlqy_core::system_settings::prefs;

use crate::{
    actions::Actions,
    apk_pack, audio,
    bridge_queue::{ACTIVE_SHEET, CMD_QUEUE},
    chat_file, craft_sheet, e2e_rpc, frame_cost, mobile_bridge, monotonic_elapsed,
    movement_sync::{MapGrid, RemoteMotions, ServerTimeline, Walker},
    net,
    preparation_lifecycle::{ActiveCastPreparation, CastPreparation, PREP_INBOX},
    runtime::{self, inbox::*},
    screen_ui, tutorial_page, ui, version_gate, world_scene,
};

pub(crate) struct GameCore {
    pub(super) session: xlqy_app::SessionState,
    pub(super) model: ui::UiModel,
    pub(super) walker: Walker,
    pub(super) grid: MapGrid,
    pub(super) actions: Actions,
    pub(super) remote_motions: RemoteMotions,
    pub(super) server_timeline: ServerTimeline,
    pub(super) preparation: CastPreparation,
    pub(super) dialogue_state: screen_ui::dialogue::DialogueState,
    pub(super) mobile_runtime: mobile_bridge::commands::MobileRuntimeState,
    pub(super) craft_sheet: craft_sheet::CraftSheet,
    pub(super) assistant_shown: bool,
    pub(super) section_cache: mobile_bridge::snapshot::SectionCache,
    pub(super) world_render: world_scene::WorldRenderState,
    pub(super) audio_ctrl: audio::NativeAudioController,
    pub(super) cached_world: Arc<ui::WorldSnapshot>,
    pub(super) cached_world_rev: u64,
    pub(super) pinch_zoom: Option<f32>,
    pub(super) last_settings_zoom: f32,
    /// 系统设置 as last read or written on this device.
    pub(super) saved_prefs: Option<prefs::Prefs>,
    pub(super) remote_positions: Vec<xlqy_core::RemoteMotionPoint>,
    pub(super) remote_poses: Vec<(i64, u8, i64)>,
    pub(super) remote_lifts: Vec<i32>,
    pub(super) logout_deadline: Option<Duration>,
    pub(super) remembered_checked: bool,
    /// 联网版 / 单机版, chosen on the login screen (`offline`).
    pub(super) play_mode: xlqy_app::PlayMode,
    /// The local server port the socket points at (单机版).
    pub(super) offline_port_applied: Option<u16>,
    pub(super) files_dir: Option<PathBuf>,
    pub(super) offline_store: Option<Arc<apk_pack::NativeAssetStore>>,
    pub(super) trade_was_active: bool,
    pub(super) ui_rev: u64,
    /// What the assistant's NPC list was last built from.
    pub(super) observed_map: Option<(String, String, usize, bool)>,
    pub(super) last_snapshot_ms: u64,
    pub(super) chat_file: chat_file::ChatFile,
    /// The phone's own clock, for the times in the chat page.
    pub(super) clock: xlqy_core::chat_window::Moment,
    pub(super) elapsed_sec: f64,
    pub(super) last_pub_in_game: Option<bool>,
    pub(super) last_pub_conn: String,
    pub(super) last_pregame_session: Value,
    pub(super) last_mount_sent_ms: Option<u64>,
    pub(super) pending_mount_target: Option<(u64, bool)>,
}

impl GameCore {
    pub(crate) fn entity_visuals(&self) -> &std::collections::HashMap<String, ui::Sprite> {
        &self.cached_world.entity_visuals
    }
}

impl Default for GameCore {
    fn default() -> Self {
        // Every kill shows its experience in the phone log, not only 1000+.
        ui::action_feedback::set_exp_line_minimum(1);
        let session = xlqy_app::SessionState::default();
        let model = ui::UiModel::default();
        let last_settings_zoom = model.settings.world_zoom.factor();
        Self {
            session,
            model,
            walker: Walker::default(),
            grid: MapGrid::default(),
            actions: Actions::default(),
            remote_motions: RemoteMotions::default(),
            server_timeline: ServerTimeline::default(),
            preparation: CastPreparation::default(),
            dialogue_state: screen_ui::dialogue::DialogueState::default(),
            mobile_runtime: mobile_bridge::commands::MobileRuntimeState::default(),
            craft_sheet: Default::default(),
            assistant_shown: false,
            section_cache: mobile_bridge::snapshot::SectionCache::default(),
            world_render: world_scene::WorldRenderState::default(),
            audio_ctrl: audio::NativeAudioController::default(),
            cached_world: Arc::new(ui::WorldSnapshot::default()),
            cached_world_rev: 0,
            pinch_zoom: None,
            last_settings_zoom,
            saved_prefs: None,
            remote_positions: Vec::new(),
            remote_poses: Vec::new(),
            remote_lifts: Vec::new(),
            logout_deadline: None,
            remembered_checked: false,
            play_mode: xlqy_app::PlayMode::Online,
            offline_port_applied: None,
            files_dir: None,
            offline_store: None,
            trade_was_active: false,
            ui_rev: 1,
            observed_map: None,
            last_snapshot_ms: 0,
            chat_file: chat_file::ChatFile::default(),
            clock: xlqy_core::chat_window::Moment::default(),
            elapsed_sec: 0.0,
            last_pub_in_game: None,
            last_pub_conn: String::new(),
            last_pregame_session: Value::Null,
            last_mount_sent_ms: None,
            pending_mount_target: None,
        }
    }
}

impl GameCore {
    pub(super) fn tick(&mut self, delta: f32) {
        let dt = delta.clamp(0.0, 0.25);
        self.elapsed_sec += f64::from(dt);
        let now_dur = monotonic_elapsed();
        let now_ms = (now_dur.as_secs_f64() * 1_000.0).round().max(0.0) as u64;

        tutorial_page::poll();

        // 0. 单机版: follow the local server; the login waits for it.
        let offline_ready = self.step_offline();
        // Auto-resume stored login ONCE after version_gate passes (`STATE_OK`)
        let v_state = version_gate::current_state().0;
        if !self.remembered_checked && v_state != version_gate::STATE_CHECKING && offline_ready {
            self.remembered_checked = true;
            if v_state == version_gate::STATE_OK
                && self.session.screen == xlqy_app::SessionScreen::Login
                && !self.session.is_login_connecting()
            {
                runtime::reconnect::start_remembered(&mut self.session);
            }
        }

        // 1. Drain Mobile UI Commands & Console Commands
        let cmds: Vec<_> = CMD_QUEUE.lock().unwrap().drain(..).collect();
        let in_game = self.session.in_game_world();
        let had_cmds =
            !cmds.is_empty() || self.mobile_runtime.queued_quick_skill.is_some() || in_game;
        let mut session_events = Vec::new();
        let mut ui_events = Vec::new();
        if !cmds.is_empty() || in_game {
            if cmds.iter().any(|c| c.verb == "set_zoom") {
                self.pinch_zoom = None;
            }
            let world_arc = self.sync_cached_world();
            if in_game {
                let sheet = ACTIVE_SHEET.lock().unwrap().clone();
                let pages = &mut self.mobile_runtime.v3_pages;
                pages.tick(&sheet, &world_arc, self.elapsed_sec, &mut ui_events);
            }
            mobile_bridge::commands::execute_commands(
                cmds.clone(),
                &mut self.mobile_runtime,
                in_game,
                self.elapsed_sec,
                &mut session_events,
                &world_arc,
                &mut self.model,
                &mut self.walker,
                &self.grid,
                &mut self.actions,
                &mut ui_events,
                &mut self.dialogue_state,
            );
            // The held joystick says where to seven times a second; that
            // changes no window.
            if cmds
                .iter()
                .any(|c| !matches!(c.verb.as_str(), "stick" | "stick_stop"))
            {
                self.ui_rev = self.ui_rev.wrapping_add(1);
            }
        }
        let had_user_cmds = !cmds.is_empty();
        for sev in session_events {
            SESSION_INBOX.lock().unwrap().push(sev);
        }

        self.drain_console_commands(now_ms);

        // 2. Session State Machine & Reconnect
        self.step_session(now_dur);

        // 3. Drain S2C Motion / Move / Path / Map Inboxes
        self.step_world_inboxes(now_ms);

        // 4. UI Model Reduction (`ui_events` + `UI_INBOX` + screen window inboxes)
        self.step_ui_state(ui_events, now_ms);

        // 5. Local Walker A* & Camera Smoothing
        self.step_walker_and_camera(dt, now_ms);

        // 6. Flush Outbound Actions over Native WebSocket
        self.flush_actions(now_ms);

        // 7. Update World Render VFX / Floaters & Remote Actor Positions
        let sound_on = self.model.system_options[ui::SystemOption::Sound.index()];
        {
            let mut guard = FBS_WORLD.lock().unwrap();
            let prep_in = PREP_INBOX.lock().unwrap().take();
            if let Some((skill_name, actor_action, duration_ms)) = prep_in {
                self.preparation.active = Some(ActiveCastPreparation {
                    cast_id: format!("prep-{now_ms}"),
                    skill_id: String::new(),
                    skill_name,
                    actor_action,
                    started_at_ms: now_ms,
                    duration_ms,
                });
            }
            self.preparation.tick_expire(guard.as_ref(), now_ms);

            if let Some(world) = guard.as_mut() {
                let base_map = world.char.map.split('@').next().unwrap_or(&world.char.map);
                if !base_map.is_empty() && self.grid.begin_fetch(base_map) {
                    net::fetch_map(base_map);
                }
                let orig_poses: Vec<_> = world
                    .entities
                    .iter()
                    .map(|e| (e.direction, e.appearance_action, e.state))
                    .collect();
                self.remote_positions =
                    self.remote_motions
                        .0
                        .project(&world.char.map, &mut world.entities, now_ms);
                self.remote_poses = world
                    .entities
                    .iter()
                    .map(|e| (e.direction, e.appearance_action, e.state))
                    .collect();
                self.remote_lifts = world
                    .entities
                    .iter()
                    .map(|e| self.remote_motions.0.jump_lift(&e.id, now_ms))
                    .collect();
                for (ent, (dir, app, st)) in world.entities.iter_mut().zip(orig_poses) {
                    ent.direction = dir;
                    ent.appearance_action = app;
                    ent.state = st;
                }
            } else {
                self.remote_positions.clear();
                self.remote_poses.clear();
                self.remote_lifts.clear();
            }
        }
        {
            let world_arc = self.sync_cached_world();
            if !world_arc.char.name.is_empty() {
                self.world_render.ingest_events(
                    &world_arc,
                    &mut self.walker,
                    &mut self.preparation,
                    &self.remote_positions,
                    &self.remote_poses,
                    &self.remote_lifts,
                    sound_on,
                    now_ms,
                    self.elapsed_sec,
                );
            }
        }

        // 8. Step Native Audio (BGM + Craft/Invite/LevelUp SFX + Mute Toggles)
        let in_game = self.session.in_game_world();
        {
            let music_on = self.model.system_options[ui::SystemOption::Music.index()];
            let sound_on = self.model.system_options[ui::SystemOption::Sound.index()];
            let (map_name, craft_serial, open_requests, hero_lv) = FBS_WORLD
                .lock()
                .unwrap()
                .as_ref()
                .map(|w| {
                    let open_requests = w.pending_team_invitations.len()
                        + w.pending_team_applications.len()
                        + w.pending_friend_invitations.len()
                        + w.pending_trade_invitations.len()
                        + w.guild.pending_invitations.len()
                        + w.guild.pending_applications.len();
                    (
                        w.char.map.clone(),
                        w.craft_effect_start.as_ref().map(|(s, _)| *s),
                        open_requests,
                        Some(w.char.level),
                    )
                })
                .unwrap_or_default();
            self.audio_ctrl.step(
                music_on,
                sound_on,
                in_game,
                &map_name,
                craft_serial,
                open_requests,
                hero_lv,
            );
        }

        // 9. Throttled Delta Snapshot Projection (`SectionCache`)
        let _ = had_cmds;
        let cur_world_rev = FBS_WORLD_REVISION.load(Ordering::Relaxed);
        if had_user_cmds
            || !in_game
            || cur_world_rev != self.cached_world_rev
            || now_ms.saturating_sub(self.last_snapshot_ms) >= 85
        {
            self.last_snapshot_ms = now_ms;
            if in_game {
                self.observe_chat(now_ms);
            }
            let all = cfg!(test) || (e2e_rpc::is_running() && !frame_cost::recording());
            let build = if all {
                mobile_bridge::snapshot::LazyBuild::All
            } else {
                mobile_bridge::snapshot::LazyBuild::None
            };
            frame_cost::timed("tick.snapshot", || self.publish_snapshot(now_ms, build));
        }
    }
}
