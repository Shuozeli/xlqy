//! The world's record of a running assistant exchange (the session's
//! `assistant_exchange` drives it).

use xlqy3_shared::models::AssistantExchangeKind;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Runtime {
    pub(crate) kind: AssistantExchangeKind,
    pub(crate) run_id: u64,
    pub(crate) revision: u64,
    pub(crate) next_navigation_id: u64,
    pub(crate) pending_navigation_id: Option<u64>,
}

impl Runtime {
    pub(crate) fn new(kind: AssistantExchangeKind, run_id: u64) -> Self {
        Self {
            kind,
            run_id,
            revision: 1,
            next_navigation_id: 0,
            pending_navigation_id: None,
        }
    }
}
