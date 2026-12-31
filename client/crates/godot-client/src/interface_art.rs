//! Pictures of windows and keys: the enlarged copy of a small original under
//! `hd/`, and the smaller sizes a big picture needs to be drawn small.
//!
//! Pictures of the map and of actors are not looked up here: their places and
//! sizes on the screen are cut for the originals.

use image::{Rgba, RgbaImage};

/// The enlarged copy of a window picture, or `None` for a picture that has
/// none by design. The copy may be missing: an older APK has only originals.
pub fn enlarged(relative: &str) -> Option<String> {
    const WHOLE: [&str; 6] = [
        "items/",
        "ui/character-creation/",
        "ui/character-team/portraits/",
        "ui/dialogue/heads/",
        "ui/session/",
        "ui/tasks/",
    ];
    let (stem, kind) = relative.rsplit_once('.')?;
    let skill = stem.starts_with("skills/") && stem.ends_with("_icon");
    let shown_in_windows = skill || WHOLE.iter().any(|folder| stem.starts_with(folder));
    (shown_in_windows && matches!(kind, "png" | "jpg")).then(|| format!("hd/{stem}.webp"))
}

/// Backdrops fill the screen, and the figures before the game have their size
/// on the screen; everything else is drawn smaller than it is.
pub fn needs_smaller_sizes(relative: &str) -> bool {
    const AS_LARGE: [&str; 2] = ["ui/session/", "ui/character-creation/"];
    enlarged(relative).is_some() && !AS_LARGE.iter().any(|folder| relative.starts_with(folder))
        || relative.starts_with("ui/phone-keys/")
}

/// The picture and its halves down to 1×1, one after the other, as Godot wants
/// them. Colours are weighted by their alpha, and transparent pixels take the
/// colour around them: a cut-out icon gets no dark rim when it is scaled.
pub fn with_smaller_sizes(picture: RgbaImage) -> Vec<u8> {
    let mut sizes = vec![picture];
    while sizes.last().is_some_and(|last| last.dimensions() != (1, 1)) {
        let half = halved(&sizes[sizes.len() - 1]);
        sizes.push(half);
    }
    for at in (1..sizes.len()).rev() {
        let (larger, smaller) = sizes.split_at_mut(at);
        spread_colour(&mut larger[at - 1], &smaller[0]);
    }
    sizes.into_iter().flat_map(RgbaImage::into_raw).collect()
}

fn halved(picture: &RgbaImage) -> RgbaImage {
    let (width, height) = picture.dimensions();
    RgbaImage::from_fn((width / 2).max(1), (height / 2).max(1), |x, y| {
        let mut sum = [0u32; 4];
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (x, y) = ((x * 2 + dx).min(width - 1), (y * 2 + dy).min(height - 1));
            let [r, g, b, a] = picture.get_pixel(x, y).0.map(u32::from);
            sum = [sum[0] + r * a, sum[1] + g * a, sum[2] + b * a, sum[3] + a];
        }
        let weight = sum[3].max(1);
        let colour = |channel: u32| ((channel + weight / 2) / weight) as u8;
        Rgba([
            colour(sum[0]),
            colour(sum[1]),
            colour(sum[2]),
            ((sum[3] + 2) / 4) as u8,
        ])
    })
}

fn spread_colour(picture: &mut RgbaImage, half: &RgbaImage) {
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        if pixel.0[3] == 0 {
            let near = half.get_pixel(
                (x / 2).min(half.width() - 1),
                (y / 2).min(half.height() - 1),
            );
            pixel.0[..3].copy_from_slice(&near.0[..3]);
        }
    }
}

#[cfg(test)]
#[path = "interface_art_tests.rs"]
mod tests;
