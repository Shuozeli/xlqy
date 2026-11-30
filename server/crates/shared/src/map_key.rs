//! Map instance keys.
//!
//! The authoritative server keys every live map by a string. Public source
//! maps use their original name (`小比武场`). Private dungeon copies use
//! `<base>@<kind>:<id>` (`小比武场@tower:7`). Clients never see the suffix:
//! every outbound protocol field carrying a map name passes through
//! [`base_map_name`], so existing desktop clients load the original base map.
//! Original source map names never contain [`INSTANCE_MARKER`].

use crate::models::S2cMsg;

/// Separator between a base map name and its private instance suffix.
pub const INSTANCE_MARKER: char = '@';

/// Base (client-visible, terrain/passability) map name of a server map key.
pub fn base_map_name(key: &str) -> &str {
    key.split_once(INSTANCE_MARKER)
        .map_or(key, |(base, _)| base)
}

/// True when `key` names a private map instance rather than a public map.
pub fn is_instance_key(key: &str) -> bool {
    key.contains(INSTANCE_MARKER)
}

/// Compose a private instance key.
pub fn instance_key(base: &str, kind: &str, id: &str) -> String {
    format!("{base}{INSTANCE_MARKER}{kind}:{id}")
}

fn strip(value: &mut String) {
    if let Some(index) = value.find(INSTANCE_MARKER) {
        value.truncate(index);
    }
}

/// Rewrite every map-name field of an owned outbound message to its base
/// map name. `encode_s2c` performs the same projection on borrowed fields;
/// this owned form serves transports that convert `S2cMsg` by value.
pub fn strip_instance_keys(message: &mut S2cMsg) {
    match message {
        S2cMsg::LoginOk { chars, .. } => {
            for character in chars {
                strip(&mut character.map);
            }
        }
        S2cMsg::EnterMap { map_id, .. }
        | S2cMsg::MapPkMode { map_id, .. }
        | S2cMsg::NpcVisibility { map_id, .. }
        | S2cMsg::ActorMotionStopped { map_id, .. }
        | S2cMsg::ActionResult { map_id, .. }
        | S2cMsg::SkillPresentation { map_id, .. }
        | S2cMsg::MapPresentation { map_id, .. } => strip(map_id),
        S2cMsg::MoveAck { ack } => strip(&mut ack.map_id),
        S2cMsg::ActorRunReaffirmed { reaffirmed } => strip(&mut reaffirmed.map_id),
        S2cMsg::EntityMovement { movement } => strip(&mut movement.map_id),
        S2cMsg::ActorMotionPlan { plan } => strip(&mut plan.map_id),
        S2cMsg::TeamUpdate {
            inspection: Some(inspection),
            ..
        } => strip(&mut inspection.map_id),
        S2cMsg::FriendList { friends } => {
            for friend in friends {
                strip(&mut friend.map);
            }
        }
        S2cMsg::FriendProfile { location, .. } => strip(location),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_name_of_an_instance_key_is_the_public_map() {
        // Arrange
        let key = instance_key("小比武场", "tower", "42");

        // Act
        let base = base_map_name(&key);

        // Assert
        assert_eq!(key, "小比武场@tower:42");
        assert_eq!(base, "小比武场");
        assert!(is_instance_key(&key));
        assert!(!is_instance_key("小比武场"));
        assert_eq!(base_map_name("杭州城"), "杭州城");
    }

    #[test]
    fn owned_messages_lose_the_instance_suffix() {
        // Arrange
        let mut message = S2cMsg::MapPkMode {
            map_id: instance_key("小比武场", "tower", "1"),
            pk_mode: 2,
        };

        // Act
        strip_instance_keys(&mut message);

        // Assert
        assert!(matches!(message, S2cMsg::MapPkMode { ref map_id, .. } if map_id == "小比武场"));
    }
}
