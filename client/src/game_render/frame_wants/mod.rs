//! Which missing actor frames the player is looking at.
//!
//! Every rendered frame the actor renderer notes the frames it needed and did
//! not have; the asset reader then gives those loads the main thread before
//! the hundreds of prefetched directions, actions and death frames that were
//! requested earlier (`package_assets::stream::turns`).

use bevy::platform::collections::HashMap;
use std::sync::Arc;

use bevy::prelude::*;

use super::WorldVisualRegistry;
use crate::package_assets::wants::{Want, Wanted};

mod displayed;

/// World pixels around the view that still count as on screen: sprites reach
/// past the actor's feet, and the camera moves on while a frame loads.
const VIEW_MARGIN: f32 = 200.0;

/// Whose frame it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Viewed {
    LocalPlayer,
    OnScreen,
    OffScreen,
}

#[derive(Default)]
pub(crate) struct FrameWants {
    view: Option<Rect>,
    urls: Wanted,
    /// The frame each blank visual waits for. Kept while its clip plays on:
    /// asking for the clip's current frame every time would start a new load
    /// each animation step and show none of them sooner.
    first_frames: HashMap<String, String>,
}

impl FrameWants {
    /// The world view this frame: its centre and half extents.
    pub(crate) fn look_at(&mut self, camera: Vec2, half: Vec2) {
        self.view = Some(Rect::from_center_half_size(camera, half + VIEW_MARGIN));
    }

    pub(crate) fn viewed(&self, id: &str, position: Vec2) -> Viewed {
        if id == "player.local" {
            Viewed::LocalPlayer
        } else if self.view.is_none_or(|view| view.contains(position)) {
            Viewed::OnScreen
        } else {
            Viewed::OffScreen
        }
    }

    pub(crate) fn want(&mut self, url: &str, want: Want) {
        match self.urls.get_mut(url) {
            Some(known) => *known = (*known).max(want),
            None => {
                self.urls.insert(Arc::from(url), want);
            }
        }
    }

    pub(crate) fn forget(&mut self, visual: &str) {
        self.first_frames.remove(visual);
    }

    /// `visual` needs the frame `url` and does not have it. `clip` is every
    /// frame of what it plays, the current one last; `shown` is whether an
    /// earlier frame is drawn meanwhile. Returns the frame a blank visual
    /// waits for, which the caller must have requested.
    fn missing(&mut self, visual: &str, url: &str, shown: bool, clip: &[String], viewed: Viewed) -> Option<String> {
        if viewed != Viewed::OffScreen {
            let local = viewed == Viewed::LocalPlayer;
            let sheet = clip.iter().all(|frame| frame != url);
            for frame in clip {
                self.want(frame, if local { Want::Now } else { Want::Clip });
            }
            self.want(url, if local { Want::Now } else if sheet { Want::Sheet } else { Want::Clip });
        }
        if shown {
            self.forget(visual);
            return None;
        }
        let kept = self.first_frames.get(visual).filter(|kept| clip.contains(kept));
        let frame = kept.or(clip.last()).cloned().unwrap_or_else(|| url.to_owned());
        self.want(&frame, if viewed == Viewed::OffScreen { Want::Nearby } else { Want::Now });
        self.first_frames.insert(visual.to_owned(), frame.clone());
        Some(frame)
    }

    /// Hand this frame's wants to the asset reader.
    pub(super) fn publish(&mut self) {
        let wanted = std::mem::take(&mut self.urls);
        #[cfg(target_arch = "wasm32")]
        crate::net::budget::set_wanted(wanted);
        #[cfg(not(target_arch = "wasm32"))]
        drop(wanted);
    }
}

#[cfg(test)]
mod tests;
