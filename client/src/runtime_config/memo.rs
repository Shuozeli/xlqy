//! Answers that are worked out once for each question. The names of the
//! pictures on screen are asked for on every frame and seldom change.

use bevy::platform::collections::HashMap;

/// At most `limit` answers; all are dropped when another one comes.
pub(crate) struct Memo<V> {
    known: HashMap<Box<[u8]>, V>,
    limit: usize,
}

impl<V: Clone> Memo<V> {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            known: HashMap::default(),
            limit,
        }
    }

    pub(crate) fn get_or(&mut self, question: &[u8], work_out: impl FnOnce() -> V) -> V {
        if let Some(answer) = self.known.get(question) {
            return answer.clone();
        }
        let answer = work_out();
        if self.known.len() >= self.limit {
            self.known.clear();
        }
        self.known.insert(question.into(), answer.clone());
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_worked_out_once() {
        // Arrange
        let (mut memo, mut worked) = (Memo::new(4), 0);

        // Act
        let answers = [b"a", b"a", b"b", b"a"].map(|question| {
            memo.get_or(question, || {
                worked += 1;
                question.to_vec()
            })
        });

        // Assert
        assert_eq!(answers, [b"a", b"a", b"b", b"a"]);
        assert_eq!(worked, 2);
    }

    #[test]
    fn the_memory_is_bounded() {
        // Arrange
        let mut memo = Memo::new(2);

        // Act
        for question in 0..5_u8 {
            memo.get_or(&[question], || question);
        }

        // Assert
        assert!(memo.known.len() <= 2, "{}", memo.known.len());
        assert_eq!(memo.get_or(&[4], || 9), 4);
    }
}
