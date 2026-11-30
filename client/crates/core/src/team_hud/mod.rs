//! Source team list HUD (原版 `Team.cpp` `KmTeam::DrawList`, drawn by
//! `GameMain.cpp` at (664, 18) below the minimap): a pure projection of the
//! private team roster. Its row menu lives in [`crate::player_menu`].

mod model;
mod projection;

#[cfg(test)]
mod tests;

pub use model::TeamHudRow;
pub use projection::team_hud_rows;
