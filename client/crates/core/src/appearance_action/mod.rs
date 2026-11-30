//! Source ActionMenu single-player action identities.

pub fn appearance_action_name(action: u8) -> Option<&'static str> {
    match action {
        20 => Some(crate::tr!("抱拳")),
        21 => Some(crate::tr!("跪拜")),
        22 => Some(crate::tr!("睡觉")),
        23 => Some(crate::tr!("吹笛子")),
        24 => Some(crate::tr!("吹萧")),
        25 => Some(crate::tr!("弹琴")),
        26 => Some(crate::tr!("坐椅子")),
        27 => Some(crate::tr!("打伞")),
        28 => Some(crate::tr!("提灯笼")),
        _ => None,
    }
}

pub fn appearance_action_id(name: &str) -> Option<u8> {
    (20..=28).find(|action| appearance_action_name(*action) == Some(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_action_ids_round_trip_without_aliases() {
        for action in 20..=28 {
            // Arrange
            let name = appearance_action_name(action).expect("source action");

            // Act
            let decoded = appearance_action_id(name);

            // Assert
            assert_eq!(decoded, Some(action));
        }
        assert_eq!(appearance_action_name(0), None);
        assert_eq!(appearance_action_id("御剑"), None);
    }
}
