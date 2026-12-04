use crate::{assistant::Phase, session::assistant_cast::SessionPort};

/// A navigation belongs to the run that scheduled it. Every DoRun branch
/// re-checks this before and after the ordinary movement command, so a route
/// is never saved for a run that stopped, was reconfigured, or already
/// replanned while the command was in flight.
pub(super) async fn current(
    port: &SessionPort<'_>,
    run: u64,
    revision: u64,
    navigation: u64,
) -> bool {
    port.world
        .lease()
        .await
        .assistant_runtimes
        .get(&port.player.name)
        .is_some_and(|runtime| {
            runtime.phase != Phase::Idle
                && runtime.run_id == run
                && runtime.revision == revision
                && runtime.pending_navigation_id == Some(navigation)
        })
}
