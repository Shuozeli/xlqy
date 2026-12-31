//! Per-frame time budget for generated-frame work on a single-threaded
//! target. The browser/Electron build decodes sheets and composes frames on
//! the main thread inside asset-reader futures; each unit of work first
//! checks the budget and otherwise waits for the next rendered frame, so no
//! single frame absorbs a whole burst of frame builds.

/// Generated-frame and image-readback work allowed per rendered frame on WASM.
/// Native `createImageBitmap` decodes PNG/JPEG off-thread, leaving ~6.7 ms for
/// Bevy + egui rendering at 60 FPS while draining burst loads 2.5x faster.
#[cfg(target_arch = "wasm32")]
pub const WASM_FRAME_BUDGET_MS: f64 = 3.5;
/// Boosted per-frame decode/unpack budget while the initial viewport map tiles
/// and on-screen scene objects are still settling after entering a map.
#[cfg(target_arch = "wasm32")]
pub const WASM_INITIAL_MAP_BUDGET_MS: f64 = 28.0;
/// Pixels decoded per fallback Rust sheet-decode step.
#[cfg(target_arch = "wasm32")]
pub const DECODE_STEP_PIXELS: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct FrameBudget {
    limit_ms: f64,
    generation: u64,
    spent_ms: f64,
}

impl FrameBudget {
    pub const fn new(limit_ms: f64) -> Self {
        Self {
            limit_ms,
            generation: 0,
            spent_ms: 0.0,
        }
    }

    pub fn set_limit_ms(&mut self, limit_ms: f64) {
        if limit_ms.is_finite() && limit_ms > 0.0 {
            self.limit_ms = limit_ms;
        }
    }

    /// A new rendered frame starts: reset the spent time.
    pub fn begin_frame(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.spent_ms = 0.0;
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether another unit of work may start in this frame.
    pub fn has_room(&self) -> bool {
        self.has_room_beyond(0.0)
    }

    /// Whether a unit that may overdraw the budget by `extra_ms` may start.
    pub fn has_room_beyond(&self, extra_ms: f64) -> bool {
        self.spent_ms < self.limit_ms + extra_ms
    }

    pub fn charge(&mut self, elapsed_ms: f64) {
        if elapsed_ms.is_finite() && elapsed_ms > 0.0 {
            self.spent_ms += elapsed_ms;
        }
    }

    #[cfg(test)]
    pub fn spent_ms(&self) -> f64 {
        self.spent_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_stops_once_the_frame_budget_is_spent() {
        // Arrange
        let mut budget = FrameBudget::new(4.0);
        budget.charge(2.5);

        // Act
        budget.charge(1.6);

        // Assert
        assert!(!budget.has_room());
    }

    #[test]
    fn urgent_work_may_overdraw_the_budget_by_its_extra_only() {
        // Arrange
        let mut budget = FrameBudget::new(4.0);
        budget.charge(5.0);

        // Act
        let within_extra = budget.has_room_beyond(2.0);
        budget.charge(1.5);

        // Assert
        assert!(within_extra && !budget.has_room());
        assert!(!budget.has_room_beyond(2.0));
    }

    #[test]
    fn next_frame_restores_the_budget_and_advances_the_generation() {
        // Arrange
        let mut budget = FrameBudget::new(4.0);
        budget.charge(9.0);
        let before = budget.generation();

        // Act
        budget.begin_frame();

        // Assert
        assert!(budget.has_room());
        assert_eq!(budget.generation(), before + 1);
        assert_eq!(budget.spent_ms(), 0.0);
    }

    #[test]
    fn invalid_elapsed_times_are_not_charged() {
        // Arrange
        let mut budget = FrameBudget::new(4.0);

        // Act
        budget.charge(f64::NAN);
        budget.charge(-3.0);

        // Assert
        assert_eq!(budget.spent_ms(), 0.0);
    }

    #[test]
    fn dynamic_limit_expands_and_contracts_frame_room() {
        let mut budget = FrameBudget::new(10.0);
        budget.charge(12.0);
        assert!(!budget.has_room());

        budget.set_limit_ms(28.0);
        assert!(budget.has_room());

        budget.set_limit_ms(10.0);
        assert!(!budget.has_room());
    }
}
