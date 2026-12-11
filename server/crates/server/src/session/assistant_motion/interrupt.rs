use crate::{
    effects::{TIMER_FAINT, TIMER_FIXUP},
    session::{
        assistant_cast::SessionPort,
        assistant_meditation::{self, PoseRequest, ResultState},
    },
};

/// Source OnRun calls DoStand as soon as root/faint is active. A death must
/// retire navigation without executing Stand or overwriting the death pose.
pub(in crate::session) async fn interrupt(
    port: &mut SessionPort<'_>,
    now_ms: u64,
) -> anyhow::Result<()> {
    if !port.player.actor.dead
        && port.player.effects.timers[TIMER_FAINT] <= 0
        && port.player.effects.timers[TIMER_FIXUP] <= 0
    {
        return Ok(());
    }
    let owner = port
        .world
        .lease()
        .await
        .assistant_navigations
        .get(&port.player.name)
        .map(|nav| (nav.run_id, nav.runtime_revision));
    let Some((run, revision)) = owner else {
        return Ok(());
    };
    if port.player.actor.dead {
        super::retire(port, run, revision, now_ms).await?;
    } else {
        let result = assistant_meditation::execute(port, PoseRequest::Stand).await?;
        if matches!(
            result,
            ResultState::Confirmed | ResultState::AlreadySatisfied
        ) {
            super::retire(port, run, revision, now_ms).await?;
        }
    }
    Ok(())
}
