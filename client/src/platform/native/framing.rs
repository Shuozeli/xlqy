//! Native transport framing for the existing size-prefixed FlatBuffers wire.
//!
//! A WebSocket message may contain a partial frame or several complete frames.
//! Preserve the four-byte little-endian prefix when passing bytes to xlqy-wire.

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

#[derive(Default)]
pub(super) struct FrameDecoder {
    pending: Vec<u8>,
}

impl FrameDecoder {
    pub(super) fn push(&mut self, bytes: &[u8]) -> Result<Vec<Vec<u8>>, FrameError> {
        let mut input = bytes;
        let mut frames = Vec::new();
        while !input.is_empty() {
            if self.pending.len() < 4 {
                let count = (4 - self.pending.len()).min(input.len());
                self.pending.extend_from_slice(&input[..count]);
                input = &input[count..];
                if self.pending.len() < 4 {
                    break;
                }
            }
            let length = u32::from_le_bytes(self.pending[..4].try_into().unwrap()) as usize;
            if length == 0 {
                self.pending.clear();
                return Err(FrameError::Empty);
            }
            if length > MAX_INBOUND_BODY_BYTES {
                self.pending.clear();
                return Err(FrameError::Oversized);
            }
            let frame_len = 4 + length;
            let count = (frame_len - self.pending.len()).min(input.len());
            self.pending.extend_from_slice(&input[..count]);
            input = &input[count..];
            if self.pending.len() == frame_len {
                frames.push(std::mem::take(&mut self.pending));
            }
        }
        Ok(frames)
    }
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
    fn split_header_and_body_are_emitted_as_one_original_frame() {
        // Arrange
        let expected = frame(b"binary-only");
        let mut decoder = FrameDecoder::default();

        // Act
        let first = decoder.push(&expected[..2]).unwrap();
        let second = decoder.push(&expected[2..6]).unwrap();
        let completed = decoder.push(&expected[6..]).unwrap();

        // Assert
        assert!(first.is_empty());
        assert!(second.is_empty());
        assert_eq!(completed, vec![expected]);
    }

    #[test]
    fn coalesced_frames_and_partial_tail_are_drained_in_order() {
        // Arrange
        let first = frame(b"a");
        let second = frame(b"bc");
        let third = frame(b"def");
        let mut packet = first.clone();
        packet.extend_from_slice(&second);
        packet.extend_from_slice(&third[..5]);
        let mut decoder = FrameDecoder::default();

        // Act
        let completed = decoder.push(&packet).unwrap();
        let tail = decoder.push(&third[5..]).unwrap();

        // Assert
        assert_eq!(completed, vec![first, second]);
        assert_eq!(tail, vec![third]);
    }

    #[test]
    fn invalid_length_fails_closed_and_clears_partial_state() {
        // Arrange
        let mut decoder = FrameDecoder::default();
        let oversized = ((MAX_INBOUND_BODY_BYTES + 1) as u32).to_le_bytes();

        // Act
        let empty_error = decoder.push(&0_u32.to_le_bytes()).unwrap_err();
        let oversized_error = decoder.push(&oversized).unwrap_err();
        let recovered = decoder.push(&frame(b"valid")).unwrap();

        // Assert
        assert_eq!(empty_error, FrameError::Empty);
        assert_eq!(oversized_error, FrameError::Oversized);
        assert_eq!(recovered, vec![frame(b"valid")]);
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
    fn authoritative_maximum_frame_round_trips_and_one_extra_byte_is_rejected() {
        // Arrange
        let largest = frame(&vec![7; MAX_FRAME_BODY_BYTES]);
        let oversized_header = ((MAX_FRAME_BODY_BYTES + 1) as u32).to_le_bytes();
        let mut decoder = FrameDecoder::default();

        // Act
        let outbound = validate_outbound(&largest);
        let decoded = decoder.push(&largest).unwrap();
        let oversized = decoder.push(&oversized_header);

        // Assert
        assert_eq!(outbound, Ok(()));
        assert_eq!(decoded, vec![largest]);
        assert_eq!(oversized, Err(FrameError::Oversized));
        assert!(decoder.pending.is_empty());
    }

    #[test]
    fn oversized_header_is_rejected_without_appending_its_body() {
        // Arrange
        let header = ((MAX_FRAME_BODY_BYTES + 1) as u32).to_le_bytes();
        let input = [header.as_slice(), &vec![9; MAX_FRAME_BYTES]].concat();
        let mut decoder = FrameDecoder::default();

        // Act
        let result = decoder.push(&input);

        // Assert
        assert_eq!(result, Err(FrameError::Oversized));
        assert!(decoder.pending.is_empty());
    }
}
