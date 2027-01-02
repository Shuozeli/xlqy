use xlqy_app::{SessionEffect, SessionEvent};

use super::{TransportAction, WebClient};

impl WebClient {
    /// Run one event through the shared session state machine and perform
    /// its effects on this page's transport.
    pub(super) fn apply(&mut self, event: SessionEvent) {
        self.revision = self.revision.wrapping_add(1);
        if matches!(
            event,
            SessionEvent::BackToLogin
                | SessionEvent::EnteredGame
                | SessionEvent::LoginFailed(_)
                | SessionEvent::Kicked(_)
                | SessionEvent::LogoutTimedOut
        ) {
            self.reconnect_due_ms = None;
        }
        // 断线续挂 sees the session before and after the event.
        self.follow_assistant();
        for effect in xlqy_app::update_session(&mut self.session, event) {
            self.perform(effect);
        }
        self.follow_assistant();
    }

    pub(super) fn perform(&mut self, effect: SessionEffect) {
        if let Some(frame) = xlqy_wire::session_link::lobby_frame(&effect) {
            self.outbox.push_back(frame);
            return;
        }
        match effect {
            SessionEffect::Connect { .. } => {
                self.reset_connection();
                self.transport.push_back(TransportAction::Open);
            }
            SessionEffect::Disconnect => {
                self.reset_connection();
                self.transport.push_back(TransportAction::Close);
            }
            // Sent above as lobby frames.
            SessionEffect::SelectCharacter(_)
            | SessionEffect::DeleteCharacter(_)
            | SessionEffect::CreateCharacter { .. } => {}
            // 记住登录状态: the page stores the text; a revoke goes out on
            // its own short-lived socket (the game socket may be closing).
            SessionEffect::PersistLogin {
                account,
                character,
                token,
            } => self.login_store.push_back(
                xlqy_app::StoredLogin {
                    account,
                    character,
                    token,
                }
                .encode(),
            ),
            SessionEffect::ForgetLogin { token, revoke } => {
                self.login_store.push_back(String::new());
                if let (true, Some(token)) = (revoke, token) {
                    self.revoke_frames
                        .push_back(engine_wire::envelope::wrap_game(
                            xlqy_wire::resume_link::encode_revoke(&token.0),
                        ));
                }
            }
            SessionEffect::ScheduleReconnect(delay) => {
                self.reconnect_due_ms = Some(self.now_ms + delay.as_millis() as u64);
            }
            // A browser tab has no app window or desktop play mode; the
            // reconnect announcement is already the session status text.
            SessionEffect::CloseApp
            | SessionEffect::Register { .. }
            | SessionEffect::SwitchPlayMode(_)
            | SessionEffect::Announce(_) => {}
        }
    }

    fn reset_connection(&mut self) {
        self.socket_open = false;
        self.reconnect_due_ms = None;
        self.link = Default::default();
        self.outbox.clear();
        self.next_ping_ms = None;
        self.store.clear();
        self.display_names = Default::default();
        self.chat_sequence = 0;
        self.game = Default::default();
    }
}
