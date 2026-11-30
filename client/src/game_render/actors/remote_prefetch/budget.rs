use crate::game_render::sprite::{frame_geometry, frame_url_with_override};
use std::collections::HashSet;
use xlqy_core::Sprite;

const MAX_IMAGES: usize = 1024;
// 192 MiB of decoded RGBA pixels; GPU/cache copies are additional. Admission
// remains independently capped at 16 in-flight requests by PreparedImages.
const MAX_PIXELS: u64 = 48 * 1024 * 1024;

#[derive(Default)]
pub(super) struct ClipBudget {
    seen: HashSet<String>,
    urls: Vec<String>,
    pixels: u64,
}

impl ClipBudget {
    /// Admit a complete facing clip or all remaining directions of the clip.
    /// Duplicate aliases and previously reserved directions cost nothing.
    pub(super) fn append(
        &mut self,
        sprite: Option<&Sprite>,
        action: Option<&str>,
        direction: Option<i64>,
    ) {
        self.append_starting_at(sprite, action, direction, 0);
    }

    /// Admit one complete clip while placing its currently projected frame at
    /// the front of the request queue. Admission remains all-or-nothing.
    pub(super) fn append_starting_at(
        &mut self,
        sprite: Option<&Sprite>,
        action: Option<&str>,
        direction: Option<i64>,
        first_frame: usize,
    ) {
        let Some(sprite) = sprite else {
            return;
        };
        let frames = match action {
            None => sprite.frames,
            Some(name) => match sprite.actions.iter().find(|clip| clip.name == name) {
                Some(clip) => clip.frames,
                None => return,
            },
        };
        let Ok(frames) = usize::try_from(frames) else {
            return;
        };
        let geometry = frame_geometry(sprite, action);
        if !(1..=8).contains(&geometry.dirs)
            // Long source strips are valid and sometimes cannot use the
            // direct-atlas path. Bound them by the existing request-pool cap
            // instead of silently rejecting every clip above 16 frames.
            || !(1..=MAX_IMAGES).contains(&frames)
            || !geometry.fw.is_finite()
            || !geometry.fh.is_finite()
            || geometry.fw < 1.0
            || geometry.fh < 1.0
        {
            return;
        }
        let area = u64::from(geometry.fw as u32).saturating_mul(u64::from(geometry.fh as u32));
        let mut batch = Vec::new();
        for d in 0..geometry.dirs {
            if direction.is_some_and(|wanted| wanted.rem_euclid(geometry.dirs) != d) {
                continue;
            }
            for offset in 0..frames {
                let frame = (first_frame + offset) % frames;
                if let Some(url) = frame_url_with_override(sprite, d, action, 0.0, Some(frame)) {
                    if !self.seen.contains(&url) {
                        batch.push(url);
                    }
                }
            }
        }
        let charge = area.saturating_mul(batch.len() as u64);
        if self.urls.len() + batch.len() > MAX_IMAGES
            || self.pixels.saturating_add(charge) > MAX_PIXELS
        {
            return;
        }
        self.pixels += charge;
        for url in batch {
            self.seen.insert(url.clone());
            self.urls.push(url);
        }
    }

    pub(super) fn finish(self) -> Vec<String> {
        self.urls
    }
}
