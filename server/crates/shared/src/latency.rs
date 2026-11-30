//! Transport-level latency probe (`latency.fbs`).
//!
//! Source GameMain.cpp sends NM_PING every 1500 ticks and stores the elapsed
//! milliseconds when the reply arrives (Menu.cpp `PING：%dms`). The remake
//! echoes the client's opaque nonce; the probe never reads or writes game
//! state, so it is answered on the transport loop.

use crate::{models::C2sMsg, proto::wrapper::xlqy3::proto as p};
use anyhow::{anyhow, Result};
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

pub(crate) fn encode_c2s<'a>(
    b: &mut FlatBufferBuilder<'a>,
    nonce: u32,
) -> (p::AnyC2s, WIPOffset<UnionWIPOffset>) {
    let ping = p::C2sPing::create(b, &p::C2sPingArgs { nonce });
    (p::AnyC2s::C2sPing, ping.as_union_value())
}

pub(crate) fn decode_c2s(wrapper: p::C2sWrapper<'_>) -> Result<C2sMsg> {
    let ping = wrapper
        .msg_as_c2s_ping()
        .ok_or_else(|| anyhow!("missing C2sPing"))?;
    Ok(C2sMsg::Ping {
        nonce: ping.nonce(),
    })
}

/// Size-prefixed `S2cWrapper { S2cPong }` frame echoing `nonce`.
pub fn pong_frame(nonce: u32) -> Vec<u8> {
    let mut b = FlatBufferBuilder::with_capacity(32);
    let pong = p::S2cPong::create(&mut b, &p::S2cPongArgs { nonce });
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cPong,
            msg: Some(pong.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

/// The echoed nonce when `frame` is a size-prefixed `S2cPong`.
pub fn pong_nonce(frame: &[u8]) -> Option<u32> {
    flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame)
        .ok()?
        .msg_as_s2c_pong()
        .map(|pong| pong.nonce())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::{decode_c2s as decode, encode_c2s as encode, is_world_snapshot_frame};

    #[test]
    fn ping_round_trips_through_the_c2s_wrapper() {
        // Arrange
        let ping = C2sMsg::Ping { nonce: 0xDEAD_BEEF };

        // Act
        let decoded = decode(&encode(&ping)).expect("decode ping");

        // Assert
        assert!(matches!(decoded, C2sMsg::Ping { nonce: 0xDEAD_BEEF }));
    }

    #[test]
    fn pong_frame_carries_the_nonce_and_is_skipped_by_s2c_msg_consumers() {
        // Arrange
        let nonce = 7;

        // Act
        let frame = pong_frame(nonce);

        // Assert
        assert_eq!(pong_nonce(&frame), Some(7));
        assert!(is_world_snapshot_frame(&frame));
    }

    #[test]
    fn malformed_frames_have_no_nonce() {
        // Arrange
        let frame = [3u8, 0, 0, 0, 1, 2, 3];

        // Act
        let nonce = pong_nonce(&frame);

        // Assert
        assert_eq!(nonce, None);
    }
}
