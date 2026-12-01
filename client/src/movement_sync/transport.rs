//! ECS glue between the shared walker (`xlqy_movement`) and this client: its
//! ordered commands leave over the game socket (or the local action queue),
//! and its world and grid questions read the authoritative world store.

use xlqy_core::navigation::source_path::{SourceObstacleGrid, SourceOccupancy};
use xlqy_movement::{MoveCommand, NavGrid, Outbox, RouteWorld, RunContext};

use super::MapGrid;
use crate::runtime::inbox::FBS_WORLD;
use crate::net;

/// Send movement packets in order. A local action (`Act`) goes to `act`
/// (the frame's action queue).
pub(crate) fn send(out: Outbox, mut act: impl FnMut(&str, &str, u64)) {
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

/// Send movement packets of a call that never completes an interaction.
pub(crate) fn send_packets(out: Outbox) {
    for command in out {
        debug_assert!(!matches!(command, MoveCommand::Act { .. }), "{command:?}");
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
        } => net::send_run(x, y, dest_x, dest_y, speed),
        MoveCommand::Move { x, y } => net::send_move(x, y),
        MoveCommand::Stand { x, y, direction } => net::send_stand(x, y, direction),
        MoveCommand::RequestPath {
            map,
            start,
            end,
            mounted,
        } => net::fetch_path(&map, start, end, mounted),
        MoveCommand::Act { .. } => {}
    }
}

/// The authoritative world store as the walker's world.
pub(crate) struct StoreWorld;

impl RouteWorld for StoreWorld {
    fn mounted(&self) -> bool {
        FBS_WORLD
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|world| world.char.mount)
    }

    fn occupancy(&self) -> SourceOccupancy {
        FBS_WORLD
            .lock()
            .unwrap()
            .as_ref()
            .map(xlqy_movement::world_occupancy)
            .unwrap_or_default()
    }
}

/// A DoRun's speed and mount as the store holds them now.
pub(crate) fn run_context() -> RunContext {
    let world = FBS_WORLD.lock().unwrap();
    RunContext {
        speed: super::local_run_speed(world.as_ref()),
        mounted: world.as_ref().is_some_and(|world| world.char.mount),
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
