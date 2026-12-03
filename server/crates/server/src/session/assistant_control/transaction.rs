use super::policy;
use crate::session::Out;
use crate::{
    session::{
        self,
        assistant_cast::SessionPort,
        assistant_meditation::{execute, PoseRequest},
    },
    world::{SessionVisibility, SharedWorld},
};
use anyhow::Result;
use xlqy3_shared::models::{C2sMsg, PlayerState, S2cMsg};

/// Run() first changes the helper state, then GetDownMount sends ordinary
/// commands. A denied dismount does not undo the accepted start/stop. Each pose
/// command uses its normal transaction rather than nesting commits inside the
/// original control transaction or directly rewriting mount/pose fields.
pub(in crate::session) async fn handle(
    msg: C2sMsg,
    account: &str,
    revision: &mut i64,
    player: &mut PlayerState,
    world: &SharedWorld,
    storage_url: &str,
    writer: &mut Out,
    map_rx: &mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    visibility: &mut SessionVisibility,
) -> Result<()> {
    let request_id = policy::request_id(&msg).expect("toggle-only entry");
    let mut response = Out::new();
    Box::pin(session::handle_authenticated_input(
        session::AuthenticatedInput::Client(msg),
        account,
        revision,
        player,
        world,
        storage_url,
        &mut response,
        map_rx,
        visibility,
    ))
    .await?;
    let accepted = policy::accepted(&response, request_id);
    crate::session::outgoing::push_batch(writer, &mut response);
    if !accepted {
        return Ok(());
    }
    let mut port = SessionPort {
        account,
        revision,
        player,
        world,
        storage_url,
        map_rx,
        visibility,
        response: Out::new(),
    };
    // GetDownMount still attempts the dismount after DoStand; it doesn't wait
    // for a new MainLoop callback and never invokes automatic remount here.
    execute(&mut port, PoseRequest::Stand).await?;
    execute(&mut port, PoseRequest::Dismount).await?;
    crate::session::outgoing::push_batch(writer, &mut port.response);
    Ok(())
}
