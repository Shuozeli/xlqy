use anyhow::Result;
use xlqy3_shared::models::{C2sMsg, EntityState, PlayerState};

/// These are ordinary source pose commands, not direct state mutations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::session) enum PoseRequest {
    Stand,
    Dismount,
    Sit,
}

pub(in crate::session) trait Port {
    fn player(&self) -> &PlayerState;
    fn execute(&mut self, command: C2sMsg) -> impl std::future::Future<Output = Result<()>> + Send;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::session) enum ResultState {
    Dead,
    AlreadySatisfied,
    SourceRejected,
    Confirmed,
    NotConfirmed,
}

fn can_sit(player: &PlayerState) -> bool {
    // KmNpc::DoSit: cloth >=2048 is permitted! is_body_transformed() would
    // over-reject it. RecvSpcSit only checks death, so retain these client gates.
    !(256..2048).contains(&player.profile.cloth_appearance)
        && !player.is_mounted()
        && player.effects.timers[crate::effects::TIMER_FAINT] <= 0
        && player.actor.entity_state == EntityState::Stand
}

fn satisfied(player: &PlayerState, request: PoseRequest) -> bool {
    match request {
        PoseRequest::Stand => {
            player.actor.entity_state == EntityState::Stand && !player.motion.move_running
        }
        PoseRequest::Dismount => !player.is_mounted(),
        PoseRequest::Sit => player.actor.entity_state == EntityState::Sit,
    }
}

/// Execute only this request; a successful dismount must not implicitly append
/// Sit. The source policy chooses the next callback's action from fresh state.
/// Transport success is insufficient: return the actual authoritative outcome.
pub(in crate::session) async fn execute(
    port: &mut impl Port,
    request: PoseRequest,
) -> Result<ResultState> {
    let player = port.player();
    if player.actor.dead {
        return Ok(ResultState::Dead);
    }
    if satisfied(player, request) {
        return Ok(ResultState::AlreadySatisfied);
    }
    if request == PoseRequest::Sit && !can_sit(player) {
        return Ok(ResultState::SourceRejected);
    }
    let command = match request {
        PoseRequest::Stand => C2sMsg::Stand {
            x: player.location.x,
            y: player.location.y,
            direction: player.location.move_direction,
            appearance_action: 0,
            contact_name: String::new(),
        },
        PoseRequest::Dismount => C2sMsg::SetMount { mounted: false },
        PoseRequest::Sit => C2sMsg::Sit,
    };
    port.execute(command).await?;
    let player = port.player();
    Ok(if !player.actor.dead && satisfied(player, request) {
        ResultState::Confirmed
    } else {
        ResultState::NotConfirmed
    })
}
