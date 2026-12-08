//! 过关特效 on the phone (`docs/stage-clear-fireworks.md`): the shared
//! `xlqy_core::fireworks` show, painted like the desktop
//! (`screen_ui/hud/fireworks`) over the world and the screen fade, under the
//! HUD. It draws on the world canvas, so it never takes a tap.

mod paint;

pub use paint::{draw, report};
