//! Client error reporting (docs/architecture/client-observability.md).
//!
//! The page's `window.xlqyReport` bridge (client/web/observe, the pinned
//! Sentry SDK) does the reporting; this module feeds it what only the WASM
//! client knows: Rust panics (message, location, backtrace), asset downloads
//! that gave up and the 系统设置 发送错误报告 switch. Without a DSN in the
//! page the bridge is a no-op; native builds report nothing.

use bevy::prelude::*;

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod format;
#[cfg(test)]
mod tests;

/// Installs the panic hook after the engine's own (DefaultPlugins' panic
/// handler replaces any earlier hook), and keeps the bridge in step with
/// the 发送错误报告 option.
pub(crate) struct CrashReportPlugin;

impl Plugin for CrashReportPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(target_arch = "wasm32")]
        {
            install_panic_hook();
            bridge::install_test_panic();
            app.add_systems(Update, sync_switch);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = app;
    }
}

/// An asset download that failed after its retries (`reason` is the
/// retry outcome, never a body).
pub(crate) fn asset_failed(url: &str, reason: &str) {
    #[cfg(target_arch = "wasm32")]
    bridge::call("assetFailed", &[url.into(), reason.into()]);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (url, reason);
}

/// The world compositing path chosen at start-up (`render_path` in the
/// page bridge: a console line and a breadcrumb).
pub(crate) fn render_path(path: &str, detail: &str) {
    #[cfg(target_arch = "wasm32")]
    bridge::call("renderPath", &[path.into(), detail.into()]);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (path, detail);
}

/// Server-pushed on-demand diagnostic log collection (`S2cDiagnosticLogRequest`).
/// Handed straight to `window.xlqyReport.handleDiagnosticLogRequest` (which
/// checks `发送错误报告`, and on Electron delegates to the main process over IPC).
pub(crate) fn diagnostic_log_request(
    request_id: &str,
    upload_url: &str,
    token: &str,
    expires_unix_ms: u64,
    max_bytes: u32,
    include: &str,
) {
    #[cfg(target_arch = "wasm32")]
    bridge::call_diag_log_request(
        request_id,
        upload_url,
        token,
        expires_unix_ms,
        max_bytes,
        include,
    );
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (request_id, upload_url, token, expires_unix_ms, max_bytes, include);
}

#[cfg(target_arch = "wasm32")]
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|location| (location.file(), location.line(), location.column()));
        let backtrace = format::captured_backtrace(&std::backtrace::Backtrace::capture());
        let text = format::panic_text(
            format::payload_message(info.payload()),
            location,
            backtrace.as_deref(),
        );
        bridge::call("panic", &[text.as_str().into()]);
        previous(info);
    }));
}

#[cfg(target_arch = "wasm32")]
fn sync_switch(model: Res<crate::ui::UiRes>, mut reported: Local<Option<bool>>) {
    let on = model.0.system_options[xlqy_core::SystemOption::ErrorReports.index()];
    if *reported != Some(on) {
        bridge::call("setEnabled", &[on.into()]);
        *reported = Some(on);
    }
    for req in crate::runtime::inbox::diag_log::take_pending() {
        diagnostic_log_request(
            &req.request_id,
            &req.upload_url,
            &req.token,
            req.expires_unix_ms,
            req.max_bytes,
            &req.include,
        );
    }
}

#[cfg(target_arch = "wasm32")]
mod bridge {
    use wasm_bindgen::{JsCast, JsValue};

    /// `window.xlqyReport[method](...args)`, silently nothing when the page
    /// has no bridge (a page built before it, or a test page).
    pub(super) fn call(method: &str, args: &[JsValue]) {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Ok(bridge) = js_sys::Reflect::get(&window, &JsValue::from_str("xlqyReport")) else {
            return;
        };
        if bridge.is_undefined() || bridge.is_null() {
            return;
        }
        let Ok(function) = js_sys::Reflect::get(&bridge, &JsValue::from_str(method)) else {
            return;
        };
        let Some(function) = function.dyn_ref::<js_sys::Function>() else {
            return;
        };
        let list = js_sys::Array::new();
        for arg in args {
            list.push(arg);
        }
        let _ = function.apply(&bridge, &list);
    }

    pub(super) fn call_diag_log_request(
        request_id: &str,
        upload_url: &str,
        token: &str,
        expires_unix_ms: u64,
        max_bytes: u32,
        include: &str,
    ) {
        let obj = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&obj, &JsValue::from_str("requestId"), &JsValue::from_str(request_id));
        let _ = js_sys::Reflect::set(&obj, &JsValue::from_str("uploadUrl"), &JsValue::from_str(upload_url));
        let _ = js_sys::Reflect::set(&obj, &JsValue::from_str("token"), &JsValue::from_str(token));
        let _ = js_sys::Reflect::set(&obj, &JsValue::from_str("expiresUnixMs"), &JsValue::from_f64(expires_unix_ms as f64));
        let _ = js_sys::Reflect::set(&obj, &JsValue::from_str("maxBytes"), &JsValue::from_f64(f64::from(max_bytes)));
        let _ = js_sys::Reflect::set(&obj, &JsValue::from_str("include"), &JsValue::from_str(include));
        call("handleDiagnosticLogRequest", &[obj.into()]);
    }

    /// `window.xlqy_test_panic(message)`: a real Rust panic for the error
    /// report E2E, only on `?debug-simulation=1` pages (like xlqy_disconnect).
    pub(super) fn install_test_panic() {
        let Some(window) = web_sys::window() else {
            return;
        };
        let search = window.location().search().unwrap_or_default();
        if !search
            .trim_start_matches('?')
            .split('&')
            .any(|pair| pair == "debug-simulation=1")
        {
            return;
        }
        let hook = wasm_bindgen::closure::Closure::<dyn FnMut(JsValue)>::new(|message: JsValue| {
            let message = message.as_string().unwrap_or_default();
            panic!("test panic: {message}");
        });
        let _ = js_sys::Reflect::set(
            &window,
            &JsValue::from_str("xlqy_test_panic"),
            hook.as_ref().unchecked_ref(),
        );
        hook.forget();
    }
}
