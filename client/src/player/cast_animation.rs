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
                    had_preparation: false,
                });
            }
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
mod tests {
    use super::*;

    #[test]
    fn predicted_cast_opens_on_input_and_preparing_does_not_restart_it() {
        // Arrange
        let mut animation = SourceCastAnimation::default();
        animation.predict(1_000);

        // Act
        animation.prepare("cast-1", 1_300);

        // Assert
        assert_eq!(animation.frame(1_300, 10, 100).unwrap().frame, 3);
    }

    #[test]
    fn predicted_instant_cast_plays_full_sequence_without_skipping_opening_frames() {
        // Arrange: predict at 1000ms, instant release arrives at 1400ms (frame 4).
        let mut animation = SourceCastAnimation::default();
        animation.predict(1_000);
        assert_eq!(animation.frame(1_200, 10, 100).unwrap().frame, 2);

        // Act
        animation.release("cast-2", 1_400);

        // Assert: continues smoothly 4 -> 5 -> 6 -> 7 -> 8 -> 9 -> None (never teleports to 7).
        assert_eq!(animation.frame(1_400, 10, 100).unwrap().frame, 4);
        assert_eq!(animation.frame(1_600, 10, 100).unwrap().frame, 6);
        assert_eq!(animation.frame(1_700, 10, 100).unwrap().frame, 7);
        assert_eq!(animation.frame(1_900, 10, 100).unwrap().frame, 9);
        assert_eq!(animation.frame(2_000, 10, 100), None);
    }

    #[test]
    fn rejected_or_unanswered_prediction_returns_to_stand() {
        // Arrange
        let mut rejected = SourceCastAnimation::default();
        rejected.predict(1_000);
        let mut unanswered = SourceCastAnimation::default();
        unanswered.predict(1_000);

        // Act
        rejected.cancel_prediction();
        let late = unanswered.frame(1_000 + PREDICTION_TIMEOUT_MS, 10, 100);

        // Assert
        assert_eq!(rejected.frame(1_100, 10, 100), None);
        assert_eq!(late, None);
    }

    #[test]
    fn prediction_never_replaces_a_server_cast() {
        // Arrange
        let mut animation = SourceCastAnimation::default();
        animation.prepare("cast-1", 1_000);

        // Act
        animation.predict(1_500);
        animation.cancel_prediction();

        // Assert
        assert_eq!(animation.frame(1_500, 10, 100).unwrap().frame, 5);
    }

    #[test]
    fn delayed_cast_advances_holds_releases_tail_once_then_stands() {
        let mut animation = SourceCastAnimation::default();
        animation.prepare("cast-1", 1_000);

        assert_eq!(animation.frame(1_000, 10, 100).unwrap().frame, 0);
        assert_eq!(animation.frame(1_500, 10, 100).unwrap().frame, 5);
        assert_eq!(
            animation.frame(1_600, 10, 100),
            Some(CastAnimationFrame {
                frame: 6,
                fallback_frame: Some(5),
                phase: "preparing-hold"
            })
        );
        assert_eq!(animation.frame(4_000, 10, 100).unwrap().frame, 6);

        animation.release("cast-1", 4_000);
        assert_eq!(animation.frame(4_000, 10, 100).unwrap().frame, 7);
        assert_eq!(animation.frame(4_100, 10, 100).unwrap().frame, 8);
        assert_eq!(animation.frame(4_200, 10, 100).unwrap().frame, 9);
        assert_eq!(animation.frame(4_300, 10, 100), None);
        assert_eq!(animation.frame(4_400, 10, 100), None);
    }

    #[test]
    fn repeated_release_does_not_restart_multi_object_cast_tail() {
        let mut animation = SourceCastAnimation::default();
        animation.prepare("cast-1", 0);
        animation.release("cast-1", 1_000);
        animation.release("cast-1", 1_150);
        assert_eq!(animation.frame(1_200, 10, 100).unwrap().frame, 9);
    }

    #[test]
    fn immediate_cast_plays_complete_opening_and_tail_from_frame_zero() {
        let mut animation = SourceCastAnimation::default();
        animation.release("cast-1", 1_000);

        assert_eq!(
            animation.frame(1_000, 10, 100),
            Some(CastAnimationFrame {
                frame: 0,
                fallback_frame: None,
                phase: "preparing-open",
            })
        );
        assert_eq!(
            animation.frame(1_700, 10, 100),
            Some(CastAnimationFrame {
                frame: 7,
                fallback_frame: Some(6),
                phase: "release-tail",
            })
        );
        assert_eq!(animation.frame(2_000, 10, 100), None);
    }

    #[test]
    fn cancellation_only_clears_the_matching_cast() {
        let mut animation = SourceCastAnimation::default();
        animation.prepare("new", 0);
        animation.cancel("stale");
        assert!(animation.frame(500, 10, 100).is_some());
        animation.cancel("new");
        assert!(animation.frame(500, 10, 100).is_none());
    }

    #[test]
    fn warrior_ultimate_skills_map_to_source_great_action_clips() {
        assert_eq!(crate::player::warrior_ultimate_action("释家/禅宗/008"), Some("ultimate-01"));
        assert_eq!(crate::player::warrior_ultimate_action("释家/武道/008"), Some("ultimate-02"));
        assert_eq!(crate::player::warrior_ultimate_action("释家/禅宗/001"), Some("ultimate-03"));
        assert_eq!(crate::player::warrior_ultimate_action("释家/武道/001"), Some("ultimate-04"));
        assert_eq!(crate::player::warrior_ultimate_action("释家/武道/005"), Some("ultimate-05"));
        assert_eq!(crate::player::warrior_ultimate_action("释家/密宗/001"), Some("ultimate-06"));
        assert_eq!(crate::player::warrior_ultimate_action("释家/密宗/006"), Some("ultimate-07"));
        assert_eq!(crate::player::warrior_ultimate_action("儒家/冰系/001"), None);

        let mut animation = SourceCastAnimation::default();
        animation.predict_action(Some("ultimate-03"), 1_000);
        assert_eq!(animation.action_name(), Some("ultimate-03"));
        animation.release_action("cast-ult", Some("ultimate-03"), 1_050);
        assert_eq!(animation.action_name(), Some("ultimate-03"));
        // ultimate-03 has 12 frames at 80ms/frame (960ms total).
        assert_eq!(animation.frame(1_050, 12, 80).unwrap().frame, 0);
        assert_eq!(animation.frame(1_880, 12, 80).unwrap().frame, 11);
        assert_eq!(animation.frame(1_960, 12, 80), None);
    }
}
