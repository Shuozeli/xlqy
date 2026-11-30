//! Current movement must settle before pending poses and world projection.
//! Otherwise a received Sit is cleared against the previous frame's Run.

mod schedule;

pub(crate) use schedule::{configure, WorldFrameSet};

#[cfg(test)]
mod tests;

#[cfg(test)]
mod pose_tests;

#[cfg(test)]
mod snapshot_tests;
