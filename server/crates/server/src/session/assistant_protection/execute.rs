use crate::{
    assistant::{
        protection::{Command, Token},
        Intent,
    },
    session::{
        assistant_cast::SessionPort,
        assistant_meditation::{self, PoseRequest, ResultState},
    },
};

/// The token is single-use. Recheck it before every ordinary command so a
/// stopped/restarted run or a new config cannot execute old pose requests.
pub(in crate::session) async fn execute(
    port: &mut SessionPort<'_>,
    token: &Token,
    now_ms: u64,
) -> anyhow::Result<Vec<Intent>> {
    let claimed = port
        .world
        .lease()
        .await
        .assistant_runtimes
        .get_mut(&port.player.name)
        .is_some_and(|runtime| runtime.claim_protection_token(token));
    if !claimed {
        return Ok(vec![]);
    }
    let mut followups = vec![];
    for command in &token.commands {
        let current = port
            .world
            .lease()
            .await
            .assistant_runtimes
            .get(&port.player.name)
            .is_some_and(|runtime| runtime.protection_token_current(token));
        if !current || port.player.actor.dead {
            break;
        }
        let pose = match command {
            Command::Stand => PoseRequest::Stand,
            Command::Dismount => PoseRequest::Dismount,
            Command::Sit => PoseRequest::Sit,
            Command::RandomMove => {
                if let Some(intent) = port
                    .world
                    .lease()
                    .await
                    .assistant_runtimes
                    .get_mut(&port.player.name)
                    .and_then(|runtime| runtime.protection_roam(token))
                {
                    followups.push(intent);
                }
                continue;
            }
        };
        let result = assistant_meditation::execute(port, pose).await?;
        if matches!(pose, PoseRequest::Stand | PoseRequest::Sit)
            && matches!(
                result,
                ResultState::Confirmed | ResultState::AlreadySatisfied
            )
        {
            // Ordinary Stand/Sit owns pose and action cancellation; the
            // assistant adapter must also retire its own movement schedule.
            // Never remove a different run's navigation after awaiting I/O.
            crate::session::assistant_motion::retire(port, token.run_id, token.revision, now_ms)
                .await?;
        }
        // A refused dismount still follows the source RandomMove branch.
        // A refused Sit stays Sitting and is retried on a later real callback;
        // it never writes pose, resources, or "success" directly.
    }
    Ok(followups)
}
