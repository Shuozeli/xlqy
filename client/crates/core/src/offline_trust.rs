//! Client pre-checks of 离线托管 (source `Exit.cpp` `OnLeaveClick`).

/// `Exit.cpp:16-28` `OnLeaveClick`: the client refuses 离线托管 below level
/// 20 or without 托管时间 before any countdown or request. An unknown time
/// (no state update yet) is left to the authoritative server check.
pub fn offline_trust_refusal(level: i64, manage_time_seconds: Option<i32>) -> Option<&'static str> {
    if level < 20 {
        return Some(crate::tr!("等级不到20级不能离线托管"));
    }
    if manage_time_seconds.is_some_and(|seconds| seconds <= 0) {
        return Some(crate::tr!("没有托管时间无法离线托管"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_trust_below_level_twenty_is_refused_on_the_client() {
        // Arrange
        let (level, time) = (19, Some(3_600));

        // Act
        let refusal = offline_trust_refusal(level, time);

        // Assert
        assert_eq!(refusal, Some("等级不到20级不能离线托管"));
    }

    #[test]
    fn offline_trust_without_time_is_refused_on_the_client() {
        // Arrange
        let (level, time) = (40, Some(0));

        // Act
        let refusal = offline_trust_refusal(level, time);

        // Assert
        assert_eq!(refusal, Some("没有托管时间无法离线托管"));
    }

    #[test]
    fn offline_trust_with_level_and_time_is_sent() {
        // Arrange
        let (level, time) = (40, Some(60));

        // Act
        let refusal = offline_trust_refusal(level, time);

        // Assert
        assert_eq!(refusal, None);
    }
}
