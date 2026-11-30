//! The original client measured every edit box and name in GBK bytes: an ASCII
//! character costs one byte and every other (double-byte) character costs two.
//! The Rust client stores UTF-8, so limits are enforced through this count
//! rather than `str::len` (UTF-8 bytes) or `chars().count()`.

/// GBK byte cost of one character as the source edit boxes counted it.
pub const fn source_char_bytes(character: char) -> usize {
    if (character as u32) < 0x80 {
        1
    } else {
        2
    }
}

/// GBK byte length of `value`.
pub fn source_byte_len(value: &str) -> usize {
    value.chars().map(source_char_bytes).sum()
}

/// Longest prefix of `value` that fits in `maximum` GBK bytes without
/// splitting a double-byte character.
pub fn truncate_source_bytes(value: &str, maximum: usize) -> &str {
    let mut used = 0;
    for (index, character) in value.char_indices() {
        used += source_char_bytes(character);
        if used > maximum {
            return &value[..index];
        }
    }
    value
}

/// Menpai.cpp `GpInputBox->Input` byte limits (85-120, 499): notice 44,
/// 职位/称号/帮费 8, every reason 18. Other modals keep their own caps.
pub(crate) fn cap_guild_input(modal: Option<&crate::Modal>, value: String) -> String {
    let Some(crate::Modal::Input { verb, .. }) = modal else {
        return value;
    };
    let limit = match verb.as_str() {
        "guild-notice-publish" => 44,
        "guild-rank-assign" | "guild-title-assign" | "guild-donate" => 8,
        "guild-member-kick" | "guild-leave" | "guild-master-transfer" | "guild-dissolve" => 18,
        _ => return value,
    };
    truncate_source_bytes(&value, limit).to_string()
}

/// C `atoi`: optional leading whitespace and sign, then leading digits.
pub(crate) fn source_atoi(value: &str) -> i32 {
    let value = value.trim_start();
    let (sign, digits) = match value.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, value.strip_prefix('+').unwrap_or(value)),
    };
    let magnitude = digits
        .chars()
        .take_while(char::is_ascii_digit)
        .fold(0_i32, |total, digit| {
            total
                .saturating_mul(10)
                .saturating_add(digit as i32 - '0' as i32)
        });
    sign * magnitude
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guild_input_boxes_truncate_by_source_bytes() {
        // Arrange
        let input = |verb: &str| crate::Modal::Input {
            owner: crate::ModalOwner::Guild,
            prompt: String::new(),
            verb: verb.into(),
            idx: 0,
        };

        // Act
        let title = cap_guild_input(Some(&input("guild-title-assign")), "长老护法甲".into());
        let reason = cap_guild_input(Some(&input("guild-leave")), "一二三四五六七八九十".into());
        let other = cap_guild_input(Some(&input("chat")), "一二三四五六七八九十".into());

        // Assert: 8 bytes are four double-byte characters, 18 are nine.
        assert_eq!(title, "长老护法");
        assert_eq!(reason, "一二三四五六七八九");
        assert_eq!(other, "一二三四五六七八九十");
    }

    #[test]
    fn chinese_characters_cost_two_source_bytes_and_ascii_one() {
        // Arrange
        let mixed = "仙a侣1";

        // Act
        let length = source_byte_len(mixed);

        // Assert
        assert_eq!(length, 6);
    }

    #[test]
    fn truncation_never_splits_a_double_byte_character() {
        // Arrange
        let value = "a仙侣";

        // Act
        let truncated = truncate_source_bytes(value, 4);

        // Assert
        assert_eq!(truncated, "a仙");
    }
}
