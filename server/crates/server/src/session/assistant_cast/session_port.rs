use super::preparation::Port;
use crate::world::{SessionVisibility, SharedWorld};
use anyhow::Result;
use xlqy3_shared::models::{C2sMsg, PlayerState, S2cMsg};

pub(in crate::session) struct SessionPort<'a> {
    pub account: &'a str,
    pub revision: &'a mut i64,
    pub player: &'a mut PlayerState,
    pub world: &'a SharedWorld,
    pub storage_url: &'a str,
    pub map_rx: &'a mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    pub visibility: &'a mut SessionVisibility,
    pub response: Vec<u8>,
}

impl Port for SessionPort<'_> {
    fn player(&self) -> &PlayerState {
        self.player
    }

    async fn execute(&mut self, command: C2sMsg) -> Result<()> {
        // This origin does not revoke its own run as a manual override. All
        // normal validation, durable commit and binary replies remain intact.
        let response = super::super::handle_assistant_command(
            command,
            self.account,
            self.revision,
            self.player,
            self.world,
            self.storage_url,
            self.map_rx,
            self.visibility,
        )
        .await?;
        self.response.extend(response);
        Ok(())
    }
}
