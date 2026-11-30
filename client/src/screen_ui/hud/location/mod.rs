mod model;
mod projection;

pub(crate) use model::{HudLocation, MinimapProjection};
pub(crate) use projection::project;

#[cfg(test)]
mod tests;
