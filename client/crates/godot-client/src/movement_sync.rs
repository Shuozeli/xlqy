//! Walking, the map grid and the movement of others.

use std::collections::HashSet;
use std::ops::{Deref, DerefMut};

use glam::Vec2;
use xlqy_core::navigation::source_path::{
    ObstacleClass, SourceObstacleGrid, CELL_HEIGHT, CELL_WIDTH,
};
use xlqy_core::{MapSceneObject, PathResponse, WorldSnapshot};
use xlqy_movement::{MoveCommand, NavGrid, Outbox, RouteWorld, RunContext};

pub use xlqy_core::navigation::pending_action_in_range;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldView {
    zoom: f32,
}

impl Default for WorldView {
    fn default() -> Self {
        Self { zoom: 1.0 }
    }
}

impl WorldView {
    pub fn with_zoom(zoom: f32) -> Self {
        Self {
            zoom: zoom.clamp(0.5, 2.0),
        }
    }

    pub fn zoom(self) -> f32 {
        self.zoom
    }
}

pub struct Walker {
    pub motion: xlqy_movement::Walker,
    pub chase_seen_seq: Option<u64>,
    pub smooth_camera: Vec2,
    pub smooth_camera_ready: bool,
    pub camera: Vec2,
    pub view: WorldView,
    pub camera_focus: Vec2,
    pub camera_speed: f32,
    pub requested_jump: Option<Vec2>,
}

impl Default for Walker {
    fn default() -> Self {
        Self {
            motion: xlqy_movement::Walker::default(),
            chase_seen_seq: None,
            smooth_camera: Vec2::ZERO,
            smooth_camera_ready: false,
            camera: Vec2::ZERO,
            view: WorldView::default(),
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
    pub fn display_camera(&self) -> Vec2 {
        if self.smooth_camera_ready {
            self.smooth_camera
        } else {
            self.camera
        }
    }
}

#[derive(Default)]
pub struct MapGrid {
    pub loaded_for: String,
    pub cell_w: f32,
    pub cell_h: f32,
    pub blocked: HashSet<(i32, i32)>,
    pub fetching: bool,
    pub img: String,
    pub world_w: f32,
    pub world_h: f32,
    pub tile_cols: u32,
    pub tile_rows: u32,
    pub tile_names: Vec<String>,
    pub tile_indices: Vec<u16>,
    pub tile_base: String,
    pub obj_ground: Vec<MapSceneObject>,
    pub obj_scene: Vec<MapSceneObject>,
    pub npc_placements: Vec<xlqy_core::MapNpcPlacement>,
    pub obstacles: Option<SourceObstacleGrid>,
}

impl MapGrid {
    pub fn begin_fetch(&mut self, map: &str) -> bool {
        if map.is_empty() || self.loaded_for == map || self.fetching {
            return false;
        }
        *self = Self {
            fetching: true,
            ..Default::default()
        };
        true
    }

    pub fn apply_resource(&mut self, v: xlqy_core::MapResource, url: impl Fn(&str) -> String) {
        self.cell_w = v.cell_width.max(1.0);
        self.cell_h = v.cell_height.max(1.0);
        self.loaded_for = v.map;
        self.img = url(&v.image);
        self.world_w = v.world_width as f32;
        self.world_h = v.world_height as f32;
        self.tile_cols = v.tile_columns;
        self.tile_rows = v.tile_rows;
        self.tile_base = url(&v.tile_base);
        self.tile_names = v.tile_names;
        self.tile_indices = v.tile_indices;
        self.obj_ground = v.ground_objects;
        self.obj_scene = v.scene_objects;
        self.npc_placements = v.npc_placements;
        self.blocked = v.blocked.into_iter().map(|c| (c.x, c.y)).collect();
        self.obstacles = v.obstacles;
        self.fetching = false;
    }

    pub fn is_blocked(&self, wx: f32, wy: f32) -> bool {
        if self.cell_w <= 0.0 {
            return false;
        }
        let c = (
            (wx / self.cell_w).floor() as i32,
            (wy / self.cell_h).floor() as i32,
        );
        self.blocked.contains(&c)
    }

    /// Source `GetObst`, as the desktop's grid answers it: outside the map
    /// is an obstacle; before the map has loaded, only the server can tell.
    pub fn obstacle_class(&self, x: i32, y: i32) -> ObstacleClass {
        let Some(grid) = &self.obstacles else {
            return ObstacleClass::Passable;
        };
        let col = x.div_euclid(i32::from(CELL_WIDTH)) as isize;
        let row = y.div_euclid(i32::from(CELL_HEIGHT)) as isize;
        grid.cell(col, row).unwrap_or(ObstacleClass::MapObstacle)
    }

    pub fn tile_name(&self, row: u32, column: u32) -> Option<&str> {
        let flat = row.checked_mul(self.tile_cols)?.checked_add(column)?;
        let encoded = *self.tile_indices.get(flat as usize)?;
        encoded
            .checked_sub(1)
            .and_then(|idx| self.tile_names.get(idx as usize))
            .map(String::as_str)
    }
}

impl NavGrid for MapGrid {
    fn loaded_for(&self) -> &str {
        &self.loaded_for
    }
    fn obstacles(&self) -> Option<&SourceObstacleGrid> {
        self.obstacles.as_ref()
    }
    fn cell_size(&self) -> (f32, f32) {
        (self.cell_w, self.cell_h)
    }
    fn is_blocked(&self, x: f32, y: f32) -> bool {
        MapGrid::is_blocked(self, x, y)
    }
}

pub struct StoreWorld;

impl RouteWorld for StoreWorld {
    fn mounted(&self) -> bool {
        crate::FBS_WORLD
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|w| w.char.mount)
    }
}

pub fn local_run_speed(world: Option<&WorldSnapshot>) -> u8 {
    world.map_or(8, |w| w.char.speed.clamp(1, 32) as u8)
}

pub fn current_run_speed() -> u8 {
    local_run_speed(crate::FBS_WORLD.lock().unwrap().as_ref())
}

pub fn run_context() -> RunContext {
    let world = crate::FBS_WORLD.lock().unwrap();
    RunContext {
        speed: local_run_speed(world.as_ref()),
        mounted: world.as_ref().is_some_and(|w| w.char.mount),
    }
}

pub fn send(out: Outbox, mut act: impl FnMut(&str, &str, u64)) {
    for command in out {
        match command {
            MoveCommand::Act {
                action,
                argument,
                index,
            } => act(&action, &argument, index),
            packet => send_packet(packet),
        }
    }
}

pub fn send_packets(out: Outbox) {
    for command in out {
        send_packet(command);
    }
}

fn send_packet(command: MoveCommand) {
    match command {
        MoveCommand::Run {
            x,
            y,
            dest_x,
            dest_y,
            speed,
        } => crate::net::send_run(x, y, dest_x, dest_y, speed),
        MoveCommand::Move { x, y } => crate::net::send_move(x, y),
        MoveCommand::Stand { x, y, direction } => crate::net::send_stand(x, y, direction),
        MoveCommand::RequestPath {
            map,
            start,
            end,
            mounted,
        } => crate::net::fetch_path(&map, start, end, mounted),
        MoveCommand::Act { .. } => {}
    }
}

pub fn request_walk_path(walker: &mut Walker, destination: Vec2) {
    let mut out = Vec::new();
    xlqy_movement::request_walk_path(walker, destination, run_context(), &mut out);
    send_packets(out);
}

pub fn defer_local_run_destination(walker: &mut Walker, destination: Vec2) -> bool {
    xlqy_movement::defer_local_run_destination(walker, destination)
}

pub fn stop_for_action(walker: &mut Walker) {
    let mut out = Vec::new();
    xlqy_movement::stop_for_action(walker, &mut out);
    send_packets(out);
}

pub fn stand_in_place(walker: &mut Walker) -> (u16, u16, u8) {
    let mut out = Vec::new();
    let res = xlqy_movement::stand_in_place(walker, &mut out);
    send_packets(out);
    res
}

pub fn interact_or_request_approach(
    walker: &mut Walker,
    actions: &mut crate::Actions,
    action: &str,
    target_id: &str,
    target: Vec2,
) {
    let mut out = Vec::new();
    xlqy_movement::interact_or_request_approach(
        walker,
        action,
        target_id,
        target,
        run_context(),
        &mut out,
    );
    send(out, |a, arg, idx| actions.push(a, arg, idx));
}

pub fn apply_move_result(walker: &mut Walker, point: (u16, u16), accepted: bool) {
    let mut out = Vec::new();
    xlqy_movement::apply_move_result(walker, point, accepted, &mut out);
    send_packets(out);
}

pub fn apply_path_reply(walker: &mut Walker, grid: &MapGrid, reply: &PathResponse) -> bool {
    let mounted = StoreWorld.mounted();
    xlqy_movement::apply_path_reply(walker, grid, reply, mounted)
}

pub fn source_direction_vector(direction: u8) -> Vec2 {
    match direction % 8 {
        0 => Vec2::new(0.0, 1.0),
        1 => Vec2::new(-1.0, 1.0).normalize(),
        2 => Vec2::new(-1.0, 0.0),
        3 => Vec2::new(-1.0, -1.0).normalize(),
        4 => Vec2::new(0.0, -1.0),
        5 => Vec2::new(1.0, -1.0).normalize(),
        6 => Vec2::new(1.0, 0.0),
        _ => Vec2::new(1.0, 1.0).normalize(),
    }
}

pub use crate::peer_manual_path_impl as peer_manual_path;

#[derive(Default)]
pub struct RemoteMotions(pub xlqy_core::remote_presentation::RemotePresentation);

#[derive(Default)]
pub struct ServerTimeline(pub xlqy_core::ServerTimelineAnchor);
