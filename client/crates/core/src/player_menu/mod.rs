//! Cursor menu on a player name outside the chat log: Ctrl+right-click on a
//! player in the world (原版 `PopMenu.cpp`, `GameMain.cpp:763`) and
//! right-click on a team list HUD row (an addition; the source HUD had no
//! mouse handling). The chat log's own menu is [`crate::chat_player_menu`].

mod model;
mod projection;
mod update;

#[cfg(test)]
mod tests;

pub use model::{PlayerMenu, PlayerMenuAction, PlayerMenuSource};
pub use projection::player_menu_actions;
pub(crate) use update::{open, reduce};
