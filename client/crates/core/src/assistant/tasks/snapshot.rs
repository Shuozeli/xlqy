use crate::WorldSnapshot;

/// World baselines do not carry task lifecycle counters. Keep the last typed
/// task snapshot across same-character baselines, never across account/role changes.
pub fn retain_completion_counts(previous: &WorldSnapshot, next: &mut WorldSnapshot) {
    if !previous.char.name.is_empty()
        && previous.char.name == next.char.name
        && next.task_completion_counts.is_none()
    {
        next.task_completion_counts
            .clone_from(&previous.task_completion_counts);
    }
}
