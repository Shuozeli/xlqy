//! Local owner movement state (prediction, route, run lifecycle, camera).

use bevy::prelude::*;

/// local authoritative player position (world coords) for smooth walking
#[derive(Resource)]
pub(crate) struct Walker {
    pub(crate) pos: Vec2,
    pub(crate) have_pos: bool,
    /// Current source-path waypoint. Remaining waypoints are consumed without
    /// ending the Run between cells.
    pub(crate) target: Option<Vec2>,
    pub(crate) waypoints: Vec<Vec2>,
    pub(crate) route_destination: Option<Vec2>,
    /// Source DoRun received while an unowned local Run is active. Keep the
    /// current path until its next nonterminal waypoint, then request a path
    /// from that point to this latest raw destination.
    pub(crate) pending_source_destination: Option<Vec2>,
    pub(crate) last_navigation_request: Option<Vec2>,
    /// FindPath queued this frame; `resolve_route` answers it before the
    /// walk step (locally, or by asking the server without a map grid).
    pub(crate) route_request: Option<super::RouteRequest>,
    pub(crate) path_waiting: bool,
    pub(crate) pending: Option<(String, String, u64)>,
    /// Original entity position for pending action validation. A blocked NPC
    /// may require a path request to a different, passable talk-range cell.
    pub(crate) pending_target: Option<Vec2>,
    /// Source `DoRun` found no path for the pending action, so `DoWithObject`
    /// completes it where the actor stands (see `PathReplyPlan::InteractHere`).
    pub(crate) pending_unrouted: bool,
    /// Last `LAST_ACTION_OUTCOME_SEQ` the refused-repeat chase looked at.
    pub(crate) chase_seen_seq: Option<u64>,
    /// Latest accepted MoveResult checkpoint. Initial/resync snapshots can seed
    /// or correct it, but ordinary world observation must not move it backward.
    pub(crate) last_server: Vec2,
    pub(crate) last_map: String,
    pub(crate) applied_placement_revision: u64,
    pub(crate) facing: Vec2,
    pub(crate) moving: bool,
    pub(crate) anim: f32,
    /// transient one-shot action (cast/attack/rest) + render-clock deadline
    /// it should keep playing until; overrides walk/idle while active.
    pub(crate) act: String,
    pub(crate) act_started_at: f64,
    pub(crate) act_until: f64,
    /// last local position reported to the server (move-sync throttle)
    pub(crate) last_sent: Vec2,
    /// Source movement protocol lifecycle and cadence accumulator.
    pub(crate) run_active: bool,
    pub(crate) checkpoint_elapsed: f32,
    /// Unspent time toward the next whole 40 ms source game tick. One clock
    /// for the Run and the MoveMap camera (`route_ticks`), never reset by a
    /// Run, so the hero and the camera step in the same ticks.
    pub(crate) tick_carry: f32,
    /// Source ticks this display frame covers, and the hero's position after
    /// each tick it ran (the camera steps the same ticks toward them).
    pub(crate) frame_ticks: u32,
    pub(crate) tick_origin: Vec2,
    pub(crate) tick_positions: Vec<Vec2>,
    /// Previous whole-tick position used for smooth sub-tick visual
    /// interpolation on 60/120 Hz displays while preserving exact 40 ms ticks.
    pub(crate) prev_tick_pos: Vec2,
    /// True while interpolating the most recent local route tick from
    /// `prev_tick_pos` to `pos`, including through the final arrival tick.
    pub(crate) tick_interpolating: bool,
    /// Smooth 60/120 Hz visual camera centre updated each display frame.
    /// Until initialized by `camera_system`, [`display_camera`] returns `camera`.
    pub(crate) smooth_camera: Vec2,
    pub(crate) smooth_camera_ready: bool,
    /// World point at the centre of the 800x600 view: the player position
    /// clamped so the view stays on the map (source `KmMap::MoveTo`).
    pub(crate) camera: Vec2,
    /// 画面缩放 view around `camera` this frame (effective zoom for the map).
    pub(crate) view: super::WorldView,
    /// Source `KmGame::MoveMap` (`GameMain.cpp:186-220`) smooth-scroll focus,
    /// current camera speed (`m_MapSpeed`); it ticks on `frame_ticks`.
    pub(crate) camera_focus: Vec2,
    pub(crate) camera_speed: f32,
    /// Server-authored assistant/script route. While present, local prediction
    /// and movement packets are disabled; RenderTimeline samples this plan.
    pub(crate) server_motion: Option<xlqy_core::ActorMotionTrack>,
    /// Owner 定身/眩晕 countdown (`m_StateEffect`), observed each frame.
    pub(crate) control: xlqy_core::ControlClock,
    /// Alt+click jump in flight, and a ground point waiting for `DoJump`.
    pub(crate) jump: Option<super::LocalJump>,
    pub(crate) requested_jump: Option<Vec2>,
}
impl Default for Walker {
    fn default() -> Self {
        Self {
            pos: Vec2::ZERO,
            have_pos: false,
            target: None,
            waypoints: Vec::new(),
            route_destination: None,
            pending_source_destination: None,
            last_navigation_request: None,
            route_request: None,
            path_waiting: false,
            pending: None,
            pending_target: None,
            pending_unrouted: false,
            chase_seen_seq: None,
            last_server: Vec2::ZERO,
            last_map: String::new(),
            applied_placement_revision: 0,
            facing: Vec2::new(0.0, 1.0),
            moving: false,
            anim: 0.0,
            act: String::new(),
            act_started_at: 0.0,
            act_until: 0.0,
            last_sent: Vec2::new(-1e9, -1e9),
            view: super::WorldView::default(),
            run_active: false,
            checkpoint_elapsed: 0.0,
            tick_carry: 0.0,
            frame_ticks: 0,
            tick_origin: Vec2::ZERO,
            tick_positions: Vec::new(),
            prev_tick_pos: Vec2::ZERO,
            tick_interpolating: false,
            smooth_camera: Vec2::ZERO,
            smooth_camera_ready: false,
            camera: Vec2::ZERO,
            camera_focus: Vec2::ZERO,
            camera_speed: 2.0,
            server_motion: None,
            control: xlqy_core::ControlClock::default(),
            jump: None,
            requested_jump: None,
        }
    }
}

impl Walker {
    /// Sub-tick visual position for 60/120 Hz rendering.
    ///
    /// Original C++ ran both `KmNpc::OnRun` and `Draw()` on a locked 40 ms
    /// (25 Hz) timer. On 60/120 Hz monitors, moving only on whole 40 ms ticks
    /// creates a 2-3-2-3 cadence judder (frozen frames followed by 8–14 px
    /// jumps). Keeping `pos` at exact 40 ms ticks preserves wire checkpoints,
    /// while interpolating between `prev_tick_pos` and `pos` by
    /// `tick_carry / 0.04` produces smooth continuous motion.
    pub(crate) fn display_pos(&self) -> Vec2 {
        if self.tick_interpolating && self.server_motion.is_none() && self.jump.is_none() {
            let delta = self.pos - self.prev_tick_pos;
            let d2 = delta.length_squared();
            if d2 > 0.01 && d2 <= 64.0 * 64.0 {
                let alpha =
                    (self.tick_carry / (xlqy_core::SOURCE_TICK_MS / 1_000.0)).clamp(0.0, 1.0);
                return self.prev_tick_pos.lerp(self.pos, alpha);
            }
        }
        self.pos
    }

    /// Visual camera centre for 60/120 Hz rendering, smoothed by
    /// `camera_system` when `SmoothScroll` is enabled.
    pub(crate) fn display_camera(&self) -> Vec2 {
        if self.smooth_camera_ready {
            self.smooth_camera
        } else {
            self.camera
        }
    }
}
