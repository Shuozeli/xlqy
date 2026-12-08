//! Source map-object animation clocks, shared by the Bevy client and the
//! native Godot client (`crates/godot-client`, included with `#[path]`).
//!
//! `GameMain.cpp` `KmGame::Activate` runs once per 40 ms source tick and calls
//! `m_Map.m_ObjList.Activate()` before drawing. `KmObjList::Activate`
//! (`blade2/src/KmObjList.cpp:181`) walks the per-tile draw lists in a window
//! around the canvas and calls `KmObj::NextFrame` (`KmObj.cpp:441`) for every
//! object whose `m_DirFrm > 1`. `m_DirFrm` stays 1 until `KmObj::SetRect`
//! runs from the first `KmObj::Draw` that passes `IsInCanvas`, so an object
//! starts animating only after it has been on the canvas once. Each object
//! keeps its own timer/frame; objects outside the window are frozen.
//! Every frame is drawn with `KmImgFile::DrawAlpha` (plain per-pixel alpha),
//! which the exported RGBA PNG frames already encode.
//!
//! This module holds only engine-free state; each client keeps its own image
//! handles and "last loaded frame" fallback on top of it.

use bevy::prelude::{IVec2, Vec2};
use xlqy_core::MapSceneObject;

/// `KmObjList::m_TileW/m_TileH` and the 800x600 `GpCanvas`.
const TILE_W: i32 = 128;
const TILE_H: i32 = 64;
const CANVAS_W: i32 = 800;
const CANVAS_H: i32 = 600;
/// Bound catch-up after a stalled frame; the source drops coalesced
/// `GM_GAME_TIMER` messages instead of replaying them.
const MAX_CATCH_UP_TICKS: u32 = 5;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct ObjectClock {
    pub(crate) timer: i32,
    pub(crate) frame: u16,
    /// `m_DirFrm` has been set by the first on-canvas `SetRect`.
    pub(crate) primed: bool,
}

/// Exact `KmObj::NextFrame`: `if (m_Timer++ > m_Interval)`.
pub(crate) fn next_frame(clock: &mut ObjectClock, frames: u16, interval: i32) {
    let timer = clock.timer;
    clock.timer = clock.timer.saturating_add(1);
    if timer > interval {
        clock.timer = 0;
        clock.frame += 1;
        if clock.frame >= frames {
            clock.frame = 0;
        }
    }
}

/// `KmObjList::Activate` tile window for the map origin `GpMap->m_X/m_Y`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Window {
    origin: IVec2,
    tiles: IVec2,
    /// The `GpCanvas` size in world pixels: 800x600, or the 画面缩放 view.
    canvas: IVec2,
}

impl Window {
    pub(crate) fn new(origin: IVec2, world: Vec2) -> Self {
        Self {
            origin: origin.max(IVec2::ZERO),
            tiles: IVec2::new(world.x as i32 / TILE_W, world.y as i32 / TILE_H),
            canvas: IVec2::new(CANVAS_W, CANVAS_H),
        }
    }

    /// The same window over a zoomed view of `size` world pixels.
    pub(crate) fn with_canvas(self, size: Vec2) -> Self {
        Self {
            canvas: size.ceil().as_ivec2().max(IVec2::new(CANVAS_W, CANVAS_H)),
            ..self
        }
    }

    /// `KmObjList::InsertDrawNode` clamps the anchor into the tile grid.
    fn activates(&self, object: &MapSceneObject) -> bool {
        let x = (object.x / TILE_W).clamp(0, (self.tiles.x - 1).max(0));
        let y = (object.y / TILE_H).clamp(0, (self.tiles.y - 1).max(0));
        let left = self.origin.x / TILE_W;
        let top = self.origin.y / TILE_H;
        let right = self.canvas.x / TILE_W + left;
        let bottom = self.canvas.y / TILE_H + top;
        x >= left - 5 && x < right + 5 && y >= top - 6 && y < bottom + 15
    }

    /// `KmObj::IsInCanvas` against the object's `.obj` rectangle.
    fn in_canvas(&self, object: &MapSceneObject) -> bool {
        let (left, top) = (self.origin.x, self.origin.y);
        object.x1 < left + self.canvas.x
            && object.x2 > left
            && object.y1 < top + self.canvas.y
            && object.y2 > top
    }
}

fn animated(object: &MapSceneObject) -> bool {
    object.frame_count > 1
}

/// One `KmObjList::Activate` pass over one object layer.
pub(crate) fn activate(objects: &[MapSceneObject], clocks: &mut [ObjectClock], window: Window) {
    for (object, clock) in objects.iter().zip(clocks.iter_mut()) {
        if clock.primed && animated(object) && window.activates(object) {
            next_frame(clock, object.frame_count, object.frame_interval);
        }
    }
}

/// The `KmObj::Draw` -> `SetRect` side effect that enables animation.
pub(crate) fn prime(objects: &[MapSceneObject], clocks: &mut [ObjectClock], window: Window) {
    for (object, clock) in objects.iter().zip(clocks.iter_mut()) {
        if !clock.primed && window.in_canvas(object) {
            clock.primed = true;
        }
    }
}

/// Exported frame `frame` of a `_f000.png` sprite.
pub(crate) fn frame_sprite(sprite: &str, frame: u16) -> Option<String> {
    let stem = sprite.strip_suffix("_f000.png")?;
    Some(format!("{stem}_f{frame:03}.png"))
}

/// The sprite to draw for `object` at its current `frame`: frame 0 of a
/// static object, this tick's frame of an animated one (`KmObj::DrawImage`
/// draws `m_Frame + m_Dir * m_DirFrm`, `m_Dir` = 0). The Bevy client keeps
/// separate handle stores for static and animated objects, so only the
/// native client calls this.
#[cfg_attr(not(feature = "godot_host"), allow(dead_code))]
pub(crate) fn object_sprite(object: &MapSceneObject, frame: u16) -> String {
    frame_sprite(&object.sprite, frame)
        .filter(|_| object.frame_count > 1)
        .unwrap_or_else(|| object.sprite.clone())
}

/// Every object clock of the loaded map plus the 40 ms tick accumulator.
#[derive(Clone, Debug, Default)]
pub(crate) struct ObjectClocks {
    map: String,
    ground: Vec<ObjectClock>,
    scene: Vec<ObjectClock>,
    carry: f32,
    ticks: u64,
}

impl ObjectClocks {
    /// `KmGame::LoadMap` rebuilds the object list: every timer/frame is 0.
    /// Returns `true` when the clocks were reset for a new object list.
    fn sync_map(&mut self, map: &str, ground: usize, scene: usize) -> bool {
        if self.map == map && self.ground.len() == ground && self.scene.len() == scene {
            return false;
        }
        *self = Self {
            map: map.to_owned(),
            ground: vec![ObjectClock::default(); ground],
            scene: vec![ObjectClock::default(); scene],
            ..Default::default()
        };
        true
    }

    /// Current frame of `objects[index]` in the ground or scene layer.
    pub(crate) fn frame(&self, ground: bool, index: usize) -> u16 {
        let clocks = if ground { &self.ground } else { &self.scene };
        clocks.get(index).map_or(0, |clock| clock.frame)
    }

    /// Source ticks run since the current map's clocks were built (the Bevy
    /// client ages its frame handles by it).
    #[cfg_attr(feature = "godot_host", allow(dead_code))]
    pub(crate) fn ticks(&self) -> u64 {
        self.ticks
    }

    /// Run the 40 ms source ticks covered by `seconds`, then prime objects
    /// now on the canvas. Returns `true` when a new map reset every clock.
    pub(crate) fn advance(
        &mut self,
        map: &str,
        ground: &[MapSceneObject],
        scene: &[MapSceneObject],
        window: Window,
        seconds: f32,
    ) -> bool {
        let reset = self.sync_map(map, ground.len(), scene.len());
        let tick = xlqy_core::SOURCE_TICK_MS / 1_000.0;
        self.carry = (self.carry + seconds.max(0.0)).min(tick * MAX_CATCH_UP_TICKS as f32);
        while self.carry >= tick {
            self.carry -= tick;
            self.ticks += 1;
            activate(ground, &mut self.ground, window);
            activate(scene, &mut self.scene, window);
        }
        prime(ground, &mut self.ground, window);
        prime(scene, &mut self.scene, window);
        reset
    }
}
