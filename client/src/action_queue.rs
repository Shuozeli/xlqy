//! What the player asked for, until the frame sends it to the server.

use bevy::prelude::Resource;

use crate::runtime::inbox::{PendingActorAction, PENDING_ANIM};

pub(crate) enum QueuedAction {
    Routed(String, String, u64),
    Typed(xlqy_app::ClientCommand),
    NavigateTaskNpc(usize),
    NavigateNpc { name: String, x: i32, y: i32 },
    GoTo(xlqy_core::wayfinding::LinkTarget),
    AppearanceAction(u8),
}

/// Commands awaiting the binary FlatBuffers transport. Legacy UI domains
/// still use the routed tuple; newly migrated domains enqueue typed commands.
#[derive(Resource, Default)]
pub(crate) struct Actions(pub(crate) Vec<QueuedAction>);

impl Actions {
    pub(crate) fn push(&mut self, a: &str, arg: &str, idx: u64) {
        self.0.push(QueuedAction::Routed(a.into(), arg.into(), idx));
    }

    pub(crate) fn push_typed(&mut self, command: xlqy_app::ClientCommand) {
        self.0.push(QueuedAction::Typed(command));
    }

    pub(crate) fn push_task_navigation(&mut self, query_index: usize) {
        self.0.push(QueuedAction::NavigateTaskNpc(query_index));
    }

    pub(crate) fn push_npc_navigation(&mut self, name: String, x: i32, y: i32) {
        self.0.push(QueuedAction::NavigateNpc { name, x, y });
    }

    pub(crate) fn push_appearance_action(&mut self, appearance_action: u8) {
        self.0
            .push(QueuedAction::AppearanceAction(appearance_action));
    }

    /// 打坐. Source DoSit changes the owning actor immediately; the typed
    /// server event then authoritatively confirms the same persistent pose
    /// for this and nearby clients.
    pub(crate) fn push_sit(&mut self) {
        *PENDING_ANIM.lock().unwrap() = Some(PendingActorAction {
            action: "打坐".into(),
            direction: None,
        });
        self.push_typed(xlqy_app::ClientCommand::Sit);
    }

    /// Stop the current attack through the production C2sStand command.
    /// Keeping this on the stand/appearance path preserves the source
    /// position and facing contract instead of inventing a debug-only verb.
    pub(crate) fn push_disengage(&mut self) {
        self.push_appearance_action(0);
    }
}
