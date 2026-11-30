//! Player jump wire codec and runtime record (`jump.fbs`).
//!
//! Source `KmNpc::DoJump` (blade2 KmNpc.cpp:416-475) sends `NM_SPC_JUMP`
//! `{Name, X, Y, DestX, DestY}`; `RecvSpcJump` (GameServer GameMain.cpp:
//! 1806-1833) deducts 体力 and rebroadcasts the same message. Mid-flight
//! positions travel as ordinary `NM_SPC_POS` checkpoints (`C2sMove`).

use std::time::Instant;

use crate::{
    models::{C2sMsg, S2cMsg},
    proto::wrapper::xlqy3::proto as p,
};
use anyhow::{anyhow, Result};
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

/// Source `GetDistance` (GameMain.cpp:12288): `sqrt(dx² + 4·dy²)`, the
/// isometric distance both `DoJump` and `RecvSpcJump` measure.
#[must_use]
pub fn source_distance(dx: i32, dy: i32) -> i32 {
    let total = i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy) * 4;
    (total as f64).sqrt() as i32
}

/// Where the source `OnJump` leaves the jumper: frame 8 applies the frame-7
/// offset `7 * (Dt / 8) * Cos / 1000`, i.e. seven eighths of the way.
#[must_use]
pub fn source_landing(from: (u16, u16), to: (u16, u16)) -> (u16, u16) {
    let (dx, dy) = (
        i32::from(to.0) - i32::from(from.0),
        i32::from(to.1) - i32::from(from.1),
    );
    let distance = source_distance(dx, dy);
    if distance <= 0 {
        return from;
    }
    let along = 7 * (distance / 8);
    let x = i32::from(from.0) + along * (dx * 1000 / distance) / 1000;
    let y = i32::from(from.1) + along * (dy * 1000 / distance) / 1000;
    (
        x.clamp(0, i32::from(u16::MAX)) as u16,
        y.clamp(0, i32::from(u16::MAX)) as u16,
    )
}

/// Server-owned record of the jump in flight. `from` is the authoritative
/// position when the jump was accepted; `to` is the requested landing point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JumpFlight {
    pub from: (u16, u16),
    pub to: (u16, u16),
    pub distance: i32,
    /// Farthest accepted progress along `from -> to`, in source distance.
    pub progress: i32,
    pub deadline: Instant,
}

/// Connection-local jump state: the flight (only meaningful while the actor
/// is in `EntityState::Jump`) and the anti-cheat cooldown deadline.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JumpRuntime {
    pub flight: Option<JumpFlight>,
    pub cooldown_until: Option<Instant>,
}

pub(crate) fn encode_c2s<'a>(
    b: &mut FlatBufferBuilder<'a>,
    (x, y): (u16, u16),
    (dest_x, dest_y): (u16, u16),
) -> (p::AnyC2s, WIPOffset<UnionWIPOffset>) {
    let jump = p::C2sJump::create(
        b,
        &p::C2sJumpArgs {
            x,
            y,
            dest_x,
            dest_y,
        },
    );
    (p::AnyC2s::C2sJump, jump.as_union_value())
}

pub(crate) fn decode_c2s(wrapper: p::C2sWrapper<'_>) -> Result<C2sMsg> {
    let jump = wrapper
        .msg_as_c2s_jump()
        .ok_or_else(|| anyhow!("missing C2sJump"))?;
    Ok(C2sMsg::Jump {
        x: jump.x(),
        y: jump.y(),
        dest_x: jump.dest_x(),
        dest_y: jump.dest_y(),
    })
}

pub(crate) fn encode_s2c<'a>(
    b: &mut FlatBufferBuilder<'a>,
    entity_id: &str,
    (from_x, from_y): (u16, u16),
    (to_x, to_y): (u16, u16),
) -> (p::AnyS2c, WIPOffset<UnionWIPOffset>) {
    let entity_id = b.create_string(entity_id);
    let jump = p::S2cPlayerJump::create(
        b,
        &p::S2cPlayerJumpArgs {
            entity_id: Some(entity_id),
            from_x,
            from_y,
            to_x,
            to_y,
        },
    );
    (p::AnyS2c::S2cPlayerJump, jump.as_union_value())
}

pub(crate) fn decode_s2c(wrapper: p::S2cWrapper<'_>) -> Result<S2cMsg> {
    let jump = wrapper
        .msg_as_s2c_player_jump()
        .ok_or_else(|| anyhow!("missing S2cPlayerJump"))?;
    Ok(S2cMsg::PlayerJump {
        entity_id: jump.entity_id().unwrap_or("").to_string(),
        from_x: jump.from_x(),
        from_y: jump.from_y(),
        to_x: jump.to_x(),
        to_y: jump.to_y(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::{decode_c2s, decode_s2c, encode_c2s, encode_s2c};

    #[test]
    fn jump_request_round_trips_through_the_c2s_wrapper() {
        // Arrange
        let jump = C2sMsg::Jump {
            x: 320,
            y: 160,
            dest_x: 520,
            dest_y: 200,
        };

        // Act
        let decoded = decode_c2s(&encode_c2s(&jump)).unwrap();

        // Assert
        assert!(matches!(
            decoded,
            C2sMsg::Jump {
                x: 320,
                y: 160,
                dest_x: 520,
                dest_y: 200
            }
        ));
    }

    #[test]
    fn player_jump_round_trips_through_the_s2c_wrapper() {
        // Arrange
        let jump = S2cMsg::PlayerJump {
            entity_id: "entity/player/少侠".into(),
            from_x: 100,
            from_y: 200,
            to_x: 300,
            to_y: 220,
        };

        // Act
        let decoded = decode_s2c(&encode_s2c(&jump)).unwrap();

        // Assert
        assert!(matches!(
            decoded,
            S2cMsg::PlayerJump { ref entity_id, from_x: 100, from_y: 200, to_x: 300, to_y: 220 }
                if entity_id == "entity/player/少侠"
        ));
    }

    #[test]
    fn the_source_arc_lands_at_seven_eighths_of_the_jump() {
        // Arrange
        let (from, to) = ((320, 320), (520, 320));

        // Act
        let landing = source_landing(from, to);

        // Assert: Dt/8 = 25, frame 8 applies 7 * 25.
        assert_eq!(landing, (495, 320));
    }

    #[test]
    fn source_distance_weights_the_vertical_axis_twice() {
        // Arrange
        let (dx, dy) = (300, 200);

        // Act
        let distance = source_distance(dx, dy);

        // Assert: sqrt(300² + 4·200²) = 500.
        assert_eq!(distance, 500);
    }
}
