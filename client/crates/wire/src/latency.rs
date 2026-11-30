//! Transport liveness frames: `S2cHeartbeat` and the `C2sPing`/`S2cPong`
//! latency probe (`latency.fbs`, source GameMain.cpp NM_PING).

use crate::decode::S2cKind;
use crate::proto::wrapper::xlqy3::proto as p;

/// Size-prefixed `C2sWrapper { C2sPing { nonce } }`.
pub fn encode_ping(nonce: u32) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::with_capacity(32);
    let ping = p::C2sPing::create(&mut b, &p::C2sPingArgs { nonce });
    let wrapper = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sPing,
            msg: Some(ping.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

/// Decode a verified `S2cHeartbeat` or `S2cPong` wrapper.
pub(crate) fn decode(w: &p::S2cWrapper<'_>) -> S2cKind {
    if let Some(pong) = w.msg_as_s2c_pong() {
        return S2cKind::Pong {
            nonce: pong.nonce(),
        };
    }
    match w.msg_as_s2c_heartbeat() {
        Some(heartbeat) => S2cKind::Heartbeat {
            server_time_ms: heartbeat.server_time_ms(),
            sequence: heartbeat.sequence(),
            session_revision: heartbeat.session_revision(),
        },
        None => S2cKind::Other(w.msg_type().0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pong_frame(nonce: u32) -> Vec<u8> {
        let mut b = flatbuffers::FlatBufferBuilder::new();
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

    #[test]
    fn ping_encodes_a_size_prefixed_c2s_ping_with_the_nonce() {
        // Arrange
        let nonce = 0x0102_0304;

        // Act
        let frame = encode_ping(nonce);

        // Assert
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).expect("verify");
        assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sPing);
        assert_eq!(
            wrapper.msg_as_c2s_ping().map(|ping| ping.nonce()),
            Some(nonce)
        );
    }

    #[test]
    fn pong_decodes_to_its_nonce() {
        // Arrange
        let frame = pong_frame(99);

        // Act
        let event = crate::decode_s2c(&frame);

        // Assert
        assert!(matches!(event, S2cKind::Pong { nonce: 99 }));
    }
}
