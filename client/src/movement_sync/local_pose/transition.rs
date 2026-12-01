use crate::movement_sync::Walker;

/// Only an actual Run cancels SitDown (`xlqy_movement::reconcile_run_pose`).
pub(crate) fn reconcile_run_pose(walker: &mut Walker) {
    xlqy_movement::reconcile_run_pose(walker);
}
