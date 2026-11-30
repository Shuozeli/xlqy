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
        for effect in xlqy_app::update_session(&mut self.session, event) {
            self.perform(effect);
        }
    }

    pub(super) fn perform(&mut self, effect: SessionEffect) {
        match effect {
            SessionEffect::Connect { .. } => {
                self.reset_connection();
                self.transport.push_back(TransportAction::Open);
            }
            SessionEffect::Disconnect => {
                self.reset_connection();
                self.transport.push_back(TransportAction::Close);
            }
            SessionEffect::SelectCharacter(name) => {
                self.outbox.push_back(xlqy_wire::encode_select_char(&name));
            }
            SessionEffect::CreateCharacter {
                name,
                gender,
                portrait,
                profession,
            } => self.outbox.push_back(xlqy_wire::encode_create_char(
                &name, gender, portrait, profession,
            )),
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
                        .push_back(xlqy_wire::resume_link::encode_revoke(&token.0));
                }
            }
            SessionEffect::ScheduleReconnect(delay) => {
                self.reconnect_due_ms = Some(self.now_ms + delay.as_millis() as u64);
            }
            // A browser tab has no app window or desktop play mode; the
            // reconnect announcement is already the session status text.
            SessionEffect::CloseApp
            | SessionEffect::SwitchPlayMode(_)
            | SessionEffect::Announce(_) => {}
        }
    }

    fn reset_connection(&mut self) {
        self.socket_open = false;
        self.reconnect_due_ms = None;
        self.frames.clear();
        self.outbox.clear();
        self.next_ping_ms = None;
        self.store.clear();
        self.game = Default::default();
    }
}
