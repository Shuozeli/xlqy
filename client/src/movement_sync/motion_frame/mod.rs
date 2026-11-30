mod baseline;
mod model;
mod update;

pub(crate) use model::MotionFrame;
pub(crate) use update::apply_frame;

#[cfg(test)]
mod tests;
