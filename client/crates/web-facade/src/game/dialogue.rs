//! NPC dialogue replies and 挂机 start/stop through the shared builders.

use crate::WebClient;

/// A reply to the open dialogue node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogueAction {
    /// 继续 (no choices) or choose `index`.
    Say {
        index: u32,
    },
    Input(String),
    Cancel,
    /// 结束对话: on a text line the shared reply is Continue (the source Talk
    /// ends when clicked through); informational text closes locally.
    Close,
}

impl WebClient {
    pub(crate) fn dialogue_action(&mut self, action: DialogueAction) {
        // 结束对话 on text the server is not waiting on closes it here.
        if action == DialogueAction::Close && self.store.dismiss_dialogue() {
            self.revision = self.revision.wrapping_add(1);
            return;
        }
        let convo = self.world().and_then(|world| world.convo.as_ref());
        let reply = match &action {
            DialogueAction::Say { index } => {
                xlqy_app::dialogue_response(convo, "say", "", u64::from(*index))
            }
            DialogueAction::Input(text) => {
                xlqy_app::dialogue_response(convo, "dialogue-input", text, 0)
            }
            DialogueAction::Cancel => xlqy_app::dialogue_response(convo, "dialogue-cancel", "", 0),
            DialogueAction::Close => xlqy_app::dialogue_response(convo, "endtalk", "", 0),
        };
        match reply {
            Ok(command) => self.send_command(&command),
            Err(_) => self.game.notice(xlqy_core::tr!("对话已经结束")),
        }
        self.revision = self.revision.wrapping_add(1);
    }

    /// 挂机 is running on the server (仙侣助手 checkbox).
    pub fn assistant_running(&self) -> bool {
        self.game
            .assistant
            .as_ref()
            .is_some_and(|state| state.run_checkbox_checked)
    }

    /// 开始挂机 / 停止挂机 with the same revision guards as the desktop.
    pub(crate) fn assistant_toggle(&mut self, start: bool) {
        let Some(state) = self.game.assistant.clone() else {
            self.game.notice(xlqy_core::tr!("仙侣助手尚未同步，请稍候"));
            return;
        };
        self.game.assistant_request_id = self.game.assistant_request_id.wrapping_add(1);
        let request_id = self.game.assistant_request_id;
        let frame = match (start, state.run_checkbox_checked) {
            (true, false) => {
                if self.game.navigator.is_active() {
                    self.stop_travel();
                }
                xlqy_wire::encode_assistant_start(
                    request_id,
                    state.runtime_revision,
                    state.config_revision,
                )
            }
            (false, true) => {
                xlqy_wire::encode_assistant_stop(request_id, state.run_id, state.runtime_revision)
            }
            _ => return,
        };
        self.outbox.push_back(frame);
        self.revision = self.revision.wrapping_add(1);
    }
}
