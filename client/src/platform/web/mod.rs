mod catalogue_asset;
mod catalogue_cache;
mod deadline;
pub mod form_post;
pub mod guide_page;
mod lifecycle;
mod link;
mod package_source;
mod socket_link;
mod socket_send;

use link::{beat, set_conn};
pub use link::{close_if_stalled, conn_display};
pub use catalogue_asset::send_set_locale;
pub use package_source::*;
use socket_link::set_protocol;
use socket_send::send_on_socket;
pub use socket_send::{send_bytes, send_move, send_run, send_stand, send_use_portal, try_send_bytes};
use engine_wire::protocol::{Protocol, SUBPROTOCOL};

use super::{
    clock, ws_url, ConnStatus, MovementTransportEvent, CLOCK_COMMANDS, CMDS, FBS_WORLD, MAP_INBOX,
    MOVEMENT_TRANSPORT_INBOX, PATH_INBOX, PREVIEW, RENDER, SESSION_INBOX, SESSION_STATE, SNAPSHOT,
    UI_INBOX, UI_STATE, UI_TEXT,
};
use bevy::prelude::Vec2;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

thread_local! {
    static WS: RefCell<Option<web_sys::WebSocket>> = const { RefCell::new(None) };
    static AUTO_CHARACTER: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Per-frame wire tracing (off by default: it floods the console); `window.xlqy_debug(true)`.
pub static WIRE_LOG: AtomicBool = AtomicBool::new(false);
pub fn wire_log_on() -> bool {
    WIRE_LOG.load(Ordering::Relaxed)
}

/// console.log with a tag — used to trace every event both directions.
pub fn clog(msg: &str) {
    web_sys::console::log_1(&JsValue::from_str(msg));
}

/// pull `key` out of a `?a=1&key=val` query string (ascii values).
fn parse_query(search: &str, key: &str) -> Option<String> {
    search.trim_start_matches('?').split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key && !v.is_empty()).then(|| v.to_string())
    })
}

fn query_param(name: &str) -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    let query = search.strip_prefix('?').unwrap_or(&search);
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (key == name && !value.is_empty()).then(|| {
            js_sys::decode_uri_component(value)
                .ok()
                .and_then(|decoded| decoded.as_string())
                .unwrap_or_else(|| value.to_string())
        })
    })
}
pub fn startup_credentials() -> Option<(String, String, String)> {
    Some((
        query_param("account")?,
        query_param("password").unwrap_or_else(|| "dev".into()),
        query_param("char")?,
    ))
}

pub fn remembered_account() -> Option<String> {
    web_sys::window()?
        .local_storage()
        .ok()??
        .get_item("xlqy.remembered-account")
        .ok()?
}

pub fn set_remembered_account(account: Option<&str>) {
    let Some(storage) = web_sys::window()
        .and_then(|window| window.local_storage().ok())
        .flatten()
    else {
        return;
    };
    match account {
        Some(account) => {
            let _ = storage.set_item("xlqy.remembered-account", account);
        }
        None => {
            let _ = storage.remove_item("xlqy.remembered-account");
        }
    }
}

pub fn connect(account: String, password: String, character: Option<String>) {
    disconnect();
    let generation = link::bump_generation();
    let resume_token = crate::runtime::reconnect::pending_resume();
    if lifecycle::install().is_err() {
        SESSION_INBOX.lock().unwrap().push(xlqy_app::SessionEvent::ConnectionLost);
        return;
    }
    crate::action_observation::new_connection();
    if let Some(world) = FBS_WORLD.lock().unwrap().as_mut() {
        world.motion_versions.clear();
    }
    MOVEMENT_TRANSPORT_INBOX.lock().unwrap().push(MovementTransportEvent::Typed(
        xlqy_core::ActorMotionEvent::Reset,
    ));
    AUTO_CHARACTER.with(|slot| *slot.borrow_mut() = character);
    set_protocol(Protocol::Engine);
    link::begin_connection();
    catalogue_asset::prepare_then(move |hash| {
        open_socket(generation, account, password, resume_token, hash)
    });
}

/// Open the game socket once the catalogue is installed; log in on open.
fn open_socket(
    generation: u64,
    account: String,
    password: String,
    resume_token: Option<xlqy_app::ResumeToken>,
    catalogue_hash: u64,
) {
    use crate::runtime::locale_pref;
    if !link::is_current_generation(generation) {
        return;
    }
    set_protocol(Protocol::Engine);
    // Offer the engine envelope (every server since 0.8.26 agrees to it).
    let Ok(ws) = web_sys::WebSocket::new_with_str(ws_url(), SUBPROTOCOL) else {
        set_conn(ConnStatus::Lost);
        SESSION_INBOX.lock().unwrap().push(xlqy_app::SessionEvent::ConnectionInterrupted);
        return;
    };
    ws.set_binary_type(web_sys::BinaryType::Arraybuffer);
    link::begin_connection();
    WS.with(|slot| *slot.borrow_mut() = Some(ws.clone()));
    let login_ws = ws.clone();
    let mut credentials = Some((account, password, resume_token));
    let onopen = Closure::<dyn FnMut()>::new(move || {
        if !link::is_current_generation(generation) {
            return link::detach_and_close(&login_ws);
        }
        if !socket_link::adopt_handshake(&login_ws.protocol()) {
            return link::refuse_server_without_envelope(&login_ws);
        }
        let Some((account, password, resume_token)) = credentials.take() else { return };
        let login = locale_pref::encode_login_with_resume(
            &account, &password, resume_token.as_ref(),
            xlqy_wire::LOGIN_VERSION, xlqy_core::OnlineClient::Desktop, catalogue_hash,
        );
        send_on_socket(&login_ws, &login);
    });
    let onclose = Closure::<dyn FnMut(web_sys::CloseEvent)>::new(move |event: web_sys::CloseEvent| {
        if !link::is_current_generation(generation) { return; }
        WS.with(|slot| {
            if let Some(closed) = slot.borrow_mut().take() { link::detach_callbacks(&closed); }
        });
        link::mark_closures_for_release();
        set_conn(ConnStatus::Lost);
        let restarts = event.code() == xlqy_app::RESTART_CLOSE_CODE;
        SESSION_INBOX.lock().unwrap().extend(restarts.then_some(xlqy_app::SessionEvent::ServerRestarting));
        SESSION_INBOX.lock().unwrap().push(xlqy_app::SessionEvent::ConnectionInterrupted);
    });
    let onerror = Closure::<dyn FnMut()>::new(move || {
        if link::is_current_generation(generation) { set_conn(ConnStatus::Lost); }
    });
    let message_ws = ws.clone();
    let onmsg = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |e: web_sys::MessageEvent| {
        if !link::is_current_generation(generation) { return; }
        let Ok(buf) = e.data().dyn_into::<js_sys::ArrayBuffer>() else { return; };
        let bytes = js_sys::Uint8Array::new(&buf).to_vec();
        beat(); // every message, also one part of a split frame (see link::beat)
        socket_link::on_message(&message_ws, &bytes, |frame| {
            catalogue_asset::remember_in_band(frame);
            link::dispatch_frame(frame, dispatch_s2c)
        });
    });
    link::install_socket_closures(ws, onopen, onclose, onerror, onmsg);
}

/// Close the desktop shell window after a 退出游戏 logout; the Electron shell
/// (desktop/electron/main.js, which marks its page with
/// `desktop-shell=electron`) then stops its local server on quit. A plain
/// browser tab cannot be closed by script, so it stays on the login screen.
/// Returns true: the web client never exits the Bevy app itself.
pub fn close_app_window() -> bool {
    if query_param("desktop-shell").as_deref() == Some("electron") {
        if let Some(window) = web_sys::window() {
            let _ = window.close();
        }
    }
    true
}

pub fn disconnect() {
    let _ = link::bump_generation();
    catalogue_asset::cancel();
    WS.with(|slot| {
        if let Some(ws) = slot.borrow_mut().take() {
            link::detach_and_close(&ws);
        }
    });
    link::release_socket_closures();
    AUTO_CHARACTER.with(|slot| slot.borrow_mut().take());
    crate::runtime::latency::reset();
    crate::path_correlation::clear();
    set_conn(ConnStatus::Lost);
}

fn mark_live() {
    set_conn(ConnStatus::Live);
}

const INBOUND_TRANSPORT: crate::runtime::inbound::InboundTransport =
    crate::runtime::inbound::InboundTransport {
        send: send_bytes,
        try_send: try_send_bytes,
        log: clog,
        on_live: mark_live,
        sit_action: "打坐",
    };

/// Route one decoded s2c payload: handle browser-specific frames and hand the
/// shared gameplay protocol to `crate::runtime::inbound`.
fn dispatch_s2c(payload: &[u8]) {
    let message = xlqy_wire::decode_s2c(payload);
    crate::action_observation::record_transport(&message);
    match message {
        xlqy_wire::S2cKind::MapResource(resource) => {
            *MAP_INBOX.lock().unwrap() = Some(*resource);
        }
        xlqy_wire::S2cKind::PathResponse(response) => {
            *PATH_INBOX.lock().unwrap() = Some(response);
        }
        xlqy_wire::S2cKind::CorrelatedPathResponse { request_id, map, path } => {
            crate::path_correlation::receive_path(request_id, &map, path);
        }
        xlqy_wire::S2cKind::ResourceError { request_id, map, .. } => {
            crate::path_correlation::receive_error(request_id, &map);
        }
        xlqy_wire::S2cKind::LoginOk(chars) => {
            let desired = AUTO_CHARACTER.with(|slot| slot.borrow().clone());
            if let Some(desired) = desired {
                if chars.iter().any(|character| character.name == desired) {
                    send_bytes(&xlqy_wire::encode_select_char(&desired));
                } else if let Some(character) = chars.first() {
                    send_bytes(&xlqy_wire::encode_select_char(&character.name));
                } else {
                    let profession = query_param("profession")
                        .and_then(|value| value.parse::<u16>().ok())
                        .filter(|value| *value <= 2)
                        .unwrap_or(2);
                    send_bytes(&xlqy_wire::encode_create_char(&desired, 1, 0, profession));
                }
            } else {
                crate::runtime::inbound::push_session_event(&xlqy_wire::S2cKind::LoginOk(chars));
            }
        }
        event @ (xlqy_wire::S2cKind::CreateCharResult { .. }
        | xlqy_wire::S2cKind::LoginFail(_)
        | xlqy_wire::S2cKind::SelectCharFail(_)
        | xlqy_wire::S2cKind::DeleteCharResult { .. }
        | xlqy_wire::S2cKind::Kick(_)) => {
            crate::runtime::inbound::push_session_event(&event);
        }
        xlqy_wire::S2cKind::World(world) => {
            let first_world = link::take_first_world();
            if wire_log_on() {
                let with_sprite = world.entities.iter().filter(|e| e.sprite.is_some()).count();
                clog(&format!(
                    "[fbs] world: {} entities ({} w/sprite), char@({},{}) map={} char_sprite={}",
                    world.entities.len(),
                    with_sprite,
                    world.char.x,
                    world.char.y,
                    world.char.map,
                    world.char.sprite.is_some()
                ));
            }
            crate::runtime::inbound::apply_world_snapshot(world, first_world, mark_live);
        }
        other => crate::runtime::inbound::dispatch_event(other, payload, &INBOUND_TRANSPORT),
    }
}

fn path_clock() -> std::time::Duration {
    std::time::Duration::from_secs_f64(package_source::budget::now_ms().max(0.0) / 1_000.0)
}

/// Owner FindPath over the open game socket (only when the map has no local
/// static grid); a lost reply expires into the source failure reply.
pub fn fetch_path(map: &str, start: Vec2, end: Vec2, mounted: bool) {
    let send = |frame: &[u8]| try_send_bytes(frame).is_ok();
    crate::path_correlation::fetch_path(map, start, end, mounted, path_clock(), send);
}

/// Resolve a legacy peer Run over the game socket. The request token travels
/// in the correlation, so a late response cannot replace a newer command or
/// resurrect an actor after map transition.
pub fn fetch_remote_path(request: xlqy_core::remote_presentation::ManualPathRequest) {
    let send = |frame: &[u8]| try_send_bytes(frame).is_ok();
    crate::path_correlation::fetch_remote_path(request, path_clock(), send);
}

/// expose window.xlqy_cmd(str) + window.xlqy_state() so the browser console
/// (and Playwright) can drive and inspect the game.
pub fn initialize_browser() {
    let Some(win) = web_sys::window() else { return };

    // ── component-preview harness selection ──
    // URL: ?component=<name>   → render only that component in isolation
    if let Ok(search) = win.location().search() {
        if let Some(name) = parse_query(&search, "component") {
            clog(&format!("[preview] URL selected component = {name}"));
            *PREVIEW.lock().unwrap() = Some(name);
        }
    }
    // window.xlqy_component("<name>" | "") — switch/clear the previewed component
    let setc = Closure::<dyn FnMut(JsValue)>::new(|v: JsValue| {
        let name = v.as_string().unwrap_or_default();
        clog(&format!("[preview] xlqy_component({name:?})"));
        *PREVIEW.lock().unwrap() = if name.is_empty() { None } else { Some(name) };
    });
    let _ = js_sys::Reflect::set(
        &win,
        &JsValue::from_str("xlqy_component"),
        setc.as_ref().unchecked_ref(),
    );
    setc.forget();
    // window.xlqy_components() → JSON list of registered component names
    let listc = Closure::<dyn FnMut() -> JsValue>::new(|| {
        JsValue::from_str(
            &serde_json::to_string(super::preview_components()).unwrap_or_else(|_| "[]".into()),
        )
    });
    let _ = js_sys::Reflect::set(
        &win,
        &JsValue::from_str("xlqy_components"),
        listc.as_ref().unchecked_ref(),
    );
    listc.forget();

    let cmd = Closure::<dyn FnMut(JsValue)>::new(|v: JsValue| {
        if let Some(s) = v.as_string() {
            if query_param("debug-simulation").as_deref() == Some("1") {
                if s.starts_with("repeatrun") {
                    let payload =
                        FBS_WORLD.lock().unwrap().as_ref().and_then(|world| {
                            crate::repeat_run_probe::encode_command(&s, true, world)
                        });
                    if let Some(payload) = payload {
                        // This is only an alternate debug command ingress:
                        // the normal C2sRun admission and broadcast still run.
                        send_bytes(&payload);
                    }
                    return;
                }
                if let Some(npc_id) = s.strip_prefix("talknow ").map(str::trim) {
                    if !npc_id.is_empty() && !npc_id.contains(char::is_whitespace) {
                        // Controlled browser runs can suppress Bevy frames
                        // while typed network state continues to arrive. The
                        // controller has already verified the original talk
                        // rectangle from that state, so send the same formal
                        // FlatBuffers command immediately at the web adapter
                        // boundary. Queue only the local pending-intent cleanup
                        // for the next available ECS frame.
                        send_bytes(&xlqy_wire::encode_talk_to_npc(npc_id));
                        CMDS.lock()
                            .unwrap()
                            .push(format!("cleartalkpending {npc_id}"));
                        return;
                    }
                }
            }
            CMDS.lock().unwrap().push(s);
        }
    });
    let _ = js_sys::Reflect::set(
        &win,
        &JsValue::from_str("xlqy_cmd"),
        cmd.as_ref().unchecked_ref(),
    );
    cmd.forget();

    // ── UI state-machine harness (no rendering) ──
    // window.xlqy_ui("toggle:Inventory" | "slotclick:Bag:3" | ...) dispatches
    // a UiEvent; window.xlqy_ui_state() returns the serialized UiModel.
    let uicmd = Closure::<dyn FnMut(JsValue)>::new(|v: JsValue| {
        if let Some(s) = v.as_string() {
            clog(&format!("[ui] dispatch {s}"));
            UI_INBOX.lock().unwrap().push(s);
        }
    });
    let _ = js_sys::Reflect::set(
        &win,
        &JsValue::from_str("xlqy_ui"),
        uicmd.as_ref().unchecked_ref(),
    );
    uicmd.forget();
    let uistate =
        Closure::<dyn FnMut() -> JsValue>::new(|| {
            crate::request_export(crate::TestExport::UiState);
            JsValue::from_str(&UI_STATE.lock().unwrap())
        });
    let _ = js_sys::Reflect::set(
        &win,
        &JsValue::from_str("xlqy_ui_state"),
        uistate.as_ref().unchecked_ref(),
    );
    uistate.forget();
    // window.xlqy_ui_text() → the readable "command-line" render of the whole screen.
    let uitext =
        Closure::<dyn FnMut() -> JsValue>::new(|| {
            crate::request_export(crate::TestExport::UiText);
            JsValue::from_str(&UI_TEXT.lock().unwrap())
        });
    let _ = js_sys::Reflect::set(
        &win,
        &JsValue::from_str("xlqy_ui_text"),
        uitext.as_ref().unchecked_ref(),
    );
    uitext.forget();
    let getst =
        Closure::<dyn FnMut() -> JsValue>::new(|| JsValue::from_str(&SNAPSHOT.lock().unwrap()));
    let _ = js_sys::Reflect::set(
        &win,
        &JsValue::from_str("xlqy_state"),
        getst.as_ref().unchecked_ref(),
    );
    getst.forget();
    // window.xlqy_render() → structured render report (for declarative checks)
    let getrender = Closure::<dyn FnMut() -> JsValue>::new(|| {
        (crate::request_render_report(), JsValue::from_str(&RENDER.lock().unwrap())).1 });
    let _ = js_sys::Reflect::set(
        &win,
        &JsValue::from_str("xlqy_render"),
        getrender.as_ref().unchecked_ref(),
    );
    getrender.forget();
    // window.xlqy_map_timeline(quiet) → when each part of the current map
    // appeared (runtime::map_timeline). `quiet === true` also
    // stops rebuilding the per-frame render report, so timing runs measure
    // the game rather than the report.
    let map_timeline = Closure::<dyn FnMut(JsValue) -> JsValue>::new(|quiet: JsValue| {
        if quiet.as_bool() == Some(true) {
            crate::runtime::inbox::stop_render_report();
        }
        JsValue::from_str(&serde_json::to_string(&crate::runtime::map_timeline::report()).unwrap_or_default())
    });
    let _ = js_sys::Reflect::set(
        &win,
        &JsValue::from_str("xlqy_map_timeline"),
        map_timeline.as_ref().unchecked_ref(),
    );
    map_timeline.forget();
    let get_session = Closure::<dyn FnMut() -> JsValue>::new(|| {
        crate::request_export(crate::TestExport::SessionState);
        JsValue::from_str(&SESSION_STATE.lock().unwrap())
    });
    let _ = js_sys::Reflect::set(
        &win,
        &JsValue::from_str("xlqy_session_state"),
        get_session.as_ref().unchecked_ref(),
    );
    get_session.forget();
    // window.xlqy_debug(true|false) — toggle per-frame wire tracing (default off)
    let dbg = Closure::<dyn FnMut(JsValue)>::new(|v: JsValue| {
        WIRE_LOG.store(v.as_bool().unwrap_or(false), Ordering::Relaxed);
    });
    let _ = js_sys::Reflect::set(
        &win,
        &JsValue::from_str("xlqy_debug"),
        dbg.as_ref().unchecked_ref(),
    );
    dbg.forget();
    // Deterministic transport teardown for declarative multi-browser tests.
    // This hook exists only on debug-simulation pages and closes the same
    // production WebSocket that a tab/browser shutdown would close.
    if query_param("debug-simulation").as_deref() == Some("1") {
        crate::action_observation::install(&win);
        let disconnect = Closure::<dyn FnMut()>::new(|| {
            WS.with(|slot| {
                if let Some(ws) = slot.borrow_mut().take() {
                    let _ = ws.close();
                }
            });
            set_conn(ConnStatus::Lost);
        });
        let _ = js_sys::Reflect::set(
            &win,
            &JsValue::from_str("xlqy_disconnect"),
            disconnect.as_ref().unchecked_ref(),
        );
        disconnect.forget();
    }
    // window.xlqy_time("pause" | "resume" | "advance", milliseconds)
    // controls presentation/prediction time. The screenshot harness sends
    // the matching server command before enqueueing this local command.
    let time_control =
        Closure::<dyn FnMut(JsValue, JsValue)>::new(|command: JsValue, milliseconds: JsValue| {
            let command = match command.as_string().as_deref() {
                Some("pause") => Some(clock::ClockCommand::Pause),
                Some("resume") => Some(clock::ClockCommand::Resume),
                Some("advance") => Some(clock::ClockCommand::Advance(
                    std::time::Duration::from_millis(
                        milliseconds.as_f64().unwrap_or(0.0).max(0.0) as u64
                    ),
                )),
                _ => None,
            };
            if let Some(command) = command {
                CLOCK_COMMANDS.lock().unwrap().push(command);
            }
        });
    let _ = js_sys::Reflect::set(
        &win,
        &JsValue::from_str("xlqy_time"),
        time_control.as_ref().unchecked_ref(),
    );
    time_control.forget();
    let _ = js_sys::Reflect::set(
        &win,
        &JsValue::from_str("xlqy_ready"),
        &JsValue::from_bool(true),
    );
}
