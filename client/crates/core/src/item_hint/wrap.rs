//! Word wrapping of translated hint text.
//!
//! The source hint panel is a fixed 132 px (`ITEM_HINT_WIDTH`): 11 song12
//! CJK glyphs or 22 ASCII cells. Chinese lines were laid out for it; an
//! English line wider than the panel is wrapped at word boundaries onto
//! continuation lines of the same tone (Chinese lines are never touched).

use super::model::HintLine;

/// 6 px song12 cells per hint line.
pub(super) const HINT_CELLS: usize = 22;

/// Width of `text` in 6 px cells (a CJK glyph takes two).
fn cells(text: &str) -> usize {
    text.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum()
}

/// `text` split into lines of at most `limit` cells, at spaces; a word
/// longer than a line is cut. Empty text gives no line.
pub(super) fn words(text: &str, limit: usize) -> Vec<String> {
    let limit = limit.max(1);
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let mut word = word.to_owned();
        while cells(&word) > limit {
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            let mut head = String::new();
            for c in word.chars() {
                if cells(&head) + cells(c.encode_utf8(&mut [0; 4])) > limit {
                    break;
                }
                head.push(c);
            }
            word = word[head.len()..].to_owned();
            lines.push(head);
        }
        if line.is_empty() {
            line = word;
        } else if cells(&line) + 1 + cells(&word) <= limit {
            line.push(' ');
            line.push_str(&word);
        } else {
            lines.push(std::mem::replace(&mut line, word));
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Every line without CJK that is wider than the panel, wrapped onto
/// continuation lines with its tone. Chinese lines are kept as they are.
pub(super) fn fit(lines: Vec<HintLine>) -> Vec<HintLine> {
    let mut fitted = Vec::with_capacity(lines.len());
    for line in lines {
        if cells(&line.text) <= HINT_CELLS || crate::i18n::text::contains_cjk(&line.text) {
            fitted.push(line);
            continue;
        }
        for part in words(&line.text, HINT_CELLS) {
            fitted.push(HintLine::new(part, line.tone));
        }
    }
    fitted
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item_hint::HintTone;

    #[test]
    fn english_words_wrap_within_the_panel() {
        // Arrange
        let text = "Restores a little health over a short while";

        // Act
        let lines = words(text, HINT_CELLS);

        // Assert
        assert_eq!(lines, ["Restores a little", "health over a short", "while"]);
        assert!(lines.iter().all(|line| cells(line) <= HINT_CELLS));
    }

    #[test]
    fn a_word_longer_than_a_line_is_cut() {
        // Arrange
        let text = "abcdefghijklmnopqrstuvwxyz";

        // Act
        let lines = words(text, 10);

        // Assert
        assert_eq!(lines, ["abcdefghij", "klmnopqrst", "uvwxyz"]);
    }

    #[test]
    fn empty_text_has_no_line() {
        // Arrange
        let text = "  ";

        // Act
        let lines = words(text, HINT_CELLS);

        // Assert
        assert!(lines.is_empty());
    }

    #[test]
    fn chinese_lines_are_never_wrapped() {
        // Arrange
        let long = "品质类别 下品凡器品质类别 下品凡器".to_owned();
        let lines = vec![HintLine::new(long.clone(), HintTone::White)];

        // Act
        let fitted = fit(lines);

        // Assert
        assert_eq!(fitted.len(), 1);
        assert_eq!(fitted[0].text, long);
    }

    #[test]
    fn wide_english_line_keeps_its_tone_on_every_part() {
        // Arrange
        let lines = vec![HintLine::new(
            "Required Gender: Female and more".to_owned(),
            HintTone::Red,
        )];

        // Act
        let fitted = fit(lines);

        // Assert
        assert_eq!(fitted.len(), 2);
        assert!(fitted.iter().all(|line| line.tone == HintTone::Red));
    }
}
