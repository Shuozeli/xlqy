//! Ground-click destination marker.
//!
//! Source `KmGame::SetMousePos` (GameMain.cpp:4247) spawns the magic
//! `\Skill\效果\界面\001.txt` at the snapped click cell for every ground left
//! click: `运动=16` (MOVE_REGION -> MAGIC_FIXED), no sound, image
//! `\Face\目标选定1.Img`. `KmMagic::OnFixed` plays the send image once and
//! deletes itself when the frame wraps, so each marker is a one-shot that
//! ends after its ninth frame. A new click spawns another marker; earlier ones
//! keep playing to their own end.

use bevy::{prelude::*, sprite::Anchor};

use crate::game_render::WorldVisualRegistry;

/// the click-marker export manifest (`markers[ground-click]`).
pub(crate) const FRAME_COUNT: u64 = 9;
pub(crate) const FRAME_MS: u64 = 80;
pub(crate) const WIDTH: f32 = 300.0;
pub(crate) const HEIGHT: f32 = 300.0;
pub(crate) const CENTER_X: f32 = 149.0;
pub(crate) const CENTER_Y: f32 = 178.0;
/// Above the map plane (-800) and ground objects (-700 + index * 0.01), below
/// the shared actor/scene painter order (>= 0): the ring lies on the ground.
const DEPTH: f32 = -10.0;
/// Rapid clicking cannot grow the list without bound.
const MAX_ACTIVE: usize = 8;

pub(crate) fn frame_path(frame: u64) -> String {
    format!("assets/ui/click-marker/target-select_f{frame:03}.png")
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ClickMarkerInstance {
    pub point: Vec2,
    pub started_at_ms: u64,
}

#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct ClickMarker {
    active: Vec<ClickMarkerInstance>,
}

impl ClickMarker {
    /// One new marker pinned at a snapped ground click (world pixels).
    pub fn spawn(&mut self, point: Vec2, now_ms: u64) {
        self.active.push(ClickMarkerInstance {
            point,
            started_at_ms: now_ms,
        });
        if self.active.len() > MAX_ACTIVE {
            let excess = self.active.len() - MAX_ACTIVE;
            self.active.drain(..excess);
        }
    }

    /// Visible markers and the frame each one shows at `now_ms`; finished
    /// markers are not returned.
    pub(crate) fn frames(&self, now_ms: u64) -> Vec<(ClickMarkerInstance, u64)> {
        self.active
            .iter()
            .filter_map(|marker| {
                let frame = now_ms.saturating_sub(marker.started_at_ms) / FRAME_MS;
                (frame < FRAME_COUNT).then_some((*marker, frame))
            })
            .collect()
    }

    /// Drop markers whose last frame has ended.
    pub fn retire(&mut self, now_ms: u64) {
        self.active
            .retain(|marker| now_ms.saturating_sub(marker.started_at_ms) < FRAME_COUNT * FRAME_MS);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.active.is_empty()
    }
}

/// `KmImgFile::DrawAlpha` places the image centre on the point.
pub(crate) fn anchor() -> Anchor {
    Anchor(Vec2::new(CENTER_X / WIDTH - 0.5, 0.5 - CENTER_Y / HEIGHT))
}

pub(crate) fn draw(
    commands: &mut Commands,
    assets: &AssetServer,
    marker: &ClickMarker,
    camera: Vec2,
    scale: f32,
    now_ms: u64,
    registry: &mut WorldVisualRegistry,
) {
    for (index, (instance, frame)) in marker.frames(now_ms).into_iter().enumerate() {
        let image = registry.image(assets, crate::static_asset_url(&frame_path(frame)));
        let x = (instance.point.x - camera.x) * scale;
        let y = -(instance.point.y - camera.y) * scale;
        let key = format!("vfx.click-marker.{}", instance.started_at_ms);
        registry.upsert(
            commands,
            key.clone(),
            (
                Name::new(key),
                Sprite {
                    image,
                    custom_size: Some(Vec2::new(WIDTH, HEIGHT) * scale),
                    ..default()
                },
                anchor(),
                Transform::from_xyz(x, y, DEPTH + index as f32 * 0.001),
            ),
        );
    }
}

/// Ground position of the locked combat/interaction target (`GpSpc->m_Npc`)
/// when it is present and alive on the current map (`GameMain.cpp:78-256`).
pub(crate) fn locked_target_ground_position(
    world: &crate::ui::WorldSnapshot,
    positions: &[xlqy_core::RemoteMotionPoint],
    entity_lifts: &[i32],
    locked_target_id: Option<&str>,
) -> Option<Vec2> {
    let target_id = locked_target_id?;
    let index = world
        .entities
        .iter()
        .position(|entity| entity.id == target_id)?;
    let entity = &world.entities[index];
    if entity.state == 8
        || entity.kind == "corpse"
        || xlqy_core::entity_is_stealthed_from_viewer(
            world,
            entity,
            world.control.find_hide_seconds > 0,
        )
    {
        return None;
    }
    let point = positions.get(index)?;
    let lift = entity_lifts.get(index).copied().unwrap_or(0) as f32;
    Some(Vec2::new(point.x, point.y + lift))
}

/// Persistent animated ground ring under the locked target (`GpSpc->m_Npc`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_target_ring(
    commands: &mut Commands,
    assets: &AssetServer,
    point: Option<Vec2>,
    camera: Vec2,
    scale: f32,
    now_ms: u64,
    registry: &mut WorldVisualRegistry,
) {
    let Some(point) = point else {
        return;
    };
    let frame = (now_ms / FRAME_MS) % FRAME_COUNT;
    let image = registry.image(assets, crate::static_asset_url(&frame_path(frame)));
    let x = (point.x - camera.x) * scale;
    let y = -(point.y - camera.y) * scale;
    let key = "vfx.target-ring";
    registry.upsert(
        commands,
        key.to_owned(),
        (
            Name::new(key),
            Sprite {
                image,
                custom_size: Some(Vec2::new(WIDTH, HEIGHT) * scale),
                ..default()
            },
            anchor(),
            Transform::from_xyz(x, y, DEPTH - 0.5),
        ),
    );
}

/// Retire finished markers once per frame.
pub fn retire_click_markers(timeline: Res<crate::clock::RenderTimeline>, mut marker: ResMut<ClickMarker>) {
    if marker.is_empty() {
        return;
    }
    let now_ms = (timeline.now_seconds() * 1_000.0).round().max(0.0) as u64;
    marker.retire(now_ms);
}
