use std::collections::HashSet;

/// Source form-lifetime m_PickList: an attempted object ID, not its display name.
/// Run/Stop/config edits do not clear it. Fresh session initialization does.
#[derive(Debug, Clone, Default)]
pub(crate) struct State {
    pub(super) attempted: HashSet<String>,
}
