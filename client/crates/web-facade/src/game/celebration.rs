//! 过关特效: the server's `S2cStageCleared` (a 通天塔 floor, a 灵兽谷 wave,
//! a 御风台 checkpoint, or the whole run). Presentation only: the page plays
//! fireworks and a banner. The facade keeps the last clear and a sequence
//! number that grows by one per frame, so the page tells a new clear from a
//! re-render even when two clears carry the same text.

use xlqy_core::stage_clear::StageCleared;

use crate::WebClient;

/// The last stage clear the server announced.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CelebrationState {
    pub(crate) last: Option<StageCleared>,
    /// Stage clears received; 0 until the first (never 0 after one).
    pub(crate) seq: u32,
}

impl CelebrationState {
    pub fn last(&self) -> Option<&StageCleared> {
        self.last.as_ref()
    }

    pub fn seq(&self) -> u32 {
        self.seq
    }

    pub(crate) fn record(&mut self, cleared: StageCleared) {
        // 0 means "none yet", so a wrapped counter skips it.
        self.seq = self.seq.wrapping_add(1).max(1);
        self.last = Some(cleared);
    }
}

impl WebClient {
    /// A 过关特效 frame (`frame` is size-prefixed).
    pub(crate) fn receive_stage_clear_frame(&mut self, frame: &[u8]) {
        let Some(cleared) = xlqy_wire::decode_stage_clear_frame(frame) else {
            self.rejected_frames += 1;
            return;
        };
        self.game.celebration.record(cleared);
        self.revision = self.revision.wrapping_add(1);
    }
}
