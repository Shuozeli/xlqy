//! Requests of other players that wait for an answer (team, friend, guild and
//! trade). Several can be open at once: they are shown one after the other,
//! oldest first, and every answer names the player it is for.

/// A new request goes to the end of the list, one that is already there keeps
/// its place (the server repeats the first one whenever another ends), and one
/// that is over leaves.
pub fn update_open_requests<T: PartialEq>(requests: &mut Vec<T>, request: T, active: bool) {
    if !active {
        requests.retain(|open| *open != request);
    } else if !requests.contains(&request) {
        requests.push(request);
    }
}

/// The request id of a guild decision carries which request it answers: the
/// server sends it back with the result, which has no name of its own.
pub fn guild_decision_id(serial: u64, name: &str) -> u64 {
    (u64::from(name_mark(name)) << 32) | (serial & u64::from(u32::MAX))
}

/// Whether the result with `request_id` is about the request of `name`.
pub fn is_guild_decision_for(request_id: u64, name: &str) -> bool {
    request_id >> 32 == u64::from(name_mark(name))
}

/// FNV-1a.
fn name_mark(name: &str) -> u32 {
    name.bytes().fold(0x811c_9dc5, |mark, byte| {
        (mark ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_keep_the_order_in_which_they_came() {
        // Arrange
        let mut open = Vec::new();

        // Act
        update_open_requests(&mut open, "甲", true);
        update_open_requests(&mut open, "乙", true);
        update_open_requests(&mut open, "丙", true);
        update_open_requests(&mut open, "乙", false);
        update_open_requests(&mut open, "甲", true);

        // Assert
        assert_eq!(open, ["甲", "丙"]);
    }

    #[test]
    fn a_guild_decision_is_found_again_by_its_id() {
        // Arrange
        let id = guild_decision_id(7, "青云帮");

        // Act
        let own = is_guild_decision_for(id, "青云帮");
        let other = is_guild_decision_for(id, "天山派");

        // Assert
        assert!(own);
        assert!(!other);
        assert_ne!(id, guild_decision_id(8, "青云帮"));
    }
}
