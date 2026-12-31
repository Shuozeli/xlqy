//! When to give up a browser storage that does not answer. One slow read says
//! little: the browser may have been busy, or the page in the background, and
//! then every read that was waiting runs out of time together. Only silence
//! that goes on, read after read, means that it is stuck.

/// How long a read may take: at first, and after the storage has just been
/// silent once and twice.
const WAITS_MS: [i32; 3] = [5_000, 2_000, 1_000];

#[derive(Debug, Default)]
pub struct Silence {
    /// Times in a row that the storage gave no answer.
    times: usize,
    /// When the last of them was counted.
    counted_ms: u64,
}

impl Silence {
    /// How long the next read may take.
    pub fn wait_ms(&self) -> i32 {
        WAITS_MS[self.times.min(WAITS_MS.len() - 1)]
    }

    /// The storage answered, however late.
    pub fn answered(&mut self) {
        self.times = 0;
    }

    /// A read asked at `asked_ms` got no answer until `now_ms`. Whether the
    /// storage is to be given up. Reads that waited side by side count once.
    pub fn unanswered(&mut self, asked_ms: u64, now_ms: u64) -> bool {
        if self.times == 0 || asked_ms >= self.counted_ms {
            self.times += 1;
            self.counted_ms = now_ms;
        }
        self.times >= WAITS_MS.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_reads_that_run_out_together_do_not_give_the_storage_up() {
        // Arrange
        let mut silence = Silence::default();

        // Act
        let given_up = (0..48).any(|read| silence.unanswered(read, 5_050));

        // Assert
        assert!(!given_up);
        assert_eq!(silence.wait_ms(), 2_000);
    }

    #[test]
    fn silence_read_after_read_gives_the_storage_up() {
        // Arrange
        let mut silence = Silence::default();

        // Act
        let given_up = [(0, 5_000), (5_000, 7_000), (7_000, 8_000)]
            .map(|(asked, now)| silence.unanswered(asked, now));

        // Assert
        assert_eq!(given_up, [false, false, true]);
    }

    #[test]
    fn an_answer_starts_the_count_again() {
        // Arrange
        let mut silence = Silence::default();
        silence.unanswered(0, 5_000);
        silence.unanswered(5_000, 7_000);

        // Act
        silence.answered();

        // Assert
        assert_eq!(silence.wait_ms(), 5_000);
        assert!(!silence.unanswered(8_000, 13_000));
    }
}
