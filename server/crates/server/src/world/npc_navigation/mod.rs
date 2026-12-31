//! Source 40 ms NPC movement, separate from the one-second AI decision timer.
mod model;
mod replanning;
mod runtime;
mod update;
mod wishes;

pub(crate) use model::{NavigationFrame, NpcNavigationRoute, NpcNavigationState};
pub(super) use runtime::{stopped as motion_stopped, NpcMotion};
pub(super) use wishes::{NoWay, RouteWish};

#[cfg(test)]
mod tests;

#[cfg(test)]
mod retarget_tests;
