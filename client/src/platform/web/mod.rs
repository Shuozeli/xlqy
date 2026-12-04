mod catalogue_asset;
mod equipment_upgrade;
mod lifecycle;
mod link;
mod package_source;
mod socket_send;

use link::{beat, set_conn};
pub use link::{close_if_stalled, conn_display};
pub use catalogue_asset::send_set_locale;
pub use package_source::*;
use socket_send::{send_on_socket, send_raw, set_protocol};
pub use socket_send::{send_bytes, send_move, send_run, send_stand, send_use_portal, try_send_bytes};
use engine_wire::protocol::{Incoming, Protocol, SUBPROTOCOL};

use super::{
    clock, ws_url, ConnStatus, MovementTransportEvent,
    ASSISTANT_SERVER_VIEW, CLOCK_COMMANDS, CMDS, FBS_CATALOGUE, FBS_WORLD,
    FBS_WORLD_REVISION, LAST_ACTION_OUTCOME, LAST_ACTION_OUTCOME_SEQ, MAP_INBOX,
    MOVEMENT_TRANSPORT_INBOX, MOVE_INBOX, PATH_INBOX, PENDING_ANIM, PREVIEW, RECV_BUF, RENDER,
    SCREEN_FADE_INBOX, SESSION_INBOX, SESSION_STATE, SKILL_PRESENTATION_INBOX, SNAPSHOT, UI_INBOX,
    UI_STATE, UI_TEXT,
};
use bevy::prelude::Vec2;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use xlqy_core::MapCoord;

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
/// Session-flow frames use the mapping shared with every client.
fn push_session_event(event: &xlqy_wire::S2cKind) {
    if let Some(event) = xlqy_wire::session_link::session_event(event) {
        SESSION_INBOX.lock().unwrap().push(event);
    }
}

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
    RECV_BUF.lock().unwrap().clear();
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
    set_protocol(Protocol::Plain);
    // Offer the engine envelope; an older server ignores the offer and the
    // socket stays plain.
    let Ok(ws) = web_sys::WebSocket::new_with_str(ws_url(), SUBPROTOCOL) else {
        set_conn(ConnStatus::Lost);
        SESSION_INBOX.lock().unwrap().push(xlqy_app::SessionEvent::ConnectionInterrupted);
        return;
    };
    ws.set_binary_type(web_sys::BinaryType::Arraybuffer);
    link::begin_connection();
    WS.with(|slot| *slot.borrow_mut() = Some(ws.clone()));
    let login_ws = ws.clone();
    let onopen = Closure::<dyn FnMut()>::new(move || {
        if !link::is_current_generation(generation) {
            link::detach_and_close(&login_ws);
            return;
        }
        set_protocol(Protocol::from_handshake(Some(login_ws.protocol().as_bytes())));
        let (version, kind) = (xlqy_wire::LOGIN_VERSION, xlqy_core::OnlineClient::Desktop);
        let login = locale_pref::encode_login_with_resume(
            &account, &password, resume_token.as_ref(), version, kind, catalogue_hash,
        );
        send_on_socket(&login_ws, &login);
    });
    ws.set_onopen(Some(onopen.as_ref().unchecked_ref()));
    onopen.forget();
    let onclose = Closure::<dyn FnMut()>::new(move || {
        if !link::is_current_generation(generation) {
            return;
        }
        WS.with(|slot| { slot.borrow_mut().take(); });
        set_conn(ConnStatus::Lost);
        SESSION_INBOX.lock().unwrap().push(xlqy_app::SessionEvent::ConnectionInterrupted);
    });
    ws.set_onclose(Some(onclose.as_ref().unchecked_ref()));
    onclose.forget();
    let onerror = Closure::<dyn FnMut()>::new(move || {
        if link::is_current_generation(generation) {
            set_conn(ConnStatus::Lost);
        }
    });
    ws.set_onerror(Some(onerror.as_ref().unchecked_ref()));
    onerror.forget();
    let message_ws = ws.clone();
    let onmsg = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |e: web_sys::MessageEvent| {
        if !link::is_current_generation(generation) {
            return;
        }
        let Ok(buf) = e.data().dyn_into::<js_sys::ArrayBuffer>() else { return; };
        let bytes = js_sys::Uint8Array::new(&buf).to_vec();
        beat(); // every message, also one part of a split frame (see link::beat)
        let mut rb = RECV_BUF.lock().unwrap();
        rb.extend_from_slice(&bytes);
        loop {
            if rb.len() < 4 { break; }
            let len = u32::from_le_bytes([rb[0], rb[1], rb[2], rb[3]]) as usize;
            if len == 0 || len > 16 * 1024 * 1024 { rb.clear(); break; }
            if rb.len() < 4 + len { break; }
            let payload: Vec<u8> = rb[..4 + len].to_vec();
            rb.drain(..4 + len);
            // Inside the engine envelope when the server agreed to it; one
            // envelope carries one server write, which may be a batch.
            let write = match socket_send::protocol().incoming(&payload) {
                Incoming::Game(write) => write,
                Incoming::Answer(reply) => { send_raw(&message_ws, &reply); continue; }
                Incoming::Ignore => continue,
                Incoming::Malformed => Vec::new(),
            };
            let Some(frames) = xlqy_wire::split_frames(&write) else {
                // Fail closed: the close starts the normal reconnect.
                web_sys::console::error_1(&"malformed engine frame; closing the socket".into());
                rb.clear();
                let _ = message_ws.close();
                break;
            };
            for frame in frames {
                link::dispatch_frame(frame, dispatch_s2c);
            }
        }
    });
    ws.set_onmessage(Some(onmsg.as_ref().unchecked_ref()));
    onmsg.forget();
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
    AUTO_CHARACTER.with(|slot| slot.borrow_mut().take());
    crate::runtime::latency::reset();
    crate::path_correlation::clear();
    set_conn(ConnStatus::Lost);
}

/// Route one decoded s2c payload: drive the login handshake, cache the
/// catalogue, and hand each world snapshot to the renderer via FBS_WORLD.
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
        xlqy_wire::S2cKind::Pong { nonce } => crate::runtime::latency::receive_pong(nonce),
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
                push_session_event(&xlqy_wire::S2cKind::LoginOk(chars));
            }
        }
        event @ (xlqy_wire::S2cKind::CreateCharResult { .. }
        | xlqy_wire::S2cKind::Kick(_)) => {
            clog("[fbs] session: create-char result or kick");
            push_session_event(&event);
        }
        xlqy_wire::S2cKind::TaskPanel {
            kind,
            value,
            npc_id,
        } => match kind {
            xlqy_core::TaskPanelKind::Shop if !value.is_empty() => {
                send_bytes(&xlqy_wire::encode_client_command(
                    &xlqy_app::ClientCommand::OpenShop {
                        shop_id: value,
                        npc_id,
                    },
                ));
            }
            xlqy_core::TaskPanelKind::Store => {
                UI_INBOX.lock().unwrap().push("open:Storage".into());
                UI_INBOX.lock().unwrap().push("open:Inventory".into());
            }
            xlqy_core::TaskPanelKind::TopTen => crate::ranking_inbox::open(),
            other => clog(&format!("[fbs] unsupported task panel: {other:?}")),
        },
        xlqy_wire::S2cKind::RankingList { category, rows } => {
            crate::ranking_inbox::receive(category, rows);
        }
        xlqy_wire::S2cKind::RankingFailed { category, reason } => {
            clog(&format!("[fbs] invalid ranking: {reason}"));
            crate::ranking_inbox::failed(category);
        }
        event @ xlqy_wire::S2cKind::ShopList(_) => {
            let changed = FBS_WORLD
                .lock()
                .unwrap()
                .as_mut()
                .is_some_and(|world| xlqy_wire::apply_s2c_to_world(world, &event));
            if changed {
                FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
                if let xlqy_wire::S2cKind::ShopList(shop) = &event {
                    crate::shop_windows::receive(shop);
                }
            }
        }
        event @ xlqy_wire::S2cKind::ShopResult(_) => {
            let changed = FBS_WORLD
                .lock()
                .unwrap()
                .as_mut()
                .is_some_and(|world| xlqy_wire::apply_s2c_to_world(world, &event));
            if changed {
                FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
            }
        }
        event @ xlqy_wire::S2cKind::VendingView(_) => {
            let changed = FBS_WORLD
                .lock()
                .unwrap()
                .as_mut()
                .is_some_and(|world| xlqy_wire::apply_s2c_to_world(world, &event));
            if changed {
                FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
                UI_INBOX.lock().unwrap().push("open:VendingBuyer".into());
            }
        }
        event @ xlqy_wire::S2cKind::VendingResult(_) => {
            let changed = FBS_WORLD
                .lock()
                .unwrap()
                .as_mut()
                .is_some_and(|world| xlqy_wire::apply_s2c_to_world(world, &event));
            if changed {
                FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
            }
        }
        event @ xlqy_wire::S2cKind::VendingWords(_) => {
            let changed = FBS_WORLD
                .lock()
                .unwrap()
                .as_mut()
                .is_some_and(|world| xlqy_wire::apply_s2c_to_world(world, &event));
            if changed {
                FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
                UI_INBOX.lock().unwrap().push("open:VendingMessages".into());
            }
        }
        xlqy_wire::S2cKind::Catalogue(idefs, sdefs, entity_visuals, task_query, craft_recipes) => {
            clog(&format!(
                "[fbs] catalogue: {} items, {} skills, {} entity visuals, {} task query rows, {} craft recipes",
                idefs.len(),
                sdefs.len(),
                entity_visuals.len(),
                task_query.len(),
                craft_recipes.len()
            ));
            crate::runtime::inbox::install_catalogue((
                idefs,
                sdefs,
                entity_visuals,
                task_query,
                craft_recipes,
            ));
        }
        xlqy_wire::S2cKind::World(mut world) => {
            // A full World is also used as a business-state projection after
            // dialogue/task changes. It is an authoritative placement
            // baseline only for initial admission or an actual map change;
            // treating every projection as placement used to erase an
            // in-flight owning-client walk/talk intent.
            // The first world of a connection (also a reconnect that kept
            // the last frame on screen) is always a placement baseline.
            let first_world = link::take_first_world();
            if let Some(catalogue) = FBS_CATALOGUE.lock().unwrap().as_ref() {
                xlqy_wire::session_link::hydrate_from_catalogue(&mut world, catalogue);
            }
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
            let placement_baseline =
                xlqy_wire::session_link::merge_baseline(&mut FBS_WORLD.lock().unwrap(), *world)
                    || first_world;
            FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
            if placement_baseline {
                crate::runtime::inbox::begin_placement();
            }
            set_conn(ConnStatus::Live); // first world snapshot ⇒ fully connected
            SESSION_INBOX
                .lock()
                .unwrap()
                .push(xlqy_app::SessionEvent::EnteredGame);
        }
        event @ xlqy_wire::S2cKind::EnterMap { .. } => {
            let changed = {
                let mut world = FBS_WORLD.lock().unwrap();
                world
                    .as_mut()
                    .map(|world| xlqy_wire::apply_s2c_to_world(world, &event))
                    .unwrap_or(false)
            };
            if changed {
                // Explicit map entry/teleport is a new authoritative
                // placement baseline, unlike ordinary movement acks.
                FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
                crate::runtime::inbox::begin_placement();
                if wire_log_on() {
                    clog("[fbs] applied enter-map baseline");
                }
            }
        }
        event @ (xlqy_wire::S2cKind::StateUpdate { .. }
        | xlqy_wire::S2cKind::AttrUpdate { .. }
        | xlqy_wire::S2cKind::Inventory { .. }
        | xlqy_wire::S2cKind::EquipmentUpgrade(_)
        | xlqy_wire::S2cKind::EquipmentRefine(_)
        | xlqy_wire::S2cKind::EquipmentInlay(_)
        | xlqy_wire::S2cKind::EquipmentRecycle(_)
        | xlqy_wire::S2cKind::MountAppearance(_)
        | xlqy_wire::S2cKind::CraftResult(_)
        | xlqy_wire::S2cKind::GoldUpdate { .. }
        | xlqy_wire::S2cKind::PkUpdate { .. } | xlqy_wire::S2cKind::MapPkMode { .. }
        | xlqy_wire::S2cKind::SkillList { .. }
        | xlqy_wire::S2cKind::NpcVisibility(_)
        | xlqy_wire::S2cKind::NpcChanged(_)
        | xlqy_wire::S2cKind::NpcDespawned(_)
        | xlqy_wire::S2cKind::NpcUpdate { .. }
        | xlqy_wire::S2cKind::NpcDied { .. }
        | xlqy_wire::S2cKind::FloorItem { .. }
        | xlqy_wire::S2cKind::PlayerRun { .. }
        | xlqy_wire::S2cKind::PlayerStand { .. }
        | xlqy_wire::S2cKind::PlayerSit { .. }
        | xlqy_wire::S2cKind::PlayerJump(_)
        | xlqy_wire::S2cKind::EntityMovement(_)
        | xlqy_wire::S2cKind::ActionResult(_)
        | xlqy_wire::S2cKind::DialogueNode(_)
        | xlqy_wire::S2cKind::Chat(_)
        | xlqy_wire::S2cKind::TaskSnapshot(_)
        | xlqy_wire::S2cKind::TeamUpdate { .. }
        | xlqy_wire::S2cKind::TeamInvitation { .. }
        | xlqy_wire::S2cKind::TeamApplication { .. }
        | xlqy_wire::S2cKind::FriendList(_)
        | xlqy_wire::S2cKind::FriendProfile(_)
        | xlqy_wire::S2cKind::FriendInvitation { .. }
        | xlqy_wire::S2cKind::FriendRelations { .. }
        | xlqy_wire::S2cKind::TradeInvitation(_)
        | xlqy_wire::S2cKind::TradeState(_)
        | xlqy_wire::S2cKind::GuildInfo(_)
        | xlqy_wire::S2cKind::GuildMemberDelta { .. }
        | xlqy_wire::S2cKind::GuildNoticeDelta { .. }
        | xlqy_wire::S2cKind::GuildInvitation(_)
        | xlqy_wire::S2cKind::GuildApplication(_)
        | xlqy_wire::S2cKind::GuildCommandResult(_)
        | xlqy_wire::S2cKind::GuildUpdate { .. }) => {
            crate::runtime::inbox::record_combat_event(&event);
            let local_actor = FBS_WORLD
                .lock()
                .unwrap()
                .as_ref()
                .map(|world| format!("entity/player/{}", world.char.name));
            if let xlqy_wire::S2cKind::ActionResult(result) = &event {
                if result.kind == xlqy_wire::session_link::ACTION_KIND_TRUST_MANAGE {
                    push_session_event(&event);
                    return;
                }
                crate::assistant_messages::sync_world();
                crate::action_observation::record(result);
                if local_actor.as_deref() == Some(result.actor_id.as_str()) {
                    *LAST_ACTION_OUTCOME.lock().unwrap() = Some(result.clone());
                    LAST_ACTION_OUTCOME_SEQ.fetch_add(1, Ordering::Relaxed);
                    if let Some(feedback) = crate::resource_presentation::feedback_from_action(
                        result.kind,
                        result.result,
                        &result.reason,
                        &result.actor_id,
                        &result.target_id,
                        &result.skill_id,
                        result.direction,
                        &result.ability,
                        FBS_WORLD
                            .lock()
                            .unwrap()
                            .as_ref()
                            .and_then(|world| {
                                world.entities.iter().find(|e| e.id == result.target_id)
                            })
                            .map_or(0, |entity| entity.resource_delay_seconds),
                    ) {
                        crate::resource_presentation::enqueue(feedback);
                    }
                    if let Some(feedback) = crate::item_preparation::feedback_from_action(
                        result.kind,
                        result.result,
                        &result.reason,
                        &result.item_name,
                    ) {
                        crate::item_preparation::enqueue(feedback);
                    }
                }
            }
            crate::craft_preparation::enqueue_from_s2c(&event);
            match &event {
                xlqy_wire::S2cKind::PlayerSit { id }
                    if local_actor.as_deref() == Some(id.as_str()) =>
                {
                    *PENDING_ANIM.lock().unwrap() = Some(super::PendingActorAction {
                        action: "打坐".into(),
                        direction: None,
                    });
                }
                xlqy_wire::S2cKind::PlayerRun { id, .. }
                | xlqy_wire::S2cKind::PlayerStand { id, .. }
                    if local_actor.as_deref() == Some(id.as_str()) =>
                {
                    *PENDING_ANIM.lock().unwrap() = Some(super::PendingActorAction {
                        action: String::new(),
                        direction: None,
                    });
                }
                xlqy_wire::S2cKind::PlayerJump(jump) => {
                    crate::runtime::inbox::REMOTE_JUMP_INBOX.lock().unwrap().push(jump.clone())
                }
                _ => {}
            }
            let (changed, accepted_local_action, movement_event) = {
                let mut world = FBS_WORLD.lock().unwrap();
                let accepted_local_action = world.as_ref().and_then(|world| {
                    local_basic_attack_action(world, &event)
                        .or_else(|| local_appearance_action(world, &event))
                });
                let movement_event = world.as_ref().and_then(|world| match &event {
                    xlqy_wire::S2cKind::PlayerRun {
                        id,
                        dest_x,
                        dest_y,
                        speed,
                        ..
                    } if local_actor.as_deref() == Some(id.as_str()) => {
                        Some(MovementTransportEvent::LocalRun {
                            destination: Vec2::new(f32::from(*dest_x), f32::from(*dest_y)),
                        })
                    }
                    xlqy_wire::S2cKind::PlayerRun {
                        id,
                        dest_x,
                        dest_y,
                        speed,
                        ..
                    } => crate::movement_sync::peer_manual_path::run_event(
                        world,
                        id,
                        MapCoord {
                            x: i32::from(*dest_x),
                            y: i32::from(*dest_y),
                        },
                        *speed,
                    )
                    .map(MovementTransportEvent::PeerManual),
                    xlqy_wire::S2cKind::PlayerStand { id, x, y, .. } => {
                        crate::movement_sync::peer_manual_path::stand_event(
                            world,
                            id,
                            MapCoord {
                                x: i32::from(*x),
                                y: i32::from(*y),
                            },
                        )
                        .map(MovementTransportEvent::PeerManual)
                    }
                    _ => None,
                });
                let changed = world
                    .as_mut()
                    .map(|world| xlqy_wire::apply_s2c_to_world(world, &event))
                    .unwrap_or(false);
                equipment_upgrade::send_refresh(world.as_mut());
                crate::action_observation::record_transport_application(&event, world.as_ref());
                (changed, accepted_local_action, movement_event)
            };
            if let Some(movement_event) = movement_event {
                MOVEMENT_TRANSPORT_INBOX
                    .lock()
                    .unwrap()
                    .push(movement_event);
            }
            if let Some(action) = accepted_local_action {
                *PENDING_ANIM.lock().unwrap() = Some(action);
            }
            if changed {
                if matches!(
                    event,
                    xlqy_wire::S2cKind::StateUpdate { .. }
                        | xlqy_wire::S2cKind::AttrUpdate { .. }
                        | xlqy_wire::S2cKind::Inventory { .. }
                        | xlqy_wire::S2cKind::EquipmentUpgrade(_)
                        | xlqy_wire::S2cKind::EquipmentRefine(_)
                        | xlqy_wire::S2cKind::EquipmentInlay(_)
                        | xlqy_wire::S2cKind::EquipmentRecycle(_)
                        | xlqy_wire::S2cKind::MountAppearance(_)
                        | xlqy_wire::S2cKind::CraftResult(_)
                        | xlqy_wire::S2cKind::Chat(_)
                        | xlqy_wire::S2cKind::GoldUpdate { .. }
                        | xlqy_wire::S2cKind::PkUpdate { .. }
                        | xlqy_wire::S2cKind::SkillList { .. }
                        | xlqy_wire::S2cKind::NpcVisibility(_)
                        | xlqy_wire::S2cKind::NpcChanged(_)
                        | xlqy_wire::S2cKind::NpcDespawned(_)
                        | xlqy_wire::S2cKind::NpcDied { .. }
                        | xlqy_wire::S2cKind::FloorItem { .. }
                        | xlqy_wire::S2cKind::ActionResult(_)
                        | xlqy_wire::S2cKind::DialogueNode(_)
                        | xlqy_wire::S2cKind::TaskSnapshot(_)
                        | xlqy_wire::S2cKind::TeamUpdate { .. }
                        | xlqy_wire::S2cKind::TeamInvitation { .. }
                        | xlqy_wire::S2cKind::TeamApplication { .. }
                        | xlqy_wire::S2cKind::FriendList(_)
                        | xlqy_wire::S2cKind::FriendProfile(_)
                        | xlqy_wire::S2cKind::FriendInvitation { .. }
                        | xlqy_wire::S2cKind::FriendRelations { .. }
                        | xlqy_wire::S2cKind::TradeInvitation(_)
                        | xlqy_wire::S2cKind::TradeState(_)
                        | xlqy_wire::S2cKind::GuildInfo(_)
                        | xlqy_wire::S2cKind::GuildMemberDelta { .. }
                        | xlqy_wire::S2cKind::GuildNoticeDelta { .. }
                        | xlqy_wire::S2cKind::GuildInvitation(_)
                        | xlqy_wire::S2cKind::GuildApplication(_)
                        | xlqy_wire::S2cKind::GuildCommandResult(_)
                        | xlqy_wire::S2cKind::GuildUpdate { .. }
                ) {
                    // Screen projections consume these typed domains. Actor
                    // movement remains outside this revision so it cannot
                    // force expensive screen-tree reconstruction every tick.
                    FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
                }
                if wire_log_on() {
                    clog("[fbs] applied typed world event");
                }
            }
        }
        xlqy_wire::S2cKind::MoveResult { x, y, accepted } => {
            if wire_log_on() {
                clog(&format!("[fbs] move-result: ({x},{y}) accepted={accepted}"));
            }
            {
                let mut world = FBS_WORLD.lock().unwrap();
                if let Some(world) = world.as_mut() {
                    let event = xlqy_wire::S2cKind::MoveResult { x, y, accepted };
                    let _ = xlqy_wire::apply_s2c_to_world(world, &event);
                }
            }
            MOVE_INBOX.lock().unwrap().push((x, y, accepted));
        }
        xlqy_wire::S2cKind::MoveAck(ack) => {
            if wire_log_on() {
                clog(&format!(
                    "[fbs] move-ack: seq={} kind={:?} ({},{})",
                    ack.acked_client_move_seq, ack.kind, ack.position.x, ack.position.y
                ));
            }
            let accepted = matches!(
                ack.kind,
                xlqy_wire::MoveAckKind::Ack | xlqy_wire::MoveAckKind::Stale
            );
            {
                let mut world = FBS_WORLD.lock().unwrap();
                if let Some(world) = world.as_mut() {
                    let event = xlqy_wire::S2cKind::MoveAck(ack.clone());
                    let _ = xlqy_wire::apply_s2c_to_world(world, &event);
                }
            }
            MOVE_INBOX
                .lock()
                .unwrap()
                .push((ack.position.x, ack.position.y, accepted));
        }
        xlqy_wire::S2cKind::SkillPresentation(event) => {
            if wire_log_on() {
                clog(&format!(
                    "[fbs] skill-presentation: kind={:?} cast={} phase={} skill={}",
                    event.kind, event.cast_id, event.geometry_phase, event.skill_id
                ));
            }
            SKILL_PRESENTATION_INBOX.lock().unwrap().push(event);
        }
        xlqy_wire::S2cKind::ScreenFade(fade) => SCREEN_FADE_INBOX.lock().unwrap().push(fade),
        event @ (xlqy_wire::S2cKind::MapPresentation { .. }
        | xlqy_wire::S2cKind::LevelUp { .. }) => crate::runtime::inbox::route_map_presentation(event),
        xlqy_wire::S2cKind::ActorMotionPlan(plan) => {
            let accepted = FBS_WORLD.lock().unwrap().as_mut().is_some_and(|world| {
                xlqy_wire::apply_s2c_to_world(
                    world,
                    &xlqy_wire::S2cKind::ActorMotionPlan(plan.clone()),
                )
            });
            if accepted {
                MOVEMENT_TRANSPORT_INBOX
                    .lock()
                    .unwrap()
                    .push(MovementTransportEvent::Typed(
                        xlqy_core::ActorMotionEvent::Plan(plan),
                    ));
            }
        }
        xlqy_wire::S2cKind::ActorRunReaffirmed(event) => {
            let accepted = FBS_WORLD.lock().unwrap().as_mut().is_some_and(|world| {
                xlqy_wire::apply_s2c_to_world(
                    world,
                    &xlqy_wire::S2cKind::ActorRunReaffirmed(event.clone()),
                )
            });
            if accepted {
                MOVEMENT_TRANSPORT_INBOX
                    .lock()
                    .unwrap()
                    .push(MovementTransportEvent::Typed(
                        xlqy_core::ActorMotionEvent::Reaffirmed(event),
                    ));
            }
        }
        xlqy_wire::S2cKind::ActorMotionStopped(stopped) => {
            let accepted = FBS_WORLD.lock().unwrap().as_mut().is_some_and(|world| {
                xlqy_wire::apply_s2c_to_world(
                    world,
                    &xlqy_wire::S2cKind::ActorMotionStopped(stopped.clone()),
                )
            });
            if accepted {
                FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
                MOVEMENT_TRANSPORT_INBOX
                    .lock()
                    .unwrap()
                    .push(MovementTransportEvent::Typed(
                        xlqy_core::ActorMotionEvent::Stopped(stopped),
                    ));
            }
        }
        xlqy_wire::S2cKind::AssistantSnapshot(state) => {
            let mut view = ASSISTANT_SERVER_VIEW.lock().unwrap();
            let runtime_applied = view.apply_runtime(
                state.run_id,
                state.runtime_revision,
                state.config_revision,
                state.phase,
                state.run_checkbox_checked,
                state.reason,
                state.target_entity_id,
                state.current_skill_id,
            );
            if let Some(statistics) = state.statistics {
                view.apply_statistics(state.run_id, statistics);
            }
            if !runtime_applied {
                return;
            }
            view.observe_snapshot_start(state.run_id, state.started_at_server_ms);
            if let Some(config) = state.validated_config.clone() {
                let pending = view.config_editor.pending_request_id;
                view.config_editor.apply_server(
                    state.config_version,
                    state.config_revision,
                    config,
                );
                if let Some(request) = pending {
                    if !view.config_editor.saving {
                        crate::assistant_window::finish(
                            request,
                            !view.config_editor.dirty && !view.config_editor.conflict,
                        );
                    }
                }
            }
        }
        xlqy_wire::S2cKind::AssistantStateChanged(state) => {
            let notice = ASSISTANT_SERVER_VIEW.lock().unwrap().apply_change(state);
            if let Some(notice) = notice {
                if let Some(world) = FBS_WORLD.lock().unwrap().as_mut() {
                    if xlqy_core::assistant::lifecycle::record(world, notice) {
                        FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        }
        xlqy_wire::S2cKind::AssistantControlResult(result) => {
            clog(&format!(
                "[assistant] control request={} kind={} reason={} runtime_rev={} config_rev={}",
                result.client_request_id,
                result.kind,
                result.reason,
                result.runtime_revision,
                result.config_revision,
            ));
            let mut view = ASSISTANT_SERVER_VIEW.lock().unwrap();
            view.apply_control_receipt(result.client_request_id, result.kind, result.reason);
            if result.kind != 0 {
                crate::assistant_window::finish(result.client_request_id, false);
            }
        }
        xlqy_wire::S2cKind::AssistantConfigChanged {
            config_revision,
            config_version,
            validated_config,
        } => {
            let mut view = ASSISTANT_SERVER_VIEW.lock().unwrap();
            view.config_revision = config_revision;
            let pending = view.config_editor.pending_request_id;
            view.config_editor
                .apply_server(config_version, config_revision, validated_config);
            if let Some(request) = pending {
                if !view.config_editor.saving {
                    crate::assistant_window::finish(
                        request,
                        !view.config_editor.dirty && !view.config_editor.conflict,
                    );
                }
            }
        }
        xlqy_wire::S2cKind::Heartbeat {
            server_time_ms,
            sequence,
            session_revision,
        } => {
            crate::runtime::latency::heartbeat_received(server_time_ms, try_send_bytes);
            if wire_log_on() {
                clog(&format!(
                        "[fbs] heartbeat: seq={sequence} server_time_ms={server_time_ms} rev={session_revision}"
                    ));
            }
            set_conn(ConnStatus::Live);
        }
        event @ (xlqy_wire::S2cKind::LoginFail(_)
        | xlqy_wire::S2cKind::SelectCharFail(_)
        | xlqy_wire::S2cKind::DeleteCharResult { .. }) => {
            // Source RecvPlayerGetFail keeps character select (Main.cpp:387-391).
            clog("[fbs] lobby reply (login or select refusal, character delete)");
            push_session_event(&event);
        }
        xlqy_wire::S2cKind::Invalid(error) => {
            if wire_log_on() {
                clog(&format!("[fbs] invalid s2c: {error}"));
            }
        }
        xlqy_wire::S2cKind::Other(kind) => {
            if !crate::runtime::inbox::receive_other(kind, payload) && wire_log_on() {
                clog(&format!("[fbs] unhandled s2c kind={kind}"));
            }
        }
    }
}

fn local_basic_attack_action(
    world: &xlqy_core::WorldSnapshot,
    event: &xlqy_wire::S2cKind,
) -> Option<super::PendingActorAction> {
    let xlqy_wire::S2cKind::ActionResult(action) = event else {
        return None;
    };
    super::accepted_local_basic_attack_action(world, action)
}

fn local_appearance_action(
    world: &xlqy_core::WorldSnapshot,
    event: &xlqy_wire::S2cKind,
) -> Option<super::PendingActorAction> {
    let xlqy_wire::S2cKind::ActionResult(action) = event else {
        return None;
    };
    super::accepted_local_appearance_action(world, action)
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
