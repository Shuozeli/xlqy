use super::{model::History, projection::report};
use super::{
    transport::{applied_pose, capture, TransportHistory},
    transport_projection,
};
use std::cell::RefCell;
use wasm_bindgen::{prelude::*, JsCast};

thread_local! {
    static HISTORY: RefCell<Option<History>> = const { RefCell::new(None) };
    static TRANSPORT: RefCell<Option<TransportHistory>> = const { RefCell::new(None) };
}

pub(crate) fn new_connection() {
    TRANSPORT.with(|slot| {
        if let Some(history) = slot.borrow_mut().as_mut() {
            history.new_connection();
        }
    });
    HISTORY.with(|slot| {
        if let Some(history) = slot.borrow_mut().as_mut() {
            history.new_connection();
        }
    });
}

pub(crate) fn record_transport(message: &xlqy_wire::S2cKind) {
    TRANSPORT.with(|slot| {
        if let Some(history) = slot.borrow_mut().as_mut() {
            if let Some(event) = capture(message) {
                history.record(&event);
            }
        }
    });
}

pub(crate) fn record_transport_application(
    message: &xlqy_wire::S2cKind,
    world: Option<&xlqy_core::WorldSnapshot>,
) {
    TRANSPORT.with(|slot| {
        if let Some(history) = slot.borrow_mut().as_mut() {
            if let Some(event) = applied_pose(message, world) {
                history.record(&event);
            }
        }
    });
}

fn serialized(value: &impl serde::Serialize) -> JsValue {
    JsValue::from_str(&serde_json::to_string(value).expect("typed test observation serialization"))
}

pub(crate) fn record(action: &xlqy_wire::ActionOutcome) {
    HISTORY.with(|slot| {
        if let Some(history) = slot.borrow_mut().as_mut() {
            history.record(action);
        }
    });
}

// Called only for debug-simulation pages; production pages allocate no history.
pub(crate) fn install(win: &web_sys::Window) {
    HISTORY.with(|slot| *slot.borrow_mut() = Some(History::default()));
    TRANSPORT.with(|slot| *slot.borrow_mut() = Some(TransportHistory::default()));
    let transport_read = Closure::<dyn FnMut(u32) -> JsValue>::new(|after| {
        TRANSPORT.with(|slot| {
            serialized(&transport_projection::report(
                slot.borrow().as_ref().expect("installed transport history"),
                after,
            ))
        })
    });
    let _ = js_sys::Reflect::set(
        win,
        &JsValue::from_str("xlqy_transport_history"),
        transport_read.as_ref().unchecked_ref(),
    );
    transport_read.forget();
    let read = Closure::<dyn FnMut(u32) -> JsValue>::new(|after| {
        HISTORY.with(|slot| {
            serialized(&report(
                slot.borrow().as_ref().expect("installed history"),
                after,
            ))
        })
    });
    let _ = js_sys::Reflect::set(
        win,
        &JsValue::from_str("xlqy_action_history"),
        read.as_ref().unchecked_ref(),
    );
    read.forget();
}
