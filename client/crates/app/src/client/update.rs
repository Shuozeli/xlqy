use xlqy_core::{apply_optimistic_world_event, reduce};

use crate::command::ClientCommand;

use super::{ClientEffect, ClientEvent, ClientState, ServerEvent};

pub fn update(state: &mut ClientState, event: ClientEvent) -> Vec<ClientEffect> {
    match event {
        ClientEvent::Ui(event) => {
            apply_optimistic_world_event(&mut state.world, &event);
            let actions = reduce(&mut state.ui, event);
            xlqy_core::action_feedback::log_chat_notice(&mut state.ui, &mut state.world);
            let effects = actions
                .into_iter()
                .map(|action| match ClientCommand::try_from(action) {
                    Ok(command) => ClientEffect::Send(command),
                    Err(error) => ClientEffect::CommandRejected(error),
                })
                .collect::<Vec<_>>();
            effects
        }
        ClientEvent::Server(ServerEvent::ReplaceWorld(world)) => {
            let item_defs = std::mem::take(&mut state.world.item_defs);
            let skill_defs = std::mem::take(&mut state.world.skill_defs);
            state.world = *world;
            if state.world.item_defs.is_empty() {
                state.world.item_defs = item_defs;
            }
            if state.world.skill_defs.is_empty() {
                state.world.skill_defs = skill_defs;
            }
            Vec::new()
        }
        ClientEvent::Server(ServerEvent::Catalogue {
            item_defs,
            skill_defs,
        }) => {
            state.world.item_defs = item_defs.into();
            state.world.skill_defs = skill_defs.into();
            Vec::new()
        }
        ClientEvent::Server(ServerEvent::Heartbeat { server_time_ms }) => {
            state.last_heartbeat_ms = Some(server_time_ms);
            Vec::new()
        }
        ClientEvent::Connection(connection) => {
            state.connection = connection;
            Vec::new()
        }
    }
}
