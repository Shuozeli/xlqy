//! Chat sender menu (原版 `ChatMenu.cpp`, Ctrl+右键聊天发言者).
//!
//! The renderer emits [`ChatPlayerAction`]; [`reduce`] turns it into local
//! chat-target state or one name-addressed server action.

mod model;
mod update;

pub use model::ChatPlayerAction;
pub(crate) use update::{reduce, select_private_target};
