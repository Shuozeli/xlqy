/// Presentation-only clock. Authoritative death/revival remains server-owned.
#[derive(Default)]
pub(crate) struct Playback {
    identity: String,
    started_at_ms: Option<u64>,
}

impl Playback {
    /// Cold frames hold phase zero; playback begins only when the complete
    /// finite clip is ready, so loading cannot skip the start of the fall.
    pub(crate) fn phase_ms(
        &mut self,
        identity: &str,
        dead: bool,
        ready: bool,
        now_ms: u64,
    ) -> Option<u64> {
        if self.identity != identity || !dead {
            self.identity = identity.to_owned();
            self.started_at_ms = None;
        }
        if !dead {
            return None;
        }
        if ready && self.started_at_ms.is_none() {
            self.started_at_ms = Some(now_ms);
        }
        Some(
            self.started_at_ms
                .map_or(0, |start| now_ms.saturating_sub(start)),
        )
    }
}
