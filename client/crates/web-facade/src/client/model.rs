use std::collections::VecDeque;

use xlqy_app::{SessionEvent, SessionState};
use xlqy_wire::session_link::WorldStore;

use super::{TransportAction, WebUiEvent};
use crate::frames::SocketLink;
use crate::game::GameState;

/// Latency probe cadence; also keeps the server's 300 s idle guard happy.
pub const PING_INTERVAL_MS: u64 = 60_000;

/// One web game session: shared session state machine + world store.
#[derive(Debug, Default)]
pub struct WebClient {
    pub(crate) session: SessionState,
    pub(crate) store: WorldStore,
    /// The socket's engine link: reassembly and the agreed protocol.
    pub(crate) link: SocketLink,
    /// The open socket's server agreed to no engine envelope (0.8.25 and
    /// older): [`Self::on_open`] refuses it.
    pub(crate) server_without_envelope: bool,
    pub(crate) outbox: VecDeque<Vec<u8>>,
    pub(crate) transport: VecDeque<TransportAction>,
    pub(crate) socket_open: bool,
    pub(crate) now_ms: u64,
    pub(crate) reconnect_due_ms: Option<u64>,
    pub(crate) next_ping_ms: Option<u64>,
    pub(crate) ping_nonce: u32,
    pub(crate) rejected_frames: u32,
    pub(crate) revision: u32,
    pub(crate) game: GameState,
    /// The next socket open sends `C2sRegister` instead of `C2sLogin`.
    pub(crate) register_pending: bool,
    /// Display language sent at login (i18n; chosen on the login page).
    pub(crate) locale: xlqy_core::i18n::Locale,
    /// 记住登录状态 writes for the page: the encoded `StoredLogin` to keep,
    /// or an empty string to delete it.
    pub(crate) login_store: VecDeque<String>,
    /// `C2sRevokeResume` frames the page sends on a short-lived socket.
    pub(crate) revoke_frames: VecDeque<Vec<u8>>,
    /// Item/NPC display names of this session's login catalogue.
    pub(crate) display_names: xlqy_core::i18n::DisplayNames,
    /// Engine frames to send back as they are (answers to engine pings),
    /// ahead of the game's own frames.
    pub(crate) engine_replies: VecDeque<Vec<u8>>,
    /// 断线续挂: a running 仙侣助手 the connection dropped under (kept
    /// outside `game`, which every new connection resets).
    pub(crate) assistant_resume: xlqy_app::AssistantResume,
}

impl WebClient {
    /// A client on the login screen, prefilled like the desktop 记住账号.
    pub fn new(remembered_account: Option<String>) -> Self {
        let mut client = Self::default();
        // A new page client starts in Chinese until `set_locale`.
        xlqy_core::i18n::set_thread_ui_locale(None);
        if let Some(account) = remembered_account.filter(|value| !value.trim().is_empty()) {
            client.session.account = account;
            client.session.remember_account = true;
        }
        client
    }

    pub fn session(&self) -> &SessionState {
        &self.session
    }

    pub fn world(&self) -> Option<&xlqy_core::world::WorldSnapshot> {
        self.store.world()
    }

    /// Bumped whenever the projection may have changed.
    pub fn revision(&self) -> u32 {
        self.revision
    }

    /// Frames that failed to decode and were dropped (fail closed).
    pub fn rejected_frames(&self) -> u32 {
        self.rejected_frames
    }

    /// The next frame for the socket, inside the engine envelope when the
    /// socket speaks it.
    pub fn next_outgoing(&mut self) -> Option<Vec<u8>> {
        if let Some(reply) = self.engine_replies.pop_front() {
            return Some(reply);
        }
        let frame = self.outbox.pop_front()?;
        Some(self.link.send(frame))
    }

    /// The subprotocol the page offers when it opens the socket.
    pub fn engine_subprotocol() -> &'static str {
        engine_wire::protocol::SUBPROTOCOL
    }

    /// The socket opened with `selected` as its subprotocol (empty when the
    /// server chose none); call before [`Self::on_open`].
    pub fn set_socket_protocol(&mut self, selected: &str) {
        let protocol = engine_wire::protocol::Protocol::from_handshake(Some(selected.as_bytes()));
        self.server_without_envelope = selected != engine_wire::protocol::SUBPROTOCOL;
        self.link = SocketLink::new(protocol);
    }

    pub fn next_transport(&mut self) -> Option<TransportAction> {
        self.transport.pop_front()
    }

    /// Game start with a remembered login (记住登录状态): log in with its
    /// token and enter its character. Returns whether `stored` was usable.
    pub fn restore_login(&mut self, stored: &str) -> bool {
        let Some(login) = xlqy_app::StoredLogin::decode(stored) else {
            return false;
        };
        self.session = login.session();
        let connect = self.session.remembered_login_connect();
        self.revision = self.revision.wrapping_add(1);
        self.perform(connect);
        true
    }

    /// Next 记住登录状态 write: `Some("")` deletes, else the text to keep.
    pub fn take_login_store(&mut self) -> Option<String> {
        self.login_store.pop_front()
    }

    /// Next revoke frame to send on a short-lived socket.
    pub fn take_revoke_frame(&mut self) -> Option<Vec<u8>> {
        self.revoke_frames.pop_front()
    }

    pub fn dispatch(&mut self, event: WebUiEvent) {
        let session_event = match event {
            WebUiEvent::EditAccount(value) => SessionEvent::EditAccount(value),
            WebUiEvent::EditPassword(value) => SessionEvent::EditPassword(value),
            WebUiEvent::ToggleRemember => SessionEvent::ToggleRemember,
            WebUiEvent::ToggleRememberLogin => SessionEvent::ToggleRememberLogin,
            WebUiEvent::SubmitLogin => {
                self.register_pending = false;
                SessionEvent::SubmitLogin
            }
            WebUiEvent::SubmitRegistration => return self.submit_registration(),
            WebUiEvent::SelectCharacter(index) => SessionEvent::SelectCharacter(index as usize),
            WebUiEvent::EnterGame => SessionEvent::SubmitSelectedCharacter,
            WebUiEvent::Logout => {
                if self.begin_logout() {
                    return;
                }
                self.game.logout_countdown = None;
                SessionEvent::BackToLogin
            }
            WebUiEvent::Game(event) => return self.game_event(event),
            other => match self.character_create_event(other) {
                Some(event) => event,
                None => return,
            },
        };
        self.apply(session_event);
    }

    pub fn game(&self) -> &GameState {
        &self.game
    }

    pub fn locale(&self) -> xlqy_core::i18n::Locale {
        self.locale
    }

    /// Before login: sent with the login. In game: also sent at once
    /// (`C2sSetLocale`); the server re-sends the localized catalogue (name
    /// table), the task log and an open dialogue.
    pub fn set_locale(&mut self, locale: xlqy_core::i18n::Locale) {
        if self.locale != locale && self.socket_open && self.session.in_game_world() {
            self.outbox
                .push_back(xlqy_wire::i18n_link::encode_set_locale(locale));
        }
        self.locale = locale;
        // Shared client-core wording (feedback, item hints, ...) follows the
        // page language too; one page is one WASM thread running one client.
        xlqy_core::i18n::set_thread_ui_locale(Some(locale));
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn display_names(&self) -> &xlqy_core::i18n::DisplayNames {
        &self.display_names
    }

    /// Advance the page clock: due reconnects, the keep-alive probe and the
    /// navigation Run.
    pub fn tick(&mut self, now_ms: u64) {
        self.now_ms = now_ms;
        if self.socket_open && self.session.in_game_world() {
            self.tick_navigation(now_ms);
            self.tick_hero(now_ms);
            self.tick_logout(now_ms);
        }
        self.resume_assistant();
        if self.reconnect_due_ms.is_some_and(|due| now_ms >= due) {
            self.reconnect_due_ms = None;
            self.apply(SessionEvent::ReconnectDue);
        }
        let in_world = self.socket_open && self.session.in_game_world();
        match self.next_ping_ms {
            Some(due) if in_world && now_ms >= due => {
                self.ping_nonce = self.ping_nonce.wrapping_add(1);
                self.outbox
                    .push_back(xlqy_wire::encode_ping(self.ping_nonce));
                self.next_ping_ms = Some(now_ms + PING_INTERVAL_MS);
            }
            None if in_world => self.next_ping_ms = Some(now_ms + PING_INTERVAL_MS),
            _ => {}
        }
    }
}
