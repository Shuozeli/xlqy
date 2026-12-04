//! Native transport limits and the check of outbound frames. Inbound
//! reassembly is the engine's client link (`engine_wire::link`).

// The authoritative server's read_frame accepts at most a 4 MiB FlatBuffers
// body. All desktop transports must agree on that limit before allocating.
pub(super) const MAX_FRAME_BODY_BYTES: usize = 4 * 1024 * 1024;
pub(super) const MAX_FRAME_BYTES: usize = MAX_FRAME_BODY_BYTES + 4;
/// An inbound frame may carry a whole game frame inside the engine envelope.
pub(super) const MAX_INBOUND_BODY_BYTES: usize =
    MAX_FRAME_BODY_BYTES + engine_wire::envelope::MAX_OVERHEAD;
pub(super) const MAX_INBOUND_BYTES: usize = MAX_INBOUND_BODY_BYTES + 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum FrameError {
    Empty,
    Oversized,
    IncompleteOutbound,
}

pub(super) fn validate_outbound(bytes: &[u8]) -> Result<(), FrameError> {
    if bytes.len() < 4 {
        return Err(FrameError::IncompleteOutbound);
    }
    let length = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
    if length == 0 {
        return Err(FrameError::Empty);
    }
    if length > MAX_FRAME_BODY_BYTES {
        return Err(FrameError::Oversized);
    }
    if bytes.len() != length + 4 {
        return Err(FrameError::IncompleteOutbound);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(payload: &[u8]) -> Vec<u8> {
        let mut result = (payload.len() as u32).to_le_bytes().to_vec();
        result.extend_from_slice(payload);
        result
    }

    #[test]
    fn outbound_requires_exactly_one_complete_binary_frame() {
        // Arrange
        let valid = frame(b"hello");
        let mut coalesced = valid.clone();
        coalesced.extend_from_slice(&valid);

        // Act
        let valid_result = validate_outbound(&valid);
        let short_result = validate_outbound(&valid[..4]);
        let coalesced_result = validate_outbound(&coalesced);

        // Assert
        assert_eq!(valid_result, Ok(()));
        assert_eq!(short_result, Err(FrameError::IncompleteOutbound));
        assert_eq!(coalesced_result, Err(FrameError::IncompleteOutbound));
    }

    #[test]
    fn the_authoritative_maximum_frame_may_be_sent_and_one_byte_more_may_not() {
        // Arrange
        let largest = frame(&vec![7; MAX_FRAME_BODY_BYTES]);
        let oversized = frame(&vec![7; MAX_FRAME_BODY_BYTES + 1]);

        // Act
        let results = (validate_outbound(&largest), validate_outbound(&oversized));

        // Assert
        assert_eq!(results, (Ok(()), Err(FrameError::Oversized)));
    }
}
