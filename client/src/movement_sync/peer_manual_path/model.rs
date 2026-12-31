use xlqy_core::remote_presentation::{ManualPathReply, ManualPlayerRun, ManualPlayerStand};

pub(crate) enum PeerManualEvent {
    Run(ManualPlayerRun),
    Stand(ManualPlayerStand),
    PathReply(ManualPathReply),
}
