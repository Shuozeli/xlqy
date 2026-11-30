//! Plain counters of the resource probe (test-only observability).

use serde::Serialize;

/// ECS and asset-store sizes.
#[derive(Serialize, Default)]
pub(crate) struct ResourceCensus {
    pub entities: usize,
    pub world_visuals: usize,
    pub images: usize,
    pub image_bytes: usize,
    pub atlas_layouts: usize,
    pub fonts: usize,
    pub meshes: usize,
}

/// Lengths of the platform callback inboxes and the authoritative snapshot
/// lists that grow with play time.
#[derive(Serialize, Default)]
pub(crate) struct InboxCensus {
    pub world_entities: usize,
    pub chat_log: usize,
    pub floor_items: usize,
    pub skill_presentations: usize,
    pub map_presentations: usize,
    pub movement_transport: usize,
    pub remote_jumps: usize,
    pub server_times: usize,
    pub moves: usize,
    pub session_events: usize,
    pub ui_commands: usize,
    pub console_commands: usize,
    pub npc_death_lives: usize,
    pub combat_outcomes: usize,
}

impl InboxCensus {
    pub(crate) fn now() -> Self {
        use crate::runtime::inbox as inbox;
        let (world_entities, chat_log, floor_items) = inbox::FBS_WORLD
            .lock()
            .unwrap()
            .as_ref()
            .map_or((0, 0, 0), |world| {
                let floor = world.entities.iter().filter(|e| e.kind == "item").count();
                (world.entities.len(), world.chat_log.len(), floor)
            });
        Self {
            world_entities,
            chat_log,
            floor_items,
            skill_presentations: inbox::SKILL_PRESENTATION_INBOX.lock().unwrap().len(),
            map_presentations: inbox::MAP_PRESENTATION_INBOX.lock().unwrap().len(),
            movement_transport: inbox::MOVEMENT_TRANSPORT_INBOX.lock().unwrap().len(),
            remote_jumps: inbox::REMOTE_JUMP_INBOX.lock().unwrap().len(),
            server_times: inbox::SERVER_TIME_INBOX.lock().unwrap().len(),
            moves: inbox::MOVE_INBOX.lock().unwrap().len(),
            session_events: inbox::SESSION_INBOX.lock().unwrap().len(),
            ui_commands: inbox::UI_INBOX.lock().unwrap().len(),
            console_commands: inbox::CMDS.lock().unwrap().len(),
            npc_death_lives: inbox::NPC_DEATH_LIFE.lock().unwrap().len(),
            combat_outcomes: inbox::COMBAT_OUTCOME_INBOX.lock().unwrap().len(),
        }
    }
}
