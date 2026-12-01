//! The Bevy resource around the shared local-hero movement state.
//!
//! Every movement and cast rule lives in `xlqy_movement` (shared with the web
//! facade); this resource adds only what the Bevy renderer owns: the
//! MoveMap camera, the 画面缩放 view and the pointer's pending jump. The
//! movement fields are reached through `Deref` (`walker.pos`, …).

use std::ops::{Deref, DerefMut};

use bevy::prelude::*;

/// local authoritative player position (world coords) for smooth walking
#[derive(Resource)]
pub(crate) struct Walker {
    /// Prediction, route, Run lifecycle and the local one-shot action.
    pub(crate) motion: xlqy_movement::Walker,
    /// Last `LAST_ACTION_OUTCOME_SEQ` the refused-repeat chase looked at.
    pub(crate) chase_seen_seq: Option<u64>,
    /// Smooth 60/120 Hz visual camera centre updated each display frame.
    /// Until initialized by `camera_system`, [`Walker::display_camera`]
    /// returns `camera`.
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
    /// Alt+click ground point waiting for `DoJump`.
    pub(crate) requested_jump: Option<Vec2>,
}

impl Default for Walker {
    fn default() -> Self {
        Self::from(xlqy_movement::Walker::default())
    }
}

impl From<xlqy_movement::Walker> for Walker {
    fn from(motion: xlqy_movement::Walker) -> Self {
        Self {
            motion,
            chase_seen_seq: None,
            smooth_camera: Vec2::ZERO,
            smooth_camera_ready: false,
            camera: Vec2::ZERO,
            view: super::WorldView::default(),
            camera_focus: Vec2::ZERO,
            camera_speed: 2.0,
            requested_jump: None,
        }
    }
}

impl Deref for Walker {
    type Target = xlqy_movement::Walker;

    fn deref(&self) -> &Self::Target {
        &self.motion
    }
}

impl DerefMut for Walker {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.motion
    }
}

impl Walker {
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
