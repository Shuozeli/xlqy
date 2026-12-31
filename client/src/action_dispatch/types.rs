//! What a dispatch needs and returns.

use super::*;

pub trait UiActionTransport {
    type Error;

    fn send_flatbuffer(&mut self, payload: &[u8]) -> Result<(), Self::Error>;

    /// `command` went out; a window may show that it waits for the answer.
    fn sent(&mut self, _command: &ClientCommand) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchOutcome {
    Typed,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DispatchError<E> {
    Command(CommandError),
    Transport(E),
}

/// The mouse state a quick-skill cast reads (`KmGame::UseQuickSkill`): the
/// hovered object `m_SelObj` and the mouse world point.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SkillCursor {
    pub hovered_id: Option<String>,
    pub locked_target_id: Option<String>,
    pub point: Option<(u16, u16)>,
}
