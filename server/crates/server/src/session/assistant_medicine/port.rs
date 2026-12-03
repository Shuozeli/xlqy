use super::use_item::Port;
use crate::session::Out;
use crate::world::{SessionVisibility, SharedWorld};
use anyhow::Result;
use xlqy3_shared::models::{C2sMsg, PlayerState, S2cMsg};

pub(super) struct SessionPort<'a> {
    pub account: &'a str,
    pub revision: &'a mut i64,
    pub player: &'a mut PlayerState,
    pub world: &'a SharedWorld,
    pub storage_url: &'a str,
    pub map_rx: &'a mut Option<tokio::sync::broadcast::Receiver<S2cMsg>>,
    pub visibility: &'a mut SessionVisibility,
    pub response: Out,
}

impl Port for SessionPort<'_> {
    fn player(&self) -> &PlayerState {
        self.player
    }

    async fn execute(&mut self, command: C2sMsg) -> Result<()> {
        self.response.append(
            &mut super::super::handle_assistant_command(
                command,
                self.account,
                self.revision,
                self.player,
                self.world,
                self.storage_url,
                self.map_rx,
                self.visibility,
            )
            .await?,
        );
        Ok(())
    }
}
