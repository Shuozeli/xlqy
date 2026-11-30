//! The document owns the online connection, including when entering bfcache.
use std::cell::RefCell;
use wasm_bindgen::{closure::Closure, JsCast, JsValue};

thread_local! {
    // One owned callback per document, not one leaked callback per login.
    static PAGE_HIDE: RefCell<Option<Closure<dyn FnMut(web_sys::Event)>>> =
        const { RefCell::new(None) };
}

pub(in super::super) fn install() -> Result<(), JsValue> {
    PAGE_HIDE.with(|slot| {
        if slot.borrow().is_some() {
            return Ok(());
        }
        let window = web_sys::window().ok_or_else(|| JsValue::from_str("missing window"))?;
        let callback = Closure::<dyn FnMut(web_sys::Event)>::new(|_| {
            // pagehide also runs when Chrome preserves the document for Back.
            // visibilitychange is deliberately not used: switching tabs must
            // not disconnect a player or stop their online assistant.
            super::super::disconnect();
            // A cached document can resume without rerunning startup. Feed the
            // existing session state machine so it returns to Login on restore.
            super::super::SESSION_INBOX
                .lock()
                .unwrap()
                .push(xlqy_app::SessionEvent::ConnectionLost);
        });
        window.add_event_listener_with_callback("pagehide", callback.as_ref().unchecked_ref())?;
        *slot.borrow_mut() = Some(callback);
        Ok(())
    })
}
