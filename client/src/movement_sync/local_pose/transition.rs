use crate::movement_sync::Walker;

/// Only an actual Run cancels SitDown. A failed/pending path is not a Run,
/// and unrelated cast/attack clips retain their own completion policy.
pub(crate) fn reconcile_run_pose(walker: &mut Walker) {
    if (walker.run_active || walker.moving) && walker.act == "打坐" {
        walker.act.clear();
        walker.act_started_at = 0.0;
        walker.act_until = 0.0;
    }
}
