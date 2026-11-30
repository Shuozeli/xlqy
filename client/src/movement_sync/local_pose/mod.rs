//! Local presentation transition corresponding to source DoRun.

mod transition;

pub(crate) use transition::reconcile_run_pose;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod retarget_tests;

#[cfg(test)]
mod checkpoint_tests;

#[cfg(test)]
mod stop_point_tests;
