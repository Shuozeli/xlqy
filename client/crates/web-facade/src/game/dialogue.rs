//! NPC dialogue replies and 挂机 start/stop through the shared builders.

use xlqy_app::AssistantOrder;

use crate::WebClient;

/// `AssistantPhase` wire values a 开始挂机 is accepted from.
const ASSISTANT_PHASE_IDLE: u8 = 0;
const ASSISTANT_PHASE_EXCHANGING: u8 = 12;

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

    /// The game state (and its assistant status) is reset with every
    /// connection, so a missing status is "not synchronized", not "stopped".
    fn assistant_resume_view(&self) -> xlqy_app::AssistantResumeView {
        match self.game.assistant.as_ref() {
            Some(state) => xlqy_app::AssistantResumeView {
                synchronized: true,
                running: state.run_checkbox_checked,
                // Idle, or an exchange the start switches back to normal.
                can_start: !state.run_checkbox_checked
                    && matches!(state.phase, ASSISTANT_PHASE_IDLE | ASSISTANT_PHASE_EXCHANGING),
                saving: self.game.assistant_editor.saving,
                revision: state.runtime_revision,
            },
            None => xlqy_app::AssistantResumeView::default(),
        }
    }

    /// 开始挂机 / 停止挂机 by the player. A stop holds from here on, also
    /// when the connection drops before the server has it.
    pub(crate) fn assistant_toggle(&mut self, start: bool) {
        let editor = &self.game.assistant_editor;
        if start && (editor.saving || editor.dirty || editor.conflict) {
            self.game
                .notice(xlqy_core::tr!("请先保存或放弃挂机设置的更改，再开始挂机"));
            self.revision = self.revision.wrapping_add(1);
            return;
        }
        if self.game.assistant.is_none() && self.assistant_resume.asked() == Default::default() {
            self.game.notice(xlqy_core::tr!("仙侣助手尚未同步，请稍候"));
            return;
        }
        let view = self.assistant_resume_view();
        self.assistant_resume.press(start, &self.session, view);
        self.follow_assistant();
    }

    /// Send what the player asked for or, after a reconnect, start the run
    /// the dropped connection interrupted (`xlqy_app::AssistantResume`).
    pub(crate) fn follow_assistant(&mut self) {
        let view = self.assistant_resume_view();
        if let Some(order) = self.assistant_resume.follow(&self.session, view) {
            self.order_assistant(order);
        }
    }

    /// With the same revision guards as the desktop.
    fn order_assistant(&mut self, order: AssistantOrder) {
        let Some(state) = self.game.assistant.clone() else {
            return;
        };
        self.game.assistant_request_id = self.game.assistant_request_id.wrapping_add(1);
        let request_id = self.game.assistant_request_id;
        self.assistant_resume.sent(request_id);
        let frame = match order {
            AssistantOrder::Start => {
                if self.game.navigator.is_active() {
                    self.stop_travel();
                }
                xlqy_wire::encode_assistant_start(
                    request_id,
                    state.runtime_revision,
                    state.config_revision,
                )
            }
            AssistantOrder::Stop => {
                xlqy_wire::encode_assistant_stop(request_id, state.run_id, state.runtime_revision)
            }
        };
        self.outbox.push_back(frame);
        self.revision = self.revision.wrapping_add(1);
    }
}
