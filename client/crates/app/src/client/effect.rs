use crate::command::{ClientCommand, CommandError};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientEffect {
    Send(ClientCommand),
    CommandRejected(CommandError),
}
