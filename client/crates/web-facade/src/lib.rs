//! XLQY text web client facade (网页端): the normal game client without map
//! or sprite rendering.
//!
//! - [`client`]: sans-IO session driver over `xlqy_app::update_session`, the
//!   shared FlatBuffers wire and the shared world store.
//! - [`projection`]: typed text-UI projections (session screens, character
//!   sheet, bag, warehouse, friends with 客户端在线/网页端在线).
//! - `bindings` (wasm32 only): the wasm-bindgen surface used by TypeScript.

pub mod client;
pub mod frames;
pub mod game;
pub mod projection;

#[cfg(target_arch = "wasm32")]
mod bindings;
#[cfg(test)]
mod testing;

pub use client::{GameEvent, TransportAction, WebClient, WebUiEvent};
pub use projection::{
    AppView, CharacterRowView, FriendRowView, ItemRowView, ScreenView, SheetView, StatRowView,
};
