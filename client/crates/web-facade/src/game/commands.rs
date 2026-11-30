//! Typed commands → FlatBuffers frames on the page's socket.

use xlqy_app::ClientCommand;
use xlqy_core::navigation::NavCommand;

use crate::WebClient;

impl WebClient {
    pub(crate) fn send_command(&mut self, command: &ClientCommand) {
        self.outbox
            .push_back(xlqy_wire::encode_client_command(command));
    }

    pub(crate) fn send_navigation(&mut self, commands: Vec<NavCommand>) {
        let mounted = self.world().is_some_and(|world| world.char.mount);
        for command in commands {
            let frame = match command {
                NavCommand::RequestPath {
                    request_id,
                    map,
                    start,
                    end,
                } => xlqy_wire::encode_path_request(request_id, &map, start, end, mounted, false),
                NavCommand::Run {
                    x,
                    y,
                    dest_x,
                    dest_y,
                    speed,
                } => xlqy_wire::encode_run(x, y, dest_x, dest_y, speed),
                NavCommand::Move { x, y } => xlqy_wire::encode_move(x, y),
                NavCommand::Stand { x, y, direction } => {
                    xlqy_wire::encode_stand(x, y, direction, 0, "")
                }
                NavCommand::Interact { action, target_id } if action == "talk" => {
                    xlqy_wire::encode_client_command(&ClientCommand::TalkToNpc {
                        npc_id: target_id,
                    })
                }
                // The text client only approaches NPCs to talk.
                NavCommand::Interact { .. } => continue,
            };
            self.outbox.push_back(frame);
        }
    }
}
