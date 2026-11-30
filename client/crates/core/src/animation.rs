//! Pure animation frame selection and asset-resolution policy.
//!
//! These functions are shared by the production painter and semantic tests so
//! frame timing cannot silently diverge between the two.

use std::fmt;

/// Whether a clip repeats or has a finite lifetime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Playback {
    /// Repeat forever.
    Loop,
    /// Play every frame once and then finish.
    Once,
}

/// Result of selecting a frame from logical clip time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameSelection {
    /// The clip is active and requests this zero-based frame.
    Active {
        /// Logical time since the clip started.
        phase_ms: u64,
        /// Zero-based requested frame.
        frame: usize,
    },
    /// A one-shot clip has consumed all of its frames.
    Finished,
}

/// Observable state of one image request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetLoadState {
    /// No request was made.
    NotRequested,
    /// The image loader has not completed yet.
    Pending,
    /// The image is available to paint.
    Ready,
    /// The image loader rejected the asset.
    Failed,
}

impl fmt::Display for AssetLoadState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::NotRequested => "not_requested",
            Self::Pending => "pending",
            Self::Ready => "ready",
            Self::Failed => "failed",
        })
    }
}

/// Explicit reason why the painter did not display the requested frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetFallback {
    /// The requested frame was pending, so looping sprites used frame zero.
    PendingUseFrameZero,
    /// The requested frame failed, so looping sprites used frame zero.
    FailedUseFrameZero,
    /// A one-shot frame was pending and nothing was painted.
    PendingNoFrame,
    /// A one-shot frame failed and nothing was painted.
    FailedNoFrame,
}

impl fmt::Display for AssetFallback {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::PendingUseFrameZero => "asset_pending_use_frame_zero",
            Self::FailedUseFrameZero => "asset_failed_use_frame_zero",
            Self::PendingNoFrame => "asset_pending_no_frame",
            Self::FailedNoFrame => "asset_failed_no_frame",
        })
    }
}

/// Painter-independent resolution of requested and displayed frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameResolution {
    /// Frame selected by logical time.
    pub requested_frame: usize,
    /// Frame actually available to paint.
    pub displayed_frame: Option<usize>,
    /// State of the requested frame asset.
    pub requested_asset_state: AssetLoadState,
    /// Declared fallback, if the requested frame was not displayed.
    pub fallback: Option<AssetFallback>,
}

/// Selects a frame using exact integer logical time.
///
/// Invalid zero values are normalized to one, keeping this primitive total and
/// deterministic even while declarations are being migrated.
pub fn select_frame(
    phase_ms: u64,
    frame_count: usize,
    frame_ms: u64,
    playback: Playback,
) -> FrameSelection {
    let frame_count = frame_count.max(1);
    let frame_ms = frame_ms.max(1);
    let raw = phase_ms / frame_ms;
    match playback {
        Playback::Loop => FrameSelection::Active {
            phase_ms,
            frame: raw as usize % frame_count,
        },
        Playback::Once if raw >= frame_count as u64 => FrameSelection::Finished,
        Playback::Once => FrameSelection::Active {
            phase_ms,
            frame: raw as usize,
        },
    }
}

/// Resolves a requested frame for a looping sprite which may use frame zero.
pub fn resolve_looping_frame(
    requested_frame: usize,
    requested: AssetLoadState,
    frame_zero: AssetLoadState,
) -> FrameResolution {
    if requested == AssetLoadState::Ready {
        return FrameResolution {
            requested_frame,
            displayed_frame: Some(requested_frame),
            requested_asset_state: requested,
            fallback: None,
        };
    }
    let fallback = match requested {
        AssetLoadState::Failed => AssetFallback::FailedUseFrameZero,
        _ => AssetFallback::PendingUseFrameZero,
    };
    FrameResolution {
        requested_frame,
        displayed_frame: (frame_zero == AssetLoadState::Ready).then_some(0),
        requested_asset_state: requested,
        fallback: Some(fallback),
    }
}

/// Resolves a one-shot effect frame. One-shot effects never substitute another
/// animation frame because that would change the effect's temporal meaning.
pub fn resolve_one_shot_frame(
    requested_frame: usize,
    requested: AssetLoadState,
) -> FrameResolution {
    let (displayed_frame, fallback) = match requested {
        AssetLoadState::Ready => (Some(requested_frame), None),
        AssetLoadState::Failed => (None, Some(AssetFallback::FailedNoFrame)),
        AssetLoadState::NotRequested | AssetLoadState::Pending => {
            (None, Some(AssetFallback::PendingNoFrame))
        }
    };
    FrameResolution {
        requested_frame,
        displayed_frame,
        requested_asset_state: requested,
        fallback,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_shot_uses_exact_120ms_boundaries() {
        let expected = [(0, 0), (119, 0), (120, 1), (239, 1), (600, 5), (719, 5)];
        for (time, frame) in expected {
            assert_eq!(
                select_frame(time, 6, 120, Playback::Once),
                FrameSelection::Active {
                    phase_ms: time,
                    frame
                }
            );
        }
        assert_eq!(
            select_frame(720, 6, 120, Playback::Once),
            FrameSelection::Finished
        );
    }

    #[test]
    fn looping_clip_wraps_at_duration() {
        assert_eq!(
            select_frame(720, 6, 120, Playback::Loop),
            FrameSelection::Active {
                phase_ms: 720,
                frame: 0
            }
        );
    }

    #[test]
    fn one_shot_pending_frame_is_explicitly_not_painted() {
        assert_eq!(
            resolve_one_shot_frame(2, AssetLoadState::Pending),
            FrameResolution {
                requested_frame: 2,
                displayed_frame: None,
                requested_asset_state: AssetLoadState::Pending,
                fallback: Some(AssetFallback::PendingNoFrame),
            }
        );
    }

    #[test]
    fn looping_sprite_can_fall_back_to_ready_frame_zero() {
        assert_eq!(
            resolve_looping_frame(2, AssetLoadState::Pending, AssetLoadState::Ready)
                .displayed_frame,
            Some(0)
        );
    }
}
