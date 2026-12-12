//! Held left button / always-run follow.
//!
//! Source `KmGame::OnMouseDown` (GameMain.cpp:563-578) records `m_Button`
//! and clears `m_AlwaysRun` and `m_MouseTime` on every game-layer press; an
//! entity click or a consumed UI click resets `m_Button` to -1, and
//! `OnMouseUp` resets it too. `OnTimerEvent` (2453-2482) runs every 12 ticks
//! (480 ms): shop/storage/stall-buying/own-vending clear both flags; while
//! `m_Button == mbLeft || m_AlwaysRun` it issues `DoCommand(NPC_RUN)` to the
//! raw (unsnapped) pointer world point, and after more than three repeats
//! sets `m_AlwaysRun`, so the hero keeps following after release. The `X`
//! key toggles `m_AlwaysRun` (GameMain.cpp:454-459). Repeats never spawn the
//! click marker; `DoRun` keeps the current path and updates the destination,
//! which `crate::request_walk_path` already implements.
//!
//! One addition: a mount reaches a pointer closer than 480 ms of running
//! before the next repeat, so the follow also repeats when the Run enters
//! its last leg. Otherwise the rider runs, stands and runs again.

use bevy::prelude::*;

use crate::movement_sync::{MapGrid, WorldView};
use crate::{game_ui::root::logical_scale, screen_ui::ScreenInputCapture, ui, Walker};

/// `m_EventTimer % 12` at the 40 ms source timer.
pub(crate) const REPEAT_MS: u64 = 480;
/// `if (++m_MouseTime > 3) m_AlwaysRun = TRUE`.
const ALWAYS_RUN_AFTER: u32 = 3;

#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct HeldRun {
    held: bool,
    always_run: bool,
    next_ms: u64,
    repeats: u32,
    /// Last pointer offset from the camera, in source pixels (`m_MouseX/Y`).
    offset: Vec2,
}

/// What the timer sees when a repeat is due.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FollowGate {
    /// Shop, storage, a viewed stall or the player's own stall is active.
    pub trading: bool,
    /// A modal, conversation or captured screen UI owns the pointer.
    pub blocked: bool,
}

impl HeldRun {
    /// Every game-layer mouse press: `m_AlwaysRun = FALSE; m_MouseTime = 0`.
    pub fn press(&mut self) {
        self.held = false;
        self.always_run = false;
        self.repeats = 0;
    }

    /// A ground left click that issued a run keeps `m_Button == mbLeft`.
    pub fn start(&mut self, now_ms: u64, offset: Vec2) {
        self.held = true;
        self.next_ms = now_ms + REPEAT_MS;
        self.offset = offset;
    }

    /// `OnMouseUp` resets `m_Button`; always-run keeps following.
    pub fn release(&mut self) {
        self.held = false;
    }

    /// Source `X`: toggles `m_AlwaysRun`; the next timer pass follows.
    pub fn toggle_always_run(&mut self) {
        self.always_run = !self.always_run;
        if self.always_run {
            self.next_ms = 0;
        }
    }

    pub fn following(&self) -> bool {
        self.held || self.always_run
    }

    #[cfg(test)]
    pub(crate) fn always_run(&self) -> bool {
        self.always_run
    }

    pub fn set_offset(&mut self, offset: Vec2) {
        self.offset = offset;
    }

    pub(crate) fn due(&self, now_ms: u64) -> bool {
        self.following() && now_ms >= self.next_ms
    }

    /// One timer pass; returns the pointer offset to run toward.
    pub(crate) fn tick(&mut self, now_ms: u64, gate: FollowGate) -> Option<Vec2> {
        if !self.due(now_ms) {
            return None;
        }
        if gate.trading {
            self.held = false;
            self.always_run = false;
            return None;
        }
        self.next_ms = now_ms + REPEAT_MS;
        if gate.blocked {
            return None;
        }
        self.repeats += 1;
        if self.repeats > ALWAYS_RUN_AFTER {
            self.always_run = true;
        }
        Some(self.offset)
    }
}

impl HeldRun {
    /// The pointer offset to run toward now: at a timer pass, or as soon as
    /// the current Run is `ending` (its last leg). The latter is not a timer
    /// pass: it neither moves the timer nor counts toward always-run.
    pub(crate) fn repeat(
        &mut self,
        now_ms: u64,
        ending: bool,
        gate: impl FnOnce() -> FollowGate,
    ) -> Option<Vec2> {
        if self.due(now_ms) {
            return self.tick(now_ms, gate());
        }
        if !ending || !self.following() {
            return None;
        }
        let gate = gate();
        (!gate.trading && !gate.blocked).then_some(self.offset)
    }
}

/// Window cursor -> offset from the camera centre in world pixels, clamped
/// to the 800x600 source canvas like `m_MouseX/Y`, then 画面缩放-unzoomed.
pub(crate) fn pointer_offset(window: &Window, cursor: Vec2, view: WorldView) -> Vec2 {
    let scale = logical_scale(window.width(), window.height());
    let screen = Vec2::new(
        cursor.x - window.width() * 0.5,
        cursor.y - window.height() * 0.5,
    );
    view.clamped_screen_offset_to_world(scale, screen, Vec2::new(399.0, 299.0))
}

/// The view centre a repeat measures the pointer from. A running hero takes
/// the new destination at its next path point, with the view over that point:
/// measured from the view now, a pointer near a mounted hero is already
/// behind it there, and the run stops.
pub(crate) fn follow_centre(walker: &Walker, grid: &MapGrid) -> Vec2 {
    match walker.target {
        Some(next) if walker.run_active => {
            walker.view.camera_center(next, grid.world_w, grid.world_h)
        }
        _ => walker.display_camera(),
    }
}

pub fn follow_held_pointer(
    mouse: Res<ButtonInput<MouseButton>>,
    capture: Res<ScreenInputCapture>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    timeline: Res<crate::clock::RenderTimeline>,
    model: Res<ui::UiRes>,
    grid: Res<MapGrid>,
    mut walker: ResMut<Walker>,
    mut held: ResMut<HeldRun>,
) {
    if !held.following() {
        return;
    }
    if held.held && !mouse.pressed(MouseButton::Left) {
        held.release();
        if !held.following() {
            return;
        }
    }
    let mut over_screen_ui = false;
    if let Some((window, cursor)) = windows
        .single()
        .ok()
        .and_then(|window| window.cursor_position().map(|cursor| (window, cursor)))
    {
        over_screen_ui = capture.contains_point(cursor.x, cursor.y);
        if !over_screen_ui {
            held.set_offset(pointer_offset(window, cursor, walker.view));
        }
    }
    let now_ms = (timeline.now_seconds() * 1_000.0).round().max(0.0) as u64;
    let ending = walker.run_is_ending();
    let offset = held.repeat(now_ms, ending, || {
        let (on_sale, conversation) = crate::FBS_WORLD
            .lock()
            .unwrap()
            .as_ref()
            .map_or((false, false), |world| {
                (world.on_sale, world.convo.is_some())
            });
        let model = &model.0;
        FollowGate {
            trading: on_sale
                || [
                    ui::WindowId::Shop,
                    ui::WindowId::Storage,
                    ui::WindowId::VendingBuyer,
                ]
                .into_iter()
                .any(|window| model.is_open(window)),
            blocked: over_screen_ui || conversation || model.modal.is_some(),
        }
    });
    if let Some(offset) = offset {
        let destination = follow_centre(&walker, &grid) + offset;
        crate::request_walk_path(&mut walker, destination);
    }
}
