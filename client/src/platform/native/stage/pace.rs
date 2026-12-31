//! How even the frames come, for a comparison with the browser build.

use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Frames {
    last: Option<Instant>,
    /// Milliseconds from the start of one frame to the start of the next.
    gaps: Vec<f64>,
    /// Milliseconds that the game's own thread worked on each frame.
    work: Vec<f64>,
}

static FRAMES: Mutex<Frames> = Mutex::new(Frames { last: None, gaps: Vec::new(), work: Vec::new() });

pub(super) fn note(began: Instant, worked: Duration) {
    let mut frames = FRAMES.lock().unwrap();
    if let Some(last) = frames.last.replace(began) {
        frames.gaps.push((began - last).as_secs_f64() * 1_000.0);
    }
    frames.work.push(worked.as_secs_f64() * 1_000.0);
}

/// The numbers since the last call.
pub(super) fn take() -> String {
    let Frames { gaps, work, .. } = std::mem::take(&mut *FRAMES.lock().unwrap());
    let late = gaps.iter().filter(|gap| **gap > 25.0).count();
    format!(
        "{{\"frames\":{},\"late\":{late},\"gap\":{},\"work\":{}}}",
        gaps.len(),
        spread(gaps),
        spread(work)
    )
}

/// `[middle, 95%, 99%, longest]`
fn spread(mut values: Vec<f64>) -> String {
    values.sort_by(f64::total_cmp);
    let at = |share: f64| values.get((values.len() as f64 * share) as usize).or(values.last());
    let shown = [0.5, 0.95, 0.99, 1.0].map(|share| at(share).copied().unwrap_or(0.0));
    format!("{shown:.1?}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spread_names_the_middle_and_the_longest() {
        // Arrange
        let values = (1..=100).map(f64::from).collect();

        // Act
        let shown = (spread(values), spread(Vec::new()));

        // Assert
        assert_eq!(shown.0, "[51.0, 96.0, 100.0, 100.0]");
        assert_eq!(shown.1, "[0.0, 0.0, 0.0, 0.0]");
    }
}
