use std::collections::HashMap;

/// Connection-local ordering metadata; never serialized as game content.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MotionVersions {
    pub(super) latest: HashMap<String, (u64, bool)>,
    pub(super) reaffirmed: HashMap<String, (u64, u64)>,
}
