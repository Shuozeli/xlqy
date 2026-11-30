use std::{collections::HashMap, time::Duration};

use xlqy_core::{remote_presentation::ManualPathRequest, MapCoord};

const MAX_PENDING_PATHS: usize = 32;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Clone, Debug)]
pub(super) enum PathDestination {
    Local { map: String, end: MapCoord },
    Remote(ManualPathRequest),
}

impl PathDestination {
    pub(super) fn map(&self) -> &str {
        match self {
            Self::Local { map, .. } => map,
            Self::Remote(request) => &request.map_id,
        }
    }

    pub(super) fn end(&self) -> MapCoord {
        match self {
            Self::Local { end, .. } => *end,
            Self::Remote(request) => request.destination,
        }
    }
}

#[derive(Clone, Debug)]
struct PendingPath {
    since: Duration,
    destination: PathDestination,
}

#[derive(Default)]
pub(super) struct PendingState {
    next_id: u64,
    paths: HashMap<u64, PendingPath>,
}

impl PendingState {
    fn next_id(&mut self) -> u64 {
        loop {
            self.next_id = self.next_id.wrapping_add(1).max(1);
            if !self.paths.contains_key(&self.next_id) {
                return self.next_id;
            }
        }
    }

    pub(super) fn reserve_path(
        &mut self,
        destination: PathDestination,
        now: Duration,
    ) -> Option<u64> {
        if matches!(&destination, PathDestination::Local { .. }) {
            self.paths.retain(|_, pending| {
                !matches!(&pending.destination, PathDestination::Local { .. })
            });
        }
        if self.paths.len() >= MAX_PENDING_PATHS {
            return None;
        }
        let id = self.next_id();
        self.paths.insert(
            id,
            PendingPath {
                since: now,
                destination,
            },
        );
        Some(id)
    }

    pub(super) fn take_path(
        &mut self,
        id: u64,
        map: &str,
        end: Option<MapCoord>,
    ) -> Option<PathDestination> {
        let pending = self.paths.get(&id)?;
        if pending.destination.map() != map
            || end.is_some_and(|end| pending.destination.end() != end)
        {
            return None;
        }
        self.paths.remove(&id).map(|pending| pending.destination)
    }

    /// Remove and return every path request older than the timeout.
    pub(super) fn expire(&mut self, now: Duration) -> Vec<PathDestination> {
        let mut paths = Vec::new();
        self.paths.retain(|_, pending| {
            if now.saturating_sub(pending.since) >= REQUEST_TIMEOUT {
                paths.push(pending.destination.clone());
                false
            } else {
                true
            }
        });
        paths
    }
}
