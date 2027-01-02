//! wasm-bindgen surface used by the TypeScript page. Thin by design: every
//! method forwards to [`crate::WebClient`]; the generated `.d.ts` (classes
//! `WebFacade`, `AppView`, `SheetView`, …) is the typed TS contract.

use wasm_bindgen::prelude::wasm_bindgen;

use crate::game::{DialogueAction, ItemAction};
use crate::{projection, AppView, GameEvent, TransportAction, WebClient, WebUiEvent};

mod assistant_config;
mod assistant_pages;
mod equipment;
mod extras;
mod game;
mod hero;
mod pregame;
mod register;
mod scene;
mod social;

#[wasm_bindgen]
pub struct WebFacade {
    client: WebClient,
}

#[wasm_bindgen]
impl WebFacade {
    #[wasm_bindgen(constructor)]
    pub fn new(remembered_account: Option<String>) -> WebFacade {
        WebFacade {
            client: WebClient::new(remembered_account),
        }
    }

    pub fn restore_catalogue(&mut self, record: Vec<u8>) {
        self.client.restore_catalogue(record);
    }

    pub fn take_catalogue(&mut self) -> Option<Vec<u8>> {
        self.client.take_catalogue()
    }

    pub fn edit_account(&mut self, value: String) {
        self.client.dispatch(WebUiEvent::EditAccount(value));
    }

    pub fn edit_password(&mut self, value: String) {
        self.client.dispatch(WebUiEvent::EditPassword(value));
    }

    pub fn toggle_remember(&mut self) {
        self.client.dispatch(WebUiEvent::ToggleRemember);
    }

    pub fn toggle_remember_login(&mut self) {
        self.client.dispatch(WebUiEvent::ToggleRememberLogin);
    }

    /// Resume a stored 记住登录状态 login; false when it is unusable.
    pub fn restore_login(&mut self, stored: String) -> bool {
        self.client.restore_login(&stored)
    }

    /// Next 记住登录状态 write: `""` deletes, else the text to keep.
    pub fn take_login_store(&mut self) -> Option<String> {
        self.client.take_login_store()
    }

    /// Next revoke frame to send on a short-lived socket.
    pub fn take_revoke_frame(&mut self) -> Option<Vec<u8>> {
        self.client.take_revoke_frame()
    }

    pub fn submit_login(&mut self) {
        self.client.dispatch(WebUiEvent::SubmitLogin);
    }

    pub fn select_character(&mut self, index: u32) {
        self.client.dispatch(WebUiEvent::SelectCharacter(index));
    }

    pub fn enter_game(&mut self) {
        self.client.dispatch(WebUiEvent::EnterGame);
    }

    pub fn logout(&mut self) {
        self.client.dispatch(WebUiEvent::Logout);
    }

    /// The WebSocket subprotocol to offer when opening the game socket (the
    /// engine envelope); an older server ignores it.
    pub fn engine_subprotocol(&self) -> String {
        WebClient::engine_subprotocol().to_owned()
    }

    /// The socket opened with `selected` as its subprotocol (the socket's
    /// `protocol`, empty when the server chose none); call before `on_open`.
    pub fn set_socket_protocol(&mut self, selected: &str) {
        self.client.set_socket_protocol(selected);
    }

    pub fn on_open(&mut self) {
        self.client.on_open();
    }

    pub fn on_message(&mut self, bytes: &[u8]) {
        self.client.on_message(bytes);
    }

    pub fn on_close(&mut self) {
        self.client.on_close();
    }

    pub fn tick(&mut self, now_ms: f64) {
        self.client.tick(now_ms.max(0.0) as u64);
    }

    /// Next frame to send on the socket, if any.
    pub fn next_outgoing(&mut self) -> Option<Vec<u8>> {
        self.client.next_outgoing()
    }

    /// Next socket action to perform, if any.
    pub fn next_transport(&mut self) -> Option<TransportAction> {
        self.client.next_transport()
    }

    /// Changes whenever the view may have changed.
    pub fn revision(&self) -> u32 {
        self.client.revision()
    }

    pub fn view(&self) -> AppView {
        projection::project_app(&self.client)
    }
}
