//! 记住登录状态: the remembered login on this device.
//!
//! Only the account, the last character and the server-issued resume token
//! are stored (`xlqy_app::StoredLogin`), never the password. In a browser
//! tab they live in `localStorage`; Electron keeps that storage in each
//! window's own userData (one per instance slot), so every slot remembers its
//! own account; the native desktop build keeps it in a file there
//! (`xlqy-desktop-shell`). Nothing is stored by the offline page (one HTML file opened from disk): the browser gives every
//! local HTML file the same storage, so another file could read the token.

pub(crate) use xlqy_app::StoredLogin;
use xlqy_app::ResumeToken;

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// Whether this page may keep a login (not a page opened from disk).
pub(crate) fn offered() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        static OFFERED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
            web_sys::window()
                .and_then(|window| window.location().protocol().ok())
                .is_some_and(|protocol| keeps_login(&protocol))
        });
        *OFFERED
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        true
    }
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn keeps_login(protocol: &str) -> bool {
    protocol != "file:"
}

pub(crate) fn load() -> Option<StoredLogin> {
    #[cfg(target_arch = "wasm32")]
    {
        StoredLogin::decode(&storage()?.get_item(xlqy_app::STORED_LOGIN_KEY).ok()??)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use xlqy_desktop_shell::StoredValue;
        StoredLogin::decode(&crate::net::desktop_shell::load(StoredValue::Login)?)
    }
}

pub(crate) fn save(login: &StoredLogin) {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = storage().filter(|_| offered()) {
        let _ = storage.set_item(xlqy_app::STORED_LOGIN_KEY, &login.encode());
    }
    #[cfg(not(target_arch = "wasm32"))]
    store(Some(&login.encode()));
}

/// Delete the stored login; returns its token.
pub(crate) fn clear() -> Option<ResumeToken> {
    let stored = load().map(|login| login.token);
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = storage() {
        let _ = storage.remove_item(xlqy_app::STORED_LOGIN_KEY);
    }
    #[cfg(not(target_arch = "wasm32"))]
    store(None);
    stored
}

#[cfg(not(target_arch = "wasm32"))]
fn store(text: Option<&str>) {
    crate::net::desktop_shell::store(xlqy_desktop_shell::StoredValue::Login, text);
}

/// The game socket may be cancelled in the same turn. Revoke independently.
pub(crate) fn revoke(token: &ResumeToken) {
    let frame = xlqy_wire::resume_link::encode_revoke(&token.0);
    #[cfg(target_arch = "wasm32")]
    revoke_on_own_socket(frame);
    #[cfg(not(target_arch = "wasm32"))]
    crate::net::send_on_own_connection(frame);
}

#[cfg(target_arch = "wasm32")]
struct RevokeSocket {
    socket: web_sys::WebSocket,
    _on_open: wasm_bindgen::closure::Closure<dyn FnMut()>,
}

#[cfg(target_arch = "wasm32")]
impl Drop for RevokeSocket {
    fn drop(&mut self) {
        self.socket.set_onopen(None);
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static REVOKE_SOCKETS: std::cell::RefCell<Vec<RevokeSocket>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(target_arch = "wasm32")]
fn revoke_on_own_socket(frame: Vec<u8>) {
    use wasm_bindgen::{closure::Closure, JsCast};
    let Ok(socket) = web_sys::WebSocket::new_with_str(
        crate::runtime_config::asset_urls::ws_url(),
        engine_wire::protocol::SUBPROTOCOL,
    ) else {
        return;
    };
    socket.set_binary_type(web_sys::BinaryType::Arraybuffer);
    let open_socket = socket.clone();
    let mut pending_frame = Some(engine_wire::envelope::wrap_game(frame));
    let on_open = Closure::<dyn FnMut()>::new(move || {
        if let Some(bytes) = pending_frame.take() {
            if open_socket.protocol() == engine_wire::protocol::SUBPROTOCOL {
                let _ = open_socket.send_with_u8_array(&bytes);
            }
        }
        open_socket.set_onopen(None);
        // The revoke is never answered; close once it is flushed.
        let _ = open_socket.close_with_code_and_reason(1000, "revoked");
    });
    socket.set_onopen(Some(on_open.as_ref().unchecked_ref()));
    REVOKE_SOCKETS.with(|list| {
        let mut guard = list.borrow_mut();
        guard.retain(|entry| entry.socket.ready_state() == web_sys::WebSocket::CONNECTING);
        guard.push(RevokeSocket {
            socket,
            _on_open: on_open,
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_opened_from_disk_keeps_no_login() {
        // Act
        let kept = ["https:", "http:", "file:"].map(keeps_login);

        // Assert
        assert_eq!(kept, [true, true, false]);
    }
}
