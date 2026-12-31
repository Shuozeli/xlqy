//! Scheme A 「天兽令 · 万兽仙坛」 16-slot Xianxia ring gacha UI & pure-CPU
//! 60fps animation state machine (Native Desktop & WebGL2 WASM).

pub mod catalog;
pub mod looks;
pub mod state;
pub mod view;

#[cfg(test)]
mod tests;

pub use state::GachaWheelState;
pub use view::draw;
