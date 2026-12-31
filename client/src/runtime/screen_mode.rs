//! 显示模式 (窗口/全屏): source `Option.cpp:16-24` → `KmGame::SetScreenMode`
//! (GameMain.cpp:2774-2790) really switches the window.
//!
//! - Native desktop: the chosen mode drives the primary window's mode. Like
//!   the Electron window it opens in a window, whatever was stored.
//! - Browser and Electron (both run the WASM build): the page's Fullscreen
//!   API on the `#game-frame` element. Electron's BrowserWindow follows the
//!   page into and out of fullscreen. A browser only grants fullscreen to a
//!   user gesture, so a request is made only when a click changed the mode
//!   (the 显示模式 card or 恢复默认); at load the card adopts the page's real
//!   state instead of the stored preference. `fullscreenchange` (including
//!   the browser's own Esc) and a refused request both re-read the real
//!   state, so the card never claims 全屏 in a window.

use xlqy_core::{ScreenMode, UiModel};

/// The primary window, borrowed so that only a real change marks it changed.
pub(crate) type Window<'w> = bevy::prelude::Mut<'w, bevy::window::Window>;

/// The mode last applied to (or read from) the window.
#[derive(Default)]
pub(crate) struct Synced {
    last: Option<ScreenMode>,
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn sync(model: &mut UiModel, window: Option<Window<'_>>, synced: &mut Synced) {
    if synced.last.is_none() && crate::net::desktop_shell::is_running() {
        model.screen_mode = ScreenMode::Windowed;
    }
    if synced.last == Some(model.screen_mode) {
        return;
    }
    let Some(mut window) = window else { return };
    let desired = match model.screen_mode {
        ScreenMode::Windowed => bevy::window::WindowMode::Windowed,
        ScreenMode::Fullscreen => {
            bevy::window::WindowMode::BorderlessFullscreen(bevy::window::MonitorSelection::Current)
        }
    };
    if window.mode != desired {
        window.mode = desired;
    }
    synced.last = Some(model.screen_mode);
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn sync(model: &mut UiModel, _window: Option<Window<'_>>, synced: &mut Synced) {
    let Some(last) = synced.last else {
        web::listen();
        model.screen_mode = web::actual();
        synced.last = Some(model.screen_mode);
        return;
    };
    if web::take_changed() {
        model.screen_mode = web::actual();
        synced.last = Some(model.screen_mode);
    } else if model.screen_mode != last {
        web::request(model.screen_mode);
        synced.last = Some(model.screen_mode);
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicBool, Ordering};
    use wasm_bindgen::prelude::*;
    use wasm_bindgen::JsCast;
    use xlqy_core::ScreenMode;

    /// The element the page shows full screen (client/index.html).
    const GAME_ELEMENT: &str = "game-frame";

    /// Set by `fullscreenchange` and by a refused request: re-read the state.
    static CHANGED: AtomicBool = AtomicBool::new(false);

    thread_local! {
        static FULLSCREEN_LISTENER: RefCell<Option<Closure<dyn FnMut()>>> = const { RefCell::new(None) };
        static PROMISE_REJECTED: RefCell<Option<Closure<dyn FnMut(JsValue)>>> = const { RefCell::new(None) };
    }

    fn document() -> Option<web_sys::Document> {
        web_sys::window()?.document()
    }

    pub(super) fn actual() -> ScreenMode {
        if document().and_then(|document| document.fullscreen_element()).is_some() {
            ScreenMode::Fullscreen
        } else {
            ScreenMode::Windowed
        }
    }

    pub(super) fn take_changed() -> bool {
        CHANGED.swap(false, Ordering::Relaxed)
    }

    fn mark_changed() {
        CHANGED.store(true, Ordering::Relaxed);
    }

    pub(super) fn listen() {
        FULLSCREEN_LISTENER.with(|slot| {
            if slot.borrow().is_some() {
                return;
            }
            let Some(document) = document() else { return };
            let on_change = Closure::<dyn FnMut()>::new(mark_changed);
            let _ = document.add_event_listener_with_callback(
                "fullscreenchange",
                on_change.as_ref().unchecked_ref(),
            );
            *slot.borrow_mut() = Some(on_change);
        });
    }

    /// Call `method` on `target` and re-read the state if it is missing,
    /// throws or its promise rejects (no gesture, or not allowed here).
    fn call_promise(target: &JsValue, method: &str) {
        let function = js_sys::Reflect::get(target, &JsValue::from_str(method))
            .ok()
            .and_then(|value| value.dyn_into::<js_sys::Function>().ok());
        let Some(function) = function else {
            mark_changed();
            return;
        };
        match function.call0(target) {
            Ok(result) => {
                if let Ok(promise) = result.dyn_into::<js_sys::Promise>() {
                    PROMISE_REJECTED.with(|slot| {
                        let mut guard = slot.borrow_mut();
                        let refused = guard
                            .get_or_insert_with(|| Closure::<dyn FnMut(JsValue)>::new(|_| mark_changed()));
                        let _ = promise.catch(refused);
                    });
                }
            }
            Err(_) => mark_changed(),
        }
    }

    pub(super) fn request(mode: ScreenMode) {
        let Some(document) = document() else { return };
        match mode {
            ScreenMode::Fullscreen if document.fullscreen_element().is_none() => {
                match document.get_element_by_id(GAME_ELEMENT) {
                    Some(element) => call_promise(&element.into(), "requestFullscreen"),
                    None => mark_changed(),
                }
            }
            ScreenMode::Windowed if document.fullscreen_element().is_some() => {
                call_promise(&document.into(), "exitFullscreen");
            }
            // Already in the requested state: keep the card on it.
            _ => mark_changed(),
        }
    }
}
