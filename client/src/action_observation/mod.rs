//! Bounded, read-only test evidence. Never used for gameplay or sent to a server.
#[cfg(any(target_arch = "wasm32", test))]
mod model;
mod projection;
#[cfg(any(target_arch = "wasm32", test))]
mod transport;
#[cfg(any(target_arch = "wasm32", test))]
mod transport_projection;
pub(crate) use projection::action_view;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub(crate) use web::{
    install, new_connection, record, record_transport, record_transport_application,
};
#[cfg(test)]
mod tests;
