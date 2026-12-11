//! The checkpoint lane: how the world asks one linked session for a
//! checkpoint save (`crate::session::checkpoint`). It is plain channel
//! plumbing, kept outside the session layer so the world's session record
//! (`world::ActiveCharacterSession`) does not name the session module.

use tokio::sync::{mpsc, oneshot};

/// The answer a session gives to one checkpoint request.
pub(crate) type CheckpointReply = oneshot::Sender<std::result::Result<(), String>>;

/// The world's end of one linked session's checkpoint lane. The session
/// holds the receiver among its event channels (`SessionChannels`).
#[derive(Debug, Clone, Default)]
pub struct CheckpointLane(Option<mpsc::UnboundedSender<CheckpointReply>>);

impl PartialEq for CheckpointLane {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => a.same_channel(b),
            _ => false,
        }
    }
}

impl Eq for CheckpointLane {}

impl CheckpointLane {
    /// A new lane and the receiver its session listens on.
    pub(crate) fn open() -> (Self, mpsc::UnboundedReceiver<CheckpointReply>) {
        let (sender, receiver) = mpsc::unbounded_channel();
        (Self(Some(sender)), receiver)
    }

    /// Ask the session for a checkpoint save; `None` when it no longer
    /// listens (it is leaving, and its disconnect save covers it).
    pub(crate) fn request(&self) -> Option<oneshot::Receiver<std::result::Result<(), String>>> {
        let (reply, answer) = oneshot::channel();
        self.0.as_ref()?.send(reply).ok()?;
        Some(answer)
    }
}

