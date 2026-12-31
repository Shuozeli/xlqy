//! Liveness of the browser WebSocket: the heartbeat clock, the displayed
//! connection state and the stalled-link close that starts a reconnect.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;

use crate::runtime::inbox::{ConnStatus, CONN, SESSION_INBOX};

pub(super) struct SocketClosures {
    ws: web_sys::WebSocket,
    _onopen: Closure<dyn FnMut()>,
    _onclose: Closure<dyn FnMut(web_sys::CloseEvent)>,
    _onerror: Closure<dyn FnMut()>,
    _onmessage: Closure<dyn FnMut(web_sys::MessageEvent)>,
}

impl Drop for SocketClosures {
    fn drop(&mut self) {
        detach_callbacks(&self.ws);
    }
}

thread_local! {
    /// Monotonic generation of the active connection attempt. Any callback
    /// fired by an older WebSocket after `connect`/`disconnect` is ignored so
    /// a blocked/timed-out socket can never log in twice or corrupt the socket's link state.
    static GENERATION: Cell<u64> = const { Cell::new(0) };
    /// Retained callbacks for the active WebSocket so reconnecting drops the
    /// previous closures and captured credentials instead of leaking via `.forget()`.
    static SOCKET_CLOSURES: RefCell<Option<SocketClosures>> = const { RefCell::new(None) };
    /// Deferred release flag set inside `onclose` so the closure is dropped on
    /// the next frame rather than re-entrantly while executing.
    static PENDING_CLOSURE_RELEASE: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn install_socket_closures(
    ws: web_sys::WebSocket,
    onopen: Closure<dyn FnMut()>,
    onclose: Closure<dyn FnMut(web_sys::CloseEvent)>,
    onerror: Closure<dyn FnMut()>,
    onmessage: Closure<dyn FnMut(web_sys::MessageEvent)>,
) {
    ws.set_onopen(Some(onopen.as_ref().unchecked_ref()));
    ws.set_onclose(Some(onclose.as_ref().unchecked_ref()));
    ws.set_onerror(Some(onerror.as_ref().unchecked_ref()));
    ws.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
    PENDING_CLOSURE_RELEASE.with(|flag| flag.set(false));
    SOCKET_CLOSURES.with(|slot| {
        *slot.borrow_mut() = Some(SocketClosures {
            ws,
            _onopen: onopen,
            _onclose: onclose,
            _onerror: onerror,
            _onmessage: onmessage,
        });
    });
}

pub(super) fn mark_closures_for_release() {
    PENDING_CLOSURE_RELEASE.with(|flag| flag.set(true));
}

pub(super) fn release_socket_closures() {
    PENDING_CLOSURE_RELEASE.with(|flag| flag.set(false));
    SOCKET_CLOSURES.with(|slot| {
        slot.borrow_mut().take();
    });
}

pub(super) fn bump_generation() -> u64 {
    GENERATION.with(|cell| {
        let next = cell.get().wrapping_add(1);
        cell.set(next);
        next
    })
}

pub(super) fn is_current_generation(generation: u64) -> bool {
    GENERATION.with(|cell| cell.get() == generation)
}

pub(super) fn detach_callbacks(ws: &web_sys::WebSocket) {
    ws.set_onopen(None);
    ws.set_onclose(None);
    ws.set_onerror(None);
    ws.set_onmessage(None);
}

pub(super) fn detach_and_close(ws: &web_sys::WebSocket) {
    detach_callbacks(ws);
    let _ = ws.close();
}

/// Close a socket whose server does not speak the engine envelope (0.8.25
/// and older) and give up instead of retrying: the login screen reports the
/// lost connection.
pub(super) fn refuse_server_without_envelope(ws: &web_sys::WebSocket) {
    detach_and_close(ws);
    set_conn(ConnStatus::Lost);
    SESSION_INBOX
        .lock()
        .unwrap()
        .push(xlqy_app::SessionEvent::ConnectionLost);
}

/// Set when a connection opens; the first world snapshot it delivers is a
/// placement baseline even when the previous world was kept on screen.
static FIRST_WORLD_PENDING: AtomicBool = AtomicBool::new(false);

/// Effective connection status: `Live` is downgraded to `Lost` if no frame has
/// arrived within the heartbeat window (server pushes heartbeat every ~1s).
pub fn conn_display() -> ConnStatus {
    // Drop closures of a socket that closed on its own once off its JS stack.
    if PENDING_CLOSURE_RELEASE.with(|flag| flag.replace(false))
        && super::WS.with(|slot| slot.borrow().is_none())
    {
        release_socket_closures();
    }
    // Polled every frame: a lost socket path reply expires here.
    crate::path_correlation::expire(super::path_clock());
    let (status, last) = *CONN.lock().unwrap();
    crate::runtime::reconnect::displayed(status, js_sys::Date::now() - last)
}

pub(super) fn set_conn(status: ConnStatus) {
    let mut connection = CONN.lock().unwrap();
    connection.0 = status;
    connection.1 = js_sys::Date::now();
}

/// Called for every inbound WebSocket message, not only for complete frames:
/// the server splits a large frame into 32 KiB messages, and a browser
/// reports a message only once it has fully arrived. Beating on complete
/// frames made one 2 MB catalogue on a slow link look like a dead link, so
/// a remembered login or reconnect closed it mid-frame and retried forever.
pub(super) fn beat() {
    CONN.lock().unwrap().1 = js_sys::Date::now();
}

pub(super) fn begin_connection() {
    FIRST_WORLD_PENDING.store(true, Ordering::Relaxed);
    set_conn(ConnStatus::Connecting);
}

pub(super) fn take_first_world() -> bool {
    FIRST_WORLD_PENDING.swap(false, Ordering::Relaxed)
}

/// Close a socket that stopped delivering frames, like the source server
/// dropping a silent link, and report it as an unexpected disconnect once.
pub fn close_if_stalled(reconnecting: bool) {
    let open = super::WS.with(|slot| slot.borrow().is_some());
    let (status, last) = *CONN.lock().unwrap();
    let silent_ms = js_sys::Date::now() - last;
    if !open || !crate::runtime::reconnect::stalled(status, silent_ms, reconnecting) {
        return;
    }
    super::clog(&format!(
        "[session] no server frames for {:.0} s ({status:?}); closing the connection",
        silent_ms / 1000.0
    ));
    super::disconnect();
    SESSION_INBOX
        .lock()
        .unwrap()
        .push(xlqy_app::SessionEvent::ConnectionInterrupted);
}

/// Apply one inbound frame, then report (once per CHR) any entity visual that
/// only resolved through another kind's registry entry.
pub(super) fn dispatch_frame(payload: &[u8], dispatch: fn(&[u8])) {
    dispatch(payload);
    for notice in xlqy_wire::take_entity_visual_fallback_notices() {
        web_sys::console::warn_1(&notice.into());
    }
}
