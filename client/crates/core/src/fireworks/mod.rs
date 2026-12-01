//! 过关特效 fireworks (`docs/stage-clear-fireworks.md`) as plain data.
//!
//! [`FireworksPlayer`] remembers the last `S2cStageCleared`
//! (`crate::stage_clear`) and when its show started on the HUD clock; a new
//! clear restarts the show with its own title and size. [`scene`] is the
//! frame at one moment: a pure function of the clear and the elapsed
//! seconds. The rockets are laid out by [`layout`] from a tiny PRNG seeded
//! by (activity, stage, finished), and every spark is evaluated in closed
//! form, so the same inputs always give the same particles and a renderer
//! can draw, skip or test any moment. Renderers only paint what it returns.

mod layout;
mod player;
mod rng;
mod scene;

pub use layout::{layout, Shell, HEIGHT, PALETTE, WIDTH};
pub use player::{FireworksEvent, FireworksPlayer, Show};
pub use scene::{banner_alpha, scene, Flash, Scene, Spark};

#[cfg(test)]
mod tests;
