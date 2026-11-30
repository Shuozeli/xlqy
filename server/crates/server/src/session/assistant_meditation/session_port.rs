use super::pose::Port;
use crate::session::assistant_cast::{CommandPort, SessionPort};
use xlqy3_shared::models::{C2sMsg, PlayerState};

// Reuse the existing ordinary assistant command transaction and binary replies.
// No second path that bypasses persistence or manual-override arbitration.
impl Port for SessionPort<'_> {
    fn player(&self) -> &PlayerState {
        CommandPort::player(self)
    }

    async fn execute(&mut self, command: C2sMsg) -> anyhow::Result<()> {
        CommandPort::execute(self, command).await
    }
}
