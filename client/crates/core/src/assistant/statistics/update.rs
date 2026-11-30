use super::Snapshot;

/// Publication sequence is independent of runtime revision and run toggles.
/// A new login must reset `initialized`; start/stop must not reset these values.
pub fn apply_snapshot(current: &mut Snapshot, initialized: &mut bool, next: Snapshot) -> bool {
    if *initialized && next.sequence <= current.sequence {
        return false;
    }
    *current = next;
    *initialized = true;
    true
}
