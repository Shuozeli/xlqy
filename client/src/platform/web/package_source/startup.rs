//! The page's startup loading bar (`window.xlqyLoading`, client/web/loading.js)
//! is told by the client which stage it is in: the content index loads
//! (加载资源索引), the client starts (启动中), and the first frame has been
//! drawn, which removes the bar. A page without the script (an embedding
//! that does not show it) simply ignores these calls.

use bevy::prelude::*;
use wasm_bindgen::JsValue;

use crate::package_assets::stream::waiters::should_dismiss_startup_overlay;

fn call(method: &str, argument: Option<&str>) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Ok(loading) = js_sys::Reflect::get(&window, &JsValue::from_str("xlqyLoading")) else {
        return;
    };
    let Ok(function) = js_sys::Reflect::get(&loading, &JsValue::from_str(method)) else {
        return;
    };
    let Some(function) = wasm_bindgen::JsCast::dyn_ref::<js_sys::Function>(&function) else {
        return;
    };
    let _ = match argument {
        Some(argument) => function.call1(&loading, &JsValue::from_str(argument)),
        None => function.call0(&loading),
    };
}

/// Report a startup stage (`index`, `start`) to the page bar.
pub(super) fn stage(name: &str) {
    call("stage", Some(name));
}

/// Removes the page bar once a frame has been drawn and the asset stream is
/// ready (index loaded or known missing), so the stages show in order.
pub(super) fn first_frame(mut updates: Local<u32>, mut reported: Local<bool>) {
    if *reported {
        return;
    }
    *updates = updates.saturating_add(1);
    if should_dismiss_startup_overlay(*updates, super::stream::is_ready()) {
        call("done", None);
        *reported = true;
    }
}
