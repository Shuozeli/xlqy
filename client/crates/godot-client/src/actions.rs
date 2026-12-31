//! What goes to the server at the end of the frame.

use crate::{movement_sync, ui};

pub fn peer_manual_run_event(
    world: &ui::WorldSnapshot,
    actor_id: &str,
    destination: ui::MapCoord,
    speed: u8,
) -> Option<movement_sync::peer_manual_path::PeerManualEvent> {
    movement_sync::peer_manual_path::run_event(world, actor_id, destination, speed)
}

pub fn peer_manual_stand_event(
    world: &ui::WorldSnapshot,
    actor_id: &str,
    position: ui::MapCoord,
) -> Option<movement_sync::peer_manual_path::PeerManualEvent> {
    movement_sync::peer_manual_path::stand_event(world, actor_id, position)
}

pub(crate) enum QueuedAction {
    Routed(String, String, u64),
    Typed(xlqy_app::ClientCommand),
    NavigateTaskNpc(usize),
    NavigateNpc { name: String, x: i32, y: i32 },
    AppearanceAction(u8),
}

#[derive(Default)]
pub struct Actions(pub(crate) Vec<QueuedAction>);

impl Actions {
    pub fn push(&mut self, a: &str, arg: &str, idx: u64) {
        self.0.push(QueuedAction::Routed(a.into(), arg.into(), idx));
    }

    pub fn push_typed(&mut self, command: xlqy_app::ClientCommand) {
        self.0.push(QueuedAction::Typed(command));
    }

    pub fn push_task_navigation(&mut self, query_index: usize) {
        self.0.push(QueuedAction::NavigateTaskNpc(query_index));
    }

    pub fn push_npc_navigation(&mut self, name: String, x: i32, y: i32) {
        self.0.push(QueuedAction::NavigateNpc { name, x, y });
    }

    pub fn push_appearance_action(&mut self, appearance_action: u8) {
        self.0
            .push(QueuedAction::AppearanceAction(appearance_action));
    }

    pub fn push_disengage(&mut self) {
        self.push_appearance_action(0);
    }
}
