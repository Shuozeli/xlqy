use xlqy_app::SessionEvent;
use xlqy_wire::{session_link, S2cKind};

use super::{TransportAction, WebClient};

impl WebClient {
    /// The socket opened: log in as the web client.
    pub fn on_open(&mut self) {
        // Every server since 0.8.26 speaks the engine envelope; one that
        // chose no subprotocol is older and is refused before the login.
        if std::mem::take(&mut self.server_without_envelope) {
            self.transport.push_back(TransportAction::Close);
            self.apply(SessionEvent::ConnectionLost);
            return;
        }
        self.socket_open = true;
        let hash = self.install_catalogue();
        // The automatic reconnect logs in with its in-memory resume token.
        if let Some(token) = &self.session.resume_token {
            self.outbox
                .push_back(xlqy_wire::resume_link::encode_resume_with_catalogue(
                    &token.0,
                    xlqy_wire::LOGIN_VERSION,
                    xlqy_core::OnlineClient::Web,
                    self.locale,
                    hash,
                ));
            return;
        }
        self.outbox
            .push_back(xlqy_wire::i18n_link::encode_login_with_catalogue(
                &self.session.account,
                &self.session.password,
                xlqy_wire::LOGIN_VERSION,
                xlqy_core::OnlineClient::Web,
                self.locale,
                hash,
            ));
    }

    /// The socket closed or failed.
    pub fn on_close(&mut self) {
        self.link = Default::default();
        self.server_without_envelope = false;
        self.engine_replies.clear();
        let was_open = std::mem::replace(&mut self.socket_open, false);
        let connecting = self.session.screen == xlqy_app::SessionScreen::Connecting;
        if was_open || connecting {
            self.apply(SessionEvent::ConnectionInterrupted);
        }
    }

    /// One binary WebSocket message (one or more size-prefixed frames).
    pub fn on_message(&mut self, bytes: &[u8]) {
        // The engine link reassembles the frames and unwraps the envelope;
        // one game write may be a batch. A corrupt stream cannot be
        // resynchronised: drop it.
        let Ok(received) = self.link.receive(bytes) else {
            self.rejected_frames += 1;
            self.apply(SessionEvent::ConnectionInterrupted);
            return;
        };
        for item in received {
            let write = match item {
                engine_wire::link::Received::Game(write) => write,
                engine_wire::link::Received::Reply(reply) => {
                    self.engine_replies.push_back(reply);
                    continue;
                }
            };
            let Some(game_frames) = xlqy_wire::split_frames(&write) else {
                self.rejected_frames += 1;
                self.apply(SessionEvent::ConnectionInterrupted);
                return;
            };
            for frame in game_frames {
                self.receive_server_frame(frame);
            }
        }
    }

    /// One complete size-prefixed game frame.
    fn receive_server_frame(&mut self, frame: &[u8]) {
        if let Some(event) = xlqy_wire::resume_link::session_event_of_frame(frame) {
            self.apply(event);
            return;
        }
        match xlqy_wire::decode_s2c(frame) {
            S2cKind::Other(kind) if xlqy_wire::is_v3_kind(kind) => {
                self.receive_v3_frame(frame);
            }
            S2cKind::Other(kind) if xlqy_wire::is_feedback_kind(kind) => {
                self.receive_feedback_frame(frame);
            }
            S2cKind::Other(kind) if xlqy_wire::is_player_log_kind(kind) => {
                self.receive_log_frame(frame);
            }
            S2cKind::Other(kind) if xlqy_wire::is_welfare_kind(kind) => {
                self.receive_welfare_frame(frame);
            }
            S2cKind::Other(kind) if xlqy_wire::is_mailbox_kind(kind) => {
                self.receive_mailbox_frame(frame);
            }
            S2cKind::Other(kind) if xlqy_wire::is_stage_clear_kind(kind) => {
                self.receive_stage_clear_frame(frame);
            }
            S2cKind::Other(kind) if xlqy_wire::is_afk_kind(kind) => {
                self.receive_afk_frame(frame);
            }
            S2cKind::Other(kind) if xlqy_wire::is_npc_task_marks_kind(kind) => {
                self.receive_npc_task_marks_frame(frame);
            }
            kind @ S2cKind::Catalogue(..) => {
                self.remember_catalogue(frame);
                let names = xlqy_wire::i18n_link::display_names_of_frame(frame);
                self.display_names = names.unwrap_or_default();
                self.receive_frame(kind);
            }
            kind => self.receive_frame(kind),
        }
    }

    pub(crate) fn receive_frame(&mut self, kind: S2cKind) {
        if matches!(kind, S2cKind::Invalid(_)) {
            self.rejected_frames += 1;
            return;
        }
        if let Some(event) = session_link::session_event(&kind) {
            self.apply(event);
            return;
        }
        self.revision = self.revision.wrapping_add(1);
        // Accepted MoveResult checkpoints leave the world placement behind,
        // so the navigator ignores an unchanged one; an explicit map entry
        // or teleport must still be adopted when it lands on that point.
        if kind.is_placement() {
            if self.store.world().is_some_and(|world| kind.is_stale_placement(&world.char.map)) {
                return;
            }
            self.game.navigator.expect_placement();
            self.hero_expect_placement();
        }
        let Some(kind) = self.receive_game_frame(kind) else {
            return;
        };
        if let S2cKind::Chat(line) = &kind {
            if xlqy_core::chat_route(line.channel).is_some() {
                self.chat_sequence = self.chat_sequence.wrapping_add(1);
            }
        }
        let baseline = self.store.receive(kind).is_some();
        if baseline {
            self.hero_expect_placement();
            self.apply(SessionEvent::EnteredGame);
        }
        self.observe_world();
        // An inventory frame while an equipment window is open asks the
        // server for a fresh preview, like the graphical client's
        // `send_refresh` after every frame.
        for command in self.store.take_equipment_refreshes() {
            self.send_command(&command);
        }
        let (enhance, craft) = self.store.take_prompts();
        if let Some(prompt) = enhance {
            self.game.enhance_prompt = Some(prompt);
            self.revision = self.revision.wrapping_add(1);
        }
        if let Some(prompt) = craft {
            self.game.craft_prompt = Some(prompt);
            self.revision = self.revision.wrapping_add(1);
        }
    }
}
