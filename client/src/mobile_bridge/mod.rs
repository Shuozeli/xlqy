//! Mobile touch UI <-> Rust Bevy/WASM bridge (`?hud=mobile`).
//!
//! In mobile mode, all PC 800×600 `egui` screens and windows are skipped; Bevy
//! renders ONLY the unified 1:1 game world scene + screen fade + fireworks,
//! while `client/web/mobile/` renders full-bleed mobile Login / Character
//! Select / Character Create, minimalist touch HUD, tiny chat pill + drawer,
//! and all redesigned touch panels over `<canvas id="game">`.

pub mod commands;
#[cfg(target_arch = "wasm32")]
mod js_value;
pub mod snapshot;
pub mod version_gate;

use std::hash::{Hash, Hasher};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Mutex,
};

use bevy_egui::egui;
use serde_json::Value;

use crate::screen_ui::{hud::location::HudLocation, ScreenInputCapture};
use crate::{ui, MapGrid, Walker};

static SNAPSHOT_REV: AtomicU64 = AtomicU64::new(0);
static FULL_SNAPSHOT: Mutex<Value> = Mutex::new(Value::Null);
static LAST_DELTA: Mutex<(u64, u64, Value)> = Mutex::new((0, 0, Value::Null));
static ACTIVE_SHEET: Mutex<String> = Mutex::new(String::new());
static CMD_QUEUE: Mutex<Vec<commands::MobileCmd>> = Mutex::new(Vec::new());
static MODAL_BLOCKING: AtomicBool = AtomicBool::new(false);
static INTERACTIVE_COORDS: Mutex<Vec<[f32; 4]>> = Mutex::new(Vec::new());
#[cfg(target_arch = "wasm32")]
static HUD_LAYOUT_JSON: Mutex<String> = Mutex::new(String::new());

#[derive(Default)]
pub struct MobileBridgeRuntime {
    pub commands: commands::MobileRuntimeState,
    section_cache: snapshot::SectionCache,
    last_core_fp: u64,
    last_motion_fp: u64,
    last_emit_ms: u64,
    prefetched_map_key: String,
}

#[allow(clippy::too_many_arguments)]
fn core_fingerprint(
    in_game: bool,
    conn: crate::ConnStatus,
    session: &xlqy_app::SessionState,
    world_rev: u64,
    ui_rev: u64,
    asst_stamp: (u64, u64, u64, bool, u8, bool),
    grid_loaded: &str,
    cast_active: bool,
    locked_target: Option<&str>,
    dialogue_page: usize,
    active_sheet: &str,
) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    in_game.hash(&mut hasher);
    (conn as u8).hash(&mut hasher);
    format!("{:?}", session.screen).hash(&mut hasher);
    session.is_login_connecting().hash(&mut hasher);
    session.account.hash(&mut hasher);
    session.password.len().hash(&mut hasher);
    session.remember_account.hash(&mut hasher);
    session.remember_login.hash(&mut hasher);
    session.status.hash(&mut hasher);
    version_gate::current_state().1.hash(&mut hasher);
    session.selected.hash(&mut hasher);
    session.new_character_name.hash(&mut hasher);
    session.archetype.asset_key().hash(&mut hasher);
    session.delete_prompt.hash(&mut hasher);
    session.characters.len().hash(&mut hasher);
    for ch in &session.characters {
        ch.name.hash(&mut hasher);
        ch.level.hash(&mut hasher);
    }
    if in_game {
        world_rev.hash(&mut hasher);
        ui_rev.hash(&mut hasher);
        asst_stamp.hash(&mut hasher);
        grid_loaded.hash(&mut hasher);
        cast_active.hash(&mut hasher);
        locked_target.hash(&mut hasher);
        dialogue_page.hash(&mut hasher);
        active_sheet.hash(&mut hasher);
    }
    hasher.finish()
}

fn motion_fingerprint(
    in_game: bool,
    walker: &Walker,
    preparation: &crate::preparation_lifecycle::CastPreparation,
    now_seconds: f64,
) -> u64 {
    if !in_game {
        return 0;
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    ((walker.pos.x / 2.0).round() as i32).hash(&mut hasher);
    ((walker.pos.y / 2.0).round() as i32).hash(&mut hasher);
    walker.moving.hash(&mut hasher);
    if let Some(active) = preparation.active.as_ref() {
        let cur_ms = (now_seconds * 1_000.0).max(0.0);
        let elapsed_ms = (cur_ms - active.started_at_ms as f64).max(0.0);
        let total_ms = f64::from(active.duration_ms.max(50));
        let bucket = (((elapsed_ms / total_ms) * 100.0).clamp(0.0, 100.0) as i32) / 2;
        bucket.hash(&mut hasher);
    }
    hasher.finish()
}

#[allow(clippy::too_many_arguments)]
pub fn sync_frame(
    runtime: &mut MobileBridgeRuntime,
    in_game: bool,
    now_seconds: f64,
    session: &xlqy_app::SessionState,
    session_events: &mut Vec<xlqy_app::SessionEvent>,
    world: &ui::WorldSnapshot,
    model: &mut ui::UiModel,
    walker: &mut Walker,
    grid: &MapGrid,
    location: Option<&HudLocation>,
    preparation: &crate::preparation_lifecycle::CastPreparation,
    actions: &mut crate::Actions,
    ui_events: &mut Vec<ui::UiEvent>,
    dialogue_state: &mut crate::screen_ui::dialogue::DialogueState,
) {
    if let Some(convo) = world.convo.as_ref() {
        dialogue_state.sync(convo);
    }

    let cmds: Vec<commands::MobileCmd> = {
        let mut q = CMD_QUEUE.lock().unwrap();
        q.drain(..).collect()
    };
    let has_server_cursor = in_game
        && world
            .cursor
            .as_ref()
            .is_some_and(|it| !it.name.is_empty() && it.qty > 0);
    let had_ui_cmds = cmds
        .iter()
        .any(|c| c.verb != "stick" && c.verb != "stick_stop")
        || runtime.commands.queued_quick_skill.is_some()
        || has_server_cursor;
    if !cmds.is_empty() || had_ui_cmds {
        commands::execute_commands(
            cmds,
            &mut runtime.commands,
            in_game,
            now_seconds,
            session_events,
            world,
            model,
            walker,
            grid,
            actions,
            ui_events,
            dialogue_state,
        );
    }

    let conn = crate::net::conn_display();
    if !in_game {
        match session.screen {
            xlqy_app::SessionScreen::CharacterSelect => {
                if let Some(ch) = session
                    .characters
                    .get(session.selected)
                    .or_else(|| session.characters.first())
                {
                    if !ch.map.is_empty() && runtime.prefetched_map_key != ch.map {
                        runtime.prefetched_map_key = ch.map.clone();
                        crate::net::prefetch_map(&ch.map);
                    }
                }
            }
            xlqy_app::SessionScreen::CharacterCreate => {
                if runtime.prefetched_map_key != "__create__" {
                    runtime.prefetched_map_key = "__create__".to_owned();
                    crate::net::prefetch_map("杭州城");
                    crate::net::prefetch_map("桃源村");
                }
            }
            _ => {}
        }
    }
    let world_rev = crate::FBS_WORLD_REVISION.load(Ordering::Relaxed);
    let ui_rev = model.presentation_revision();
    let asst_stamp = {
        let av = crate::runtime::inbox::ASSISTANT_SERVER_VIEW.lock().unwrap();
        (
            av.runtime_revision,
            av.config_revision,
            av.statistics.sequence,
            av.run_checkbox_checked,
            av.phase as u8,
            av.config_editor.dirty,
        )
    };
    let active_sheet = ACTIVE_SHEET.lock().unwrap().clone();
    let core_fp = core_fingerprint(
        in_game,
        conn,
        session,
        world_rev,
        ui_rev,
        asst_stamp,
        &grid.loaded_for,
        preparation.active.is_some(),
        model.locked_target_id.as_deref(),
        dialogue_state.page,
        &active_sheet,
    );
    let motion_fp = motion_fingerprint(in_game, walker, preparation, now_seconds);
    let now_ms = (now_seconds * 1_000.0).max(0.0) as u64;
    let cur_rev = SNAPSHOT_REV.load(Ordering::Relaxed);

    let core_changed = core_fp != runtime.last_core_fp || had_ui_cmds || cur_rev == 0;
    let motion_due = in_game
        && motion_fp != runtime.last_motion_fp
        && now_ms.saturating_sub(runtime.last_emit_ms) >= 50;
    let heartbeat_due = in_game && now_ms.saturating_sub(runtime.last_emit_ms) >= 450;

    if core_changed || motion_due || heartbeat_due {
        runtime.last_core_fp = core_fp;
        runtime.last_motion_fp = motion_fp;
        runtime.last_emit_ms = now_ms;
        let prev_rev = cur_rev;
        let next_rev = cur_rev + 1;
        let delta_map = snapshot::update_snapshot(
            &mut runtime.section_cache,
            next_rev,
            in_game,
            now_ms,
            ui_rev,
            world_rev,
            asst_stamp,
            &active_sheet,
            conn,
            session,
            world,
            model,
            walker,
            grid,
            location,
            preparation,
            dialogue_state,
            now_seconds,
        );
        let delta_in_game = delta_map
            .get("inGame")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        {
            let mut full_guard = FULL_SNAPSHOT.lock().unwrap();
            let prev_in_game = full_guard
                .as_object()
                .and_then(|m| m.get("inGame"))
                .and_then(Value::as_bool);
            match (&mut *full_guard, prev_in_game) {
                (Value::Object(full_map), Some(p)) if p == delta_in_game && delta_in_game => {
                    for (k, v) in &delta_map {
                        full_map.insert(k.clone(), v.clone());
                    }
                }
                _ => {
                    *full_guard = Value::Object(delta_map.clone());
                }
            }
        }
        *LAST_DELTA.lock().unwrap() = (prev_rev, next_rev, Value::Object(delta_map));
        SNAPSHOT_REV.store(next_rev, Ordering::Release);
    }
}

pub fn screen_input_capture(
    context: &egui::Context,
    in_game: bool,
    fading: bool,
) -> ScreenInputCapture {
    let viewport = context.viewport_rect();
    if !in_game || fading || MODAL_BLOCKING.load(Ordering::Relaxed) {
        return ScreenInputCapture {
            pointer: true,
            keyboard: true,
            wheel: true,
            pointer_rects: vec![viewport],
        };
    }
    let coords = INTERACTIVE_COORDS.lock().unwrap();
    let mut capture = ScreenInputCapture {
        pointer: false,
        keyboard: false,
        wheel: false,
        pointer_rects: Vec::with_capacity(coords.len()),
    };
    for &[min_x, min_y, max_x, max_y] in coords.iter() {
        let rect = egui::Rect::from_min_max(egui::pos2(min_x, min_y), egui::pos2(max_x, max_y));
        capture.claim_pointer_rect(context, rect);
    }
    capture
}

#[cfg(target_arch = "wasm32")]
pub fn install_web_bindings(win: &web_sys::Window) {
    use std::cell::RefCell;
    use wasm_bindgen::prelude::*;
    use wasm_bindgen::JsCast;

    thread_local! {
        static BACK_HANDLER: RefCell<Option<js_sys::Function>> = const { RefCell::new(None) };
    }

    let api = js_sys::Object::new();

    // poll(lastRev: number) -> object | null
    let poll_fn = Closure::<dyn FnMut(f64) -> JsValue>::new(|last_rev: f64| {
        let rev = SNAPSHOT_REV.load(Ordering::Acquire);
        let last = if last_rev > 0.0 { last_rev as u64 } else { 0 };
        if rev == 0 || last >= rev {
            return JsValue::NULL;
        }
        if last > 0 {
            let delta_guard = LAST_DELTA.lock().unwrap();
            if delta_guard.0 == last && delta_guard.1 == rev {
                return js_value::value_to_js(&delta_guard.2);
            }
        }
        let guard = FULL_SNAPSHOT.lock().unwrap();
        js_value::value_to_js(&guard)
    });
    let _ = js_sys::Reflect::set(&api, &JsValue::from_str("poll"), poll_fn.as_ref().unchecked_ref());
    poll_fn.forget();

    // setActiveSheet(name: string)
    let active_sheet_fn = Closure::<dyn FnMut(JsValue)>::new(|val: JsValue| {
        let next = val.as_string().unwrap_or_default();
        let mut guard = ACTIVE_SHEET.lock().unwrap();
        if *guard != next {
            *guard = next;
        }
    });
    let _ = js_sys::Reflect::set(
        &api,
        &JsValue::from_str("setActiveSheet"),
        active_sheet_fn.as_ref().unchecked_ref(),
    );
    active_sheet_fn.forget();

    // act(verb: string, arg?: string, a?: number, b?: number)
    let act_fn = Closure::<dyn FnMut(JsValue, JsValue, JsValue, JsValue)>::new(
        |verb: JsValue, arg: JsValue, a: JsValue, b: JsValue| {
            let Some(verb) = verb.as_string() else { return };
            let arg = arg.as_string().unwrap_or_default();
            let a = a.as_f64().unwrap_or(0.0).round() as i32;
            let b = b.as_f64().unwrap_or(0.0).round() as i32;
            CMD_QUEUE
                .lock()
                .unwrap()
                .push(commands::MobileCmd { verb, arg, a, b });
        },
    );
    let _ = js_sys::Reflect::set(&api, &JsValue::from_str("act"), act_fn.as_ref().unchecked_ref());
    act_fn.forget();

    // setBlocking(flag: boolean)
    let block_fn = Closure::<dyn FnMut(JsValue)>::new(|flag: JsValue| {
        MODAL_BLOCKING.store(flag.as_bool().unwrap_or(false), Ordering::Relaxed);
    });
    let _ = js_sys::Reflect::set(
        &api,
        &JsValue::from_str("setBlocking"),
        block_fn.as_ref().unchecked_ref(),
    );
    block_fn.forget();

    // setInteractiveRects(flatArray: number[])
    let rects_fn = Closure::<dyn FnMut(JsValue)>::new(|arr_val: JsValue| {
        let Ok(arr) = arr_val.dyn_into::<js_sys::Array>() else {
            INTERACTIVE_COORDS.lock().unwrap().clear();
            return;
        };
        let len = arr.length() as usize;
        let mut out = Vec::with_capacity(len / 4);
        let mut idx = 0;
        while idx + 3 < len {
            let x0 = arr.get(idx as u32).as_f64().unwrap_or(0.0) as f32;
            let y0 = arr.get((idx + 1) as u32).as_f64().unwrap_or(0.0) as f32;
            let x1 = arr.get((idx + 2) as u32).as_f64().unwrap_or(0.0) as f32;
            let y1 = arr.get((idx + 3) as u32).as_f64().unwrap_or(0.0) as f32;
            out.push([x0, y0, x1, y1]);
            idx += 4;
        }
        *INTERACTIVE_COORDS.lock().unwrap() = out;
    });
    let _ = js_sys::Reflect::set(
        &api,
        &JsValue::from_str("setInteractiveRects"),
        rects_fn.as_ref().unchecked_ref(),
    );
    rects_fn.forget();

    // setHudSnapshot(jsonText: string)
    let hud_snap_fn = Closure::<dyn FnMut(JsValue)>::new(|val: JsValue| {
        if let Some(s) = val.as_string() {
            *HUD_LAYOUT_JSON.lock().unwrap() = s;
        }
    });
    let _ = js_sys::Reflect::set(
        &api,
        &JsValue::from_str("setHudSnapshot"),
        hud_snap_fn.as_ref().unchecked_ref(),
    );
    hud_snap_fn.forget();

    // setBackHandler(fn: () => boolean)
    let set_back = Closure::<dyn FnMut(JsValue)>::new(|cb: JsValue| {
        let func = cb.dyn_into::<js_sys::Function>().ok();
        BACK_HANDLER.with(|slot| *slot.borrow_mut() = func);
    });
    let _ = js_sys::Reflect::set(
        &api,
        &JsValue::from_str("setBackHandler"),
        set_back.as_ref().unchecked_ref(),
    );
    set_back.forget();

    // assetUrl(ref: string) -> Promise<string | null>
    let asset_url_fn = Closure::<dyn FnMut(JsValue) -> js_sys::Promise>::new(|ref_val: JsValue| {
        let reference = ref_val.as_string().unwrap_or_default();
        wasm_bindgen_futures::future_to_promise(async move {
            if reference.is_empty() {
                return Ok(JsValue::NULL);
            }
            let uri = crate::screen_ui::hud::assets::runtime_uri(&reference);
            if uri.starts_with("xlqy://") {
                match crate::net::object_url(&uri).await {
                    Some(url) => Ok(JsValue::from_str(&url)),
                    None => Ok(JsValue::NULL),
                }
            } else {
                Ok(JsValue::from_str(&uri))
            }
        })
    });
    let _ = js_sys::Reflect::set(
        &api,
        &JsValue::from_str("assetUrl"),
        asset_url_fn.as_ref().unchecked_ref(),
    );
    asset_url_fn.forget();

    let _ = js_sys::Reflect::set(win, &JsValue::from_str("__xlqyMobile"), &api);

    // Android hardware Back callback (`MainActivity.kt` calls `window.__xlqyHandleBack()`).
    let handle_back = Closure::<dyn FnMut() -> bool>::new(|| {
        BACK_HANDLER.with(|slot| {
            slot.borrow()
                .as_ref()
                .and_then(|func| func.call0(&JsValue::NULL).ok())
                .and_then(|val| val.as_bool())
                .unwrap_or(false)
        })
    });
    let _ = js_sys::Reflect::set(
        win,
        &JsValue::from_str("__xlqyHandleBack"),
        handle_back.as_ref().unchecked_ref(),
    );
    handle_back.forget();

    // Exported HUD bounds for E2E touch automation (`window.__xlqyMobileHud()`).
    let get_mobile_hud = Closure::<dyn FnMut() -> JsValue>::new(|| {
        let guard = HUD_LAYOUT_JSON.lock().unwrap();
        JsValue::from_str(if guard.is_empty() { "{}" } else { guard.as_str() })
    });
    let _ = js_sys::Reflect::set(
        win,
        &JsValue::from_str("__xlqyMobileHud"),
        get_mobile_hud.as_ref().unchecked_ref(),
    );
    get_mobile_hud.forget();

    if crate::runtime_config::is_mobile_hud() {
        version_gate::start_probe();
    }
}
