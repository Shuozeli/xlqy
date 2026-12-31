use super::preparation::Port;
use crate::session::Out;
use crate::world::{SessionVisibility, SharedWorld};
use anyhow::Result;
use xlqy3_shared::models::{C2sMsg, PlayerState};

pub(in crate::session) struct SessionPort<'a> {
    pub account: &'a str,
    pub revision: &'a mut i64,
    pub player: &'a mut PlayerState,
    pub world: &'a SharedWorld,
    pub storage_url: &'a str,
    pub map_rx: &'a mut Option<crate::world::MapSubscription>,
    pub visibility: &'a mut SessionVisibility,
    pub response: Out,
}

impl Port for SessionPort<'_> {
    fn player(&self) -> &PlayerState {
        self.player
    }

    fn visibility(&self) -> Option<&SessionVisibility> {
        Some(self.visibility)
    }

    async fn execute(&mut self, command: C2sMsg) -> Result<()> {
        // This origin does not revoke its own run as a manual override. All
        // normal validation, durable commit and binary replies remain intact.
        let mut response = super::super::handle_assistant_command(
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
        self.response.append(&mut response);
        Ok(())
    }
}
