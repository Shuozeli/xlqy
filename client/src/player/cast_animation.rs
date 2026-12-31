/// Client-side projection of the selected client's `KmNpc::OnMagic` frame
/// lifecycle. Network events own cast identity and release timing; this state
/// only determines which source actor frame is displayed.
#[derive(Debug, Clone, Default)]
pub struct SourceCastAnimation {
    active: Option<ActiveCastAnimation>,
}

#[derive(Debug, Clone)]
struct ActiveCastAnimation {
    cast_id: String,
    action_name: Option<&'static str>,
    preparing_started_at_ms: u64,
    released_at_ms: Option<u64>,
    /// Without a release by then the held pose ends (see `expect_release`).
    release_due_ms: Option<u64>,
    had_preparation: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CastAnimationFrame {
    pub frame: usize,
    /// The only earlier pose the renderer may retain while `frame` loads.
    /// `None` means keep the standing pose (not an arbitrary cached spell frame).
    pub fallback_frame: Option<usize>,
    pub phase: &'static str,
}

/// A locally started 法术 the server has not named yet (`KmNpc::DoMagic`
/// enters NPC_MAGIC before `SendSpcMagic`).
const PREDICTED: &str = "";
/// A prediction the server never answers returns to Stand.
pub const PREDICTION_TIMEOUT_MS: u64 = 2_000;
/// How long the pose waits for its release after the preparation ran out.
pub const RELEASE_GRACE_MS: u64 = 2_000;

impl SourceCastAnimation {
    /// Enter the 法术 opening on cast input; Preparing/Released adopt it.
    #[cfg(test)]
    pub fn predict(&mut self, now_ms: u64) {
        self.predict_action(None, now_ms);
    }

    /// Enter a skill cast opening (default 法术 or warrior 大招) on input.
    pub fn predict_action(&mut self, action_name: Option<&'static str>, now_ms: u64) {
        if self.active.is_none() {
            self.prepare_action(PREDICTED, action_name, now_ms);
        }
    }

    /// Explicit source clip override for the active cast (e.g. warrior `"ultimate-04"`),
    /// or `None` to use the default `"法术"` clip.
    pub fn action_name(&self) -> Option<&'static str> {
        self.active.as_ref().and_then(|active| active.action_name)
    }

    /// The hero is in NPC_MAGIC (opening, held or in its release tail).
    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    /// A rejected cast cancels only an unconfirmed prediction.
    pub fn cancel_prediction(&mut self) {
        self.cancel(PREDICTED);
    }

    #[cfg(test)]
    pub fn prepare(&mut self, cast_id: &str, now_ms: u64) {
        self.prepare_action(cast_id, None, now_ms);
    }

    pub fn prepare_action(
        &mut self,
        cast_id: &str,
        action_name: Option<&'static str>,
        now_ms: u64,
    ) {
        // An adopted prediction keeps its opening frames: no restart.
        let (started_at_ms, inherited_action) = match self.active.as_ref() {
            Some(active) if active.cast_id == PREDICTED => {
                (active.preparing_started_at_ms, active.action_name)
            }
            _ => (now_ms, None),
        };
        self.active = Some(ActiveCastAnimation {
            cast_id: cast_id.to_owned(),
            action_name: action_name.or(inherited_action),
            preparing_started_at_ms: started_at_ms,
            released_at_ms: None,
            release_due_ms: None,
            had_preparation: true,
        });
    }

    #[cfg(test)]
    pub fn release(&mut self, cast_id: &str, now_ms: u64) {
        self.release_action(cast_id, None, now_ms);
    }

    pub fn release_action(
        &mut self,
        cast_id: &str,
        action_name: Option<&'static str>,
        now_ms: u64,
    ) {
        match self.active.as_mut() {
            Some(active) if active.cast_id == PREDICTED => {
                active.cast_id = cast_id.to_owned();
                if action_name.is_some() {
                    active.action_name = action_name;
                }
                active.released_at_ms = Some(now_ms);
            }
            Some(active) if active.cast_id == cast_id => {
                // Multi-object skills send multiple Released presentations for
                // one cast. Only the first release starts the actor's tail.
                if action_name.is_some() {
                    active.action_name = action_name;
                }
                active.released_at_ms.get_or_insert(now_ms);
            }
            _ => {
                // Immediate casts have no Preparing presentation. Play the full
                // clip from frame 0 through N-1.
                self.active = Some(ActiveCastAnimation {
                    cast_id: cast_id.to_owned(),
                    action_name,
                    preparing_started_at_ms: now_ms,
                    released_at_ms: Some(now_ms),
                    release_due_ms: None,
                    had_preparation: false,
                });
            }
        }
    }

    /// The preparation ran out: its release is due now. A cast the server
    /// broke off without a word must not hold the hero in NPC_MAGIC, where
    /// every further skill press is ignored.
    pub fn expect_release(&mut self, now_ms: u64) {
        if let Some(active) = self.active.as_mut() {
            active
                .release_due_ms
                .get_or_insert(now_ms.saturating_add(RELEASE_GRACE_MS));
        }
    }

    pub fn cancel(&mut self, cast_id: &str) {
        if self
            .active
            .as_ref()
            .is_some_and(|active| active.cast_id == cast_id)
        {
            self.active = None;
        }
    }

    /// Port of the frame-control portion of `KmNpc::OnMagic`:
    ///
    /// - advance the opening frames smoothly from frame 0;
    /// - while preparation remains, hold at `m_DirFrm - 4`;
    /// - once Released arrives:
    ///   - if the opening already reached `m_DirFrm - 4`, resume at `m_DirFrm - 3`;
    ///   - if the cast was instant or shorter than the opening (never reached
    ///     `m_DirFrm - 4`), keep playing smoothly from frame 0 through `N-1`
    ///     instead of teleporting past the cast wind-up;
    /// - after N-1, return to Stand instead of looping to frame zero.
    pub fn frame(
        &mut self,
        now_ms: u64,
        frame_count: usize,
        frame_ms: u64,
    ) -> Option<CastAnimationFrame> {
        let active = self.active.as_ref()?;
        if active.cast_id == PREDICTED
            && now_ms.saturating_sub(active.preparing_started_at_ms) >= PREDICTION_TIMEOUT_MS
        {
            self.active = None;
            return None;
        }
        if active.released_at_ms.is_none() && active.release_due_ms.is_some_and(|due| now_ms >= due)
        {
            self.active = None;
            return None;
        }
        let frame_count = frame_count.max(1);
        let frame_ms = frame_ms.max(1);
        let hold_frame = frame_count.saturating_sub(4);
        let tail_start = frame_count.saturating_sub(3);

        if let Some(released_at_ms) = active.released_at_ms {
            let open_at_release = usize::try_from(
                released_at_ms.saturating_sub(active.preparing_started_at_ms) / frame_ms,
            )
            .unwrap_or(usize::MAX);
            if open_at_release >= hold_frame {
                let tail_offset =
                    usize::try_from(now_ms.saturating_sub(released_at_ms) / frame_ms)
                        .unwrap_or(usize::MAX);
                let frame = tail_start.saturating_add(tail_offset);
                if frame >= frame_count {
                    self.active = None;
                    return None;
                }
                return Some(CastAnimationFrame {
                    frame,
                    fallback_frame: if tail_offset == 0 {
                        active.had_preparation.then(|| frame.saturating_sub(1))
                    } else {
                        frame.checked_sub(1)
                    },
                    phase: "release-tail",
                });
            }

            // Instant cast or short preparation: play the full 0..N-1 sequence
            // continuously from `preparing_started_at_ms` without teleporting to N-3.
            let frame = usize::try_from(
                now_ms.saturating_sub(active.preparing_started_at_ms) / frame_ms,
            )
            .unwrap_or(usize::MAX);
            if frame >= frame_count {
                self.active = None;
                return None;
            }
            return Some(CastAnimationFrame {
                frame,
                fallback_frame: frame.checked_sub(1),
                phase: if frame < tail_start {
                    "preparing-open"
                } else {
                    "release-tail"
                },
            });
        }

        let opening_frame =
            usize::try_from(now_ms.saturating_sub(active.preparing_started_at_ms) / frame_ms)
                .unwrap_or(usize::MAX);
        let frame = opening_frame.min(hold_frame);
        Some(CastAnimationFrame {
            frame,
            fallback_frame: frame.checked_sub(1),
            phase: if frame == hold_frame {
                "preparing-hold"
            } else {
                "preparing-open"
            },
        })
    }
}

#[cfg(test)]
#[path = "cast_animation_tests.rs"]
mod tests;
