//! 记住登录状态: the remembered login on this device.
//!
//! Only the account, the last character and the server-issued resume token
//! are stored (`xlqy_app::StoredLogin`), never the password. In a browser
//! tab they live in `localStorage`; Electron keeps that storage in each
//! window's own userData (one per instance slot), so every slot remembers its
//! own account. The native desktop build stores nothing.

pub(crate) use xlqy_app::StoredLogin;
use xlqy_app::ResumeToken;

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

pub(crate) fn load() -> Option<StoredLogin> {
    #[cfg(target_arch = "wasm32")]
    {
        StoredLogin::decode(&storage()?.get_item(xlqy_app::STORED_LOGIN_KEY).ok()??)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

pub(crate) fn save(login: &StoredLogin) {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = storage() {
        let _ = storage.set_item(xlqy_app::STORED_LOGIN_KEY, &login.encode());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = login;
}

/// Delete the stored login; returns its token.
pub(crate) fn clear() -> Option<ResumeToken> {
    let stored = load().map(|login| login.token);
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = storage() {
        let _ = storage.remove_item(xlqy_app::STORED_LOGIN_KEY);
    }
    stored
}

/// Tell the server to forget `token`: on the open game socket, or on a
/// short-lived one when no game connection is open (the login screen).
pub(crate) fn revoke(token: &ResumeToken) {
    let frame = xlqy_wire::resume_link::encode_revoke(&token.0);
    if crate::net::try_send_bytes(&frame).is_ok() {
        return;
    }
    #[cfg(target_arch = "wasm32")]
    revoke_on_own_socket(frame);
}

#[cfg(target_arch = "wasm32")]
fn revoke_on_own_socket(frame: Vec<u8>) {
    use wasm_bindgen::{closure::Closure, JsCast};
    let Ok(socket) = web_sys::WebSocket::new(crate::runtime_config::asset_urls::ws_url()) else {
        return;
    };
    socket.set_binary_type(web_sys::BinaryType::Arraybuffer);
    let open_socket = socket.clone();
    let on_open = Closure::<dyn FnMut()>::new(move || {
        let _ = open_socket.send_with_u8_array(&frame);
        // The revoke is never answered; close once it is flushed.
        let _ = open_socket.close_with_code_and_reason(1000, "revoked");
    });
    socket.set_onopen(Some(on_open.as_ref().unchecked_ref()));
    on_open.forget();
}
