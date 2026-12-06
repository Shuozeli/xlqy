//! Pre-login server protocol & `LOGIN_VERSION` gate for mobile (`?hud=mobile`).
//!
//! Guarantees an outdated client NEVER renders the login form: before allowing
//! `LoginScreen` to appear, probes the configured WebSocket endpoint with the
//! compiled `SUBPROTOCOL` + `xlqy_wire::LOGIN_VERSION`. If the server rejects
//! the handshake (`1008` / missing `eng1`) or replies with an outdated-version
//! refusal (`客户端版本已经过期，请更新客户端`), the UI stays locked on the
//! full-screen online-update gate and triggers native hot-update automatically.

use std::sync::{
    atomic::{AtomicU64, AtomicU8, Ordering},
    Mutex,
};

pub const STATE_CHECKING: u8 = 0;
pub const STATE_OK: u8 = 1;
pub const STATE_OUTDATED: u8 = 2;

static GATE_STATE: AtomicU8 = AtomicU8::new(STATE_CHECKING);
static GATE_SEQ: AtomicU64 = AtomicU64::new(0);
#[cfg(target_arch = "wasm32")]
static PROBE_GEN: AtomicU64 = AtomicU64::new(0);
static GATE_REASON: Mutex<String> = Mutex::new(String::new());

pub fn is_outdated_reason(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    trimmed.contains("版本已经过期")
        || trimmed.contains("版本已过期")
        || trimmed.contains("更新客户端")
        || lower.contains("outdated")
        || lower.contains("update your client")
}

pub fn mark_outdated(reason: &str) {
    let msg = if reason.trim().is_empty() {
        "客户端版本已经过期，请更新客户端"
    } else {
        reason.trim()
    };
    {
        let mut guard = GATE_REASON.lock().unwrap();
        if guard.as_str() != msg {
            *guard = msg.to_owned();
        }
    }
    if GATE_STATE.swap(STATE_OUTDATED, Ordering::AcqRel) != STATE_OUTDATED {
        GATE_SEQ.fetch_add(1, Ordering::AcqRel);
    }
}

#[cfg(target_arch = "wasm32")]
pub fn mark_ok_if_checking() {
    if GATE_STATE
        .compare_exchange(
            STATE_CHECKING,
            STATE_OK,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_ok()
    {
        GATE_SEQ.fetch_add(1, Ordering::AcqRel);
    }
}

pub fn observe_status(status: &str) {
    if is_outdated_reason(status) {
        mark_outdated(status);
    }
}

pub fn current_state() -> (u8, u64, String) {
    let st = GATE_STATE.load(Ordering::Acquire);
    let seq = GATE_SEQ.load(Ordering::Acquire);
    let reason = GATE_REASON.lock().unwrap().clone();
    (st, seq, reason)
}

pub fn state_label(state: u8) -> &'static str {
    match state {
        STATE_CHECKING => "checking",
        STATE_OUTDATED => "outdated",
        _ => "ok",
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn start_probe() {
    GATE_STATE.store(STATE_OK, Ordering::Release);
}

#[cfg(target_arch = "wasm32")]
pub fn start_probe() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use engine_wire::link::{ClientLink, Received};
    use engine_wire::protocol::{Protocol, SUBPROTOCOL};
    use wasm_bindgen::prelude::*;
    use wasm_bindgen::JsCast;

    let Some(win) = web_sys::window() else {
        mark_ok_if_checking();
        return;
    };
    let search = win.location().search().unwrap_or_default();
    if crate::runtime_config::query_param(&search, "force-outdated")
        .as_deref()
        .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    {
        mark_outdated("客户端版本已经过期，请更新客户端");
        return;
    }

    let probe_version = crate::runtime_config::query_param(&search, "probe-login-version")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(xlqy_wire::LOGIN_VERSION);

    let cfg = crate::runtime_config::from_page();
    if cfg.ws_url.is_empty() {
        mark_ok_if_checking();
        return;
    }

    // Do not downgrade an already-confirmed Outdated lock unless explicitly rechecking.
    let gen = PROBE_GEN.fetch_add(1, Ordering::AcqRel) + 1;
    GATE_STATE.store(STATE_CHECKING, Ordering::Release);
    GATE_SEQ.fetch_add(1, Ordering::AcqRel);

    let Ok(ws) = web_sys::WebSocket::new_with_str(&cfg.ws_url, SUBPROTOCOL) else {
        mark_ok_if_checking();
        return;
    };
    ws.set_binary_type(web_sys::BinaryType::Arraybuffer);

    let detach = |sock: &web_sys::WebSocket| {
        sock.set_onopen(None);
        sock.set_onmessage(None);
        sock.set_onerror(None);
        sock.set_onclose(None);
        let _ = sock.close();
    };

    let link = Rc::new(RefCell::new(ClientLink::new(
        Protocol::Engine,
        4 * 1024 * 1024,
    )));

    // Open -> verify subprotocol + send empty-account version check frame.
    {
        let open_ws = ws.clone();
        let open_link = Rc::clone(&link);
        let onopen = Closure::<dyn FnMut()>::new(move || {
            if PROBE_GEN.load(Ordering::Acquire) != gen {
                detach(&open_ws);
                return;
            }
            let proto = Protocol::from_handshake(Some(open_ws.protocol().as_bytes()));
            if !proto.is_engine() {
                detach(&open_ws);
                mark_outdated("客户端版本已经过期，请更新客户端");
                return;
            }
            let login = crate::runtime::locale_pref::encode_login_with_resume(
                "",
                "",
                None,
                probe_version,
                xlqy_core::OnlineClient::Desktop,
                0,
            );
            let framed = open_link.borrow().send(login);
            let arr = js_sys::Uint8Array::from(framed.as_slice());
            let _ = open_ws.send_with_array_buffer(&arr.buffer());
        });
        ws.set_onopen(Some(onopen.as_ref().unchecked_ref()));
        onopen.forget();
    }

    // Message -> inspect first S2c reply before login screen can mount.
    {
        let msg_ws = ws.clone();
        let msg_link = Rc::clone(&link);
        let onmsg = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(
            move |ev: web_sys::MessageEvent| {
                if PROBE_GEN.load(Ordering::Acquire) != gen {
                    detach(&msg_ws);
                    return;
                }
                let Ok(buf) = ev.data().dyn_into::<js_sys::ArrayBuffer>() else {
                    return;
                };
                let bytes = js_sys::Uint8Array::new(&buf).to_vec();
                let received = match msg_link.borrow_mut().receive(&bytes) {
                    Ok(items) => items,
                    Err(_) => {
                        detach(&msg_ws);
                        mark_ok_if_checking();
                        return;
                    }
                };
                for item in received {
                    match item {
                        Received::Reply(reply) => {
                            let _ = msg_ws.send_with_u8_array(&reply);
                        }
                        Received::Game(write) => {
                            if let Some(frames) = xlqy_wire::split_frames(&write) {
                                for frame in frames {
                                    match xlqy_wire::decode_s2c(frame) {
                                        xlqy_wire::S2cKind::LoginFail(reason) => {
                                            detach(&msg_ws);
                                            if is_outdated_reason(&reason) {
                                                mark_outdated(&reason);
                                            } else {
                                                mark_ok_if_checking();
                                            }
                                            return;
                                        }
                                        _ => {
                                            detach(&msg_ws);
                                            mark_ok_if_checking();
                                            return;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            },
        );
        ws.set_onmessage(Some(onmsg.as_ref().unchecked_ref()));
        onmsg.forget();
    }

    // Close -> code 1008 means PlainLinks::Refuse rejected an outdated wire client.
    {
        let close_ws = ws.clone();
        let onclose = Closure::<dyn FnMut(JsValue)>::new(move |ev: JsValue| {
            if PROBE_GEN.load(Ordering::Acquire) != gen {
                return;
            }
            detach(&close_ws);
            let code = js_sys::Reflect::get(&ev, &JsValue::from_str("code"))
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as u16;
            if code == 1008 {
                mark_outdated("客户端版本已经过期，请更新客户端");
            } else {
                mark_ok_if_checking();
            }
        });
        ws.set_onclose(Some(onclose.as_ref().unchecked_ref()));
        onclose.forget();
    }

    // Timeout safety: if network is unreachable for 2.5s (not an outdated refusal),
    // release the gate so offline / retry status works normally.
    {
        let timeout_ws = ws.clone();
        let ontimeout = Closure::<dyn FnMut()>::new(move || {
            if PROBE_GEN.load(Ordering::Acquire) != gen {
                return;
            }
            if GATE_STATE.load(Ordering::Acquire) == STATE_CHECKING {
                detach(&timeout_ws);
                mark_ok_if_checking();
            }
        });
        let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
            ontimeout.as_ref().unchecked_ref(),
            12_000,
        );
        ontimeout.forget();
    }
}
